//! An outcome can tell us that a moving creature left sight before the
//! next picture replaces its old body. Never snap it back onto that cell.
use super::*;
use crate::game::Game;

fn departing() -> (Game, View, ActorTarget) {
    let mut g = Game::default();
    let mut v = stage();
    let id = foe(&mut v);
    v.picture_sequence = 0;
    g.receive(Box::new(v.clone()), 0);
    v.picture_current = false;
    mob(&mut v, id, 0, 1, (1, 0), (2, 0));
    g.receive(Box::new(v.clone()), 100);
    let mut c = Canvas::new(480, 240);
    for i in 0..=12 {
        sample(&mut g.board, &v, &mut c, 100 + i * 20);
    }
    assert_eq!(g.board.playback.figure(&v.actors[1], 48, 0).feet, (48, 0));

    let mut exit = activity(
        &v,
        SpanKind::Step {
            from: Some(cell(2, 0).position),
            to: None,
        },
    );
    exit.actor = id;
    exit.frame = 2;
    v.activity.spans = vec![(1, exit)];
    g.receive(Box::new(v.clone()), 400);
    (g, v, id)
}

fn absent(g: &mut Game, id: ActorTarget, now: u64) {
    let v = g.view.as_deref().unwrap();
    let mut empty = v.clone();
    empty.actors.retain(|a| a.id != id);
    let mut c = Canvas::new(480, 240);
    sample(&mut g.board, v, &mut c, now);
    let field = c.pixels.clone();
    sample(&mut g.board, &empty, &mut c, now);
    assert_eq!(changes(&field, &c.pixels), 0, "ghost on the field");

    let map = Rect::new(0, 0, 174, 112);
    g.board.overview(v, &mut c, map, 8);
    let compass = c.pixels.clone();
    g.board.overview(&empty, &mut c, map, 8);
    assert_eq!(changes(&compass, &c.pixels), 0, "ghost on the compass");
    assert!(
        !v.actors.iter().any(|a| a.id == id),
        "stale inspection target"
    );
}

#[test]
fn leaving_sight_does_not_restore_a_creature_at_its_old_location() {
    let (mut g, mut stale, id) = departing();
    absent(&mut g, id, 400);
    stale.activity.spans.clear();
    g.receive(Box::new(stale.clone()), 450);
    absent(&mut g, id, 450);
    // A late picture may include the first step but still predate the exit.
    stale.picture_sequence = 1;
    stale.actors[1].position = cell(2, 0).position;
    g.receive(Box::new(stale.clone()), 500);
    absent(&mut g, id, 500);

    // Reappear once a picture covers the exit, even when the picture
    // still lags a different outcome.
    stale.picture_sequence = 3;
    stale.actors[1].position = cell(-1, 0).position;
    g.receive(Box::new(stale), 550);
    assert!(g.view.as_ref().unwrap().actors.iter().any(|a| a.id == id));
}

#[test]
fn an_exit_does_not_hide_the_same_creature_after_a_reset() {
    let (mut g, mut reset, id) = departing();
    reset.context.epoch += 1;
    reset.activity.spans.clear();
    g.receive(Box::new(reset), 500);
    assert!(g.view.as_ref().unwrap().actors.iter().any(|a| a.id == id));
}
