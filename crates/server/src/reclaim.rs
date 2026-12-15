//! Frees retired engine state off the command thread.
//!
//! Publishing a command replaces the engine's game and rewind history. The
//! replaced values are immutable and unreachable from the engine, but freeing
//! an evicted rewind boundary walks a whole game copy. A reclaimer hands those
//! values to its own thread to drop. Dropping has no gameplay effect, so the
//! thread changes only when memory is returned, never what any command sees.
//!
//! Values travel in batches: the caller collects [`RECLAIM_BATCH`] retired
//! values before handing them over, so the reclaim thread, which sleeps once it
//! has freed what it was given, wakes once per batch rather than once per
//! command. Waking a sleeping thread costs the caller far more than queueing.
//!
//! The queue is bounded: when it is full, or the thread could not start, the
//! caller drops the batch itself, so retired memory waiting to be freed never
//! exceeds the queue's capacity plus one unsent batch. Dropping the reclaimer
//! frees the unsent batch and waits until everything already handed over is
//! freed.
//!
//! A process opts in with [`use_background_reclaim`]. Freeing on another thread
//! pays off only with an allocator that returns memory to its owning thread
//! cheaply; with the system allocator on Linux it measured slower than freeing
//! inline, so engines free inline unless their process opted in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread::JoinHandle;

static BACKGROUND: AtomicBool = AtomicBool::new(false);

/// Free the state each command replaces on a background thread, in engines
/// created after this call. Call it once at process start, alongside an
/// allocator suited to cross-thread frees.
pub fn use_background_reclaim() {
    BACKGROUND.store(true, Ordering::Relaxed);
}

/// Whether engines created now free replaced state in the background.
pub(crate) fn background_reclaim() -> bool {
    BACKGROUND.load(Ordering::Relaxed)
}

/// Retired values allowed to wait for the reclaim thread.
pub(crate) const RECLAIM_QUEUE: usize = 32;

/// Retired values handed to the reclaim thread together.
pub(crate) const RECLAIM_BATCH: usize = 8;

pub(crate) struct Reclaimer<T: Send + 'static> {
    name: &'static str,
    /// Whether retired values may go to a thread at all.
    background: bool,
    worker: Option<Worker<T>>,
    /// Retired values not yet handed over, fewer than a batch.
    batch: Vec<T>,
    /// The thread failed to start once; drop inline from then on.
    unavailable: bool,
    #[cfg(test)]
    offloaded: usize,
}

struct Worker<T> {
    sender: SyncSender<Vec<T>>,
    thread: JoinHandle<()>,
}

impl<T: Send + 'static> Reclaimer<T> {
    /// The thread starts on the first retirement, so an engine that never
    /// publishes owns no thread. Without `background`, every value is dropped
    /// by the caller and no thread ever starts.
    pub(crate) fn new(name: &'static str, background: bool) -> Self {
        Self {
            name,
            background,
            worker: None,
            batch: Vec::new(),
            unavailable: false,
            #[cfg(test)]
            offloaded: 0,
        }
    }

    /// Drop `value` on the reclaim thread once its batch is complete, or here
    /// when that isn't possible.
    pub(crate) fn retire(&mut self, value: T) {
        if self.worker().is_none() {
            return drop(value);
        }
        self.batch.push(value);
        if self.batch.len() < RECLAIM_BATCH {
            return;
        }
        let batch = std::mem::replace(&mut self.batch, Vec::with_capacity(RECLAIM_BATCH));
        let Some(worker) = &self.worker else {
            return drop(batch);
        };
        match worker.sender.try_send(batch) {
            Ok(()) => {
                #[cfg(test)]
                {
                    self.offloaded += RECLAIM_BATCH;
                }
            }
            Err(TrySendError::Full(batch)) => drop(batch),
            Err(TrySendError::Disconnected(batch)) => {
                drop(batch);
                self.stop();
                self.unavailable = true;
            }
        }
    }

    fn worker(&mut self) -> Option<&Worker<T>> {
        if self.worker.is_none() && self.background && !self.unavailable {
            let (sender, receiver) = mpsc::sync_channel::<Vec<T>>(RECLAIM_QUEUE / RECLAIM_BATCH);
            match std::thread::Builder::new()
                .name(self.name.into())
                .spawn(move || receiver.into_iter().for_each(drop))
            {
                Ok(thread) => self.worker = Some(Worker { sender, thread }),
                Err(_) => self.unavailable = true,
            }
        }
        self.worker.as_ref()
    }

    /// Close the queue, wait until everything handed over is freed, then free
    /// the unsent batch, so values are freed in the order they retired.
    fn stop(&mut self) {
        let batch = std::mem::take(&mut self.batch);
        if let Some(Worker { sender, thread }) = self.worker.take() {
            drop(sender);
            let _ = thread.join();
        }
        drop(batch);
    }

    #[cfg(test)]
    pub(crate) fn offloaded(&self) -> usize {
        self.offloaded
    }
}

impl<T: Send + 'static> Drop for Reclaimer<T> {
    fn drop(&mut self) {
        self.stop();
    }
}

impl<T: Send + 'static> std::fmt::Debug for Reclaimer<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reclaimer")
            .field("name", &self.name)
            .field("background", &self.background)
            .field("running", &self.worker.is_some())
            .field("unavailable", &self.unavailable)
            .finish()
    }
}

#[cfg(test)]
#[path = "reclaim_tests.rs"]
mod tests;
