//! Check rendered pixels, independently of the playback diagnostics.
use super::*;
mod travel;
use crate::tests::{cell, view};
use tor_client_3d_model::Happening;
use tor_client_common::compositor::{ActorSpan, SpanEnd, SpanKind, StrikeMark};
use tor_protocol::{ActivityPosture, ActorTarget, Direction};

fn stage() -> View {
    let mut v = view();
    v.feet = cell(0, 0).position;
    v.visible = (-2..3).map(|i| cell(i, 0)).collect();
    v.actors.retain(|a| a.is_self);
    v.actors.truncate(1);
    v.actors[0].position = v.feet;
    v.items.clear();
    v.memory.clear();
    v
}
fn activity(v: &View, kind: SpanKind) -> ActorSpan {
    ActorSpan {
        actor: v.actors[0].id,
        kind,
        start: 0,
        end: SpanEnd::Exact(100),
        strikes: vec![],
        frame: 1,
    }
}
fn frame(b: &mut Board, v: &View, ms: u64) -> Vec<u32> {
    wide_frame(b, v, ms, 320)
}
fn wide_frame(b: &mut Board, v: &View, ms: u64, width: i32) -> Vec<u32> {
    let mut c = Canvas::new(width, 144);
    let lens = Lens {
        x: width / 2,
        y: 72,
        size: 72,
    };
    b.draw(v, &mut c, lens, ms, None, false);
    c.pixels
}
fn changes(a: &[u32], b: &[u32]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a != b).count()
}
#[test]
fn a_disclosed_step_moves_the_legs_before_the_camera_shift_arrives() {
    let before = stage();
    let mut v = stage();
    v.activity.spans.push((
        0,
        activity(
            &v,
            SpanKind::OwnStep {
                direction: Direction::East,
            },
        ),
    ));
    let mut b = Board::default();
    b.update(None, &before, 0);
    b.update(Some(&before), &v, 1000);
    let a = frame(&mut b, &v, 1020);
    let mid = frame(&mut b, &v, 1130);
    assert!(
        changes(&a, &mid) > 90,
        "a stationary hero has no walking cycle"
    );
    assert!(b.animated(1130));
    for t in (1180..=1330).step_by(50) {
        frame(&mut b, &v, t);
    }
    assert!(!b.animated(2000));
}
#[test]
fn a_melee_blow_has_distinct_wind_up_contact_and_recovery() {
    let before = stage();
    let mut v = stage();
    let mut hit = activity(
        &v,
        SpanKind::WindUp {
            posture: ActivityPosture::Melee,
        },
    );
    hit.strikes.push(StrikeMark {
        tick: 50,
        ordinal: Some(0),
    });
    v.activity.spans.push((0, hit));
    let mut b = Board::default();
    b.update(None, &before, 0);
    b.update(Some(&before), &v, 1000);
    let wind = frame(&mut b, &v, 1040);
    let contact = frame(&mut b, &v, 1150);
    let recovery = frame(&mut b, &v, 1260);
    assert!(
        changes(&wind, &contact) > 100,
        "a strike needs a contact pose"
    );
    assert!(
        changes(&contact, &recovery) > 100,
        "a strike needs recovery"
    );
    assert!(!b.animated(2100));
}
#[test]
fn visible_creature_steps_use_the_disclosed_path() {
    let make = |x| {
        let mut v = stage();
        let mut mob = v.actors[0].clone();
        mob.is_self = false;
        mob.id = ActorTarget::from_digest([213; 32]);
        mob.position = cell(x, 0).position;
        v.actors.push(mob);
        v
    };
    let before = make(2);
    let mut v = make(1);
    let mut step = activity(
        &v,
        SpanKind::Step {
            from: Some(cell(2, 0).position),
            to: Some(cell(1, 0).position),
        },
    );
    step.actor = v.actors[1].id;
    v.activity.spans.push((0, step));
    let mut b = Board::default();
    b.update(None, &before, 0);
    b.update(Some(&before), &v, 1000);
    let a = frame(&mut b, &v, 1020);
    let mid = frame(&mut b, &v, 1130);
    assert!(
        changes(&a, &mid) > 100,
        "the creature jumped to its destination"
    );
}

fn foe(v: &mut View) -> ActorTarget {
    let mut target = v.actors[0].clone();
    target.id = ActorTarget::from_digest([142; 32]);
    target.position = cell(1, 0).position;
    target.is_self = false;
    target.hostile = true;
    let id = target.id;
    v.actors.push(target);
    id
}

#[test]
fn new_generation_reuses_index_but_a_revision_cannot_replay_a_step() {
    let before = stage();
    let mut v = stage();
    let mut b = Board::default();
    b.update(None, &before, 0);
    v.activity.spans.push((
        2,
        activity(
            &v,
            SpanKind::OwnStep {
                direction: Direction::East,
            },
        ),
    ));
    b.update(Some(&before), &v, 1000);
    frame(&mut b, &v, 1020);
    let first = b.sample(&v);
    assert_eq!((first.pose, first.phase), ("walk", 0));
    v.activity.spans[0].1.end = SpanEnd::Exact(112);
    b.update(Some(&before), &v, 1500);
    assert!(!b.presenting(1510));
    v.activity.generation += 1;
    b.update(Some(&before), &v, 2000);
    frame(&mut b, &v, 2020);
    let next = b.sample(&v);
    assert_eq!((next.pose, next.phase), ("walk", 4));
    v.context.epoch += 1;
    b.update(Some(&before), &v, 2030);
    assert!(!b.animated(2030));
    assert_eq!(b.sample(&v).pose, "idle");
}
#[test]
fn camera_and_feet_share_the_same_easing_and_skip_teleports() {
    let old = stage();
    let mut v = stage();
    v.activity.spans.push((
        2,
        activity(
            &v,
            SpanKind::OwnStep {
                direction: Direction::East,
            },
        ),
    ));
    v.visible.iter_mut().for_each(|c| c.position.x -= 1);
    let mut b = Board::default();
    let c = Canvas::new(320, 144);
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 1000);
    let x = |b: &Board, t| b.lens(&v, &c, (0, 0), 63, t).x;
    assert_eq!(x(&b, 1000), 223);
    frame(&mut b, &v, 1050);
    assert!((190..=192).contains(&x(&b, 1100)));
    // A delayed presentation cannot consume the rest of the walk.
    assert_eq!(x(&b, 1410), x(&b, 1100));
    frame(&mut b, &v, 1100);
    frame(&mut b, &v, 1150);
    frame(&mut b, &v, 1200);
    assert_eq!(x(&b, 1450), 160);
    let far = stage();
    let mut jump = stage();
    jump.visible.iter_mut().for_each(|c| c.position.x -= 6);
    b.update(Some(&v), &far, 1600);
    b.update(Some(&far), &jump, 1800);
    assert!(!b.animated(1800));
}
#[test]
fn no_legs_along_an_undisclosed_path_or_flash_for_an_unseen_body() {
    let mut old = stage();
    let mut v = stage();
    let target = foe(&mut v);
    foe(&mut old);
    let mut step = activity(
        &v,
        SpanKind::Step {
            from: None,
            to: Some(cell(1, 0).position),
        },
    );
    step.actor = target;
    v.activity.spans.push((1, step));
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 1000);
    assert!(!b.animated(1000));
    let mut empty = stage();
    empty.visible.retain(|c| c.position.x != 1);
    empty.events.push(Happening::Hurt(target));
    empty.events.push(Happening::Died(target));
    b.update(Some(&v), &empty, 1550);
    assert!(!b.animated(1550));
}
#[test]
fn reactions_are_aligned_with_the_release_and_confirmed_outcome() {
    use tor_protocol::{
        AbilityOutcome, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation,
        EffectTiming,
    };
    let mut old = stage();
    foe(&mut old);
    let mut v = stage();
    let target = foe(&mut v);
    let caster = Some(v.actors[0].id);
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.intend(
        &old,
        &Cmd::Projectile(model::ProjectileStep::Fire(Direction::East)),
    );
    assert!(!b.animated(300), "an intention is not a result");
    let mut action = activity(&v, SpanKind::OwnWork);
    action.strikes.push(StrikeMark {
        tick: 50,
        ordinal: Some(0),
    });
    v.activity.spans.push((2, action));
    v.events.push(Happening::Effect {
        caster,
        source: None,
        ability: None,
        tick: 50,
        timing: EffectTiming::Instant,
        presentation: EffectPresentation::neutral(EffectAppearance::Missile),
        object_model: None,
        delivery: EffectDelivery::Projectile,
        cue: EffectCue::Physical,
        segments: vec![vec![v.feet, v.actors[1].position]],
    });
    v.events.push(Happening::Ability {
        caster,
        target: Some(target),
        id: "shot".into(),
        name: "Shot".into(),
        outcome: AbilityOutcome::Applied,
        strike: Some(0),
    });
    v.events.push(Happening::Hurt(target));
    b.update(Some(&old), &v, 1000);
    for age in (0..650).step_by(50) {
        frame(&mut b, &v, 1000 + age);
        let s = b.sample(&v);
        if age < 150 {
            assert_eq!(s.pose, "bow");
        }
        assert_eq!(s.effect, (150..510).contains(&age));
        assert_eq!(s.impact, (415..615).contains(&age));
    }
    assert!(!b.presenting(1820));
    v.events.pop();
    v.activity.generation += 1;
    b.update(Some(&old), &v, 2000);
    for age in (0..650).step_by(50) {
        frame(&mut b, &v, 2000 + age);
        assert!(
            !b.sample(&v).impact,
            "an applied ability need not cause injury"
        );
    }
}

