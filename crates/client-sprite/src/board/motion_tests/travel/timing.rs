//! Compare the light on the newly disclosed wall with the actual camera
//! translation, including when a slow display misses an entire stride.
use super::*;

fn crossing(walk: bool) -> (Board, View, Canvas, Position) {
    let mut before = stage();
    before.picture_sequence = 0;
    let mut after = before.clone();
    let mut wall = cell(3, 0);
    wall.wall = true;
    after.visible.push(wall);
    shift(&mut after, 1, 0, 1);
    if walk {
        own(&mut after, 0, 1, East);
    }
    let mut board = Board::default();
    board.update(None, &before, 0);
    board.update(Some(&before), &after, 0);
    (board, after, Canvas::new(480, 240), cell(2, 0).position)
}

#[test]
fn a_stalled_draw_reveals_only_as_much_wall_as_the_presented_stride() {
    let at = |time| {
        let (mut board, v, mut c, wall) = crossing(true);
        sample(&mut board, &v, &mut c, 0);
        let lens = sample(&mut board, &v, &mut c, time);
        (lens.pixel(wall), tile_brightness(&c, lens, wall))
    };
    // Both draws reach the same quarter stride. Both precede even the
    // first ambient animation change, so the lit pixels must agree.
    let quarter = at(50);
    assert_eq!(quarter.0, (372, 120));
    assert_eq!(at(400), quarter, "the light ran ahead of the feet");
}

#[test]
fn a_wall_reveals_during_the_step_and_is_fully_lit_at_landing() {
    let (mut board, v, mut c, wall) = crossing(true);
    let frames = [0, 50, 100, 150, 200, 300].map(|time| {
        let lens = sample(&mut board, &v, &mut c, time);
        (lens.pixel(wall).0, tile_brightness(&c, lens, wall))
    });
    assert_eq!(frames.map(|p| p.0), [384, 372, 360, 348, 336, 336]);
    let light = frames.map(|p| p.1);
    assert!(light[0] < light[1] && light[1] < light[2], "{light:?}");
    assert!(light[2] < light[4] && light[3] <= light[4], "{light:?}");
    assert_eq!(light[4], light[5], "light still catching up after landing");
}

#[test]
fn the_next_unpictured_step_does_not_restart_a_finished_reveal() {
    let (mut board, v, mut c, wall) = crossing(true);
    for t in [0, 50, 100, 150, 200] {
        sample(&mut board, &v, &mut c, t);
    }
    let landing = sample(&mut board, &v, &mut c, 210);
    let lit = tile_brightness(&c, landing, wall);
    let mut stale = v.clone();
    stale.picture_current = false;
    own(&mut stale, 1, 2, East);
    board.update(Some(&v), &stale, 250);
    let departing = sample(&mut board, &stale, &mut c, 250);
    assert_eq!(landing.pixel(wall), departing.pixel(wall));
    assert_eq!(tile_brightness(&c, departing, wall), lit);
}

#[test]
fn a_disclosed_push_survives_a_late_first_draw_and_repeated_stalls() {
    let (mut board, v, mut c, wall) = crossing(false);
    assert!(board.presenting(400), "lost the push before its first draw");
    let mut x = 384;
    for time in (1..=7).map(|i| i * 400) {
        let lens = sample(&mut board, &v, &mut c, time);
        let next = lens.pixel(wall).0;
        assert!((0..=12).contains(&(x - next)), "jumped {x} to {next}");
        assert_eq!(board.hero_pixel(&v, lens, time), (240, 120));
        x = next;
    }
    assert_eq!(x, 336);
    assert!(!board.presenting(2800));
}

#[test]
fn landing_is_presented_before_a_new_view_can_replace_the_step() {
    let (mut board, v, mut c, _) = crossing(true);
    for t in [0, 50, 100, 150] {
        sample(&mut board, &v, &mut c, t);
    }
    assert!(
        board.presenting(245),
        "the last quarter has not been painted"
    );
    assert!(board.animated(245), "ask the window to present the landing");
    let lens = sample(&mut board, &v, &mut c, 245);
    assert_eq!(lens.pixel(v.feet), (240, 120));
    assert!(!board.presenting(246));
}

#[test]
fn remote_steps_move_the_focal_light_on_known_floor_without_granting_sight() {
    let mut v = stage();
    let tile = cell(4, 0);
    v.memory.push(
        serde_json::from_value(serde_json::json!({
            "key": tile.key, "position": tile.position
        }))
        .unwrap(),
    );
    let mut b = Board::default();
    let mut c = Canvas::new(576, 240);
    b.update(None, &v, 0);
    let lens = sample(&mut b, &v, &mut c, 0);
    let far = tile_brightness(&c, lens, tile.position);
    let mut after = v.clone();
    after.picture_current = false;
    for i in 0..3 {
        own(&mut after, i, 1 + i as u64, East);
    }
    b.update(Some(&v), &after, 100);
    let mut near = 0;
    for i in 0..=30 {
        let lens = sample(&mut b, &after, &mut c, 100 + 20 * i);
        near = tile_brightness(&c, lens, tile.position);
    }
    assert!(near > far, "the route left the focal light behind");
    assert!(b.appearance(&after, tile.position).is_none());
    assert!(b.tile_preview(&after, tile.position).is_none());
    assert!(after.visible.iter().all(|cell| cell.key != tile.key));
}

#[test]
fn suspending_a_push_finishes_both_the_translation_and_the_reveal() {
    let (mut board, v, mut c, wall) = crossing(false);
    sample(&mut board, &v, &mut c, 30);
    board.suspend();
    assert!(!board.presenting(31));
    let lens = sample(&mut board, &v, &mut c, 31);
    assert_eq!(lens.pixel(wall), (336, 120));
    let light = tile_brightness(&c, lens, wall);
    let settled = sample(&mut board, &v, &mut c, 300);
    assert_eq!(tile_brightness(&c, settled, wall), light);
}
