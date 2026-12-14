//! The background writer thread: batching, checkpoint encoding and commits.
use super::*;

pub(super) fn classify_record_expansion(
    within_limit: Result<bool, tor_simulation::checkpoint::PersistError>,
    sequence: u64,
) -> Result<(), SaveFailure> {
    match within_limit {
        Ok(true) => Ok(()),
        Ok(false) => Err(SaveFailure::CheckpointCapacity { sequence }),
        Err(_) => Err(SaveFailure::Retryable),
    }
}

pub(super) fn encode_background_checkpoint(
    shared: &Shared,
    sequence: u64,
    checkpoint: &DiskCheckpoint,
    capacity_hint: usize,
) -> Result<Vec<u8>, SaveFailure> {
    classify_record_expansion(checkpoint.record_expansion_within_limit(), sequence)?;
    // The body streams in after a header placeholder, sealed once its size is known.
    let mut output = Vec::with_capacity(capacity_hint.clamp(16 * 1024, 2 * 1024 * 1024));
    output.resize(FRAME_HEADER_LEN, 0);
    #[cfg(test)]
    let encoded = checkpoint_failure_tests::encode(shared, checkpoint, output)?;
    #[cfg(not(test))]
    let encoded = match crate::process_diagnostics::checkpoint_byte_limit()
        .map_err(|_| SaveFailure::Retryable)?
    {
        Some(limit) => {
            checkpoint_codec::write_json_classified_with_limit(checkpoint, output, limit)
        }
        None => checkpoint_codec::write_json_classified(checkpoint, output),
    };
    let (mut frame, raw_len) = encoded.map_err(|error| match error {
        checkpoint_codec::EncodeError::CapacityExceeded => {
            SaveFailure::CheckpointCapacity { sequence }
        }
        checkpoint_codec::EncodeError::Other(_) => SaveFailure::Retryable,
    })?;
    codec::seal_checkpoint(&mut frame, raw_len, sequence, &shared.save_id);
    Ok(frame)
}