#[test]
fn physical_release_uses_its_disclosed_source_not_the_later_picture() {
    use model::{EffectSource, ItemModel};
    use tor_protocol::{
        ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation, EffectTiming,
    };
    let bow = Some(ItemModel::Shortbow);
    let crossbow = Some(ItemModel::Crossbow);
    let mut violations = Vec::new();
    for (name, ability, before, after, moved, disclosed, expected) in [
        (
            "stable launch",
            "rogue.launch",
            [bow, None],
            [bow, None],
            false,
            true,
            "bow",
        ),
        (
            "throw beside bow",
            "rogue.throw",
            [bow, None],
            [bow, None],
            false,
            true,
            "toss",
        ),
        (
            "later bow",
            "rogue.throw",
            [None, None],
            [bow, None],
            false,
            true,
            "toss",
        ),
        (
            "swapped launcher",
            "rogue.launch",
            [bow, None],
            [crossbow, None],
            false,
            true,
            "idle",
        ),
        (
            "moved launcher",
            "rogue.launch",
            [bow, None],
            [bow, None],
            true,
            true,
            "idle",
        ),
        (
            "ambiguous launcher",
            "rogue.launch",
            [bow, crossbow],
            [bow, crossbow],
            false,
            true,
            "brace",
        ),
        (
            "hidden origin",
            "rogue.launch",
            [bow, None],
            [bow, None],
            false,
            false,
            "idle",
        ),
    ] {
        let mut old = stage();
        old.actors[0].wearing.weapons = before;
        let mut v = old.clone();
        v.actors[0].wearing.weapons = after;
        let origin = old.feet;
        if moved {
            v.actors[0].position = cell(1, 0).position;
            v.feet = v.actors[0].position;
        }
        let caster = Some(old.actors[0].id);
        let segments = if disclosed {
            vec![vec![origin, cell(1, 0).position, cell(2, 0).position]]
        } else {
            vec![vec![cell(1, 0).position, cell(2, 0).position]]
        };
        v.events.push(Happening::Effect {
            caster,
            source: EffectSource::from_picture(caster, segments[0][0], &old.actors),
            ability: Some(ContentRef {
                id: ability.into(),
                name: "shot".into(),
            }),
            tick: 50,
            timing: EffectTiming::Instant,
            presentation: EffectPresentation::neutral(EffectAppearance::Missile),
            object_model: Some(ItemModel::Arrow),
            delivery: EffectDelivery::Projectile,
            cue: EffectCue::Physical,
            segments,
        });
        let mut b = Board::default();
        b.update(None, &old, 0);
        b.update(Some(&old), &v, 1000);
        frame(&mut b, &v, 1020);
        let observed = b.sample(&v).pose;
        if observed != expected {
            violations.push(format!("{name}: {observed}, expected {expected}"));
        }
        let mut effect_seen = false;
        for age in (40..=600).step_by(40) {
            let pixels = frame(&mut b, &v, 1000 + age);
            if [40, 120, 200, 320].contains(&age) {
                if let Some(dir) = std::env::var_os("TOR_SPRITE_PROJECTILE_CAPTURE") {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    let mut c = Canvas::new(320, 144);
                    c.pixels.clone_from(&pixels);
                    c.save(&dir.join(format!("{}-{age:04}.png", name.replace(' ', "-"))))
                        .unwrap();
                }
            }
            if matches!(expected, "toss" | "brace") {
                // A physical open-handed motion shares the body sheet, not
                // the magical spell accent. Only authoritative flight draws.
                let figure = b.playback.figure(&v.actors[0], 72, 0);
                let mut accent = Canvas::new(320, 144);
                figure.accent(&mut accent, 160, 72, 72);
                assert!(
                    accent.pixels.iter().all(|&pixel| pixel == INK),
                    "{name}: a physical release must not invent a magic aura"
                );
            }
            effect_seen |= b.sample(&v).effect;
        }
        assert!(effect_seen, "{name}: visible flight must remain");
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn a_completed_projectile_cannot_reuse_a_stale_windup_but_a_live_one_continues() {
    use model::{EffectSource, ItemModel};
    use tor_protocol::{
        ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation, EffectTiming,
    };
    let mut old = stage();
    old.actors[0].wearing.weapons[0] = Some(ItemModel::Shortbow);
    let id = old.actors[0].id;
    for (name, ability, disclosed, expected, open) in [
        ("real windup", "rogue.launch", false, "bow", true),
        (
            "valid toss replaces bow hint",
            "rogue.throw",
            true,
            "toss",
            false,
        ),
        (
            "hidden fragment closes old hint",
            "rogue.launch",
            false,
            "idle",
            false,
        ),
    ] {
        let mut v = old.clone();
        let mut span = activity(&v, SpanKind::OwnWork);
        if open {
            span.end = SpanEnd::Open;
            v.can_act = false;
            v.hud.attacking = Some("Preparing");
        } else {
            let first = if disclosed {
                v.feet
            } else {
                cell(1, 0).position
            };
            v.events.push(Happening::Effect {
                caster: Some(id),
                source: EffectSource::from_picture(Some(id), first, &old.actors),
                ability: Some(ContentRef {
                    id: ability.into(),
                    name: "shot".into(),
                }),
                tick: 100,
                timing: EffectTiming::Instant,
                presentation: EffectPresentation::neutral(EffectAppearance::Missile),
                object_model: Some(ItemModel::Arrow),
                delivery: EffectDelivery::Projectile,
                cue: EffectCue::Physical,
                segments: vec![vec![first, cell(2, 0).position]],
            });
        }
        v.activity.spans.push((0, span));
        let mut b = Board::default();
        b.update(None, &old, 0);
        b.intend(
            &old,
            &Cmd::Projectile(model::ProjectileStep::Fire(Direction::East)),
        );
        b.update(Some(&old), &v, 1000);
        frame(&mut b, &v, 1020);
        assert_eq!(b.sample(&v).pose, expected, "{name}");
    }
}

#[test]
fn an_unaffected_self_skill_does_not_claim_resistance_or_healing() {
    use tor_protocol::AbilityOutcome;
    let old = stage();
    let cast = |outcome| {
        let mut v = old.clone();
        let me = Some(v.actors[0].id);
        v.events.push(Happening::Ability {
            caster: me,
            target: me,
            id: "bind_wounds".into(),
            name: "Bind Wounds".into(),
            outcome,
            strike: None,
        });
        let mut b = Board::default();
        b.update(None, &old, 0);
        b.update(Some(&old), &v, 1000);
        let mut c = Canvas::new(320, 144);
        let empty = c.pixels.clone();
        for t in (1000..=1400).step_by(40) {
            b.playback.presented(t);
            b.playback.draw_effects(
                &mut c,
                Lens {
                    x: 160,
                    y: 72,
                    size: 72,
                },
                &v,
            );
            assert!(!b.sample(&v).impact);
            assert_eq!(changes(&c.pixels, &empty), 0, "{outcome:?} at {t}");
        }
    };
    cast(AbilityOutcome::Applied);
    cast(AbilityOutcome::Unaffected);
}

#[test]
fn recovering_health_sparkles_briefly_without_stalling_or_guessing_across_views() {
    let mut old = stage();
    old.hp = Some((6, 12));
    let image = |before: &View, after: &View, age| {
        let mut b = Board::default();
        b.update(None, before, 0);
        b.update(Some(before), after, 1000);
        assert!(!b.presenting(1000), "passive healing must not delay input");
        for t in (0..age).step_by(40) {
            b.playback.presented(1000 + t);
        }
        let pixels = frame(&mut b, after, 1000 + age);
        assert!(!b.sample(after).impact);
        pixels
    };
    let mut healed = old.clone();
    healed.hp = Some((9, 12));
    let idle = image(&old, &old, 120);
    let rising = image(&old, &healed, 120);
    assert!(changes(&idle, &rising) > 12);
    assert!(changes(&rising, &image(&old, &healed, 200)) > 12);
    assert!(image(&old, &healed, 600) == image(&old, &old, 600));
    for change in 0..6 {
        let mut prior = old.clone();
        match change {
            0 => prior.hp = None,
            1 => prior.hp = Some((6, 6)),
            2 => prior.context.epoch += 1,
            3 => prior.actors[0].id = ActorTarget::from_digest([99; 32]),
            4 => prior.actors[0].model = model::CreatureModel::Dragon,
            _ => prior.hud.dead = true,
        }
        assert!(image(&prior, &healed, 120) == idle);
    }
}

fn hand_effects(old: &View, v: &View) -> Vec<u32> {
    let mut b = Board::default();
    b.update(None, old, 0);
    b.update(Some(old), v, 1000);
    b.playback.presented(1050);
    b.playback.presented(1100);
    let mut c = Canvas::new(320, 144);
    let lens = Lens {
        x: 160,
        y: 72,
        size: 72,
    };
    b.playback.draw_effects(&mut c, lens, v);
    b.suspend();
    let mut end = Canvas::new(320, 144);
    b.playback.draw_effects(&mut end, lens, v);
    assert!(end.pixels.iter().all(|p| *p == INK));
    c.pixels
}

#[test]
fn a_confirmed_pickup_hands_the_ground_sprite_to_the_reach() {
    use model::{ItemModel, ItemSurface, WorkCue};

    let mut old = stage();
    let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
        .items
        .remove(0);
    potion.model = ItemModel::Potion;
    potion.surface = ItemSurface::Potion(4);
    potion.position = cell(1, 0).position;
    potion.quantity = 1;
    let id = potion.id;
    old.items.push(potion);
    let mut fresh = stage();
    fresh.picture_sequence = old.picture_sequence + 1;
    fresh.work.push(WorkCue::Took {
        item: id,
        result: id,
        quantity: 1,
        sequence: old.picture_sequence + 1,
    });
    let mut stale = old.clone();
    stale.picture_current = false;
    stale.work = fresh.work.clone();

    let mut reference = Board::default();
    reference.update(None, &old, 0);
    let standing = frame(&mut reference, &old, 0);
    reference = Board::default();
    reference.update(None, &fresh, 0);
    let empty = frame(&mut reference, &fresh, 0);
    let region = |a: &[u32], b: &[u32]| {
        (0..144)
            .flat_map(|y| (202..262).map(move |x| y * 320 + x))
            .filter(|&i| a[i] != b[i])
            .count()
    };
    assert!(
        region(&standing, &empty) > 50,
        "fixture needs visible ground art"
    );
    let mut violations = Vec::new();
    for (label, v) in [("current", &fresh), ("retained", &stale)] {
        let mut board = Board::default();
        board.update(None, &old, 0);
        board.update(Some(&old), v, 1000);
        let early = frame(&mut board, v, 1000);
        if region(&early, &standing) != 0 {
            violations.push(format!("{label}: ground item vanishes before reach"));
        }
        for age in (20..=340).step_by(20) {
            let pixels = frame(&mut board, v, 1000 + age);
            if age % 40 == 0 {
                if let Some(dir) = std::env::var_os("TOR_SPRITE_PICKUP_CAPTURE") {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    let mut image = Canvas::new(320, 144);
                    image.pixels.clone_from(&pixels);
                    image
                        .save(&dir.join(format!("{label}-{age:04}.png")))
                        .unwrap();
                }
            }
        }
        let late = frame(&mut board, v, 1360);
        if region(&late, &empty) != 0 {
            violations.push(format!("{label}: picked item remains on floor after reach"));
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn ground_transfer_projection_keeps_partials_and_reconciles_by_outcome_sequence() {
    use model::{ItemModel, WorkCue};
    use tor_protocol::ItemTarget;

    let mut old = stage();
    old.picture_sequence = 100;
    let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
        .items
        .remove(0);
    potion.model = ItemModel::Potion;
    potion.position = cell(1, 0).position;
    potion.quantity = 3;
    let id = potion.id;
    let mut twin = potion.clone();
    twin.id = ItemTarget::from_digest([131; 32]);
    let twin_id = twin.id;
    old.items = vec![potion, twin];
    let take = |quantity, sequence| WorkCue::Took {
        item: id,
        result: id,
        quantity,
        sequence,
    };
    let rows = |b: &Board, v: &View| {
        b.playback
            .ground_rows(v)
            .unwrap_or_else(|| v.items.iter().collect())
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>()
    };
    let advance = |b: &mut Board, v: &View, start: u64| {
        for age in (0..=400).step_by(40) {
            frame(b, v, start + age);
        }
    };
    let mut b = Board::default();
    b.update(None, &old, 0);
    let mut v = old.clone();
    v.picture_current = false;
    v.work = vec![take(1, 101)];
    b.update(Some(&old), &v, 1000);
    advance(&mut b, &v, 1000);
    assert_eq!(rows(&b, &v), [id, twin_id], "partial stack must remain");
    let first = v.clone();
    // Re-present the same outcome: it must not debit or animate again.
    v.work = vec![take(1, 101)];
    b.update(Some(&first), &v, 1500);
    advance(&mut b, &v, 1500);
    assert_eq!(rows(&b, &v), [id, twin_id]);
    assert_eq!(b.sample(&v).pose, "idle");
    // A second confirmed transfer consumes the exact remaining original.
    let prior = v.clone();
    v.work = vec![take(2, 103)];
    b.update(Some(&prior), &v, 2000);
    assert_eq!(rows(&b, &v), [id, twin_id], "keep until contact");
    advance(&mut b, &v, 2000);
    assert_eq!(
        rows(&b, &v),
        [twin_id],
        "only exact original fully consumed"
    );
    let prior = v.clone();
    v.work.clear();
    b.update(Some(&prior), &v, 2500);
    assert_eq!(
        rows(&b, &v),
        [twin_id],
        "stale outcome stays hidden after playback"
    );
    // A newer picture covers the first take, not the second. Its reduced
    // stack is still consumed by the outstanding second transfer.
    let prior = v.clone();
    v.picture_sequence = 102;
    v.items[0].quantity = 2;
    b.update(Some(&prior), &v, 2600);
    assert_eq!(rows(&b, &v), [twin_id]);
    // A committed drop into the same exact floor stack reverses that debit.
    let prior = v.clone();
    v.work = vec![WorkCue::Dropped {
        item: id,
        result: id,
        quantity: 1,
        sequence: 104,
    }];
    b.update(Some(&prior), &v, 2700);
    advance(&mut b, &v, 2700);
    assert_eq!(rows(&b, &v), [id, twin_id], "known remainder returns");
    // Once a picture covers all transfers the renderer follows it, including
    // a reappearing exact ID with no outstanding debits.
    let prior = v.clone();
    v.picture_sequence = 105;
    v.picture_current = true;
    v.items[0].quantity = 1;
    v.work.clear();
    b.update(Some(&prior), &v, 3200);
    assert_eq!(rows(&b, &v), [id, twin_id]);
    assert!(b.playback.ground_rows(&v).is_none());
}

#[test]
fn a_caught_up_picture_does_not_erase_the_remainder_of_an_older_partial_pickup_early() {
    use model::WorkCue;
    let mut old = stage();
    old.picture_sequence = 100;
    let mut item = crate::tests::observed_view(crate::tests::skills::aid())
        .items
        .remove(0);
    item.position = cell(1, 0).position;
    item.quantity = 3;
    let id = item.id;
    old.items.push(item);
    let take = |quantity, sequence| WorkCue::Took {
        item: id,
        result: id,
        quantity,
        sequence,
    };
    let rows = |b: &Board, v: &View| {
        b.playback
            .ground_rows(v)
            .unwrap_or_else(|| v.items.iter().collect())
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>()
    };
    let mut b = Board::default();
    b.update(None, &old, 0);
    let mut retained = old.clone();
    retained.picture_current = false;
    retained.work = vec![take(1, 101)];
    b.update(Some(&old), &retained, 1000);
    for age in (0..=300).step_by(20) {
        frame(&mut b, &retained, 1000 + age);
    }
    assert_eq!(rows(&b, &retained), [id]);
    let mut caught = stage();
    caught.picture_sequence = 103;
    caught.work = vec![take(2, 102)];
    b.update(Some(&retained), &caught, 1400);
    assert_eq!(
        rows(&b, &caught),
        [id],
        "the remaining old stack must survive until contact"
    );
    for age in (0..=300).step_by(20) {
        frame(&mut b, &caught, 1400 + age);
    }
    assert!(rows(&b, &caught).is_empty());
}

#[test]
fn a_batch_pickup_reserves_the_old_pile_until_contact_but_never_restores_lost_sight() {
    use model::{ItemModel, WorkCue};
    use tor_protocol::ItemTarget;

    let mut old = stage();
    old.picture_sequence = 20;
    let mut first = crate::tests::observed_view(crate::tests::skills::aid())
        .items
        .remove(0);
    first.model = ItemModel::Potion;
    first.position = cell(1, 0).position;
    first.quantity = 1;
    let mut middle = first.clone();
    middle.id = ItemTarget::from_digest([131; 32]);
    let mut last = first.clone();
    last.id = ItemTarget::from_digest([132; 32]);
    let ids = [first.id, middle.id, last.id];
    old.items = vec![first, middle.clone(), last];
    let took = |item| WorkCue::Took {
        item,
        result: item,
        quantity: 1,
        sequence: 21,
    };
    let rows = |b: &Board, v: &View| {
        b.playback
            .ground_rows(v)
            .unwrap_or_else(|| v.items.iter().collect())
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>()
    };
    for retained in [false, true] {
        let mut v = old.clone();
        if retained {
            v.picture_current = false;
        } else {
            v.picture_sequence = 21;
            v.items = vec![middle.clone()];
        }
        v.work = vec![took(ids[0]), took(ids[2])];
        let mut b = Board::default();
        b.update(None, &old, 0);
        b.update(Some(&old), &v, 1000);
        assert_eq!(rows(&b, &v), ids, "old three pile slots before contact");
        for age in (0..=300).step_by(20) {
            frame(&mut b, &v, 1000 + age);
        }
        assert_eq!(rows(&b, &v), [ids[1]], "only the unselected twin remains");
    }
    let mut unseen = stage();
    unseen.picture_sequence = 21;
    unseen.visible.retain(|c| c.position != cell(1, 0).position);
    unseen.work = vec![took(ids[0])];
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &unseen, 1000);
    assert!(
        rows(&b, &unseen).is_empty(),
        "no old item restored outside current sight"
    );

    let mut b = Board::default();
    b.update(None, &old, 0);
    b.intend(&old, &Cmd::Take(ids[0]));
    let mut rejected = old.clone();
    rejected.picture_sequence = 21;
    b.update(Some(&old), &rejected, 1000);
    frame(&mut b, &rejected, 1200);
    assert_eq!(
        rows(&b, &rejected),
        ids,
        "intention alone never removes items"
    );
    assert_eq!(b.sample(&rejected).pose, "idle");
}

#[test]
fn a_picked_up_potion_keeps_its_color_on_the_side_that_was_reached() {
    use model::{ItemModel, ItemSurface, WorkCue};
    let render = |x, finish| {
        let mut old = stage();
        let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
            .items
            .remove(0);
        potion.model = ItemModel::Potion;
        potion.surface = ItemSurface::Potion(finish);
        potion.position = cell(x, 0).position;
        let item = potion.id;
        old.items.push(potion);
        let mut v = stage();
        v.work.push(WorkCue::Took {
            item,
            result: item,
            quantity: 1,
            sequence: old.picture_sequence + 1,
        });
        hand_effects(&old, &v)
    };
    for x in [-1, 1] {
        let azure = render(x, 3);
        let crimson = render(x, 4);
        let mut differences = 0;
        for (i, (a, b)) in azure.iter().zip(&crimson).enumerate() {
            if a != b {
                assert_eq!((i % 320) < 160, x < 0, "potion changed hands");
                differences += 1;
            }
        }
        assert!(differences > 20, "the lifted potion lost its appearance");
    }
}

#[test]
fn using_and_dropping_the_last_bottle_keep_the_finish_from_the_pack() {
    use model::{ItemModel, ItemSurface, WorkCue};
    use tor_protocol::ItemWorkKind;
    let observation = tor_client_common::test_support::portable_light_observation(false);
    let mut old = stage();
    old.inventory = crate::tests::observed_view(observation).inventory;
    let id = old.inventory[0].id;
    old.inventory[0].model = ItemModel::Potion;
    for cue in [
        WorkCue::Dropped {
            item: id,
            result: id,
            quantity: 1,
            sequence: old.picture_sequence + 1,
        },
        WorkCue::Handling(ItemWorkKind::Drink, id),
    ] {
        let mut v = stage();
        v.work.push(cue);
        old.inventory[0].surface = ItemSurface::Potion(4);
        let red = hand_effects(&old, &v);
        old.inventory[0].surface = ItemSurface::Potion(3);
        assert!(changes(&red, &hand_effects(&old, &v)) > 20);
    }
}

#[test]
fn suspension_retires_unseen_steps_and_resume_does_not_replay_them() {
    let old = stage();
    let mut v = stage();
    v.activity.spans.push((
        0,
        activity(
            &v,
            SpanKind::OwnStep {
                direction: Direction::East,
            },
        ),
    ));
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 100);
    assert!(b.presenting(110));
    b.suspend();
    assert!(!b.presenting(111));
    assert!(!b.animated(111));
    frame(&mut b, &v, 112);
    assert_eq!(b.sample(&v).pose, "idle");
    b.update(Some(&old), &v, 800);
    frame(&mut b, &v, 850);
    assert_eq!(b.sample(&v).pose, "idle");
}

#[test]
fn a_slow_first_presentation_does_not_swallow_a_walk() {
    let old = stage();
    let mut v = stage();
    v.activity.spans.push((
        0,
        activity(
            &v,
            SpanKind::OwnStep {
                direction: Direction::East,
            },
        ),
    ));
    let mut board = Board::default();
    board.update(None, &old, 0);
    board.update(Some(&old), &v, 1000);
    assert!(
        board.presenting(1375),
        "hold the next update until the first visible frame"
    );
    frame(&mut board, &v, 1375);
    let first = board.sample(&v);
    assert_eq!(first.pose, "walk");
    frame(&mut board, &v, 1435);
    assert_ne!(first.phase, board.sample(&v).phase);
    // Even a second stall must preserve the remaining poses.
    for (t, phase) in [(2100, 2), (2150, 3)] {
        frame(&mut board, &v, t);
        assert_eq!(board.sample(&v).phase, phase);
    }
    frame(&mut board, &v, 2200);
    assert!(!board.presenting(3400));
}

#[test]
fn a_second_and_third_strike_in_one_revision_react_at_their_own_contacts() {
    use tor_protocol::AbilityOutcome;
    let mut old = stage();
    let target = foe(&mut old);
    let mut v = old.clone();
    let caster = Some(v.actors[0].id);
    let mut span = activity(&v, SpanKind::OwnWork);
    span.strikes = vec![StrikeMark {
        tick: 30,
        ordinal: Some(0),
    }];
    v.activity.spans.push((0, span));
    let mut with_miss = Board::default();
    let mut no_miss = Board::default();
    for b in [&mut with_miss, &mut no_miss] {
        b.update(None, &old, 0);
        b.update(Some(&old), &v, 10);
        frame(b, &v, 30);
    }
    v.activity.spans[0].1.strikes.extend([
        StrikeMark {
            tick: 45,
            ordinal: Some(1),
        },
        StrikeMark {
            tick: 55,
            ordinal: Some(2),
        },
    ]);
    let strike = |n, outcome| Happening::Ability {
        caster,
        target: Some(target),
        id: "basic_melee".into(),
        name: "Strike".into(),
        outcome,
        strike: Some(n),
    };
    v.events = vec![
        strike(1, AbilityOutcome::Miss),
        strike(2, AbilityOutcome::Applied),
        Happening::Hurt(target),
    ];
    let mut other = v.clone();
    other.events.remove(0);
    with_miss.update(Some(&old), &v, 1000);
    no_miss.update(Some(&old), &other, 1000);
    for elapsed in (0..=340).step_by(20) {
        let drawn = frame(&mut with_miss, &v, 1000 + elapsed);
        let plain = frame(&mut no_miss, &other, 1000 + elapsed);
        if elapsed == 160 {
            assert!(
                changes(&drawn, &plain) > 15,
                "the first new miss vanished behind a later hit"
            );
            assert!(!with_miss.sample(&v).impact);
        }
        if elapsed == 260 {
            assert!(with_miss.sample(&v).impact);
        }
    }
}

#[test]
fn the_same_work_span_can_report_later_blows_without_replaying_earlier_ones() {
    let old = stage();
    let mut v = stage();
    let hit = activity(
        &v,
        SpanKind::WindUp {
            posture: ActivityPosture::Melee,
        },
    );
    v.activity.spans.push((0, hit));
    let mut b = Board::default();
    b.update(None, &old, 0);
    for ordinal in 0..=1 {
        v.activity.spans[0].1.strikes.push(StrikeMark {
            tick: 50 + u64::from(ordinal) * 10,
            ordinal: Some(ordinal),
        });
        let start = 1000 + u64::from(ordinal) * 500;
        b.update(Some(&old), &v, start);
        let mut contacts = 0;
        let mut last = None;
        for ms in (0..460).step_by(20) {
            frame(&mut b, &v, start + ms);
            let s = b.sample(&v);
            if s.pose == "melee" && s.phase == 3 && last != Some(3) {
                contacts += 1;
            }
            last = Some(s.phase);
        }
        assert_eq!(contacts, 1);
    }
}

#[test]
fn a_prepared_shot_stays_drawn_until_release_or_cancellation() {
    let before = stage();
    let mut preparing = stage();
    let mut span = activity(&preparing, SpanKind::OwnWork);
    span.end = SpanEnd::Open;
    preparing.activity.spans.push((0, span));
    preparing.can_act = false;
    preparing.hud.attacking = Some("Preparing");
    let mut b = Board::default();
    b.update(None, &before, 0);
    b.intend(
        &before,
        &Cmd::Projectile(model::ProjectileStep::Fire(Direction::North)),
    );
    b.update(Some(&before), &preparing, 100);
    frame(&mut b, &preparing, 600);
    assert_eq!(
        (b.sample(&preparing).pose, b.sample(&preparing).phase),
        ("bow", 2)
    );
    let mut later = preparing.clone();
    later.activity.spans.clear();
    b.update(Some(&preparing), &later, 650);
    frame(&mut b, &later, 800);
    assert_eq!(b.sample(&later).phase, 2);
    b.update(Some(&later), &before, 900);
    frame(&mut b, &before, 1080);
    assert_eq!(b.sample(&before).pose, "idle");
    assert!(!b.animated(1100));
}
#[test]
fn a_visible_door_swings_only_for_a_confirmed_door_action() {
    use tor_protocol::{DoorTarget, DoorView};
    let mut before = stage();
    let id = DoorTarget::from_digest([91; 32]);
    before.visible[3].door = Some(DoorView {
        id,
        open: false,
        name: "gate".into(),
        description: String::new(),
        reachable: true,
        approaches: vec![],
        asset: None,
    });
    let mut v = before.clone();
    v.visible[3].door.as_mut().unwrap().open = true;
    let mut b = Board::default();
    b.update(None, &before, 0);
    b.intend(&before, &Cmd::Door(id, true));
    assert!(!b.presenting(10));
    v.work.push(model::WorkCue::Door(id));
    b.update(Some(&before), &v, 100);
    let at = cell(1, 0).position;
    assert_eq!(b.playback.doorway(at, true), terrain::door(false));
    for t in [140, 180, 220] {
        frame(&mut b, &v, t);
    }
    let half = b.playback.doorway(at, true);
    assert!(half != terrain::door(true) && half != terrain::door(false));
    frame(&mut b, &v, 800);
    assert_eq!(b.playback.doorway(at, true), terrain::door(true));
}
#[test]
fn lethal_flight_lands_before_the_old_body_dissolves() {
    use tor_protocol::{
        AbilityOutcome, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation,
        EffectTiming,
    };
    let mut old = stage();
    let target = foe(&mut old);
    let mut v = stage();
    let caster = Some(v.actors[0].id);
    v.events.push(Happening::Effect {
        caster,
        source: None,
        ability: None,
        tick: 20,
        timing: EffectTiming::Instant,
        presentation: EffectPresentation::neutral(EffectAppearance::Missile),
        object_model: None,
        delivery: EffectDelivery::Projectile,
        cue: EffectCue::Physical,
        segments: vec![vec![v.feet, cell(1, 0).position]],
    });
    v.events.push(Happening::Ability {
        caster,
        target: Some(target),
        id: "throw".into(),
        name: "Throw".into(),
        outcome: AbilityOutcome::Applied,
        strike: None,
    });
    v.events.push(Happening::Died(target));
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 1000);
    let mut hit = None;
    for age in (0..700).step_by(20) {
        frame(&mut b, &v, 1000 + age);
        if b.sample(&v).impact {
            hit.get_or_insert(age);
        }
    }
    assert_eq!(hit, Some(380));
    v.visible.retain(|c| c.position != cell(1, 0).position);
    b.update(Some(&old), &v, 2000);
    for age in (0..750).step_by(50) {
        frame(&mut b, &v, 2000 + age);
        assert!(!b.sample(&v).impact);
    }
}

#[test]
fn witnessed_corpse_waits_for_the_fall_without_hiding_other_piles() {
    use tor_protocol::{AppearanceSeed, ItemClass, ItemTarget};
    let mut old = stage();
    let target = foe(&mut old);
    let a = old.actors.last_mut().unwrap();
    a.model = model::CreatureModel::Human;
    let seed = AppearanceSeed::from_digest([8; 32]);
    a.appearance_seed = Some(seed);
    let at = a.position;
    let gender = a.gender;
    let item = |id: u8, appearance| model::GroundItem {
        id: ItemTarget::from_digest([id; 32]),
        position: at,
        name: "corpse".into(),
        description: String::new(),
        model: model::ItemModel::Corpse,
        surface: Default::default(),
        corpse_model: model::CreatureModel::Human,
        corpse_seed: appearance,
        corpse_gender: gender,
        class: ItemClass::Corpse,
        quantity: 1,
        reachable: true,
    };
    let existing = item(1, Some(seed));
    old.items.push(existing.clone());
    let match_item = item(2, Some(seed));
    let unrelated = item(3, Some(AppearanceSeed::from_digest([9; 32])));
    let mut v = stage();
    v.items = vec![existing.clone(), match_item.clone(), unrelated.clone()];
    v.events.push(Happening::Died(target));
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 1000);
    assert_eq!(b.playback.corpse_replacement_slot(match_item.id), Some(1));
    assert!(b.playback.corpse_replacement_slot(existing.id).is_none());
    assert!(b.playback.corpse_replacement_slot(unrelated.id).is_none());
    let start = frame(&mut b, &v, 1000);
    // Inspect actual local board output without making screenshots a CI gate.
    let review = std::env::var_os("TOR_SPRITE_FALL_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &review {
        std::fs::create_dir_all(dir).unwrap();
    }
    for t in (1020..=1200).step_by(20) {
        let pixels = frame(&mut b, &v, t);
        if let Some(dir) = &review {
            if t % 40 == 0 {
                let mut image = Canvas::new(320, 144);
                image.pixels.clone_from(&pixels);
                image
                    .save(&dir.join(format!("departed-{:04}.png", t - 1000)))
                    .unwrap();
            }
        }
    }
    let fall = frame(&mut b, &v, 1220);
    assert!(
        changes(&start, &fall) > 50,
        "departed body must move during its fall"
    );
    assert!(
        b.playback.corpse_replacement_slot(match_item.id).is_none(),
        "the settled corpse must return to ordinary pile draw order before playback expires"
    );
    for t in (1240..=1400).step_by(20) {
        let pixels = frame(&mut b, &v, t);
        if let Some(dir) = &review {
            if t % 40 == 0 {
                let mut image = Canvas::new(320, 144);
                image.pixels.clone_from(&pixels);
                image
                    .save(&dir.join(format!("departed-{:04}.png", t - 1000)))
                    .unwrap();
            }
        }
    }
    assert!(b.playback.corpse_replacement_slot(match_item.id).is_none());

    // The same appearance might occur more than once. Never guess which
    // new pile item belongs to a departure when the witness is ambiguous.
    v.items.push(item(4, Some(seed)));
    b.update(Some(&old), &v, 2000);
    assert!(b.playback.corpse_replacement_slot(match_item.id).is_none());
    assert!(b
        .playback
        .corpse_replacement_slot(ItemTarget::from_digest([4; 32]))
        .is_none());

    // Even an exact item beyond the displayed pile has no icon to replace.
    v.items = vec![
        existing.clone(),
        unrelated.clone(),
        item(6, None),
        match_item.clone(),
    ];
    b.update(Some(&old), &v, 2500);
    assert!(b.playback.corpse_replacement_slot(match_item.id).is_none());

    // Missing appearance evidence and lost sight do not authorize hiding.
    v.items = vec![item(5, None)];
    b.update(Some(&old), &v, 3000);
    assert!(b
        .playback
        .corpse_replacement_slot(ItemTarget::from_digest([5; 32]))
        .is_none());
    v.items = vec![match_item.clone()];
    v.visible.retain(|c| c.position != at);
    b.update(Some(&old), &v, 4000);
    assert!(b.playback.corpse_replacement_slot(match_item.id).is_none());

    // An undisclosed body uses a generic corpse icon, not a modeled handoff.
    old.actors.last_mut().unwrap().model = model::CreatureModel::Placeholder;
    let mut unknown = match_item.clone();
    unknown.corpse_model = model::CreatureModel::Placeholder;
    v.items = vec![unknown];
    v.visible.push(cell(at.x, at.y));
    b.update(Some(&old), &v, 5000);
    assert!(b.playback.corpse_replacement_slot(match_item.id).is_none());
}

#[test]
fn a_retained_dead_player_waits_for_the_authorized_hit() {
    use tor_protocol::{
        AbilityOutcome, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation,
        EffectTiming,
    };
    let mut old = stage();
    let caster = foe(&mut old);
    let id = old.actors[0].id;
    let mut v = old.clone();
    v.hud.dead = true;
    v.events.push(Happening::Effect {
        caster: Some(caster),
        source: None,
        ability: None,
        tick: 20,
        timing: EffectTiming::Instant,
        presentation: EffectPresentation::neutral(EffectAppearance::Missile),
        object_model: None,
        delivery: EffectDelivery::Projectile,
        cue: EffectCue::Physical,
        segments: vec![vec![cell(1, 0).position, v.feet]],
    });
    v.events.push(Happening::Ability {
        caster: Some(caster),
        target: Some(id),
        id: "throw".into(),
        name: "Throw".into(),
        outcome: AbilityOutcome::Applied,
        strike: None,
    });
    v.events.push(Happening::Died(id));
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &v, 1000);
    assert!(b.playback.death_pending(id));
    assert!(!b.playback.figure(&v.actors[0], 72, 0).falling);
    let before = frame(&mut b, &v, 1000);
    // Optional local inspection of real board pixels; never required by CI.
    let review = std::env::var_os("TOR_SPRITE_FALL_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &review {
        std::fs::create_dir_all(dir).unwrap();
    }
    let mut fell = false;
    for age in (20..1000).step_by(20) {
        let drawn = frame(&mut b, &v, 1000 + age);
        if let Some(dir) = &review {
            if age % 80 == 0 {
                let mut image = Canvas::new(320, 144);
                image.pixels.clone_from(&drawn);
                image
                    .save(&dir.join(format!("retained-{age:04}.png")))
                    .unwrap();
            }
        }
        if b.sample(&v).impact {
            let figure = b.playback.figure(&v.actors[0], 72, 0);
            assert!(!b.playback.death_pending(id));
            assert!(figure.falling);
            fell |= changes(&before, &drawn) > 50;
        }
    }
    assert!(fell, "the retained body must visibly fall");
    assert!(!b.playback.death_pending(id));
    let mut figure = b.playback.figure(&v.actors[0], 72, 0);
    figure.settle_dead(&v.actors[0]);
    assert_eq!(figure.tile, cast::falling(&v.actors[0], cast::FALL_SETTLED));
}

