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
    for id in 0..5 {
        reclaimer.retire(Tracked::new(id, &log));
    }
    assert!(reclaimer.worker.is_some());
    assert_eq!(reclaimer.offloaded(), 5);
    drop(reclaimer);

    let log = log.lock().unwrap();
    let here = std::thread::current().id();
    assert_eq!(
        log.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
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
    // The reclaim thread now holds the blocker, so the queue is empty.
    entered_rx.recv().unwrap();
    for id in 1..=RECLAIM_QUEUE {
        reclaimer.retire(Tracked::new(id, &log));
    }
    assert!(log.lock().unwrap().is_empty());

    let overflow = RECLAIM_QUEUE + 1;
    reclaimer.retire(Tracked::new(overflow, &log));
    let here = std::thread::current().id();
    assert_eq!(*log.lock().unwrap(), [(overflow, here)]);
    assert_eq!(reclaimer.offloaded(), RECLAIM_QUEUE + 1);

    release_tx.send(()).unwrap();
    drop(reclaimer);
    let log = log.lock().unwrap();
    assert_eq!(log.len(), RECLAIM_QUEUE + 2);
    assert!(log[1..]
        .iter()
        .all(|(id, thread)| (*id == overflow) == (*thread == here)));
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
