//! Travel must move the scene at the same time as the walking pose. Exercise
//! the same observer-relative coordinates as the graphical network worker.
use super::*;
use tor_protocol::Direction::{East, North, South};

mod anchors;
mod exits;
mod reactions;
mod reveals;
mod timing;

fn own(v: &mut View, index: usize, frame: u64, direction: Direction) {
    let mut step = activity(v, SpanKind::OwnStep { direction });
    step.frame = frame;
    v.activity.spans.push((index, step));
}

fn mob(v: &mut View, who: ActorTarget, index: usize, frame: u64, from: (i32, i32), to: (i32, i32)) {
    let mut step = activity(
        v,
        SpanKind::Step {
            from: Some(cell(from.0, from.1).position),
            to: Some(cell(to.0, to.1).position),
        },
    );
    step.actor = who;
    step.frame = frame;
    v.activity.spans.push((index, step));
}

fn sample(b: &mut Board, v: &View, c: &mut Canvas, ms: u64) -> Lens {
    let lens = b.lens(v, c, (0, 0), 48, ms);
    b.draw(v, c, lens, ms, None, false);
    lens
}

fn shift(v: &mut View, dx: i32, dy: i32, sequence: u64) {
    for cell in &mut v.visible {
        cell.position.x -= dx;
        cell.position.y -= dy;
    }
    v.picture_sequence = sequence;
    v.picture_current = true;
}

#[test]
fn a_delayed_seven_cell_walk_scrolls_every_step_then_reanchors_once() {
    let mut b = Board::default();
    let mut old = stage();
    old.picture_sequence = 0;
    old.visible = (-3..=9).map(|x| cell(x, 0)).collect();
    let mut c = Canvas::new(480, 240);
    b.update(None, &old, 0);
    sample(&mut b, &old, &mut c, 0);
    // The previous observation stays on screen for the entire journey.
    // The network has delivered the ordered action spans for each step.
    for i in 0..7 {
        let mut next = old.clone();
        next.picture_current = false;
        next.activity.spans.clear();
        own(&mut next, i, (i + 1) as u64, East);
        let t = 500 + i as u64 * 300;
        b.update(Some(&old), &next, t);
        let mut x = 240 - i as i32 * 48;
        assert_eq!(sample(&mut b, &next, &mut c, t).x, x);
        for frame in 1..=13 {
            let lens = sample(&mut b, &next, &mut c, t + frame * 20);
            assert!(
                (0..=10).contains(&(x - lens.x)),
                "jump at step {i}, frame {frame}: {x} to {}",
                lens.x
            );
            x = lens.x;
            // The gold ring remains in the viewport, even when the retained
            // observation's original square has moved off screen.
            assert!(c.pixels[132 * 480 + 215..146 * 480 + 265]
                .iter()
                .any(|&rgb| (rgb >> 16) > 170 && (rgb & 255) < 140));
        }
        assert_eq!(
            x,
            240 - (i as i32 + 1) * 48,
            "step {i} did not move the scenery"
        );
        old = next;
    }
    let mut caught_up = old.clone();
    caught_up.activity.spans.clear();
    shift(&mut caught_up, 7, 0, 7);
    let old_tile = b
        .lens(&old, &c, (0, 0), 48, 2600)
        .pixel(cell(7, 0).position);
    b.update(Some(&old), &caught_up, 2600);
    assert_eq!(
        sample(&mut b, &caught_up, &mut c, 2600).pixel(cell(0, 0).position),
        old_tile
    );
    assert!(!b.presenting(2601), "the final picture replayed the walk");
}

#[test]
fn an_early_partial_picture_then_a_corner_follows_the_path_in_order() {
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    let mut old = stage();
    old.picture_sequence = 0;
    b.update(None, &old, 0);
    let mut first = old.clone();
    first.picture_current = false;
    own(&mut first, 0, 1, East);
    b.update(Some(&old), &first, 100);
    for n in 0..=12 {
        sample(&mut b, &first, &mut c, 100 + n * 20);
    }
    let mut turn = first.clone();
    // Only the east step is reflected in this partial observation.
    shift(&mut turn, 1, 0, 1);
    turn.picture_current = false;
    own(&mut turn, 1, 2, North);
    b.update(Some(&first), &turn, 400);
    let mut path = Vec::new();
    for n in 0..=12 {
        path.push(sample(&mut b, &turn, &mut c, 400 + n * 20).pixel(cell(-1, 0).position));
    }
    assert_eq!(path[0], (192, 120));
    assert_eq!(path[12], (192, 168));
    assert!(path.iter().all(|p| p.0 == 192));
    let mut last = turn.clone();
    shift(&mut last, 0, -1, 2);
    last.activity.spans.clear();
    b.update(Some(&turn), &last, 700);
    assert_eq!(
        sample(&mut b, &last, &mut c, 700).pixel(cell(-1, 1).position),
        (192, 168)
    );
    assert!(!b.presenting(701));
}