#[test]
fn hobgoblin_art_remains_readable_in_motion_and_with_a_grip() {
    use tor_client_3d_model::{CreatureModel, ItemModel};
    concept_art_motion(CreatureModel::Hobgoblin, Some(ItemModel::Mace), "hobgoblin");
}

#[test]
fn aquator_art_remains_readable_through_its_contact_sweep() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Aquator, None, "aquator");
}

#[test]
fn xeroc_art_remains_readable_through_its_open_maw_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Xeroc, None, "xeroc");
}

#[test]
fn emu_art_keeps_its_crest_and_neck_during_walk_and_peck() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Emu, None, "emu");
}

#[test]
fn troll_art_keeps_its_ochre_skin_and_tusks_during_armed_motion() {
    use tor_client_3d_model::{CreatureModel, ItemModel};
    concept_art_motion(CreatureModel::Troll, Some(ItemModel::Mace), "troll");
}

#[test]
fn zombie_art_remains_readable_through_the_reaching_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Zombie, None, "zombie");
}

#[test]
fn black_unicorn_art_remains_readable_during_stride_and_horn_strike() {
    concept_art_motion(
        tor_client_3d_model::CreatureModel::BlackUnicorn,
        None,
        "black-unicorn",
    );
}

#[test]
fn bat_art_remains_readable_during_flight_and_bite() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Bat, None, "bat");
}

#[test]
fn kestrel_art_remains_readable_during_flight_and_talon_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Kestrel, None, "kestrel");
}

#[test]
fn wraith_art_remains_readable_during_glide_and_reaching_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Wraith, None, "wraith");
}

#[test]
fn griffin_art_remains_readable_during_stride_and_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Griffin, None, "griffin");
}

#[test]
fn griffin_cast_animation_reads_as_a_roar_on_the_board() {
    concept_art_motion_with_posture(
        tor_client_3d_model::CreatureModel::Griffin,
        None,
        "griffin-roar",
        ActivityPosture::Casting,
        Some(("rogue.fear", "Roar")),
    );
}

#[test]
fn medusa_art_remains_readable_during_stride_and_gaze() {
    concept_art_motion_with_posture(
        tor_client_3d_model::CreatureModel::Medusa,
        None,
        "medusa",
        ActivityPosture::Casting,
        Some(("rogue.confusing_gaze", "Confusing Gaze")),
    );
}

#[test]
fn nymph_art_remains_readable_during_stride_and_reach() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Nymph, None, "nymph");
}

#[test]
fn flytrap_art_remains_readable_during_rooted_bite() {
    concept_art_motion_review(
        tor_client_3d_model::CreatureModel::Flytrap,
        None,
        "flytrap",
        ActivityPosture::Melee,
        None,
        false,
    );
}

#[test]
fn snake_art_remains_readable_during_coiled_motion_and_bite() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Snake, None, "snake");
}

#[test]
fn ice_monster_art_remains_readable_through_its_freezing_touch() {
    concept_art_motion_with_posture(
        tor_client_3d_model::CreatureModel::Ice,
        None,
        "ice",
        ActivityPosture::Melee,
        Some(("rogue.freezing_touch", "Freezing Touch")),
    );
}

fn concept_art_motion(
    model: tor_client_3d_model::CreatureModel,
    held: Option<tor_client_3d_model::ItemModel>,
    name: &str,
) {
    concept_art_motion_with_posture(model, held, name, ActivityPosture::Melee, None);
}

fn concept_art_motion_with_posture(
    model: tor_client_3d_model::CreatureModel,
    held: Option<tor_client_3d_model::ItemModel>,
    name: &str,
    posture: ActivityPosture,
    ability: Option<(&str, &str)>,
) {
    concept_art_motion_review(model, held, name, posture, ability, true);
}

fn concept_art_motion_review(
    model: tor_client_3d_model::CreatureModel,
    held: Option<tor_client_3d_model::ItemModel>,
    name: &str,
    posture: ActivityPosture,
    ability: Option<(&str, &str)>,
    walking: bool,
) {
    concept_art_motion_review_equipment(
        model,
        name,
        posture,
        ability,
        walking,
        320,
        |actor, striking| {
            if striking {
                actor.wearing.weapons[0] = held;
            }
        },
    );
}

fn concept_art_motion_review_equipment(
    model: tor_client_3d_model::CreatureModel,
    name: &str,
    posture: ActivityPosture,
    ability: Option<(&str, &str)>,
    walking: bool,
    width: i32,
    configure: impl Fn(&mut model::Actor, bool),
) {
    concept_art_motion_review_equipment_facing(
        model,
        name,
        posture,
        ability,
        walking,
        (width, 1),
        configure,
    );
}

fn concept_art_motion_review_equipment_facing(
    model: tor_client_3d_model::CreatureModel,
    name: &str,
    posture: ActivityPosture,
    ability: Option<(&str, &str)>,
    walking: bool,
    (width, side): (i32, i32),
    configure: impl Fn(&mut model::Actor, bool),
) {
    concept_art_motion_review_staged(
        model,
        name,
        posture,
        ability,
        walking,
        (width, side, stage()),
        configure,
    );
}

fn concept_art_motion_review_staged(
    model: tor_client_3d_model::CreatureModel,
    name: &str,
    posture: ActivityPosture,
    ability: Option<(&str, &str)>,
    walking: bool,
    (width, side, mut before): (i32, i32, View),
    configure: impl Fn(&mut model::Actor, bool),
) {
    foe(&mut before);
    before.actors[1].model = model;
    configure(&mut before.actors[1], false);
    before.actors[1].position = cell(side * if walking { 2 } else { 1 }, 0).position;
    let mut arrived = before.clone();
    arrived.actors[1].position = cell(side, 0).position;
    if walking {
        let mut step = activity(
            &arrived,
            SpanKind::Step {
                from: Some(before.actors[1].position),
                to: Some(arrived.actors[1].position),
            },
        );
        step.actor = arrived.actors[1].id;
        arrived.activity.spans.push((0, step));
    }
    let mut b = Board::default();
    b.update(None, &before, 0);
    let capture = |label: &str, pixels: &[u32]| {
        if let Some(dir) = std::env::var_os("TOR_SPRITE_CONCEPT_CAPTURE") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut c = Canvas::new(width, 144);
            c.pixels.copy_from_slice(pixels);
            c.save(&dir.join(format!("{name}-{label}.png"))).unwrap();
        }
    };
    capture("idle", &wide_frame(&mut b, &before, 0, width));
    if walking {
        b.update(Some(&before), &arrived, 1000);
        let early = wide_frame(&mut b, &arrived, 1020, width);
        let stride = wide_frame(&mut b, &arrived, 1130, width);
        assert!(changes(&early, &stride) > 90);
        capture("walk-start", &early);
        capture("walk-stride", &stride);
        capture("walk-end", &wide_frame(&mut b, &arrived, 1500, width));
    }

    let mut armed = arrived.clone();
    armed.activity.spans.clear();
    configure(&mut armed.actors[1], true);
    let mut strike = activity(&armed, SpanKind::WindUp { posture });
    strike.actor = armed.actors[1].id;
    strike.strikes.push(StrikeMark {
        tick: 50,
        ordinal: Some(0),
    });
    armed.activity.spans.push((1, strike));
    if let Some((id, name)) = ability {
        armed.events.push(Happening::Ability {
            caster: Some(armed.actors[1].id),
            target: Some(armed.actors[0].id),
            id: id.into(),
            name: name.into(),
            outcome: tor_protocol::AbilityOutcome::Applied,
            strike: Some(0),
        });
    }
    b.update(Some(&arrived), &armed, 1800);
    let wind = wide_frame(&mut b, &armed, 1840, width);
    let contact = wide_frame(&mut b, &armed, 1950, width);
    let recovery = wide_frame(&mut b, &armed, 2060, width);
    assert!(changes(&wind, &contact) > 90);
    assert!(changes(&contact, &recovery) > 90);
    capture("armed-wind-up", &wind);
    capture("armed-contact", &contact);
    capture("armed-recovery", &recovery);
}

