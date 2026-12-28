//! A long travel can round a bend between two requested pictures. Only
//! yesterday's map and the new live view have common landmarks here.
use super::*;

fn around_corner() -> (Board, Canvas, View, View) {
    let mut b = Board::default();
    let mut c = Canvas::new(480, 240);
    let mut old = stage();
    let mut next = old.clone();
    next.visible = vec![cell(6, -1), cell(6, 0), cell(6, -2), cell(5, -1)];
    for tile in next
        .visible
        .iter()
        .cloned()
        .chain((3..6).map(|x| cell(x, 0)))
    {
        old.memory.push(
            serde_json::from_value(serde_json::json!({
                "key":tile.key, "position":tile.position,
            }))
            .unwrap(),
        );
    }
    b.update(None, &old, 0);
    let mut stale = old.clone();
    stale.picture_current = false;
    for i in 0..6 {
        own(&mut stale, i, i as u64 + 1, East);
    }
    b.update(Some(&old), &stale, 100);
    for i in 0..=40 {
        sample(&mut b, &stale, &mut c, 100 + i * 20);
    }
    assert!(!b.presenting(900));
    shift(&mut next, 6, -1, 7);
    own(&mut next, 6, 7, North);
    (b, c, stale, next)
}

#[test]
fn mapped_landmarks_keep_the_last_stride_when_the_visible_rooms_do_not_overlap() {
    let (mut b, mut c, stale, next) = around_corner();
    let before = sample(&mut b, &stale, &mut c, 990).pixel(cell(6, -1).position);
    assert_eq!(before, (240, 72));
    b.update(Some(&stale), &next, 1000);
    let mut last = before;
    for frame in 0..=12 {
        let t = 1000 + frame * 20;
        let lens = sample(&mut b, &next, &mut c, t);
        let destination = lens.pixel(next.feet);
        assert_eq!(b.hero_pixel(&next, lens, t), (240, 120));
        assert_eq!(destination.0, last.0, "do not replay the eastward leg");
        assert!(
            (0..=8).contains(&(destination.1 - last.1)),
            "jump from {last:?} to {destination:?}"
        );
        if frame == 5 {
            assert_eq!(b.sample(&next).pose, "walk");
            assert_eq!(destination, (240, 96));
        }
        last = destination;
    }
    assert_eq!(last, (240, 120));
    assert!(!b.presenting(1240));

    // A permissions update on the same picture cannot replay any part of the walk.
    let mut ready = next.clone();
    ready.activity.spans.clear();
    b.update(Some(&next), &ready, 1300);
    assert!(!b.presenting(1300));
    assert_eq!(sample(&mut b, &ready, &mut c, 1300).pixel(ready.feet), last);
}

#[test]
fn a_repeated_memory_key_cannot_conceal_a_live_anchor_conflict() {
    let mut b = Board::default();
    let mut old = stage();
    old.visible = vec![cell(0, 0), cell(1, 0)];
    old.picture_current = false;
    old.memory.push(
        serde_json::from_value(serde_json::json!({
            "key":old.visible[0].key, "position":cell(4, 0).position,
        }))
        .unwrap(),
    );
    b.update(None, &old, 0);
    let mut next = old.clone();
    next.memory.clear();
    shift(&mut next, 1, 0, 1);
    next.visible[0].position.y += 1;
    own(&mut next, 0, 1, East);
    b.update(Some(&old), &next, 100);
    assert!(!b.presenting(100), "discard conflicting translations");
}

#[test]
fn mapped_landmarks_never_bridge_a_reset_or_conflicting_translations() {
    for reset in [false, true] {
        let (mut b, mut c, stale, mut next) = around_corner();
        if reset {
            next.context.epoch += 1;
        } else {
            next.visible[3].position.x -= 1;
        }
        b.update(Some(&stale), &next, 1000);
        let lens = sample(&mut b, &next, &mut c, 1000);
        assert_eq!(lens.pixel(next.feet), (240, 120));
        assert!(!b.presenting(1000));
        assert_eq!(b.sample(&next).pose, "idle");
    }
}
