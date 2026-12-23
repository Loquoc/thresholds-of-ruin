//! Background save scheduling policy and writer status.
use super::*;

/// Background write scheduling and admission bounds for one open save.
///
/// These are host resource policies, not simulation clocks. A write becomes due
/// after the target age and quiet interval, at the [latest start](Self::latest_start)
/// even without a quiet interval, at 75% queue capacity, or on an explicit save
/// request. A due write is not yet durable.
/// [`Engine::open_with_policy`](crate::Engine::open_with_policy) validates the
/// policy before opening the save.
#[derive(Clone, Debug)]
pub struct SavePolicy {
    /// Accepted journal entries between periodic checkpoint captures; at most
    /// 1,000,000. Zero disables periodic captures, not pre-publication capacity
    /// checks required when chart history grows.
    pub checkpoint_interval: u64,
    /// Positive age of the oldest unsaved entry before a quiet-time write is due.
    pub target_interval: Duration,
    /// Maximum age before session backpressure applies. Must be at least
    /// `target_interval` and at most one day. This is not an upper bound on
    /// completion time for slow or failed storage.
    pub max_unsaved_age: Duration,
    /// Quiet time since the last admission needed for a target-age write.
    /// May be zero; must not exceed `max_unsaved_age`.
    pub idle_interval: Duration,
    /// Encoded admission budget, including pending and in-flight journal,
    /// attachment and copied region bytes; between one byte and 1 GiB.
    ///
    /// The record and attachment must fit. Copied region inputs/rows may exceed
    /// this budget only when the queue is empty, so a large first acquisition can
    /// make progress. Checkpoints and other runtime allocations are separate;
    /// this is not a bound on total process memory.
    pub max_pending_bytes: usize,
}
impl Default for SavePolicy {
    fn default() -> Self {
        Self {
            checkpoint_interval: 1024,
            target_interval: Duration::from_secs(30),
            max_unsaved_age: Duration::from_secs(60),
            idle_interval: Duration::from_millis(750),
            // One maximum PNG plus its bounded journal envelope must fit.
            max_pending_bytes: 16 * MAX_PAYLOAD,
        }
    }
}
impl SavePolicy {
    /// Check the field relationships and supported bounds without opening a save.
    /// Returns [`ErrorCode::InvalidRequest`](tor_protocol::ErrorCode::InvalidRequest)
    /// for an invalid policy.
    pub fn validate(&self) -> Result<(), Failure> {
        if self.checkpoint_interval > 1_000_000
            || self.target_interval.is_zero()
            || self.max_unsaved_age < self.target_interval
            || self.max_unsaved_age > Duration::from_secs(86400)
            || self.max_pending_bytes == 0
            || self.max_pending_bytes > 1024 * MAX_PAYLOAD
            || self.idle_interval > self.max_unsaved_age
        {
            return Err(Failure::new(
                tor_protocol::ErrorCode::InvalidRequest,
                "Invalid background save policy",
            ));
        }
        Ok(())
    }
    /// Age of the oldest unsaved entry at which a write starts even while
    /// admissions continue: halfway from the target age to the maximum age.
    ///
    /// Continuous play, such as a bot or autonomous monsters, never leaves a
    /// quiet interval. Waiting for one until the maximum age would start every
    /// such write exactly when backpressure holds play, for the whole batch.
    pub fn latest_start(&self) -> Duration {
        self.target_interval + self.max_unsaved_age.saturating_sub(self.target_interval) / 2
    }
    pub(super) fn due(&self, age: Duration, idle: Duration, bytes: usize, forced: bool) -> bool {
        forced
            || age >= self.latest_start()
            || bytes >= self.max_pending_bytes.saturating_mul(3) / 4
            || (age >= self.target_interval && idle >= self.idle_interval)
    }
    /// Time until a pending batch is due by age and quiet time alone, or zero
    /// if it is already due: the earlier of its quiet opportunity and the
    /// latest start. Later admissions can only defer the quiet opportunity.
    pub(super) fn until_due(&self, age: Duration, idle: Duration) -> Duration {
        let quiet = self
            .target_interval
            .saturating_sub(age)
            .max(self.idle_interval.saturating_sub(idle));
        quiet.min(self.latest_start().saturating_sub(age))
    }
}
/// A point-in-time view of one save writer, not a durability promise for future work.
///
/// A requested sequence is durable once `durable_sequence` reaches it. Accepted
/// work above that sequence can still be lost after a crash. Counters and timings
/// describe this open writer; they are diagnostics, not persisted gameplay state.
/// An engine without a save returns the default, all-zero status.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SaveStatus {
    /// Sequence covered by the latest committed checkpoint, or zero without one.
    pub checkpoint_sequence: u64,
    /// Checkpoints successfully written by this writer since opening.
    pub checkpoints: u64,
    /// Encoded bytes of the latest written checkpoint and its region rows.
    pub checkpoint_bytes: u64,
    /// Encoding time of that checkpoint and its region rows, in milliseconds.
    pub last_checkpoint_ms: u64,
    /// Highest sequence accepted into this save's in-memory queue.
    pub accepted_sequence: u64,
    /// Highest sequence in the successfully committed database prefix.
    pub durable_sequence: u64,
    /// Encoded admission bytes not yet committed, including the in-flight batch.
    pub pending_bytes: usize,
    /// Age of the oldest uncommitted admission in milliseconds, or zero if empty.
    pub unsaved_age_ms: u64,
    /// Whether the worker currently owns a batch for encoding and writing.
    pub saving: bool,
    /// Whether the oldest uncommitted admission reached the maximum age.
    pub overdue: bool,
    /// Latest checkpoint omitted because it exceeded the encoder capacity.
    /// Journal durability continues independently; a later checkpoint clears it.
    pub checkpoint_deferred_sequence: Option<u64>,
    /// Retained background failure. New mutations are rejected while present.
    /// An explicit save retries journal/serialization failures. Capacity-only
    /// checkpoint deferrals are reported separately and do not block admission.
    pub error: Option<String>,
    /// Successful background batches since opening this writer.
    pub batches: u64,
    /// Committed journal-frame bytes since opening, excluding copied sources,
    /// region rows and attachments. Not physical filesystem writes.
    pub journal_bytes: u64,
    /// Total elapsed time of the last successful batch, in milliseconds.
    pub last_batch_ms: u64,
    /// SQLite commit time for the last successful batch, within last_batch_ms.
    pub last_commit_ms: u64,
    /// Statement time inside the last successful batch's transaction before
    /// its commit (rows, checkpoint, history rotation and region cleanup),
    /// within last_batch_ms and disjoint from last_commit_ms.
    pub last_write_ms: u64,
}