/// A stationary presentation may bend, snap or flash but must not slide
/// its actual support through the ground. This tests the composed position
/// (not just the independently authored atlas tile).
#[test]
fn rooted_and_sliding_sprite_support_respects_actions_and_reactions() {
    use model::CreatureModel;
    use tor_protocol::AbilityOutcome;

    let mut violations = Vec::new();
    let review = std::env::var_os("TOR_SPRITE_ROOTED_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &review {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (kind, rooted, grounded_slide) in [
        (CreatureModel::Flytrap, true, false),
        (CreatureModel::Tentacle, true, false),
        (CreatureModel::Snake, false, true),
        (CreatureModel::Rattlesnake, false, true),
        (CreatureModel::Serpent, false, true),
        (CreatureModel::Human, false, false),
    ] {
        for (name, posture, outcome, attacking) in [
            (
                "bite",
                ActivityPosture::Melee,
                AbilityOutcome::Applied,
                true,
            ),
            (
                "cast",
                ActivityPosture::Casting,
                AbilityOutcome::Applied,
                true,
            ),
            (
                "reach",
                ActivityPosture::Other,
                AbilityOutcome::Applied,
                true,
            ),
            (
                "hurt",
                ActivityPosture::Melee,
                AbilityOutcome::Applied,
                false,
            ),
            ("miss", ActivityPosture::Melee, AbilityOutcome::Miss, false),
        ] {
            let mut old = stage();
            let id = foe(&mut old);
            old.actors[1].model = kind;
            let mut v = old.clone();
            let (caster, target) = if attacking {
                (id, v.actors[0].id)
            } else {
                (v.actors[0].id, id)
            };
            if attacking {
                let mut span = activity(&v, SpanKind::WindUp { posture });
                span.actor = caster;
                span.strikes.push(StrikeMark {
                    tick: 50,
                    ordinal: Some(0),
                });
                v.activity.spans.push((0, span));
            }
            v.events.push(Happening::Ability {
                caster: Some(caster),
                target: Some(target),
                id: "basic_melee".into(),
                name: "Attack".into(),
                outcome,
                strike: attacking.then_some(0),
            });
            if !attacking && outcome == AbilityOutcome::Applied {
                v.events.push(Happening::Hurt(id));
            }
            let mut b = Board::default();
            b.update(None, &old, 0);
            let idle = frame(&mut b, &old, 0);
            b.update(Some(&old), &v, 1000);
            let mut moved = false;
            let mut hopped = false;
            let mut posed = false;
            let mut previous_pose = None;
            let mut flashed = false;
            let mut changed = false;
            for age in (20..=400).step_by(20) {
                let pixels = frame(&mut b, &v, 1000 + age);
                let figure = b.playback.figure(&v.actors[1], 72, 0);
                moved |= figure.feet != (0, 0);
                hopped |= figure.lift != 0;
                posed |= previous_pose
                    .as_ref()
                    .is_some_and(|tile| tile != &figure.tile);
                previous_pose = Some(figure.tile);
                flashed |= figure.flash != 0;
                changed |= changes(&pixels, &idle) > 50;
                if [40, 120, 160, 220, 320].contains(&age) {
                    if let Some(dir) = &review {
                        let mut canvas = Canvas::new(320, 144);
                        canvas.pixels = pixels;
                        canvas
                            .save(&dir.join(format!("{kind:?}-{name}-{age:03}.png")))
                            .unwrap();
                    }
                }
            }
            assert!(changed, "{kind:?}/{name}: board should not freeze");
            if attacking {
                assert!(posed, "{kind:?}/{name}: action pose should remain animated");
            } else if name == "hurt" {
                assert!(flashed, "{kind:?}: hurt feedback should remain");
            }
            if (rooted || grounded_slide) && hopped {
                violations.push(format!("{kind:?}/{name}: grounded support hopped"));
            }
            if moved == rooted {
                violations.push(format!("{kind:?}/{name}: moved={moved}, rooted={rooted}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "rooted support translated: {}",
        violations.join("; ")
    );
}

#[test]
fn rooted_and_sliding_sprite_support_preserves_disclosed_cell_relocation() {
    use model::CreatureModel;
    for kind in [
        CreatureModel::Flytrap,
        CreatureModel::Tentacle,
        CreatureModel::Snake,
        CreatureModel::Rattlesnake,
        CreatureModel::Serpent,
    ] {
        let mut before = stage();
        let id = foe(&mut before);
        before.actors[1].model = kind;
        before.actors[1].position = cell(2, 0).position;
        let mut after = before.clone();
        after.actors[1].position = cell(1, 0).position;
        let mut step = activity(
            &after,
            SpanKind::Step {
                from: Some(before.actors[1].position),
                to: Some(after.actors[1].position),
            },
        );
        step.actor = id;
        after.activity.spans.push((0, step));
        let mut b = Board::default();
        b.update(None, &before, 0);
        b.update(Some(&before), &after, 1000);
        let mut displaced = false;
        for age in (20..=400).step_by(20) {
            frame(&mut b, &after, 1000 + age);
            let figure = b.playback.figure(&after.actors[1], 72, 0);
            displaced |= figure.feet.0 != 0;
            assert_eq!(
                figure.lift, 0,
                "{kind:?}: actual relocation is not a bouncy walk"
            );
        }
        assert!(
            displaced,
            "{kind:?}: actual disclosed movement must remain visible"
        );
        frame(&mut b, &after, 1800);
        assert_eq!(b.playback.figure(&after.actors[1], 72, 0).feet, (0, 0));
    }
}

#[test]
fn ice_monster_falls_then_fades_without_inventing_a_corpse() {
    let mut old = stage();
    let id = foe(&mut old);
    old.actors[1].model = model::CreatureModel::Ice;
    old.actors[1].appearance_seed = Some(tor_protocol::AppearanceSeed::from_digest([7; 32]));
    let mut v = stage();
    v.events.push(Happening::Died(id));
    let mut b = Board::default();
    b.update(None, &old, 0);
    let idle = frame(&mut b, &old, 0);
    b.update(Some(&old), &v, 1000);
    let review = std::env::var_os("TOR_SPRITE_ICE_FALL_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &review {
        std::fs::create_dir_all(dir).unwrap();
    }
    let mut changed = false;
    for age in (0..=1000).step_by(20) {
        let pixels = frame(&mut b, &v, 1000 + age);
        changed |= changes(&idle, &pixels) > 90;
        if [0, 80, 160, 240, 320, 400, 480, 560, 640, 800].contains(&age) {
            if let Some(dir) = &review {
                let mut image = Canvas::new(320, 144);
                image.pixels = pixels;
                image
                    .save(&dir.join(format!("ice-fall-{age:03}.png")))
                    .unwrap();
            }
        }
    }
    assert!(changed);
    assert!(v.items.is_empty());
    assert!(!b.animated(2000));
}

#[test]
fn jabberwock_art_remains_readable_during_stride_and_claw_rake() {
    concept_art_motion(
        tor_client_3d_model::CreatureModel::Jabberwock,
        None,
        "jabberwock",
    );
}

#[test]
fn yeti_art_remains_readable_through_stride_and_claw_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Yeti, None, "yeti");
}

#[test]
fn rattlesnake_art_remains_readable_during_slither_and_venomous_bite() {
    concept_art_motion_with_posture(
        tor_client_3d_model::CreatureModel::Rattlesnake,
        None,
        "rattlesnake",
        ActivityPosture::Melee,
        Some(("rogue.venomous_bite", "Venomous Bite")),
    );
}

#[test]
fn phantom_art_remains_readable_during_glide_and_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Phantom, None, "phantom");
}

#[test]
fn quagga_art_remains_readable_during_trot_and_rearing_strike() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Quagga, None, "quagga");
}

#[test]
fn centaur_art_remains_readable_during_trot_and_armed_or_unarmed_strike() {
    use tor_client_3d_model::{CreatureModel, ItemModel};
    concept_art_motion(CreatureModel::Centaur, None, "centaur");
    concept_art_motion(
        CreatureModel::Centaur,
        Some(ItemModel::Spear),
        "centaur-spear",
    );
}

#[test]
fn disclosed_mounted_spear_is_not_lost_in_the_board_compositor() {
    use tor_client_3d_model::{CreatureModel, ItemModel};
    let mut bare = stage();
    foe(&mut bare);
    bare.actors[1].model = CreatureModel::Centaur;
    let mut armed = bare.clone();
    armed.actors[1].wearing.weapons[0] = Some(ItemModel::Spear);
    let mut before = Board::default();
    before.update(None, &bare, 0);
    let mut after = Board::default();
    after.update(None, &armed, 0);
    assert!(
        changes(&frame(&mut before, &bare, 0), &frame(&mut after, &armed, 0)) >= 20,
        "a disclosed spear changes the Centaur's rendered pixels"
    );
}

#[test]
fn mounted_equipment_review_preserves_grips_through_movement_and_contact() {
    use model::{CreatureModel, ItemModel, Wearing};
    use tor_protocol::livery::Livery;
    for (name, posture, wearing) in [
        (
            "centaur-held-spear",
            ActivityPosture::Melee,
            Wearing {
                weapons: [Some(ItemModel::Spear), None],
                ..Default::default()
            },
        ),
        (
            "centaur-dual",
            ActivityPosture::Melee,
            Wearing {
                weapons: [Some(ItemModel::Mace), Some(ItemModel::Dagger)],
                ..Default::default()
            },
        ),
        (
            "centaur-shield",
            ActivityPosture::Melee,
            Wearing {
                weapons: [Some(ItemModel::LongSword), None],
                shield: Some(ItemModel::Shield),
                shield_livery: Some(Livery::ROYAL),
                ..Default::default()
            },
        ),
        (
            "centaur-bow",
            ActivityPosture::Ranged,
            Wearing {
                weapons: [Some(ItemModel::Shortbow), None],
                ..Default::default()
            },
        ),
    ] {
        concept_art_motion_review_equipment(
            CreatureModel::Centaur,
            name,
            posture,
            None,
            true,
            480,
            |who, _| {
                who.wearing = wearing;
            },
        );
    }
}

#[test]
fn dragon_art_remains_readable_in_stride_and_breath() {
    concept_art_motion(tor_client_3d_model::CreatureModel::Dragon, None, "dragon");
    concept_art_motion_review(
        tor_client_3d_model::CreatureModel::Dragon,
        None,
        "dragon-breath",
        ActivityPosture::Ranged,
        Some(("rogue.breath_weapon", "Breath Weapon")),
        true,
    );
}

#[test]
fn leprechaun_art_remains_readable_during_stride_and_raised_hand_motion() {
    use model::CreatureModel;
    concept_art_motion_with_posture(
        CreatureModel::Leprechaun,
        None,
        "leprechaun",
        ActivityPosture::Melee,
        Some(("filch_gold", "Filch Gold")),
    );
    concept_art_motion_with_posture(
        CreatureModel::Leprechaun,
        None,
        "leprechaun-cast",
        ActivityPosture::Casting,
        None,
    );
}

#[test]
fn vampire_regalia_remains_readable_through_stride_and_draining_strike() {
    use model::CreatureModel;
    concept_art_motion_with_posture(
        CreatureModel::Vampire,
        None,
        "vampire",
        ActivityPosture::Melee,
        Some(("rogue.drain_vitality", "Drain Vitality")),
    );
    concept_art_motion_with_posture(
        CreatureModel::Vampire,
        None,
        "vampire-cast",
        ActivityPosture::Casting,
        None,
    );
}

#[test]
fn orc_olive_skin_and_regalia_remain_readable_through_armed_motion() {
    use model::{CreatureModel, ItemModel};
    concept_art_motion(CreatureModel::Orc, Some(ItemModel::LongSword), "orc");
}

#[test]
fn disclosed_body_variants_in_actual_board_motion() {
    use model::{CreatureModel, ItemModel};
    use tor_protocol::AppearanceGender::{Female, Male};
    for (species, label) in [
        (CreatureModel::Hobgoblin, "hobgoblin"),
        (CreatureModel::Vampire, "vampire"),
    ] {
        for (name, gender) in [("male", Male), ("female", Female)] {
            concept_art_motion_review_equipment(
                species,
                &format!("{label}-{name}"),
                ActivityPosture::Melee,
                None,
                true,
                480,
                |actor, _| {
                    actor.gender = Some(gender);
                    actor.wearing.weapons[0] = Some(ItemModel::LongSword);
                },
            );
        }
        let mut stage_male = stage();
        foe(&mut stage_male);
        stage_male.actors[1].model = species;
        stage_male.actors[1].gender = Some(Male);
        let mut stage_female = stage_male.clone();
        stage_female.actors[1].gender = Some(Female);
        let mut a = Board::default();
        a.update(None, &stage_male, 0);
        let mut b = Board::default();
        b.update(None, &stage_female, 0);
        assert!(
            changes(
                &frame(&mut a, &stage_male, 0),
                &frame(&mut b, &stage_female, 0)
            ) >= 20,
            "{species:?}: explicitly disclosed body must change the board"
        );
    }
    for (name, posture, ability) in [
        (
            "vampire-female-drain",
            ActivityPosture::Melee,
            Some(("rogue.drain_vitality", "Drain Vitality")),
        ),
        ("vampire-female-cast", ActivityPosture::Casting, None),
    ] {
        concept_art_motion_review_equipment(
            CreatureModel::Vampire,
            name,
            posture,
            ability,
            true,
            480,
            |actor, _| actor.gender = Some(Female),
        );
    }
}

#[test]
fn witnessed_alternate_body_and_retained_corpse_share_disclosed_gender() {
    for (species, label) in [
        (model::CreatureModel::Hobgoblin, "hobgoblin"),
        (model::CreatureModel::Vampire, "vampire"),
    ] {
        variant_retained_corpse(species, label, false);
    }
    for (species, label) in [
        (model::CreatureModel::Ghost, "ghost"),
        (model::CreatureModel::SolidGhost, "solid-ghost"),
    ] {
        variant_retained_corpse(species, label, true);
    }
}

fn variant_retained_corpse(species: model::CreatureModel, label: &str, male_variant: bool) {
    use tor_protocol::{
        AppearanceGender::{Female, Male, Neither},
        AppearanceSeed, ItemClass, ItemTarget,
    };
    let mut old = stage();
    let target = foe(&mut old);
    let who = old.actors.last_mut().unwrap();
    who.model = species;
    who.gender = Some(Female);
    let seed = AppearanceSeed::from_digest([71; 32]);
    who.appearance_seed = Some(seed);
    let at = who.position;
    let item = |gender| model::GroundItem {
        id: ItemTarget::from_digest([71; 32]),
        position: at,
        name: "corpse".into(),
        description: String::new(),
        model: model::ItemModel::Corpse,
        surface: Default::default(),
        corpse_model: species,
        corpse_seed: Some(seed),
        corpse_gender: gender,
        class: ItemClass::Corpse,
        quantity: 1,
        reachable: true,
    };
    let mut departed = stage();
    departed.items = vec![item(Some(Female))];
    departed.events.push(Happening::Died(target));
    let mut b = Board::default();
    b.update(None, &old, 0);
    b.update(Some(&old), &departed, 1000);
    assert!(b
        .playback
        .corpse_replacement_slot(departed.items[0].id)
        .is_some());
    let review = std::env::var_os("TOR_SPRITE_CONCEPT_CAPTURE").map(std::path::PathBuf::from);
    for age in (0..=800).step_by(40) {
        let pixels = frame(&mut b, &departed, 1000 + age);
        if let Some(dir) = &review {
            std::fs::create_dir_all(dir).unwrap();
            if [0, 80, 160, 240, 320, 480, 800].contains(&age) {
                let mut image = Canvas::new(320, 144);
                image.pixels = pixels;
                image
                    .save(&dir.join(format!("{label}-female-fall-{age:03}.png")))
                    .unwrap();
            }
        }
    }
    assert!(b
        .playback
        .corpse_replacement_slot(departed.items[0].id)
        .is_none());
    let draw_corpse = |gender| {
        let mut v = stage();
        v.items = vec![item(gender)];
        let mut b = Board::default();
        b.update(None, &v, 0);
        frame(&mut b, &v, 0)
    };
    let female = draw_corpse(Some(Female));
    let male = draw_corpse(Some(Male));
    assert!(changes(&female, &male) >= 12);
    let neutral = draw_corpse(None);
    assert_eq!(draw_corpse(Some(Neither)), neutral);
    if male_variant {
        assert!(changes(&male, &neutral) >= 12);
        assert!(changes(&female, &neutral) >= 12);
    } else {
        assert_eq!(neutral, male);
    }
}

#[test]
fn disclosed_vampire_bow_poses_preserve_the_grip_in_both_directions() {
    use model::{CreatureModel, ItemModel};
    use tor_protocol::AppearanceGender::{Female, Male};
    for (label, gender) in [("male", Male), ("female", Female)] {
        for (facing, side) in [("left", 1), ("right", -1)] {
            concept_art_motion_review_equipment_facing(
                CreatureModel::Vampire,
                &format!("vampire-{label}-bow-{facing}"),
                ActivityPosture::Ranged,
                None,
                true,
                (480, side),
                |actor, _| {
                    actor.gender = Some(gender);
                    actor.wearing.weapons[0] = Some(ItemModel::Shortbow);
                },
            );
        }
    }
}

#[test]
fn disclosed_ghosts_retain_readable_glide_and_reach_in_both_optics() {
    use model::CreatureModel;
    use tor_protocol::AppearanceGender::{Female, Male, Neither};
    let species = [
        (CreatureModel::Ghost, "ghost"),
        (CreatureModel::SolidGhost, "solid-ghost"),
    ];
    for (kind, label) in species {
        for (name, gender) in [("male", Male), ("female", Female)] {
            concept_art_motion_review_equipment(
                kind,
                &format!("{label}-{name}"),
                ActivityPosture::Melee,
                None,
                true,
                480,
                |actor, _| actor.gender = Some(gender),
            );
            // Optional local art review on equally disclosed but unlit
            // terrain. Do not infer visibility from illumination.
            if std::env::var_os("TOR_SPRITE_CONCEPT_CAPTURE").is_some() {
                let mut unlit = stage();
                for cell in &mut unlit.visible {
                    if cell.position != unlit.feet {
                        cell.lit = false;
                    }
                }
                concept_art_motion_review_staged(
                    kind,
                    &format!("{label}-{name}-unlit"),
                    ActivityPosture::Melee,
                    None,
                    true,
                    (480, 1, unlit),
                    |actor, _| actor.gender = Some(gender),
                );
            }
        }
    }
    let draw = |kind, gender| {
        let mut v = stage();
        foe(&mut v);
        v.actors[1].model = kind;
        v.actors[1].gender = gender;
        let mut b = Board::default();
        b.update(None, &v, 0);
        frame(&mut b, &v, 0)
    };
    for (kind, _) in species {
        let male = draw(kind, Some(Male));
        let female = draw(kind, Some(Female));
        let neutral = draw(kind, None);
        assert_eq!(draw(kind, Some(Neither)), neutral);
        assert!(changes(&male, &female) >= 20, "{kind:?}: disclosed bodies");
        assert!(changes(&male, &neutral) >= 20);
        assert!(changes(&female, &neutral) >= 20);
    }
    for gender in [Male, Female] {
        let spectral = draw(CreatureModel::Ghost, Some(gender));
        let solid = draw(CreatureModel::SolidGhost, Some(gender));
        assert!(changes(&spectral, &solid) >= 20);
    }
}