pub(super) fn run_worker(shared: Arc<Shared>, conn: Connection, path: PathBuf) {
    let test_barrier = std::env::var_os("TOR_TEST_SAVE_BARRIER").map(PathBuf::from);
    let mut conn = Some(conn);
    let mut last_checkpoint_bytes = 64 * 1024usize;
    loop {
        let mut s = shared.state.lock().unwrap();
        let age = s.oldest.map(|t| t.elapsed()).unwrap_or_default();
        let due = !s.pending.is_empty()
            && shared.policy.due(
                age,
                s.last_activity.elapsed(),
                s.status.pending_bytes,
                s.force > s.status.durable_sequence,
            );
        if s.closing && (s.pending.is_empty() || s.status.error.is_some()) {
            break;
        }
        if !due || s.status.error.is_some() {
            if s.pending.is_empty() || s.status.error.is_some() {
                drop(shared.wake.wait(s).unwrap());
            } else {
                let deadline = shared.policy.max_unsaved_age.saturating_sub(age);
                let opportunity = shared.policy.target_interval.saturating_sub(age).max(
                    shared
                        .policy
                        .idle_interval
                        .saturating_sub(s.last_activity.elapsed()),
                );
                drop(
                    shared
                        .wake
                        .wait_timeout(s, deadline.min(opportunity).max(Duration::from_millis(1)))
                        .unwrap(),
                );
            }
            continue;
        }
        let batch: Vec<_> = s.pending.drain(..).collect();
        let mut checkpoint = s.checkpoint.take();
        s.status.saving = true;
        drop(s);
        let start = Instant::now();
        let checkpoint_started = Instant::now();
        let encoded = checkpoint
            .as_ref()
            .map(|(seq, state)| {
                Ok((
                    encode_background_checkpoint(
                        &shared,
                        *seq,
                        &state.encode(&shared.save_id, *seq),
                        last_checkpoint_bytes,
                    )?,
                    RegionWrite::encode(state).map_err(|_| SaveFailure::Retryable)?,
                ))
            })
            .transpose();
        // A checkpoint is optional compaction, not the durability boundary.
        // Discard the oversized capture (never retry it) and commit the same
        // admitted journal/source/region batch against the last good checkpoint.
        // Newer captures concurrently queued in State remain eligible.
        let (encoded, deferred) = match encoded {
            Err(SaveFailure::CheckpointCapacity { sequence }) => {
                checkpoint = None;
                (Ok(None), Some(sequence))
            }
            other => (other, None),
        };
        let checkpoint_ms = checkpoint_started
            .elapsed()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        let checkpoint_bytes = encoded
            .as_ref()
            .ok()
            .and_then(|v| v.as_ref())
            .map(|(b, regions)| {
                (b.len() + regions.rows.iter().map(|r| r.1.len()).sum::<usize>()) as u64
            })
            .unwrap_or(0);
        let mut commit_started = None;
        let mut commit_ms = 0;
        let mut write_ms = 0;
        let outcome = encoded.and_then(|encoded| {
            #[cfg(test)]
            {
                let pause = shared.write_pause.lock().unwrap().take();
                if let Some((entered, resume)) = pause {
                    entered.send(()).map_err(|_| SaveFailure::Retryable)?;
                    resume
                        .recv_timeout(Duration::from_secs(15))
                        .map_err(|_| SaveFailure::Retryable)?;
                }
            }

            crate::process_diagnostics::save_barrier(
                test_barrier.as_deref(),
                Duration::from_secs(30),
            )
            .map_err(|_| SaveFailure::Retryable)?;
            if conn.is_none() {
                conn = Some(connection(&path).map_err(|_| SaveFailure::Retryable)?);
            }
            let write_started = Instant::now();
            let entry_key = *shared.entry_key.lock().unwrap();
            if let Some(row) = entry_key {
                write_pending_entry_key(conn.as_mut().unwrap(), row)
                    .map_err(|_| SaveFailure::Retryable)?;
                *shared.entry_key.lock().unwrap() = None;
            }
            commit_batch(
                conn.as_mut().unwrap(),
                &shared.save_id,
                &batch,
                checkpoint
                    .as_ref()
                    .zip(encoded.as_ref())
                    .map(|((seq, _), (bytes, _))| (*seq, bytes.as_slice())),
                encoded.as_ref().map(|(_, regions)| regions),
                |_, stage| {
                    if stage == "before_commit" {
                        write_ms = write_started
                            .elapsed()
                            .as_millis()
                            .min(u128::from(u64::MAX)) as u64;
                        commit_started = Some(Instant::now());
                    } else if stage == "after_commit" {
                        commit_ms = commit_started
                            .expect("commit has started")
                            .elapsed()
                            .as_millis()
                            .min(u128::from(u64::MAX)) as u64;
                    }
                    Ok(())
                },
            )
            .map_err(|_| SaveFailure::Retryable)
        });
        let mut s = shared.state.lock().unwrap();
        s.status.saving = false;
        if let Some(sequence) = deferred {
            s.status.checkpoint_deferred_sequence = Some(sequence);
        }
        match outcome {
            Ok(()) => {
                {
                    let mut inputs = shared.inputs.lock().unwrap();
                    for entry in &batch {
                        inputs.committed(entry.sequence, &entry.sources);
                    }
                }
                if let Some((seq, state)) = &checkpoint {
                    s.appended.clear();
                    s.written = Some((state.referenced(), state.watermark));
                    s.status.checkpoint_sequence = *seq;
                    s.status.checkpoint_deferred_sequence = None;
                    s.status.checkpoints += 1;
                    s.status.checkpoint_bytes = checkpoint_bytes;
                    s.status.last_checkpoint_ms = checkpoint_ms;
                    last_checkpoint_bytes = usize::try_from(checkpoint_bytes).unwrap_or(64 * 1024);
                }
                let journal_bytes = batch.iter().map(|p| p.bytes.len()).sum::<usize>();
                let source_bytes = batch
                    .iter()
                    .flat_map(|p| &p.sources)
                    .map(|(_, text)| text.len())
                    .sum::<usize>();
                let region_bytes = batch
                    .iter()
                    .flat_map(|entry| &entry.regions)
                    .map(|(_, frame)| frame.len())
                    .sum::<usize>();
                s.appended.extend(
                    batch
                        .iter()
                        .flat_map(|entry| &entry.regions)
                        .map(|(id, _)| tor_simulation::RecordId(*id)),
                );
                // Both frames and copied sources consume admission capacity.
                // Release it only after their shared transaction commits;
                // journal_bytes continues to describe journal frames alone.
                let attachment_bytes = batch
                    .iter()
                    .filter_map(|p| p.attachment.as_ref())
                    .map(|(_, bytes)| bytes.len())
                    .sum::<usize>();
                s.status.pending_bytes -=
                    journal_bytes + source_bytes + region_bytes + attachment_bytes;
                s.status.journal_bytes += journal_bytes as u64;
                s.status.durable_sequence = batch.last().unwrap().sequence;
                s.status.batches += 1;
                s.status.last_batch_ms =
                    start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                s.status.last_commit_ms = commit_ms;
                s.status.last_write_ms = write_ms;
                s.oldest = s.pending.front().map(|p| p.queued);
            }
            Err(_) => {
                if s.checkpoint.is_none() {
                    s.checkpoint = checkpoint;
                }
                for entry in batch.into_iter().rev() {
                    s.pending.push_front(entry);
                }
                s.status.error = Some(
                    "Background save failed; recent play is not saved. Use save to retry.".into(),
                );
                // Discard uncertain connection state before an explicit retry.
                drop(s);
                conn = None;
                s = shared.state.lock().unwrap();
            }
        }
        shared.durable.notify_all();
        drop(s);
    }
}
