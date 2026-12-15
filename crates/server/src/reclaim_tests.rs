use super::*;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

type Log = Arc<Mutex<Vec<(usize, ThreadId)>>>;

/// Records which thread dropped it; a gated value waits in its drop until
/// released, holding the reclaim thread.
struct Tracked {
    id: usize,
    log: Log,
    gate: Option<(Sender<()>, Receiver<()>)>,
}

impl Tracked {
    fn new(id: usize, log: &Log) -> Self {
        Self {
            id,
            log: log.clone(),
            gate: None,
        }
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        if let Some((entered, release)) = self.gate.take() {
            entered.send(()).unwrap();
            release.recv().unwrap();
        }
        self.log
            .lock()
            .unwrap()
            .push((self.id, std::thread::current().id()));
    }
}

#[test]
fn retired_values_are_freed_on_the_reclaim_thread_before_it_stops() {
    let log = Log::default();
    let mut reclaimer = Reclaimer::new("test-reclaim", true);
    assert!(
        reclaimer.worker.is_none(),
        "no thread before the first retirement"
    );
    let handed = 2 * RECLAIM_BATCH;
    let unsent = 3;
    for id in 0..handed + unsent {
        reclaimer.retire(Tracked::new(id, &log));
    }
    assert!(reclaimer.worker.is_some());
    assert_eq!(reclaimer.offloaded(), handed);
    drop(reclaimer);

    // Whole batches are freed on the reclaim thread; stopping frees the
    // unsent remainder here, after everything handed over.
    let log = log.lock().unwrap();
    let here = std::thread::current().id();
    assert_eq!(
        log.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        (0..handed + unsent).collect::<Vec<_>>()
    );
    assert!(
        log.iter()
            .all(|(id, thread)| (*id < handed) == (*thread != here)),
        "{log:?}"
    );
}

#[test]
fn retired_values_wait_for_a_whole_batch_before_the_thread_is_woken() {
    let log = Log::default();
    let mut reclaimer = Reclaimer::new("test-reclaim", true);
    reclaimer.retire(Tracked::new(0, &log));
    assert_eq!(reclaimer.offloaded(), 0, "one retirement wakes nothing");
    for id in 1..RECLAIM_BATCH - 1 {
        reclaimer.retire(Tracked::new(id, &log));
    }
    assert_eq!(reclaimer.offloaded(), 0, "a partial batch stays here");
    assert_eq!(reclaimer.batch.len(), RECLAIM_BATCH - 1);
    assert!(log.lock().unwrap().is_empty());

    reclaimer.retire(Tracked::new(RECLAIM_BATCH - 1, &log));
    assert_eq!(reclaimer.offloaded(), RECLAIM_BATCH);
    assert!(reclaimer.batch.is_empty());
    drop(reclaimer);
    let here = std::thread::current().id();
    let log = log.lock().unwrap();
    assert_eq!(log.len(), RECLAIM_BATCH);
    assert!(log.iter().all(|(_, thread)| *thread != here), "{log:?}");
}

#[test]
fn a_full_queue_frees_on_the_caller_instead_of_growing() {
    let log = Log::default();
    let mut reclaimer = Reclaimer::new("test-reclaim", true);
    let (entered, entered_rx) = mpsc::channel();
    let (release_tx, release) = mpsc::channel();
    let mut blocker = Tracked::new(0, &log);
    blocker.gate = Some((entered, release));
    reclaimer.retire(blocker);
    for id in 1..RECLAIM_BATCH {
        reclaimer.retire(Tracked::new(id, &log));
    }
    // The reclaim thread now holds the blocker's batch, so the queue is empty.
    entered_rx.recv().unwrap();
    let queued = RECLAIM_BATCH + RECLAIM_QUEUE;
    for id in RECLAIM_BATCH..queued {
        reclaimer.retire(Tracked::new(id, &log));
    }
    assert!(log.lock().unwrap().is_empty());

    let overflow = queued..queued + RECLAIM_BATCH;
    for id in overflow.clone() {
        reclaimer.retire(Tracked::new(id, &log));
    }
    let here = std::thread::current().id();
    assert_eq!(
        *log.lock().unwrap(),
        overflow.clone().map(|id| (id, here)).collect::<Vec<_>>()
    );
    assert_eq!(reclaimer.offloaded(), queued);

    release_tx.send(()).unwrap();
    drop(reclaimer);
    let log = log.lock().unwrap();
    assert_eq!(log.len(), overflow.end);
    assert!(log[RECLAIM_BATCH..]
        .iter()
        .all(|(id, thread)| overflow.contains(id) == (*thread == here)));
}

#[test]
fn without_background_reclaim_the_caller_frees_and_no_thread_starts() {
    let log = Log::default();
    let mut reclaimer = Reclaimer::new("test-reclaim", false);
    for id in 0..3 {
        reclaimer.retire(Tracked::new(id, &log));
    }
    assert!(
        reclaimer.worker.is_none(),
        "an inline reclaimer owns no thread"
    );
    assert_eq!(reclaimer.offloaded(), 0);
    let here = std::thread::current().id();
    assert_eq!(*log.lock().unwrap(), [(0, here), (1, here), (2, here)]);
}