#[test]
fn magic_eye_art_remains_readable_in_hover_and_flash() {
    use model::CreatureModel;
    for (label, posture) in [
        ("magic-eye", ActivityPosture::Melee),
        ("magic-eye-cast", ActivityPosture::Casting),
    ] {
        concept_art_motion_review_equipment(
            CreatureModel::MagicEye,
            label,
            posture,
            None,
            true,
            480,
            |_, _| {},
        );
    }
}

#[test]
fn bile_demon_ornaments_remain_readable_in_stride_and_strike() {
    use model::CreatureModel;
    concept_art_motion_review_equipment(
        CreatureModel::BileDemon,
        "bile-demon",
        ActivityPosture::Melee,
        None,
        true,
        480,
        |_, _| {},
    );
}

#[test]
fn drider_native_art_remains_readable_in_stride_and_strike() {
    use model::CreatureModel;
    concept_art_motion_review_equipment(
        CreatureModel::Drider,
        "drider",
        ActivityPosture::Melee,
        None,
        true,
        480,
        |_, _| {},
    );
}

#[test]
fn drider_grip_composition_uses_the_authored_upper_hands() {
    use model::{CreatureModel, ItemModel, Wearing};
    use tor_protocol::livery::Livery;
    for (label, posture, side, wearing) in [
        (
            "drider-grip-spear",
            ActivityPosture::Melee,
            1,
            Wearing {
                weapons: [Some(ItemModel::Spear), None],
                ..Default::default()
            },
        ),
        (
            "drider-grip-dual",
            ActivityPosture::Melee,
            1,
            Wearing {
                weapons: [Some(ItemModel::Mace), Some(ItemModel::Dagger)],
                ..Default::default()
            },
        ),
        (
            "drider-grip-shield",
            ActivityPosture::Melee,
            1,
            Wearing {
                weapons: [Some(ItemModel::LongSword), None],
                shield: Some(ItemModel::Shield),
                shield_livery: Some(Livery::ROYAL),
                ..Default::default()
            },
        ),
        (
            "drider-grip-bow-left",
            ActivityPosture::Ranged,
            1,
            Wearing {
                weapons: [Some(ItemModel::Shortbow), None],
                ..Default::default()
            },
        ),
        (
            "drider-grip-bow-right",
            ActivityPosture::Ranged,
            -1,
            Wearing {
                weapons: [Some(ItemModel::Shortbow), None],
                ..Default::default()
            },
        ),
    ] {
        concept_art_motion_review_equipment_facing(
            CreatureModel::Drider,
            label,
            posture,
            None,
            true,
            (480, side),
            |who, _| who.wearing = wearing,
        );
    }
    // A disclosed weapon must change the actual board, not just a socket table.
    let mut bare = stage();
    foe(&mut bare);
    bare.actors[1].model = CreatureModel::Drider;
    let mut armed = bare.clone();
    armed.actors[1].wearing.weapons[0] = Some(ItemModel::Spear);
    let mut a = Board::default();
    let mut b = Board::default();
    a.update(None, &bare, 0);
    b.update(None, &armed, 0);
    assert!(changes(&frame(&mut a, &bare, 0), &frame(&mut b, &armed, 0)) >= 20);
}

#[test]
fn magic_colossus_native_art_remains_readable_in_stride_and_strike() {
    use model::CreatureModel;
    concept_art_motion_review_equipment(
        CreatureModel::MagicColossus,
        "magic-colossus",
        ActivityPosture::Melee,
        None,
        true,
        480,
        |_, _| {},
    );
}

#[test]
fn native_art_followup_remains_readable_in_rooted_and_walking_strikes() {
    use model::CreatureModel;
    for (model, label, walking) in [
        (CreatureModel::Tentacle, "tentacle-native", false),
        (CreatureModel::Guardian, "guardian-native", true),
        (CreatureModel::Salamander, "salamander-native", true),
    ] {
        concept_art_motion_review_equipment(
            model,
            label,
            ActivityPosture::Melee,
            None,
            walking,
            480,
            |_, _| {},
        );
    }
}

#[test]
fn native_hound_arthropods_and_imp_remain_readable_in_motion() {
    use model::CreatureModel;
    for (model, label) in [
        (CreatureModel::Hellhound, "hellhound-native"),
        (CreatureModel::Beetle, "beetle-native"),
        (CreatureModel::Spider, "spider-native"),
        (CreatureModel::Imp, "imp-native"),
        (CreatureModel::Goblin, "goblin-native"),
    ] {
        concept_art_motion_review_equipment(
            model,
            label,
            ActivityPosture::Melee,
            None,
            true,
            480,
            |_, _| {},
        );
    }
}

/// Compare creature silhouettes at the two ordinary gameplay cell sizes.
/// The local capture is optional; motion must remain visible at both sizes
/// on equally disclosed lit and unlit terrain, independently of the enlarged
/// review boards.
#[test]
fn native_art_has_readable_motion_at_gameplay_sizes() {
    use model::CreatureModel;
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    use tor_protocol::AppearanceGender::{Female, Male};
    for (creature, gender, appearance) in [
        (CreatureModel::Guardian, None, "Guardian"),
        (CreatureModel::MagicColossus, None, "MagicColossus"),
        (CreatureModel::Hellhound, None, "Hellhound"),
        (CreatureModel::Beetle, None, "Beetle"),
        (CreatureModel::Spider, None, "Spider"),
        (CreatureModel::Imp, None, "Imp"),
        (CreatureModel::Goblin, None, "Goblin"),
        (CreatureModel::DarkAngel, None, "DarkAngel-neutral"),
        (CreatureModel::DarkAngel, Some(Male), "DarkAngel-male"),
        (CreatureModel::DarkAngel, Some(Female), "DarkAngel-female"),
        (CreatureModel::Fairy, None, "Fairy-neutral"),
        (CreatureModel::Fairy, Some(Male), "Fairy-male"),
        (CreatureModel::Fairy, Some(Female), "Fairy-female"),
        (CreatureModel::HornedReaper, None, "Reaper-neutral"),
        (CreatureModel::HornedReaper, Some(Male), "Reaper-male"),
        (CreatureModel::HornedReaper, Some(Female), "Reaper-female"),
        (CreatureModel::Giant, None, "Giant-neutral"),
        (CreatureModel::Giant, Some(Male), "Giant-male"),
        (CreatureModel::Giant, Some(Female), "Giant-female"),
        (CreatureModel::DarkElf, None, "DarkElf-neutral"),
        (CreatureModel::DarkElf, Some(Male), "DarkElf-male"),
        (CreatureModel::DarkElf, Some(Female), "DarkElf-female"),
        (CreatureModel::Skeleton, None, "Skeleton"),
        (CreatureModel::Firefly, None, "Firefly"),
        (CreatureModel::Fly, None, "Fly"),
        (CreatureModel::DragonWhelp, None, "DragonWhelp"),
        (CreatureModel::Orc, None, "Orc-neutral"),
        (CreatureModel::Orc, Some(Male), "Orc-male"),
        (CreatureModel::Orc, Some(Female), "Orc-female"),
        (CreatureModel::Troll, None, "Troll-neutral"),
        (CreatureModel::Troll, Some(Male), "Troll-male"),
        (CreatureModel::Troll, Some(Female), "Troll-female"),
    ] {
        for (lit, lighting) in [(true, "lit"), (false, "unlit")] {
            let mut before = stage();
            for cell in &mut before.visible {
                if cell.position != before.feet {
                    cell.lit = lit;
                }
            }
            let actor = foe(&mut before);
            before.actors[1].model = creature;
            before.actors[1].gender = gender;
            let mut armed = before.clone();
            let mut strike = activity(
                &armed,
                SpanKind::WindUp {
                    posture: ActivityPosture::Melee,
                },
            );
            strike.actor = actor;
            strike.strikes.push(StrikeMark {
                tick: 50,
                ordinal: Some(0),
            });
            armed.activity.spans.push((1, strike));
            for size in [48, 64] {
                let mut board = Board::default();
                board.update(None, &before, 0);
                let draw = |b: &mut Board, view: &View, at, label: &str| {
                    let width = 7 * size;
                    let mut canvas = Canvas::new(width, 2 * size);
                    b.draw(
                        view,
                        &mut canvas,
                        Lens {
                            x: width / 2,
                            y: size,
                            size,
                        },
                        at,
                        None,
                        false,
                    );
                    if let Some(dir) = &output {
                        canvas
                            .save(&dir.join(format!("{appearance}-{size}-{lighting}-{label}.png")))
                            .unwrap();
                    }
                    canvas.pixels
                };
                draw(&mut board, &before, 0, "idle");
                board.update(Some(&before), &armed, 1000);
                let wind = draw(&mut board, &armed, 1040, "wind");
                let contact = draw(&mut board, &armed, 1150, "contact");
                let recovery = draw(&mut board, &armed, 1260, "recovery");
                assert!(
                    changes(&wind, &contact) > 40,
                    "{appearance} / {size} / {lighting}: contact"
                );
                assert!(
                    changes(&contact, &recovery) > 40,
                    "{appearance} / {size} / {lighting}: recovery"
                );
            }
        }
    }
}

#[test]
fn darkangel_disclosed_body_forms_preserve_armed_motion_and_corpse() {
    armed_disclosed_forms_review(model::CreatureModel::DarkAngel, "darkangel");
}

#[test]
fn fairy_disclosed_forms_preserve_flight_casting_and_corpse_art() {
    use model::CreatureModel;
    use tor_protocol::AppearanceGender::{Female, Male};
    for (label, gender) in [
        ("neutral", None),
        ("male", Some(Male)),
        ("female", Some(Female)),
    ] {
        for (name, posture) in [
            ("melee", ActivityPosture::Melee),
            ("casting", ActivityPosture::Casting),
        ] {
            concept_art_motion_review_equipment(
                CreatureModel::Fairy,
                &format!("fairy-{label}-{name}"),
                posture,
                None,
                true,
                480,
                |actor, _| actor.gender = gender,
            );
        }
    }
    variant_retained_corpse(CreatureModel::Fairy, "fairy", true);
}

#[test]
fn horned_reaper_disclosed_forms_preserve_armed_motion_and_corpse_art() {
    armed_disclosed_forms_review(model::CreatureModel::HornedReaper, "reaper");
}

#[test]
fn giant_disclosed_forms_preserve_armed_motion_and_corpse_art() {
    armed_disclosed_forms_review(model::CreatureModel::Giant, "giant");
}

#[test]
fn darkelf_disclosed_forms_preserve_armed_motion_and_corpse_art() {
    armed_disclosed_forms_review(model::CreatureModel::DarkElf, "darkelf");
}

#[test]
fn skeleton_native_bone_is_readable_through_armed_motion() {
    use model::{CreatureModel, ItemModel};
    for (name, posture, held) in [
        (
            "skeleton-sword",
            ActivityPosture::Melee,
            ItemModel::LongSword,
        ),
        ("skeleton-bow", ActivityPosture::Ranged, ItemModel::Shortbow),
    ] {
        concept_art_motion_review_equipment(
            CreatureModel::Skeleton,
            name,
            posture,
            None,
            true,
            480,
            |actor, _| actor.wearing.weapons[0] = Some(held),
        );
    }
}

#[test]
fn native_airborne_insects_remain_readable_in_motion() {
    use model::CreatureModel;
    for (model, name) in [
        (CreatureModel::Firefly, "firefly-native"),
        (CreatureModel::Fly, "fly-native"),
    ] {
        concept_art_motion_review_equipment(
            model,
            name,
            ActivityPosture::Melee,
            None,
            true,
            480,
            |actor, _| actor.airborne = true,
        );
    }
}

#[test]
fn native_airborne_insects_land_then_fade_or_reveal_disclosed_corpse() {
    use model::{CreatureModel, ItemModel};
    use tor_protocol::{AppearanceSeed, ItemClass, ItemTarget};
    for (model, name) in [
        (CreatureModel::Firefly, "firefly-native"),
        (CreatureModel::Fly, "fly-native"),
    ] {
        for retained in [false, true] {
            let mut old = stage();
            let id = foe(&mut old);
            let a = &mut old.actors[1];
            a.model = model;
            a.airborne = true;
            let seed = AppearanceSeed::from_digest([7; 32]);
            a.appearance_seed = Some(seed);
            let at = a.position;
            let gender = a.gender;
            let mut v = stage();
            let item = ItemTarget::from_digest([42; 32]);
            if retained {
                v.items.push(model::GroundItem {
                    id: item,
                    position: at,
                    name: "corpse".into(),
                    description: String::new(),
                    model: ItemModel::Corpse,
                    surface: Default::default(),
                    corpse_model: model,
                    corpse_seed: Some(seed),
                    corpse_gender: gender,
                    class: ItemClass::Corpse,
                    quantity: 1,
                    reachable: true,
                });
            }
            v.events.push(Happening::Died(id));
            let mut b = Board::default();
            b.update(None, &old, 0);
            let idle = frame(&mut b, &old, 0);
            b.update(Some(&old), &v, 1000);
            assert_eq!(
                b.playback.corpse_replacement_slot(item),
                retained.then_some(0)
            );
            let mut changed = false;
            for age in (0..=800).step_by(20) {
                let pixels = frame(&mut b, &v, 1000 + age);
                changed |= changes(&idle, &pixels) > 90;
                if [0, 80, 160, 200, 240, 280, 320, 480].contains(&age) {
                    if let Some(dir) = std::env::var_os("TOR_SPRITE_CONCEPT_CAPTURE") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::create_dir_all(&dir).unwrap();
                        let mut image = Canvas::new(320, 144);
                        image.pixels = pixels;
                        let kind = if retained { "retained" } else { "fade" };
                        image
                            .save(&dir.join(format!("{name}-{kind}-{age:03}.png")))
                            .unwrap();
                    }
                }
            }
            assert!(changed);
            assert_eq!(v.items.len(), usize::from(retained));
            assert!(!b.animated(1800));
            assert!(b.playback.corpse_replacement_slot(item).is_none());
            assert_eq!(
                cast::falling(&old.actors[1], cast::FALL_SETTLED),
                cast::corpse(model, Some(seed), gender)
            );
        }
    }
}

#[test]
fn disclosed_held_focus_materials_remain_readable_through_casting() {
    use model::{CreatureModel, ItemModel, ItemSurface};
    for (kind, surface, name) in [
        (
            ItemModel::Wand,
            ItemSurface::Wand(1),
            "held-focus-bronze-wand",
        ),
        (
            ItemModel::Wand,
            ItemSurface::Wand(10),
            "held-focus-silver-wand",
        ),
        (
            ItemModel::Staff,
            ItemSurface::Staff(1),
            "held-focus-birch-staff",
        ),
        (
            ItemModel::Staff,
            ItemSurface::Staff(6),
            "held-focus-mahogany-staff",
        ),
    ] {
        concept_art_motion_review_equipment(
            CreatureModel::Mage,
            name,
            ActivityPosture::Casting,
            None,
            true,
            480,
            |actor, _| {
                actor.wearing.weapons[0] = Some(kind);
                actor.wearing.weapon_surfaces[0] = surface;
            },
        );
    }
}
#[test]
fn held_focus_materials_remain_distinct_on_disclosed_small_boards() {
    use model::{CreatureModel, ItemModel, ItemSurface};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (kind, variants) in [
        (
            ItemModel::Wand,
            [
                ("bronze", ItemSurface::Wand(1)),
                ("silver", ItemSurface::Wand(10)),
            ],
        ),
        (
            ItemModel::Staff,
            [
                ("birch", ItemSurface::Staff(1)),
                ("mahogany", ItemSurface::Staff(6)),
            ],
        ),
    ] {
        for (lit, lighting) in [(true, "lit"), (false, "unlit")] {
            for size in [48, 64] {
                let frames = variants.map(|(name, surface)| {
                    let mut before = stage();
                    for cell in &mut before.visible {
                        if cell.position != before.feet {
                            cell.lit = lit;
                        }
                    }
                    let actor = foe(&mut before);
                    before.actors[1].model = CreatureModel::Mage;
                    before.actors[1].wearing.weapons[0] = Some(kind);
                    before.actors[1].wearing.weapon_surfaces[0] = surface;
                    let mut armed = before.clone();
                    let mut strike = activity(
                        &armed,
                        SpanKind::WindUp {
                            posture: ActivityPosture::Casting,
                        },
                    );
                    strike.actor = actor;
                    strike.strikes.push(StrikeMark {
                        tick: 50,
                        ordinal: Some(0),
                    });
                    armed.activity.spans.push((1, strike));
                    let mut board = Board::default();
                    board.update(None, &before, 0);
                    let draw = |board: &mut Board, view: &View, at, label: &str| {
                        let width = 7 * size;
                        let mut canvas = Canvas::new(width, 2 * size);
                        board.draw(
                            view,
                            &mut canvas,
                            Lens {
                                x: width / 2,
                                y: size,
                                size,
                            },
                            at,
                            None,
                            false,
                        );
                        if let Some(dir) = &output {
                            canvas
                                .save(&dir.join(format!(
                                    "held-focus-{name}-{size}-{lighting}-{label}.png"
                                )))
                                .unwrap();
                        }
                        canvas.pixels
                    };
                    let idle = draw(&mut board, &before, 0, "idle");
                    board.update(Some(&before), &armed, 1000);
                    let wind = draw(&mut board, &armed, 1040, "wind");
                    let contact = draw(&mut board, &armed, 1150, "contact");
                    let recovery = draw(&mut board, &armed, 1260, "recovery");
                    assert!(changes(&wind, &contact) > 40);
                    assert!(changes(&contact, &recovery) > 40);
                    [idle, wind, contact, recovery]
                });
                // A casting flash may completely cover the focus at contact.
                // The resting and wind-up material must still be readable.
                for phase in 0..2 {
                    assert!(
                        changes(&frames[0][phase], &frames[1][phase]) > 0,
                        "{kind:?} {size} {lighting} phase {phase}"
                    );
                }
            }
        }
    }
}

#[test]
fn dragon_whelp_native_horns_remain_clear_in_stride_bite_and_breath() {
    use model::CreatureModel;
    concept_art_motion(CreatureModel::DragonWhelp, None, "dragon-whelp");
    concept_art_motion_review(
        CreatureModel::DragonWhelp,
        None,
        "dragon-whelp-breath",
        ActivityPosture::Ranged,
        Some(("rogue.breath_weapon", "Breath Weapon")),
        true,
    );
}