#[test]
fn a_batched_turn_scrolls_along_the_bend_instead_of_cutting_the_corner() {
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    let old = stage();
    b.update(None, &old, 0);
    let mut v = old.clone();
    own(&mut v, 0, 1, East);
    own(&mut v, 1, 2, South);
    own(&mut v, 2, 3, South);
    shift(&mut v, 1, 2, 3);
    b.update(Some(&old), &v, 100);
    let mut seen_corner = false;
    let mut previous = (240, 120);
    for frame in 0..=36 {
        let p = sample(&mut b, &v, &mut c, 100 + frame * 20).pixel(cell(-1, -2).position);
        assert!(p.0 == 192 || p.1 == 120, "diagonal shortcut at {p:?}");
        assert!((0..=11).contains(&(previous.0 - p.0)) && (0..=11).contains(&(previous.1 - p.1)));
        seen_corner |= p.0 < 198 && p.1 >= 114;
        previous = p;
    }
    assert!(seen_corner);
    assert_eq!(previous, (192, 24));
}

#[test]
fn a_creature_keeps_pace_through_a_late_picture_and_a_second_step() {
    let mut old = stage();
    old.picture_sequence = 0;
    let id = foe(&mut old);
    let mut b = Board::default();
    let mut c = Canvas::new(480, 240);
    b.update(None, &old, 0);
    let mut first = old.clone();
    first.picture_current = false;
    own(&mut first, 0, 1, East);
    // After the observer steps east the creature is on screen at (0,0).
    mob(&mut first, id, 1, 2, (0, 0), (1, 0));
    b.update(Some(&old), &first, 100);
    for frame in 0..=13 {
        let lens = sample(&mut b, &first, &mut c, 100 + frame * 20);
        let other = &first.actors[1];
        let pos = lens.pixel(other.position);
        let figure = b.playback.figure(other, 48, 0);
        assert_eq!((pos.0 + figure.feet.0, pos.1 + figure.feet.1), (288, 120));
        if frame == 5 {
            assert!(
                figure.feet.0 > 0 && figure.feet.0 < 48,
                "an NPC should move with the observer"
            );
        }
    }
    let mut next = first.clone();
    next.activity.spans.clear();
    shift(&mut next, 1, 0, 3);
    mob(&mut next, id, 2, 3, (1, 0), (1, 1));
    next.actors[1].position = cell(1, 1).position;
    next.visible.push(cell(1, 1));
    b.update(Some(&first), &next, 500);
    let mut y = 120;
    for frame in 0..=13 {
        let lens = sample(&mut b, &next, &mut c, 500 + frame * 20);
        let other = &next.actors[1];
        let pos = lens.pixel(other.position);
        let fig = b.playback.figure(other, 48, 0);
        assert_eq!(pos.0 + fig.feet.0, 288);
        assert!((0..=10).contains(&(pos.1 + fig.feet.1 - y)));
        y = pos.1 + fig.feet.1;
    }
    assert_eq!(y, 168);
}

#[test]
fn compass_scrolls_the_same_corridor_and_creature_as_the_field() {
    let mut old = stage();
    old.picture_sequence = 0;
    old.visible.extend([cell(3, 0), cell(2, 1)]);
    let id = foe(&mut old);
    old.actors[1].position = cell(3, 0).position;
    let mut b = Board::default();
    let mut c = Canvas::new(480, 240);
    b.update(None, &old, 0);
    let mut v = old.clone();
    v.picture_current = false;
    own(&mut v, 0, 1, East);
    mob(&mut v, id, 1, 2, (2, 0), (1, 1));
    b.update(Some(&old), &v, 100);
    let map = Rect::new(0, 0, 174, 112);
    let (cx, cy) = map.center();
    for i in 0..=4 {
        let at = 100 + i * 50;
        let field = sample(&mut b, &v, &mut c, at as u64);
        let mini = b.overview(&v, &mut c, map, 8);
        assert_eq!(mini.size, 8);
        assert_eq!(mini.x, cx - i * 2);
        assert_eq!(240 - field.x, (cx - mini.x) * 6);
        let pixel = |x, y| c.pixels[(x + y * c.w) as usize];
        assert_eq!(pixel(cx, cy), LIGHT);
        assert_eq!(pixel(cx + 24 - 4 * i, cy + 2 * i), ROSE);
    }

    let mut next = v.clone();
    next.activity.spans.clear();
    shift(&mut next, 1, 0, 2);
    next.actors[1].position = cell(1, 1).position;
    next.visible.push(cell(15, 0));
    b.update(Some(&v), &next, 400);
    sample(&mut b, &next, &mut c, 400);
    let mini = b.overview(&next, &mut c, map, 8);
    assert_eq!(
        (mini.size, mini.x),
        (8, cx),
        "learning a distant tile must not change the scale"
    );
    assert_eq!(c.pixels[((cy + 8) * c.w + cx + 8) as usize], ROSE);
    let large = b.explored(&next, &mut c, map, &MapCamera::default());
    assert!(large.on_map(map, cell(15, 0).position));
}

