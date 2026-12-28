//! Read-only requests the connection sends on the client's behalf.
//!
//! Each query has a reply budget of [`DEADLINE`]. The budget is charged only for
//! time the connection spends writing or waiting for replies; time a frontend
//! spends between calls (rendering, publishing to another thread) is not the
//! server's delay and never expires a query.
use super::{ConnectionError, Socket};
use futures_util::SinkExt;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::Message;
use tor_protocol::{encode_bounded_json, ClientMessage, Request};

pub(super) const DEADLINE: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(super) struct QueryExpired(pub &'static str);
impl std::fmt::Display for QueryExpired {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}
impl std::error::Error for QueryExpired {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QueryPhase {
    Queue,
    Flush,
    AwaitReply,
}

/// Stored across canceled `next` calls. A queued request is flushed again,
/// never queued again; uncertainty never causes gameplay input to be replayed.
pub(super) struct PendingQuery {
    pub request_id: String,
    /// What is left of this query's reply budget.
    pub remaining: Duration,
    pub phase: QueryPhase,
}

impl PendingQuery {
    pub fn new() -> Self {
        Self {
            request_id: uuid::Uuid::new_v4().to_string(),
            remaining: DEADLINE,
            phase: QueryPhase::Queue,
        }
    }

    /// A query whose identity names its family, so late replies are recognizable.
    pub fn with_prefix(prefix: &str) -> Self {
        let mut query = Self::new();
        query.request_id.insert_str(0, prefix);
        query
    }

    pub fn expired(&self) -> bool {
        self.remaining.is_zero()
    }

    /// Charge time the connection spent waiting while this query was outstanding.
    pub fn charge(&mut self, waited: Duration) {
        self.remaining = self.remaining.saturating_sub(waited);
    }

    /// Advance the stored write phase. Callers bound the wait and charge it;
    /// cancellation keeps the phase, so a queued frame is never queued twice.
    pub async fn send(
        &mut self,
        socket: &mut Socket,
        request: impl FnOnce() -> Request,
        limit: usize,
    ) -> Result<(), ConnectionError> {
        if self.phase == QueryPhase::Queue {
            let message = ClientMessage::Request {
                request_id: self.request_id.clone(),
                request: Box::new(request()),
            };
            socket
                .feed(Message::Text(encode_bounded_json(&message, limit)?.into()))
                .await?;
            self.phase = QueryPhase::Flush;
        }
        if self.phase == QueryPhase::Flush {
            socket.flush().await?;
            self.phase = QueryPhase::AwaitReply;
        }
        Ok(())
    }
}

/// One visual demand at a time. Ordered outcomes continue while a picture is
/// pending; a later visual change dirties the next client-paced picture.
#[derive(Default)]
pub(super) struct ObservationDemand {
    pub pending: Option<PendingQuery>,
    pub dirty: bool,
    urgent: bool,
    pub completed: Option<String>,
}

impl ObservationDemand {
    pub fn automatic(&self, expects_picture: bool) -> bool {
        self.dirty && self.pending.is_none() && (!expects_picture || self.urgent)
    }
    pub fn hurry(&mut self) {
        self.urgent = self.dirty;
    }
    pub fn ensure_pending(&mut self) -> &mut PendingQuery {
        self.pending.get_or_insert_with(PendingQuery::new)
    }
    pub fn outcome(&mut self, visual_changed: bool) {
        self.dirty |= visual_changed;
    }
    pub fn published(&mut self) {
        self.completed = self.pending.take().map(|pending| pending.request_id);
        self.dirty = false;
        self.urgent = false;
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

impl PendingQuery {
    /// Send the request within this query's remaining budget. The caller
    /// meters the wait; a spent budget is reported as `expired`.
    pub async fn send_within(
        &mut self,
        socket: &mut Socket,
        request: impl FnOnce() -> Request,
        limit: usize,
        expired: &'static str,
    ) -> Result<(), ConnectionError> {
        if self.expired() {
            return Err(QueryExpired(expired).into());
        }
        let budget = self.remaining;
        match tokio::time::timeout(budget, self.send(socket, request, limit)).await {
            Ok(result) => result,
            Err(_) => {
                self.remaining = Duration::ZERO;
                Err(QueryExpired(expired).into())
            }
        }
    }
}

/// Time spent waiting on the server, recorded even when a frontend cancels
/// the wait (for example to handle input first).
#[derive(Default)]
pub(super) struct WaitMeter(Arc<AtomicU64>);

impl WaitMeter {
    /// Simulate a cancelled read without sleeping through the query deadline.
    #[cfg(test)]
    pub fn simulate_wait(&self, elapsed: Duration) {
        let mut guard = self.start();
        guard.started -= elapsed;
    }

    /// Record from now until the returned guard is dropped.
    pub fn start(&self) -> WaitGuard {
        WaitGuard {
            total: Arc::clone(&self.0),
            started: Instant::now(),
        }
    }

    /// The waiting recorded since the last call.
    pub fn take(&self) -> Duration {
        Duration::from_nanos(self.0.swap(0, Ordering::Relaxed))
    }
}

pub(super) struct WaitGuard {
    total: Arc<AtomicU64>,
    started: Instant,
}

impl Drop for WaitGuard {
    fn drop(&mut self) {
        let waited = u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.total.fetch_add(waited, Ordering::Relaxed);
    }
}

/// Poll a stored query's write once, without awaiting it.
pub(super) fn poll_write(
    query: &mut PendingQuery,
    socket: &mut Socket,
    request: impl FnOnce() -> Request,
    limit: usize,
    cx: &mut std::task::Context<'_>,
) -> std::task::Poll<Result<(), ConnectionError>> {
    use std::future::Future;
    let mut send = std::pin::pin!(query.send(socket, request, limit));
    send.as_mut().poll(cx)
}