fn armed_disclosed_forms_review(species: model::CreatureModel, species_label: &str) {
    use model::ItemModel;
    use tor_protocol::AppearanceGender::{Female, Male};
    for (label, gender) in [
        ("neutral", None),
        ("male", Some(Male)),
        ("female", Some(Female)),
    ] {
        for (name, posture, held) in [
            ("sword", ActivityPosture::Melee, ItemModel::LongSword),
            ("bow", ActivityPosture::Ranged, ItemModel::Shortbow),
        ] {
            concept_art_motion_review_equipment(
                species,
                &format!("{species_label}-{label}-{name}"),
                posture,
                None,
                true,
                480,
                |actor, _| {
                    actor.gender = gender;
                    actor.wearing.weapons[0] = Some(held);
                },
            );
        }
    }
    variant_retained_corpse(species, species_label, true);
}

#[test]
fn orc_disclosed_forms_preserve_armed_motion_and_corpse_art() {
    armed_disclosed_forms_review(model::CreatureModel::Orc, "orc");
}

#[test]
fn troll_disclosed_forms_preserve_armed_motion_and_corpse_art() {
    armed_disclosed_forms_review(model::CreatureModel::Troll, "troll");
}
#[test]
fn disclosed_headwear_replaces_native_head_layers_during_motion() {
    use model::{CreatureModel, ItemModel, WearableLook};
    for (model, label) in [
        (CreatureModel::Sentinel, "sentinel"),
        (CreatureModel::RedSentinel, "red-sentinel"),
        (CreatureModel::BlueSentinel, "blue-sentinel"),
        (CreatureModel::Scout, "scout"),
    ] {
        for (look, style) in [
            (None, "ordinary"),
            (Some(WearableLook::IronSkullCap), "skullcap"),
            (Some(WearableLook::VisoredHelmet), "visor"),
        ] {
            concept_art_motion_review_equipment(
                model,
                &format!("headwear-{label}-{style}"),
                ActivityPosture::Melee,
                None,
                true,
                480,
                |actor, _| {
                    actor.wearing.head = Some(ItemModel::RingMail);
                    actor.wearing.head_look = look;
                    actor.wearing.weapons[0] = Some(ItemModel::LongSword);
                },
            );
        }
    }
}

#[test]
fn headwear_keeps_actual_delver_direction_and_stride() {
    use model::{CreatureModel, ItemModel, WearableLook};
    let output = std::env::var_os("TOR_SPRITE_CONCEPT_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for direction in [
        Direction::East,
        Direction::SouthEast,
        Direction::South,
        Direction::NorthEast,
        Direction::North,
    ] {
        let frames = [WearableLook::IronSkullCap, WearableLook::VisoredHelmet].map(|style| {
            let mut before = stage();
            before.visible = (-2..3)
                .flat_map(|y| (-2..3).map(move |x| cell(x, y)))
                .collect();
            before.actors[0].model = CreatureModel::Human;
            before.actors[0].wearing.head = Some(ItemModel::RingMail);
            before.actors[0].wearing.head_look = Some(style);
            let mut next = before.clone();
            next.activity
                .spans
                .push((0, activity(&next, SpanKind::OwnStep { direction })));
            let mut board = Board::default();
            board.update(None, &before, 0);
            board.update(Some(&before), &next, 1000);
            let draw = |board: &mut Board, at, label: &str| {
                let pixels = wide_frame(board, &next, at, 480);
                if let Some(dir) = &output {
                    let mut c = Canvas::new(480, 144);
                    c.pixels.copy_from_slice(&pixels);
                    c.save(&dir.join(format!(
                        "headwear-delver-{direction:?}-{style:?}-{label}.png"
                    )))
                    .unwrap();
                }
                pixels
            };
            let start = draw(&mut board, 1020, "start");
            let stride = draw(&mut board, 1130, "stride");
            let rest = draw(&mut board, 1500, "rest");
            assert!(changes(&start, &stride) > 90);
            [start, stride, rest]
        });
        assert!(changes(&frames[0][1], &frames[1][1]) >= 12);
        assert!(changes(&frames[0][2], &frames[1][2]) >= 12);
    }
}
#[test]
fn uniform_torso_replacement_retains_independent_head_and_held_motion() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::Livery;
    for (model, label) in [
        (CreatureModel::Sentinel, "sentinel"),
        (CreatureModel::RedSentinel, "red-sentinel"),
        (CreatureModel::BlueSentinel, "blue-sentinel"),
    ] {
        for (variant, body, head, shirt) in [
            ("shirt", None, None, true),
            ("shirt-skull", None, Some(WearableLook::IronSkullCap), true),
            ("leather", Some(ItemModel::LeatherArmor), None, false),
            (
                "plate-visor",
                Some(ItemModel::PlateMail),
                Some(WearableLook::VisoredHelmet),
                true,
            ),
        ] {
            for (motion, pose, held) in [
                ("melee", ActivityPosture::Melee, ItemModel::LongSword),
                ("cast", ActivityPosture::Casting, ItemModel::Wand),
            ] {
                concept_art_motion_review_equipment(
                    model,
                    &format!("torso-{label}-{variant}-{motion}"),
                    pose,
                    None,
                    true,
                    480,
                    |actor, _| {
                        actor.wearing.guard_livery = Some(Livery::ROYAL);
                        actor.wearing.body = body;
                        actor.wearing.head = head.map(|_| ItemModel::RingMail);
                        actor.wearing.head_look = head;
                        actor.wearing.shirt_look = shirt.then_some(WearableLook::TShirt);
                        actor.wearing.finishes.shirt = shirt.then_some(Livery::CRIMSON);
                        actor.wearing.weapons[0] = Some(held);
                    },
                );
            }
        }
    }
}
#[test]
fn uniform_torso_replacement_is_readable_at_normal_sizes_in_native_liveries() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::Livery;
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (model, name) in [
        (CreatureModel::Sentinel, "sentinel"),
        (CreatureModel::RedSentinel, "red"),
        (CreatureModel::BlueSentinel, "blue"),
    ] {
        for (lit, lighting) in [(true, "lit"), (false, "unlit")] {
            let mut before = stage();
            for cell in &mut before.visible {
                if cell.position != before.feet {
                    cell.lit = lit;
                }
            }
            let actor = foe(&mut before);
            before.actors[1].model = model;
            before.actors[1].wearing.shirt_look = Some(WearableLook::TShirt);
            before.actors[1].wearing.finishes.shirt = Some(Livery::VERDANT);
            before.actors[1].wearing.weapons[0] = Some(ItemModel::LongSword);
            // No guard livery override: the native decorative head retains
            // each model's own colors, distinct from the real green shirt.
            assert!(before.actors[1].wearing.guard_livery.is_none());
            let mut armed = before.clone();
            let mut strike = activity(
                &armed,
                SpanKind::WindUp {
                    posture: ActivityPosture::Melee,
                },
            );
            strike.actor = actor;
            strike.strikes.push(StrikeMark {
                tick: 50,
                ordinal: Some(0),
            });
            armed.activity.spans.push((1, strike));
            for size in [48, 64] {
                let mut board = Board::default();
                board.update(None, &before, 0);
                let draw =
                    |b: &mut Board, view: &View, at, label: &str| {
                        let width = 7 * size;
                        let mut canvas = Canvas::new(width, 2 * size);
                        b.draw(
                            view,
                            &mut canvas,
                            Lens {
                                x: width / 2,
                                y: size,
                                size,
                            },
                            at,
                            None,
                            false,
                        );
                        if let Some(dir) = &output {
                            canvas
                                .save(&dir.join(format!(
                                    "torso-native-{name}-{size}-{lighting}-{label}.png"
                                )))
                                .unwrap();
                        }
                        canvas.pixels
                    };
                draw(&mut board, &before, 0, "idle");
                board.update(Some(&before), &armed, 1000);
                let wind = draw(&mut board, &armed, 1040, "wind");
                let contact = draw(&mut board, &armed, 1150, "contact");
                let recovery = draw(&mut board, &armed, 1260, "recovery");
                assert!(changes(&wind, &contact) > 40);
                assert!(changes(&contact, &recovery) > 40);
            }
        }
    }
}
#[test]
fn disclosed_fedora_survives_actual_stride_mirrored_reach_and_removal_at_play_scale() {
    use model::WearableLook;
    review_delver_hat_motion(
        "fedora",
        &[(Direction::East, (1, 0)), (Direction::NorthWest, (-1, -1))],
        &[Some(WearableLook::Fedora), Some(WearableLook::LeatherHat)],
    );
}

#[test]
fn disclosed_conical_hat_survives_directional_stride_and_reach() {
    use model::WearableLook;
    review_delver_hat_motion(
        "conical",
        &[
            (Direction::East, (1, 0)),
            (Direction::SouthEast, (1, 1)),
            (Direction::South, (0, 1)),
            (Direction::NorthEast, (1, -1)),
            (Direction::North, (0, -1)),
            (Direction::NorthWest, (-1, -1)),
        ],
        &[Some(WearableLook::ConicalHat)],
    );
}

fn review_delver_hat_motion(
    name: &str,
    directions: &[(Direction, (i32, i32))],
    styles: &[Option<model::WearableLook>],
) {
    use model::{CreatureModel, ItemModel, WorkCue};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for &(direction, (x, y)) in directions {
        for &style in styles {
            let mut old = stage();
            old.visible = (-2..3)
                .flat_map(|y| (-2..3).map(move |x| cell(x, y)))
                .collect();
            old.actors[0].model = CreatureModel::Human;
            old.actors[0].wearing.head = Some(ItemModel::LeatherArmor);
            old.actors[0].wearing.head_look = style;
            let mut next = old.clone();
            next.activity
                .spans
                .push((0, activity(&next, SpanKind::OwnStep { direction })));
            let mut board = Board::default();
            board.update(None, &old, 0);
            let draw = |board: &mut Board, v: &View, at, label: &str| {
                let mut canvas = Canvas::new(336, 144);
                board.draw(
                    v,
                    &mut canvas,
                    Lens {
                        x: 168,
                        y: 72,
                        size: 48,
                    },
                    at,
                    None,
                    false,
                );
                if let Some(dir) = &output {
                    let style = style
                        .map_or_else(|| "GenericHelm".to_owned(), |s| format!("{s:?}"));
                    canvas
                        .save(&dir.join(format!("{name}-{style}-{direction:?}-{label}.png")))
                        .unwrap();
                }
                canvas.pixels
            };
            draw(&mut board, &old, 0, "idle");
            board.update(Some(&old), &next, 1000);
            let walk = draw(&mut board, &next, 1040, "walk");
            let stride = draw(&mut board, &next, 1130, "stride");
            draw(&mut board, &next, 1500, "rest");
            assert!(changes(&walk, &stride) > 40);
            let mut before = next.clone();
            before.activity.spans.clear();
            let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
                .items
                .remove(0);
            potion.model = ItemModel::Potion;
            potion.position = cell(x, y).position;
            let item = potion.id;
            before.items.push(potion);
            before.picture_sequence += 1;
            board.update(Some(&next), &before, 1600);
            draw(&mut board, &before, 1600, "floor");
            let mut after = before.clone();
            after.picture_sequence += 1;
            after.items.clear();
            after.work.push(WorkCue::Took {
                item,
                result: item,
                quantity: 1,
                sequence: after.picture_sequence,
            });
            board.update(Some(&before), &after, 2000);
            let reach = draw(&mut board, &after, 2040, "reach");
            let contact = draw(&mut board, &after, 2120, "contact");
            draw(&mut board, &after, 2500, "recovered");
            assert!(changes(&reach, &contact) > 20);
            let mut removed = after.clone();
            removed.work.clear();
            removed.actors[0].wearing.head = None;
            removed.actors[0].wearing.head_look = None;
            board.update(Some(&after), &removed, 2600);
            draw(&mut board, &removed, 2700, "removed");
        }
    }
}

#[test]
fn disclosed_fedora_fits_native_body_slots_through_motion() {
    use model::WearableLook;
    review_native_hat_motion(&[
        (Some(WearableLook::LeatherHat), "ordinary", None),
        (Some(WearableLook::Fedora), "fedora", None),
    ]);
}

#[test]
fn disclosed_fedora_uses_native_crown_and_band_finishes() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (Some(WearableLook::Fedora), "fedora-crimson", Some(Livery::CRIMSON)),
        (Some(WearableLook::Fedora), "fedora-royal", Some(Livery::ROYAL)),
    ]);
}

#[test]
fn disclosed_conical_hat_fits_native_body_and_uses_its_finish() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (Some(WearableLook::ConicalHat), "conical", None),
        (
            Some(WearableLook::ConicalHat),
            "conical-crimson",
            Some(Livery::CRIMSON),
        ),
    ]);
}

#[test]
fn disclosed_dented_pot_fits_native_head_and_materials_through_motion() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (None, "pot-control", None),
        (
            None,
            "pot-control-crimson",
            Some(Livery::CRIMSON),
        ),
        (
            None,
            "pot-control-royal",
            Some(Livery::ROYAL),
        ),
        (Some(WearableLook::DentedPot), "dented-pot", None),
        (
            Some(WearableLook::DentedPot),
            "dented-pot-crimson",
            Some(Livery::CRIMSON),
        ),
        (
            Some(WearableLook::DentedPot),
            "dented-pot-royal",
            Some(Livery::ROYAL),
        ),
    ]);
}

#[test]
fn disclosed_dented_pot_follows_delver_stride_reach_and_removal() {
    use model::WearableLook;
    review_delver_hat_motion(
        "dented-pot",
        &[
            (Direction::East, (1, 0)),
            (Direction::SouthEast, (1, 1)),
            (Direction::South, (0, 1)),
            (Direction::NorthEast, (1, -1)),
            (Direction::North, (0, -1)),
            (Direction::NorthWest, (-1, -1)),
        ],
        &[None, Some(WearableLook::DentedPot)],
    );
}

#[test]
fn disclosed_hard_hat_fits_native_head_and_keeps_directional_lamp() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (Some(WearableLook::HardHat), "hard-hat", None),
        (
            Some(WearableLook::HardHat),
            "hard-hat-crimson",
            Some(Livery::CRIMSON),
        ),
        (
            Some(WearableLook::HardHat),
            "hard-hat-royal",
            Some(Livery::ROYAL),
        ),
    ]);
}

#[test]
fn disclosed_hard_hat_follows_delver_stride_reach_and_removal() {
    use model::WearableLook;
    review_delver_hat_motion(
        "hard-hat",
        &[
            (Direction::East, (1, 0)),
            (Direction::SouthEast, (1, 1)),
            (Direction::South, (0, 1)),
            (Direction::NorthEast, (1, -1)),
            (Direction::North, (0, -1)),
            (Direction::NorthWest, (-1, -1)),
        ],
        &[Some(WearableLook::HardHat)],
    );
}

#[test]
fn disclosed_etched_helmet_fits_native_head_and_ornament_finishes() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (Some(WearableLook::EtchedHelmet), "etched", None),
        (
            Some(WearableLook::EtchedHelmet),
            "etched-crimson",
            Some(Livery::CRIMSON),
        ),
        (
            Some(WearableLook::EtchedHelmet),
            "etched-royal",
            Some(Livery::ROYAL),
        ),
    ]);
}

#[test]
fn disclosed_etched_helmet_follows_delver_stride_reach_and_removal() {
    use model::WearableLook;
    review_delver_hat_motion(
        "etched",
        &[
            (Direction::East, (1, 0)),
            (Direction::SouthEast, (1, 1)),
            (Direction::South, (0, 1)),
            (Direction::NorthEast, (1, -1)),
            (Direction::North, (0, -1)),
            (Direction::NorthWest, (-1, -1)),
        ],
        &[Some(WearableLook::EtchedHelmet)],
    );
}

#[test]
fn disclosed_crested_helmet_fits_native_head_and_brush_finishes() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (Some(WearableLook::CrestedHelmet), "crested", None),
        (
            Some(WearableLook::CrestedHelmet),
            "crested-crimson",
            Some(Livery::CRIMSON),
        ),
        (
            Some(WearableLook::CrestedHelmet),
            "crested-royal",
            Some(Livery::ROYAL),
        ),
    ]);
}

#[test]
fn disclosed_crested_helmet_follows_delver_stride_reach_and_removal() {
    use model::WearableLook;
    review_delver_hat_motion(
        "crested",
        &[
            (Direction::East, (1, 0)),
            (Direction::SouthEast, (1, 1)),
            (Direction::South, (0, 1)),
            (Direction::NorthEast, (1, -1)),
            (Direction::North, (0, -1)),
            (Direction::NorthWest, (-1, -1)),
        ],
        &[Some(WearableLook::CrestedHelmet)],
    );
}

#[test]
fn disclosed_plumed_helmet_fits_native_heads_and_its_feather_finishes() {
    use model::WearableLook;
    use tor_protocol::livery::Livery;
    review_native_hat_motion(&[
        (Some(WearableLook::PlumedHelmet), "plumed", None),
        (
            Some(WearableLook::PlumedHelmet),
            "plumed-crimson",
            Some(Livery::CRIMSON),
        ),
        (
            Some(WearableLook::PlumedHelmet),
            "plumed-royal",
            Some(Livery::ROYAL),
        ),
    ]);
}

#[test]
fn disclosed_plumed_helmet_follows_delver_stride_reach_and_removal() {
    use model::WearableLook;
    review_delver_hat_motion(
        "plumed",
        &[
            (Direction::East, (1, 0)),
            (Direction::SouthEast, (1, 1)),
            (Direction::South, (0, 1)),
            (Direction::NorthEast, (1, -1)),
            (Direction::North, (0, -1)),
            (Direction::NorthWest, (-1, -1)),
        ],
        &[Some(WearableLook::PlumedHelmet)],
    );
}

