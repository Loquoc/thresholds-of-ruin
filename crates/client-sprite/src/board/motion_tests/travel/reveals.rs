//! The network may fold away the first picture of a creature.
use super::*;

fn entrance(v: &mut View) -> ActorTarget {
    let id = foe(v);
    let mut step = activity(
        v,
        SpanKind::Step {
            from: None,
            to: Some(cell(2, 0).position),
        },
    );
    step.actor = id;
    v.activity.spans.push((0, step));
    id
}

fn path(old: &View, v: &View, frames: u64) -> Vec<(i32, i32)> {
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    b.update(None, old, 0);
    b.update(Some(old), v, 100);
    let actor = &v.actors[1];
    (0..=frames)
        .map(|n| {
            let lens = sample(&mut b, v, &mut c, 100 + n * 20);
            let (x, y) = lens.pixel(actor.position);
            let (dx, dy) = b.playback.figure(actor, lens.size, 0).feet;
            (x + dx, y + dy)
        })
        .collect()
}

#[test]
fn an_unseen_entrance_does_not_hide_the_next_two_visible_steps() {
    let old = stage();
    let mut v = old.clone();
    let id = entrance(&mut v);
    v.visible.push(cell(1, 1));
    mob(&mut v, id, 1, 2, (2, 0), (1, 0));
    mob(&mut v, id, 2, 3, (1, 0), (1, 1));
    v.actors[1].position = cell(1, 1).position;
    v.picture_sequence = 3;
    let feet = path(&old, &v, 20);
    assert_eq!(feet[0], (336, 120), "start at the first visible square");
    assert_eq!(feet[5], (312, 120));
    assert_eq!(feet[10], (288, 120), "visit the corner");
    assert_eq!(feet[15], (288, 144));
    assert_eq!(feet[20], (288, 168));
}

#[test]
fn a_step_revealed_by_scrolling_uses_the_observers_new_origin() {
    let old = stage();
    let mut v = old.clone();
    own(&mut v, 0, 1, East);
    v.visible.push(cell(3, 0));
    shift(&mut v, 1, 0, 2);
    let id = foe(&mut v);
    // In the new frame, the creature walks west as the observer walks east.
    mob(&mut v, id, 1, 2, (2, 0), (1, 0));
    let feet = path(&old, &v, 10);
    assert_eq!(feet[0], (384, 120));
    assert_eq!(feet[5], (336, 120));
    assert_eq!(feet[10], (288, 120));
}

#[test]
fn an_entrance_never_licenses_an_unknown_or_contradictory_leg() {
    let old = stage();
    let mut v = old.clone();
    let id = entrance(&mut v);
    v.picture_sequence = 1;
    v.actors[1].position = cell(2, 0).position;
    assert_eq!(path(&old, &v, 2), [(336, 120); 3]);
    mob(&mut v, id, 1, 2, (2, 0), (1, 0));
    v.picture_sequence = 2;
    // This complete picture still places the creature at the start.
    assert_eq!(path(&old, &v, 2), [(336, 120); 3]);
    v.actors[1].position = cell(1, 0).position;
    let mut changed = old.clone();
    foe(&mut changed);
    changed.actors[1].model = model::CreatureModel::Dragon;
    assert_ne!(changed.actors[1].model, v.actors[1].model);
    assert_eq!(path(&changed, &v, 2), [(288, 120); 3]);
}