#[test]
fn a_stall_in_a_long_route_does_not_swallow_even_a_single_square() {
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    let mut old = stage();
    old.picture_sequence = 0;
    b.update(None, &old, 0);
    let mut v = old.clone();
    v.picture_current = false;
    for i in 0..7 {
        own(&mut v, i, i as u64 + 1, East);
    }
    b.update(Some(&old), &v, 100);
    let mut prev = 240;
    let mut t = 100;
    let mut visited = [0; 7];
    for gap in [0, 20, 120, 470, 100, 95, 20]
        .into_iter()
        .chain(std::iter::repeat_n(22, 42))
    {
        t += gap;
        let x = sample(&mut b, &v, &mut c, t).x;
        let distance = 240 - x;
        assert!(
            (0..=12).contains(&(prev - x)),
            "jumped from {prev} to {x} at {t}"
        );
        if distance % 48 != 0 && prev != x {
            visited[(distance / 48) as usize] += 1;
        }
        prev = x;
    }
    assert_eq!(prev, 240 - 7 * 48);
    assert!(visited.into_iter().all(|n| n >= 3));
    assert!(!b.presenting(t));
}

#[test]
fn a_tall_mob_rounds_a_diagonal_bend_as_one_body() {
    let mut old = stage();
    old.picture_sequence = 0;
    let id = foe(&mut old);
    let mut upper = old.actors[1].clone();
    upper.position.z += 1;
    old.actors.insert(1, upper);
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    b.update(None, &old, 0);
    let mut v = old.clone();
    mob(&mut v, id, 0, 1, (1, 0), (2, 1));
    mob(&mut v, id, 1, 2, (2, 1), (1, 2));
    mob(&mut v, id, 2, 3, (1, 2), (1, 3));
    v.picture_sequence = 3;
    for a in &mut v.actors[1..] {
        a.position.y += 3;
    }
    b.update(Some(&old), &v, 100);
    for n in 0..=30 {
        sample(&mut b, &v, &mut c, 100 + n * 20);
        let upper = b.playback.figure(&v.actors[1], 50, 0).feet;
        let lower = b.playback.figure(&v.actors[2], 50, 0).feet;
        let k = n as i32 * 5;
        assert_eq!(upper, lower);
        assert_eq!(upper, (k.min(100 - k).max(0), k - 150));
    }
}

fn tile_brightness(c: &Canvas, lens: Lens, at: Position) -> u32 {
    let (x, y) = lens.pixel(at);
    (y - 12..y + 12)
        .flat_map(|row| {
            let start = (row * c.w + x - 12) as usize;
            &c.pixels[start..start + 24]
        })
        .map(|p| (p >> 16) & 255)
        .sum()
}

#[test]
fn newly_disclosed_masonry_emerges_gradually_even_when_the_picture_is_late() {
    let mut old = stage();
    old.picture_sequence = 0;
    let (mut b, mut c) = (Board::default(), Canvas::new(480, 240));
    b.update(None, &old, 0);
    let mut step = old.clone();
    step.picture_current = false;
    own(&mut step, 0, 1, East);
    b.update(Some(&old), &step, 100);
    for n in 0..=10 {
        sample(&mut b, &step, &mut c, 100 + n * 20);
    }
    let mut v = step.clone();
    shift(&mut v, 1, 0, 1);
    v.activity.spans.clear();
    let mut wall = cell(3, 0);
    wall.wall = true;
    wall.position.x -= 1;
    v.visible.push(wall.clone());
    b.update(Some(&step), &v, 340);
    assert!(!b.presenting(340), "a light change must not block input");
    let mut light = vec![];
    let mut stable = vec![];
    for t in [340, 380, 420, 460, 500, 540] {
        let lens = sample(&mut b, &v, &mut c, t);
        light.push(tile_brightness(&c, lens, wall.position));
        stable.push(tile_brightness(&c, lens, cell(-1, 0).position));
    }
    assert!(
        light[0] < light[1] && light[1] < light[2] && light[2] < light[3],
        "{light:?}"
    );
    assert_eq!(light[4], light[5]);
    assert!(
        stable.windows(2).all(|p| p[0] == p[1]),
        "unrelated tiles flashed: {stable:?}"
    );
    assert!(!b.animated(540));
    v.context.epoch += 1;
    b.update(Some(&step), &v, 550);
    let lens = sample(&mut b, &v, &mut c, 550);
    assert_eq!(tile_brightness(&c, lens, wall.position), light[5]);
    assert!(!b.animated(550));
}