fn review_native_hat_motion(
    styles: &[(
        Option<model::WearableLook>,
        &str,
        Option<tor_protocol::livery::Livery>,
    )],
) {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::AppearanceGender::{Female, Male};
    for (model, gender, label) in [
        (CreatureModel::Human, None, "human"),
        (CreatureModel::Humanoid, None, "humanoid"),
        (CreatureModel::Scout, None, "scout"),
        (CreatureModel::Sentinel, None, "sentinel"),
        (CreatureModel::BlueSentinel, None, "shirt-blue-sentinel"),
        (CreatureModel::DarkElf, None, "darkelf-neutral"),
        (CreatureModel::DarkElf, Some(Male), "darkelf-male"),
        (CreatureModel::DarkElf, Some(Female), "darkelf-female"),
    ] {
        for &(style, style_name, finish) in styles {
            concept_art_motion_review_equipment(
                model,
                &format!("native-hat-{label}-{style_name}"),
                ActivityPosture::Melee,
                None,
                true,
                480,
                |actor, _| {
                    actor.gender = gender;
                    actor.wearing.head = Some(ItemModel::LeatherArmor);
                    actor.wearing.head_look = style;
                    actor.wearing.finishes.head = finish;
                    actor.wearing.weapons[0] = Some(ItemModel::LongSword);
                    if model == CreatureModel::BlueSentinel {
                        actor.wearing.shirt_look = Some(WearableLook::TShirt);
                    }
                },
            );
        }
    }
}


#[test]
fn crossed_material_channels_remain_readable_on_native_and_replacement_outfits() {
    use model::{CreatureModel, ItemModel, ItemSurface, WearableLook};
    use tor_protocol::livery::{Livery, Metal, Rgb};
    let finish = Livery {
        primary: Some(Rgb::hex(0x748cb2)),
        metal: Some(Metal::Bronze),
        trim: Some(Rgb::hex(0x96513a)),
        leather: Some(Rgb::hex(0x684ca0)),
        ..Livery::default()
    };
    for (model, shirt, label) in [
        (CreatureModel::Sentinel, false, "native-uniform"),
        (CreatureModel::BlueSentinel, true, "replacement-shirt"),
        (CreatureModel::Human, false, "delver-gear"),
    ] {
        concept_art_motion_review_equipment(
            model,
            &format!("crossed-material-{label}"),
            ActivityPosture::Melee,
            None,
            true,
            480,
            |actor, _| {
                actor.wearing.guard_livery = Some(finish);
                if shirt {
                    actor.wearing.shirt_look = Some(WearableLook::TShirt);
                    actor.wearing.finishes.shirt = Some(finish);
                }
                actor.wearing.shield = Some(ItemModel::Shield);
                actor.wearing.shield_livery = Some(finish);
                actor.wearing.weapons[0] = Some(ItemModel::LongSword);
                actor.wearing.weapon_surfaces[0] = ItemSurface::Gear(finish);
            },
        );
    }
}

#[test]
fn disclosed_robe_headwear_replaces_native_hat_without_discarding_the_robe() {
    use model::{CreatureModel, ItemModel, WearableLook};

    let mut failures = Vec::new();
    for model in [CreatureModel::Mage, CreatureModel::RedMage] {
        let mut actor = stage().actors.remove(0);
        actor.model = model;
        actor.wearing = Default::default();
        for style in [WearableLook::Fedora, WearableLook::IronSkullCap, WearableLook::CrestedHelmet] {
            let mut equipped = actor.clone();
            equipped.wearing.head = Some(ItemModel::LeatherArmor);
            equipped.wearing.head_look = Some(style);
            let review = |a: &model::Actor, phase| {
                [
                    cast::actor(a, phase),
                    cast::walking(a, phase, 1, 0),
                    cast::action(a, cast::Motion::Cast, phase, 1, 0),
                    cast::action(a, cast::Motion::Melee, phase, 1, 0),
                    cast::action(a, cast::Motion::Reach, phase, 1, 0),
                ]
            };
            for phase in 0..8 {
                for (pose, (native, worn)) in review(&actor, phase)
                    .into_iter()
                    .zip(review(&equipped, phase))
                    .enumerate()
                {
                    if native == worn {
                        failures.push(format!("{model:?}/{style:?}/{phase}/{pose}: invisible headwear"));
                    }
                    assert_eq!(&native.0[22 * 32..], &worn.0[22 * 32..], "{model:?}/{style:?}/{phase}/{pose}: lower robe changed");
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
#[test]
fn disclosed_robe_headwear_remains_readable_in_native_board_motion() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::Livery;
    for (model, name) in [
        (CreatureModel::Mage, "mage"),
        (CreatureModel::RedMage, "red-mage"),
    ] {
        for (style, finish, label) in [
            (None, None, "native"),
            (Some(WearableLook::Fedora), None, "fedora"),
            (Some(WearableLook::IronSkullCap), None, "skull-cap"),
            (
                Some(WearableLook::CrestedHelmet),
                Some(Livery::ROYAL),
                "crested-royal",
            ),
            (
                Some(WearableLook::VisoredHelmet),
                Some(Livery::CRIMSON),
                "visor-crimson",
            ),
            (Some(WearableLook::PlumedHelmet), None, "plumed"),
        ] {
            for (posture, motion) in [
                (ActivityPosture::Casting, "cast"),
                (ActivityPosture::Melee, "melee"),
            ] {
                concept_art_motion_review_equipment(
                    model,
                    &format!("robe-headwear-{name}-{label}-{motion}"),
                    posture,
                    None,
                    true,
                    480,
                    |actor, _| {
                        actor.wearing.head = style.map(|_| ItemModel::LeatherArmor);
                        actor.wearing.head_look = style;
                        actor.wearing.finishes.head = finish;
                        actor.wearing.weapons[0] = Some(ItemModel::Staff);
                    },
                );
            }
        }
    }
}
#[test]
fn robed_headwear_removal_restores_native_hat_after_actual_motion() {
    use model::{CreatureModel, ItemModel, WearableLook};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (model, name) in [
        (CreatureModel::Mage, "mage"),
        (CreatureModel::RedMage, "red-mage"),
    ] {
        let mut before = stage();
        before.actors[0].model = model;
        before.actors[0].wearing = Default::default();
        let mut equipped = before.clone();
        equipped.actors[0].wearing.head = Some(ItemModel::LeatherArmor);
        equipped.actors[0].wearing.head_look = Some(WearableLook::Fedora);
        let mut board = Board::default();
        board.update(None, &before, 0);
        let draw = |board: &mut Board, v: &View, at, label: &str| {
            let mut canvas = Canvas::new(336, 144);
            board.draw(
                v,
                &mut canvas,
                Lens {
                    x: 168,
                    y: 72,
                    size: 48,
                },
                at,
                None,
                false,
            );
            if let Some(dir) = &output {
                canvas
                    .save(&dir.join(format!("robe-headwear-{name}-{label}.png")))
                    .unwrap();
            }
            canvas.pixels
        };
        let native = draw(&mut board, &before, 0, "native");
        board.update(Some(&before), &equipped, 1000);
        let worn = draw(&mut board, &equipped, 1000, "equipped");
        assert!(changes(&native, &worn) > 10);
        let mut moved = equipped.clone();
        moved.activity.spans.push((
            0,
            activity(
                &moved,
                SpanKind::OwnStep {
                    direction: Direction::East,
                },
            ),
        ));
        board.update(Some(&equipped), &moved, 1100);
        draw(&mut board, &moved, 1150, "stride");
        draw(&mut board, &moved, 1500, "settled");
        let mut removed = moved.clone();
        removed.activity.spans.clear();
        removed.actors[0].wearing.head = None;
        removed.actors[0].wearing.head_look = None;
        board.update(Some(&moved), &removed, 1600);
        let reverted = draw(&mut board, &removed, 2000, "removed");
        assert_ne!(worn, reverted);
        assert_eq!(
            cast::actor(&removed.actors[0], 0),
            cast::actor(&before.actors[0], 0)
        );
    }
}

#[test]
fn fitted_robe_torso_is_readable_in_native_board_motion() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::{Livery, Metal, Rgb};
    let custom = Livery {
        primary: Some(Rgb::hex(0x819427)),
        metal: Some(Metal::Bronze),
        leather: Some(Rgb::hex(0x69448b)),
        ..Livery::default()
    };
    for (model, name) in [
        (CreatureModel::Mage, "mage"),
        (CreatureModel::RedMage, "red-mage"),
    ] {
        for (body, shirt, finish, helmet, label) in [
            (None, false, None, false, "native"),
            (Some(ItemModel::LeatherArmor), false, None, false, "leather"),
            (Some(ItemModel::RingMail), false, None, false, "mail"),
            (Some(ItemModel::PlateMail), false, None, false, "plate"),
            (None, true, None, false, "shirt"),
            (None, true, Some(custom), true, "dyed-shirt-helmet"),
            (
                Some(ItemModel::PlateMail),
                true,
                Some(custom),
                true,
                "bronze-plate-helmet",
            ),
        ] {
            for (posture, motion) in [
                (ActivityPosture::Casting, "cast"),
                (ActivityPosture::Melee, "melee"),
            ] {
                concept_art_motion_review_equipment(
                    model,
                    &format!("robe-torso-{name}-{label}-{motion}"),
                    posture,
                    None,
                    true,
                    480,
                    |actor, _| {
                        actor.wearing.body = body;
                        actor.wearing.shirt_look = shirt.then_some(WearableLook::TShirt);
                        actor.wearing.finishes.body = finish;
                        actor.wearing.finishes.shirt = finish;
                        actor.wearing.head = helmet.then_some(ItemModel::RingMail);
                        actor.wearing.head_look = helmet.then_some(WearableLook::IronSkullCap);
                        actor.wearing.weapons[0] = Some(ItemModel::Staff);
                    },
                );
            }
        }
    }
}

#[test]
fn robe_torso_removal_reveals_the_independent_shirt_and_native_robe() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::{Livery, Rgb};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (model, name) in [
        (CreatureModel::Mage, "mage"),
        (CreatureModel::RedMage, "red-mage"),
    ] {
        let mut before = stage();
        before.actors[0].model = model;
        before.actors[0].wearing = Default::default();
        before.actors[0].wearing.head = Some(ItemModel::RingMail);
        before.actors[0].wearing.head_look = Some(WearableLook::IronSkullCap);
        let mut shirt = before.clone();
        shirt.actors[0].wearing.shirt_look = Some(WearableLook::TShirt);
        shirt.actors[0].wearing.finishes.shirt = Some(Livery {
            primary: Some(Rgb::hex(0x819427)),
            ..Livery::default()
        });
        let mut armored = shirt.clone();
        armored.actors[0].wearing.body = Some(ItemModel::PlateMail);
        let mut board = Board::default();
        board.update(None, &before, 0);
        let draw = |board: &mut Board, v: &View, at, label: &str| {
            let mut canvas = Canvas::new(336, 144);
            board.draw(
                v,
                &mut canvas,
                Lens {
                    x: 168,
                    y: 72,
                    size: 48,
                },
                at,
                None,
                false,
            );
            if let Some(dir) = &output {
                canvas
                    .save(&dir.join(format!("robe-torso-{name}-{label}.png")))
                    .unwrap();
            }
            canvas.pixels
        };
        let native = draw(&mut board, &before, 0, "native");
        board.update(Some(&before), &shirt, 1000);
        let under = draw(&mut board, &shirt, 1000, "shirt");
        assert!(changes(&native, &under) > 10);
        board.update(Some(&shirt), &armored, 2000);
        let plate = draw(&mut board, &armored, 2000, "plate");
        assert!(changes(&under, &plate) > 10);
        let mut moved = armored.clone();
        moved.activity.spans.push((
            0,
            activity(
                &moved,
                SpanKind::OwnStep {
                    direction: Direction::East,
                },
            ),
        ));
        board.update(Some(&armored), &moved, 2100);
        draw(&mut board, &moved, 2150, "stride");
        draw(&mut board, &moved, 2500, "settled");
        let mut unarmored = moved.clone();
        unarmored.activity.spans.clear();
        unarmored.actors[0].wearing.body = None;
        board.update(Some(&moved), &unarmored, 2600);
        draw(&mut board, &unarmored, 3000, "armor-removed");
        assert_eq!(
            cast::actor(&unarmored.actors[0], 0),
            cast::actor(&shirt.actors[0], 0)
        );
        let mut reverted = unarmored.clone();
        reverted.actors[0].wearing.shirt_look = None;
        reverted.actors[0].wearing.finishes.shirt = None;
        board.update(Some(&unarmored), &reverted, 3100);
        draw(&mut board, &reverted, 3500, "shirt-removed");
        assert_eq!(
            cast::actor(&reverted.actors[0], 0),
            cast::actor(&before.actors[0], 0)
        );
    }
}

#[test]
fn fitted_robed_footwear_remains_readable_at_native_board_motion_scale() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::{Livery, Metal};
    let bronze = Livery {
        metal: Some(Metal::Bronze),
        ..Livery::default()
    };
    for (model, name) in [
        (CreatureModel::Mage, "mage"),
        (CreatureModel::RedMage, "red-mage"),
    ] {
        for (feet, finish, gear, label) in [
            (false, None, false, "native"),
            (true, None, false, "generic"),
            (true, Some(bronze), true, "bronze-full-gear"),
        ] {
            for (posture, motion) in [
                (ActivityPosture::Casting, "cast"),
                (ActivityPosture::Melee, "melee"),
            ] {
                concept_art_motion_review_equipment(
                    model,
                    &format!("robe-footwear-{name}-{label}-{motion}"),
                    posture,
                    None,
                    true,
                    480,
                    |actor, _| {
                        actor.wearing.feet = feet.then_some(ItemModel::LeatherArmor);
                        actor.wearing.feet_look = gear.then_some(WearableLook::HardShoes);
                        actor.wearing.finishes.feet = finish;
                        actor.wearing.body = gear.then_some(ItemModel::PlateMail);
                        actor.wearing.head = gear.then_some(ItemModel::RingMail);
                        actor.wearing.head_look = gear.then_some(WearableLook::IronSkullCap);
                        actor.wearing.weapons[0] = Some(ItemModel::Staff);
                    },
                );
            }
        }
    }
}

#[test]
fn fitted_robed_footwear_follows_mirrored_travel_pickup_and_removal() {
    use model::{CreatureModel, ItemModel, WearableLook, WorkCue};
    use tor_protocol::livery::{Livery, Metal};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (model, name) in [
        (CreatureModel::Mage, "mage"),
        (CreatureModel::RedMage, "red-mage"),
    ] {
        for (direction, x) in [(Direction::East, 1), (Direction::West, -1)] {
            for (finish, label) in [
                (None, "generic"),
                (
                    Some(Livery {
                        metal: Some(Metal::Bronze),
                        ..Livery::default()
                    }),
                    "bronze",
                ),
            ] {
                let mut old = stage();
                old.visible = (-2..3)
                    .flat_map(|y| (-2..3).map(move |x| cell(x, y)))
                    .collect();
                old.actors[0].model = model;
                old.actors[0].wearing.feet = Some(ItemModel::LeatherArmor);
                old.actors[0].wearing.feet_look = finish.map(|_| WearableLook::HardShoes);
                old.actors[0].wearing.finishes.feet = finish;
                let mut next = old.clone();
                next.activity
                    .spans
                    .push((0, activity(&next, SpanKind::OwnStep { direction })));
                let mut board = Board::default();
                board.update(None, &old, 0);
                let draw = |board: &mut Board, v: &View, at, phase: &str| {
                    let mut canvas = Canvas::new(336, 144);
                    board.draw(
                        v,
                        &mut canvas,
                        Lens {
                            x: 168,
                            y: 72,
                            size: 48,
                        },
                        at,
                        None,
                        false,
                    );
                    if let Some(dir) = &output {
                        canvas
                            .save(&dir.join(format!(
                                "robe-footwear-{name}-{label}-{direction:?}-{phase}.png"
                            )))
                            .unwrap();
                    }
                    canvas.pixels
                };
                draw(&mut board, &old, 0, "idle");
                board.update(Some(&old), &next, 1000);
                let walk = draw(&mut board, &next, 1040, "walk");
                let stride = draw(&mut board, &next, 1130, "stride");
                draw(&mut board, &next, 1500, "rest");
                assert!(changes(&walk, &stride) > 40);
                let mut before = next.clone();
                before.activity.spans.clear();
                let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
                    .items
                    .remove(0);
                potion.model = ItemModel::Potion;
                potion.position = cell(x, 0).position;
                let item = potion.id;
                before.items.push(potion);
                before.picture_sequence += 1;
                board.update(Some(&next), &before, 1600);
                draw(&mut board, &before, 1600, "floor");
                let mut after = before.clone();
                after.picture_sequence += 1;
                after.items.clear();
                after.work.push(WorkCue::Took {
                    item,
                    result: item,
                    quantity: 1,
                    sequence: after.picture_sequence,
                });
                board.update(Some(&before), &after, 2000);
                let reach = draw(&mut board, &after, 2040, "reach");
                let contact = draw(&mut board, &after, 2120, "contact");
                draw(&mut board, &after, 2500, "recovered");
                assert!(changes(&reach, &contact) > 20);
                let mut removed = after.clone();
                removed.work.clear();
                removed.actors[0].wearing.feet = None;
                removed.actors[0].wearing.feet_look = None;
                removed.actors[0].wearing.finishes.feet = None;
                board.update(Some(&after), &removed, 2600);
                draw(&mut board, &removed, 2700, "removed");
                let mut native = old.actors[0].clone();
                native.wearing.feet = None;
                native.wearing.feet_look = None;
                native.wearing.finishes.feet = None;
                assert_eq!(cast::actor(&removed.actors[0], 0), cast::actor(&native, 0));
            }
        }
    }
}

#[test]
fn named_footwear_remains_readable_on_equipped_body_motion_boards() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::livery::{Livery, Rgb};
    let finish = Livery {
        leather: Some(Rgb([104, 70, 38])),
        ..Livery::default()
    };
    for (model, name, posture) in [
        (CreatureModel::Human, "human", ActivityPosture::Melee),
        (CreatureModel::Scout, "scout", ActivityPosture::Melee),
        (CreatureModel::Sentinel, "sentinel", ActivityPosture::Melee),
        (CreatureModel::DarkElf, "dark-elf", ActivityPosture::Melee),
        (CreatureModel::Mage, "mage", ActivityPosture::Casting),
        (CreatureModel::RedMage, "red-mage", ActivityPosture::Casting),
    ] {
        for (look, dye, label) in [
            (None, None, "generic"),
            (Some(WearableLook::WalkingShoes), None, "shoe"),
            (Some(WearableLook::RidingBoots), None, "riding"),
            (Some(WearableLook::WalkingShoes), Some(finish), "shoe-dyed"),
            (Some(WearableLook::RidingBoots), Some(finish), "riding-dyed"),
        ] {
            concept_art_motion_review_equipment(
                model,
                &format!("named-footwear-{name}-{label}"),
                posture,
                None,
                true,
                480,
                |actor, _| {
                    actor.wearing.feet = Some(ItemModel::LeatherArmor);
                    actor.wearing.feet_look = look;
                    actor.wearing.finishes.feet = dye;
                    actor.wearing.body = Some(ItemModel::RingMail);
                    actor.wearing.head = Some(ItemModel::LeatherArmor);
                    actor.wearing.head_look = Some(WearableLook::IronSkullCap);
                    actor.wearing.weapons[0] = Some(ItemModel::Staff);
                },
            );
        }
    }
}

