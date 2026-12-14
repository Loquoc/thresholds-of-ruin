//! Publication hands the history and game it replaces to the reclaim thread.
use super::*;

fn wait(engine: &mut Engine, step: usize) {
    let player = ActorId(1);
    while let Some(next) = engine.next_actor().filter(|actor| *actor != player) {
        engine.advance_ai(next).unwrap();
    }
    engine
        .command(
            "player",
            "test",
            player,
            &format!("wait-{step}"),
            &engine.branch().clone(),
            Command::Act {
                expected_boundary: engine.causal_boundary(player).unwrap(),
                action: Action::Wait,
            },
        )
        .unwrap();
}

fn background() -> crate::reclaim::Reclaimer<Retired> {
    crate::reclaim::Reclaimer::new("engine-reclaim", true)
}

#[test]
fn publication_frees_evicted_history_on_the_reclaim_thread() {
    let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
    engine.reclaimer = background();
    let first = Arc::downgrade(engine.boundaries.front().unwrap());
    let retained = |engine: &Engine| {
        engine
            .boundaries
            .iter()
            .any(|boundary| std::ptr::eq(Arc::as_ptr(boundary), first.as_ptr()))
    };
    // Replaced histories and games go to the reclaim thread a batch at a time.
    let offloaded = engine.reclaimer.offloaded();
    let mut step = 0;
    while engine.reclaimer.offloaded() == offloaded {
        assert!(
            step < crate::reclaim::RECLAIM_BATCH,
            "a whole batch of replaced history and games went to the reclaim thread"
        );
        wait(&mut engine, step);
        step += 1;
    }

    while retained(&engine) {
        wait(&mut engine, step);
        step += 1;
        assert!(
            step < 4 * REWIND_BOUNDARIES,
            "the first boundary never left the window"
        );
    }
    // Stopping the reclaimer waits for everything handed over and frees the
    // unsent batch: nothing else keeps the evicted boundary alive.
    drop(std::mem::replace(&mut engine.reclaimer, background()));
    assert!(first.upgrade().is_none());
    for _ in 0..crate::reclaim::RECLAIM_BATCH {
        wait(&mut engine, step);
        step += 1;
    }
    assert!(
        engine.reclaimer.offloaded() > 0,
        "a new reclaimer starts on demand"
    );
}

#[test]
fn an_engine_that_did_not_opt_in_frees_evicted_history_inline() {
    let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
    engine.reclaimer = crate::reclaim::Reclaimer::new("engine-reclaim", false);
    let first = Arc::downgrade(engine.boundaries.front().unwrap());
    let mut step = 0;
    while first.upgrade().is_some() {
        wait(&mut engine, step);
        step += 1;
        assert!(
            step < 4 * REWIND_BOUNDARIES,
            "the first boundary was never freed"
        );
    }
    assert_eq!(engine.reclaimer.offloaded(), 0);
}