#[test]
fn auto_pickup_waits_for_the_presented_arrival_before_reaching() {
    use model::{ItemModel, ItemSurface, WorkCue};
    let mut old = stage();
    old.picture_sequence = 20;
    let mut item = crate::tests::observed_view(crate::tests::skills::aid())
        .items
        .remove(0);
    item.model = ItemModel::Potion;
    item.surface = ItemSurface::Potion(4);
    item.position = cell(1, 0).position;
    item.quantity = 1;
    let id = item.id;
    old.items.push(item);
    let mut violations = Vec::new();
    for (retained, bystander) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut old = old.clone();
        let mover = if bystander {
            old.visible = (-5..=3).map(|x| cell(x, 0)).collect();
            let id = foe(&mut old);
            old.actors[1].position = cell(-1, 0).position;
            Some(id)
        } else {
            None
        };
        let mut v = old.clone();
        own(&mut v, 0, 21, East);
        if retained {
            v.picture_current = false;
        } else {
            shift(&mut v, 1, 0, 22);
            v.items.clear();
        }
        if let Some(mover) = mover {
            // The unrelated three-leg route is still active when the
            // observer has already arrived and picked up the item.
            mob(&mut v, mover, 1, 23, (-2, 0), (-3, 0));
            mob(&mut v, mover, 2, 24, (-3, 0), (-4, 0));
            mob(&mut v, mover, 3, 25, (-4, 0), (-5, 0));
            if !retained {
                v.picture_sequence = 26;
                v.actors[1].position = cell(-5, 0).position;
            }
        }
        v.work = vec![WorkCue::Took {
            item: id,
            result: id,
            quantity: 1,
            sequence: 22,
        }];
        let mut b = Board::default();
        let mut c = Canvas::new(480, 240);
        b.update(None, &old, 0);
        sample(&mut b, &old, &mut c, 0);
        b.update(Some(&old), &v, 1000);
        let mut first_reach = None;
        let mut removed = None;
        for age in (0..=560).step_by(20) {
            let lens = sample(&mut b, &v, &mut c, 1000 + age);
            let ground = b
                .playback
                .ground_rows(&v)
                .unwrap_or_else(|| v.items.iter().collect());
            let pose = b.sample(&v).pose;
            if bystander && age == 480 {
                assert!(
                    b.presenting(1000 + age),
                    "bystander route must outlast the observer's reach"
                );
            }
            let source = if retained {
                cell(1, 0).position
            } else {
                cell(0, 0).position
            };
            let hero = b.hero_pixel(&v, lens, 1000 + age);
            if pose == "reach" {
                first_reach.get_or_insert(age);
            }
            if ground.iter().all(|item| item.id != id) {
                removed.get_or_insert(age);
            }
            if age < 200 && pose != "walk" {
                violations.push(format!(
                    "retained={retained}, bystander={bystander}, {age}ms: arrival gait interrupted by {pose}"
                ));
            }
            if age >= 200 && lens.pixel(source) != hero {
                violations.push(format!(
                    "retained={retained}, bystander={bystander}, {age}ms: arrived body and source diverge"
                ));
            }
            if let Some(dir) = std::env::var_os("TOR_SPRITE_PICKUP_ARRIVAL_CAPTURE") {
                if age % 40 == 0 {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    c.save(&dir.join(format!(
                        "{}-{age:04}.png",
                        match (retained, bystander) {
                            (true, true) => "retained-bystander",
                            (false, true) => "current-bystander",
                            (true, false) => "retained",
                            (false, false) => "current",
                        }
                    )))
                    .unwrap();
                }
            }
        }
        if first_reach != Some(200) || removed != Some(300) {
            violations.push(format!("retained={retained}, bystander={bystander}: reach={first_reach:?}, handoff={removed:?}, expected arrival 200 and contact 300"));
        }
        let mut caught = v.clone();
        if retained {
            shift(&mut caught, 1, 0, if bystander { 26 } else { 23 });
            caught.items.clear();
            if bystander {
                caught.actors[1].position = cell(-5, 0).position;
            }
        }
        caught.activity.spans.clear();
        caught.work.clear();
        b.update(Some(&v), &caught, 1700);
        sample(&mut b, &caught, &mut c, 1700);
        if b.sample(&caught).pose != "idle" || b.playback.ground_rows(&caught).is_some() {
            violations.push(format!(
                "retained={retained}, bystander={bystander}: reconciliation replayed arrival/pickup"
            ));
        }
    }
    assert!(
        violations.is_empty(),
        "{}",
        violations.join(
            "
"
        )
    );
}