#[test]
fn named_footwear_follows_actual_delver_stride_pickup_and_removal() {
    use model::{CreatureModel, ItemModel, WearableLook, WorkCue};
    use tor_protocol::livery::{Livery, Rgb};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    let finish = Livery {
        leather: Some(Rgb([104, 70, 38])),
        ..Livery::default()
    };
    for (direction, x) in [(Direction::East, 1), (Direction::West, -1)] {
        for (look, dye, label) in [
            (WearableLook::WalkingShoes, None, "shoe"),
            (WearableLook::RidingBoots, None, "riding"),
            (WearableLook::WalkingShoes, Some(finish), "shoe-dyed"),
            (WearableLook::RidingBoots, Some(finish), "riding-dyed"),
        ] {
            let mut old = stage();
            old.visible = (-2..3)
                .flat_map(|y| (-2..3).map(move |x| cell(x, y)))
                .collect();
            old.actors[0].model = CreatureModel::Human;
            old.actors[0].wearing.feet = Some(ItemModel::LeatherArmor);
            old.actors[0].wearing.feet_look = Some(look);
            old.actors[0].wearing.finishes.feet = dye;
            let mut next = old.clone();
            next.activity
                .spans
                .push((0, activity(&next, SpanKind::OwnStep { direction })));
            let mut board = Board::default();
            board.update(None, &old, 0);
            let draw = |board: &mut Board, v: &View, at, phase: &str| {
                let mut canvas = Canvas::new(336, 144);
                board.draw(
                    v,
                    &mut canvas,
                    Lens {
                        x: 168,
                        y: 72,
                        size: 48,
                    },
                    at,
                    None,
                    false,
                );
                if let Some(dir) = &output {
                    canvas
                        .save(&dir.join(format!(
                            "named-footwear-delver-{label}-{direction:?}-{phase}.png"
                        )))
                        .unwrap();
                }
                canvas.pixels
            };
            draw(&mut board, &old, 0, "idle");
            board.update(Some(&old), &next, 1000);
            let walk = draw(&mut board, &next, 1040, "walk");
            let stride = draw(&mut board, &next, 1130, "stride");
            assert!(changes(&walk, &stride) > 40);
            draw(&mut board, &next, 1500, "rest");
            let mut before = next.clone();
            before.activity.spans.clear();
            let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
                .items
                .remove(0);
            potion.model = ItemModel::Potion;
            potion.position = cell(x, 0).position;
            let item = potion.id;
            before.items.push(potion);
            before.picture_sequence += 1;
            board.update(Some(&next), &before, 1600);
            draw(&mut board, &before, 1600, "floor");
            let mut after = before.clone();
            after.picture_sequence += 1;
            after.items.clear();
            after.work.push(WorkCue::Took {
                item,
                result: item,
                quantity: 1,
                sequence: after.picture_sequence,
            });
            board.update(Some(&before), &after, 2000);
            let reach = draw(&mut board, &after, 2040, "reach");
            let contact = draw(&mut board, &after, 2120, "contact");
            assert!(changes(&reach, &contact) > 20);
            draw(&mut board, &after, 2500, "recovered");
            let mut removed = after.clone();
            removed.work.clear();
            removed.actors[0].wearing.feet = None;
            removed.actors[0].wearing.feet_look = None;
            removed.actors[0].wearing.finishes.feet = None;
            board.update(Some(&after), &removed, 2600);
            draw(&mut board, &removed, 2700, "removed");
            let mut native = old.actors[0].clone();
            native.wearing.feet = None;
            native.wearing.feet_look = None;
            native.wearing.finishes.feet = None;
            assert_eq!(cast::actor(&removed.actors[0], 0), cast::actor(&native, 0));
        }
    }
}

#[test]
fn equipped_hobgoblin_headwear_forms_follow_both_body_arts_in_motion() {
    use model::{CreatureModel, ItemModel, WearableLook};
    use tor_protocol::AppearanceGender::{Female, Male};
    use tor_protocol::livery::{Livery, Metal};
    for (gender, name) in [(Male, "male"), (Female, "female")] {
        for (worn, look, label) in [
            (false, None, "native"),
            (true, None, "generic"),
            (true, Some(WearableLook::IronSkullCap), "skull"),
            (true, Some(WearableLook::VisoredHelmet), "visor"),
            (true, Some(WearableLook::LeatherHat), "leather"),
            (true, Some(WearableLook::Fedora), "fedora"),
            (true, Some(WearableLook::ConicalHat), "conical"),
            (true, Some(WearableLook::DentedPot), "pot"),
            (true, Some(WearableLook::HardHat), "hard"),
            (true, Some(WearableLook::EtchedHelmet), "etched"),
            (true, Some(WearableLook::CrestedHelmet), "crested"),
            (true, Some(WearableLook::PlumedHelmet), "plumed"),
        ] {
            concept_art_motion_review_equipment(
                CreatureModel::Hobgoblin,
                &format!("hobgoblin-headwear-{name}-{label}"),
                ActivityPosture::Melee,
                None,
                true,
                480,
                |actor, _| {
                    actor.gender = Some(gender);
                    actor.wearing.head = worn.then_some(ItemModel::RingMail);
                    actor.wearing.head_look = look;
                    actor.wearing.weapons[0] = Some(ItemModel::Mace);
                },
            );
        }
        for (style, label) in [
            (WearableLook::IronSkullCap, "bronze-cap"),
            (WearableLook::Fedora, "royal-fedora"),
            (WearableLook::PlumedHelmet, "royal-plume"),
        ] {
            concept_art_motion_review_equipment_facing(
                CreatureModel::Hobgoblin,
                &format!("hobgoblin-headwear-{name}-{label}"),
                ActivityPosture::Casting,
                None,
                true,
                (480, -1),
                |actor, _| {
                    actor.gender = Some(gender);
                    actor.wearing.head = Some(ItemModel::RingMail);
                    actor.wearing.head_look = Some(style);
                    actor.wearing.finishes.head = Some(if style == WearableLook::IronSkullCap {
                        Livery {
                            metal: Some(Metal::Bronze),
                            ..Livery::default()
                        }
                    } else {
                        Livery::ROYAL
                    });
                    actor.wearing.weapons[0] = Some(ItemModel::Staff);
                },
            );
        }
    }
}

#[test]
fn equipped_hobgoblin_headwear_remains_at_the_crown_during_pickup_and_removal() {
    use model::{CreatureModel, ItemModel, WearableLook, WorkCue};
    use tor_protocol::AppearanceGender::{Female, Male};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (gender, name) in [(Male, "male"), (Female, "female")] {
        for (direction, x) in [(Direction::East, 1), (Direction::West, -1)] {
            for (look, label) in [
                (WearableLook::IronSkullCap, "skull"),
                (WearableLook::LeatherHat, "hat"),
                (WearableLook::Fedora, "fedora"),
            ] {
                let mut old = stage();
                old.visible = (-2..3)
                    .flat_map(|y| (-2..3).map(move |x| cell(x, y)))
                    .collect();
                old.actors[0].model = CreatureModel::Hobgoblin;
                old.actors[0].gender = Some(gender);
                old.actors[0].wearing.head = Some(ItemModel::RingMail);
                old.actors[0].wearing.head_look = Some(look);
                let mut next = old.clone();
                next.activity
                    .spans
                    .push((0, activity(&next, SpanKind::OwnStep { direction })));
                let mut board = Board::default();
                board.update(None, &old, 0);
                let draw = |board: &mut Board, v: &View, at, phase: &str| {
                    let mut canvas = Canvas::new(336, 144);
                    board.draw(
                        v,
                        &mut canvas,
                        Lens {
                            x: 168,
                            y: 72,
                            size: 48,
                        },
                        at,
                        None,
                        false,
                    );
                    if let Some(dir) = &output {
                        canvas
                            .save(&dir.join(format!(
                                "hobgoblin-headwear-{name}-{label}-{direction:?}-{phase}.png"
                            )))
                            .unwrap();
                    }
                    canvas.pixels
                };
                draw(&mut board, &old, 0, "idle");
                board.update(Some(&old), &next, 1000);
                let walk = draw(&mut board, &next, 1040, "walk");
                let stride = draw(&mut board, &next, 1130, "stride");
                assert!(changes(&walk, &stride) > 40);
                draw(&mut board, &next, 1500, "rest");
                let mut before = next.clone();
                before.activity.spans.clear();
                let mut potion = crate::tests::observed_view(crate::tests::skills::aid())
                    .items
                    .remove(0);
                potion.model = ItemModel::Potion;
                potion.position = cell(x, 0).position;
                let item = potion.id;
                before.items.push(potion);
                before.picture_sequence += 1;
                board.update(Some(&next), &before, 1600);
                draw(&mut board, &before, 1600, "floor");
                let mut after = before.clone();
                after.picture_sequence += 1;
                after.items.clear();
                after.work.push(WorkCue::Took {
                    item,
                    result: item,
                    quantity: 1,
                    sequence: after.picture_sequence,
                });
                board.update(Some(&before), &after, 2000);
                let reach = draw(&mut board, &after, 2040, "reach");
                let contact = draw(&mut board, &after, 2120, "contact");
                assert!(changes(&reach, &contact) > 20);
                draw(&mut board, &after, 2500, "recovered");
                let mut removed = after.clone();
                removed.work.clear();
                removed.actors[0].wearing.head = None;
                removed.actors[0].wearing.head_look = None;
                board.update(Some(&after), &removed, 2600);
                draw(&mut board, &removed, 2700, "removed");
                let mut native = old.actors[0].clone();
                native.wearing.head = None;
                native.wearing.head_look = None;
                assert_eq!(cast::actor(&removed.actors[0], 0), cast::actor(&native, 0));
            }
        }
    }
}

fn fitted_creature_torso_board_motion(
    model: model::CreatureModel,
    creature: &str,
    genders: &[(Option<tor_protocol::AppearanceGender>, &str)],
    headwear: bool,
) {
    use model::{ItemModel, WearableLook};
    use tor_protocol::livery::{Livery, Metal, Rgb};
    let custom = Livery {
        primary: Some(Rgb::hex(0x819427)),
        metal: Some(Metal::Bronze),
        leather: Some(Rgb::hex(0x69448b)),
        ..Livery::default()
    };
    for &(gender, name) in genders {
        for (body, shirt, finish, helmet, label) in [
            (None, false, None, false, "native"),
            (Some(ItemModel::LeatherArmor), false, None, false, "leather"),
            (Some(ItemModel::RingMail), false, None, false, "mail"),
            (Some(ItemModel::PlateMail), false, None, false, "plate"),
            (None, true, None, false, "shirt"),
            (
                None,
                true,
                Some(custom),
                headwear,
                if headwear {
                    "dyed-shirt-helmet"
                } else {
                    "dyed-shirt"
                },
            ),
            (
                Some(ItemModel::PlateMail),
                true,
                Some(custom),
                headwear,
                if headwear {
                    "bronze-plate-helmet"
                } else {
                    "bronze-plate"
                },
            ),
        ] {
            for (posture, motion, held, side) in [
                (ActivityPosture::Casting, "cast", ItemModel::Staff, -1),
                (ActivityPosture::Melee, "melee", ItemModel::Mace, 1),
                (ActivityPosture::Ranged, "bow", ItemModel::Shortbow, -1),
            ] {
                concept_art_motion_review_equipment_facing(
                    model,
                    &format!("{creature}-torso-{name}-{label}-{motion}"),
                    posture,
                    None,
                    true,
                    (480, side),
                    |actor, _| {
                        actor.gender = gender;
                        actor.wearing.body = body;
                        actor.wearing.shirt_look = shirt.then_some(WearableLook::TShirt);
                        actor.wearing.finishes.body = finish;
                        actor.wearing.finishes.shirt = finish;
                        actor.wearing.head = helmet.then_some(ItemModel::RingMail);
                        actor.wearing.head_look = helmet.then_some(WearableLook::IronSkullCap);
                        actor.wearing.weapons[0] = Some(held);
                    },
                );
            }
        }
    }
}

fn fitted_creature_torso_removal(
    model: model::CreatureModel,
    creature: &str,
    genders: &[(Option<tor_protocol::AppearanceGender>, &str)],
    headwear: bool,
) {
    use model::{ItemModel, WearableLook};
    use tor_protocol::livery::{Livery, Rgb};
    let output = std::env::var_os("TOR_SPRITE_SMALL_ART_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    for &(gender, name) in genders {
        let mut before = stage();
        before.actors[0].model = model;
        before.actors[0].gender = gender;
        before.actors[0].wearing = Default::default();
        before.actors[0].wearing.head = headwear.then_some(ItemModel::RingMail);
        before.actors[0].wearing.weapons[0] = Some(ItemModel::Mace);
        before.actors[0].wearing.head_look = headwear.then_some(WearableLook::IronSkullCap);
        let mut shirt = before.clone();
        shirt.actors[0].wearing.shirt_look = Some(WearableLook::TShirt);
        shirt.actors[0].wearing.finishes.shirt = Some(Livery {
            primary: Some(Rgb::hex(0x819427)),
            ..Livery::default()
        });
        let mut armored = shirt.clone();
        armored.actors[0].wearing.body = Some(ItemModel::PlateMail);
        let mut board = Board::default();
        board.update(None, &before, 0);
        let draw = |board: &mut Board, v: &View, at, label: &str| {
            let mut canvas = Canvas::new(336, 144);
            board.draw(
                v,
                &mut canvas,
                Lens {
                    x: 168,
                    y: 72,
                    size: 48,
                },
                at,
                None,
                false,
            );
            if let Some(dir) = &output {
                canvas
                    .save(&dir.join(format!("{creature}-torso-{name}-{label}.png")))
                    .unwrap();
            }
            canvas.pixels
        };
        let native = draw(&mut board, &before, 0, "native");
        board.update(Some(&before), &shirt, 1000);
        let under = draw(&mut board, &shirt, 1000, "shirt");
        assert!(changes(&native, &under) > 10);
        board.update(Some(&shirt), &armored, 2000);
        let plate = draw(&mut board, &armored, 2000, "plate");
        assert!(changes(&under, &plate) > 10);
        let mut moved = armored.clone();
        moved.activity.spans.push((
            0,
            activity(
                &moved,
                SpanKind::OwnStep {
                    direction: Direction::East,
                },
            ),
        ));
        board.update(Some(&armored), &moved, 2100);
        draw(&mut board, &moved, 2150, "stride");
        draw(&mut board, &moved, 2500, "settled");
        let mut unarmored = moved.clone();
        unarmored.activity.spans.clear();
        unarmored.actors[0].wearing.body = None;
        board.update(Some(&moved), &unarmored, 2600);
        draw(&mut board, &unarmored, 3000, "armor-removed");
        assert_eq!(
            cast::actor(&unarmored.actors[0], 0),
            cast::actor(&shirt.actors[0], 0)
        );
        let mut reverted = unarmored.clone();
        reverted.actors[0].wearing.shirt_look = None;
        reverted.actors[0].wearing.finishes.shirt = None;
        board.update(Some(&unarmored), &reverted, 3100);
        draw(&mut board, &reverted, 3500, "shirt-removed");
        assert_eq!(
            cast::actor(&reverted.actors[0], 0),
            cast::actor(&before.actors[0], 0)
        );
    }
}

#[test]
fn fitted_hobgoblin_torso_is_readable_in_native_board_motion() {
    use tor_protocol::AppearanceGender::{Female, Male};
    fitted_creature_torso_board_motion(
        model::CreatureModel::Hobgoblin,
        "hobgoblin",
        &[(Some(Male), "male"), (Some(Female), "female")],
        true,
    );
}

#[test]
fn hobgoblin_torso_removal_reveals_the_independent_shirt_and_native_vest() {
    use tor_protocol::AppearanceGender::{Female, Male};
    fitted_creature_torso_removal(
        model::CreatureModel::Hobgoblin,
        "hobgoblin",
        &[(Some(Male), "male"), (Some(Female), "female")],
        true,
    );
}

#[test]
fn fitted_orc_torso_is_readable_in_native_board_motion() {
    use tor_protocol::AppearanceGender::{Female, Male};
    fitted_creature_torso_board_motion(
        model::CreatureModel::Orc,
        "orc",
        &[
            (None, "undisclosed"),
            (Some(Male), "male"),
            (Some(Female), "female"),
        ],
        false,
    );
}

#[test]
fn orc_torso_removal_reveals_the_independent_shirt_and_native_vest() {
    use tor_protocol::AppearanceGender::{Female, Male};
    fitted_creature_torso_removal(
        model::CreatureModel::Orc,
        "orc",
        &[
            (None, "undisclosed"),
            (Some(Male), "male"),
            (Some(Female), "female"),
        ],
        false,
    );
}

#[test]
fn fitted_troll_torso_is_readable_in_native_board_motion() {
    use tor_protocol::AppearanceGender::{Female, Male};
    fitted_creature_torso_board_motion(
        model::CreatureModel::Troll,
        "troll",
        &[
            (None, "undisclosed"),
            (Some(Male), "male"),
            (Some(Female), "female"),
        ],
        false,
    );
}

#[test]
fn troll_torso_removal_reveals_the_independent_shirt_and_native_vest() {
    use tor_protocol::AppearanceGender::{Female, Male};
    fitted_creature_torso_removal(
        model::CreatureModel::Troll,
        "troll",
        &[
            (None, "undisclosed"),
            (Some(Male), "male"),
            (Some(Female), "female"),
        ],
        false,
    );
}
