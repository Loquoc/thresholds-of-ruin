//! Sample the actual scrolling lens, then isolate the painted effect from
//! terrain and clothing of the same colour.
use super::*;

fn effect_x(b: &Board, v: &View, c: &mut Canvas, lens: Lens) -> i32 {
    c.pixels.fill(0);
    b.playback.draw_effects(c, lens, v);
    let mut left = c.w;
    let mut right = -1;
    for (i, &pixel) in c.pixels.iter().enumerate() {
        if pixel != 0 {
            let x = i as i32 % c.w;
            left = left.min(x);
            right = right.max(x);
        }
    }
    assert!(left < right, "no reaction was painted");
    (left + right) / 2
}

#[test]
fn injury_sparks_stay_with_the_player_during_a_step() {
    let mut old = stage();
    old.hp = Some((10, 10));
    let mut v = old.clone();
    own(&mut v, 0, 1, East);
    shift(&mut v, 1, 0, 1);
    v.hp = Some((8, 10));
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 100);
    for elapsed in [0, 40, 80, 120] {
        let lens = sample(&mut b, &v, &mut c, 100 + elapsed);
        assert!(lens.x > 240 && b.sample(&v).impact);
        let x = effect_x(&b, &v, &mut c, lens);
        assert!((x - 240).abs() <= 5, "sparks at {x} after {elapsed} ms");
    }
}

#[test]
fn a_miss_label_follows_the_creature_between_visible_squares() {
    let mut old = stage();
    let id = foe(&mut old);
    old.actors[1].position = cell(2, 0).position;
    let mut v = old.clone();
    mob(&mut v, id, 0, 1, (2, 0), (1, 0));
    v.picture_sequence = 1;
    v.actors[1].position = cell(1, 0).position;
    v.events.push(Happening::Ability {
        caster: Some(v.actors[0].id),
        target: Some(id),
        id: "basic_melee".into(),
        name: "Strike".into(),
        outcome: tor_protocol::AbilityOutcome::Miss,
        strike: Some(0),
    });
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 100);
    for elapsed in [0, 40, 80, 120, 160, 200] {
        let lens = sample(&mut b, &v, &mut c, 100 + elapsed);
        if elapsed >= 120 {
            let x = effect_x(&b, &v, &mut c, lens);
            let feet = 288 + (200 - elapsed as i32) * 48 / 200;
            assert!((x - feet).abs() <= 5, "Miss at {x}, creature at {feet}");
        }
    }
}
