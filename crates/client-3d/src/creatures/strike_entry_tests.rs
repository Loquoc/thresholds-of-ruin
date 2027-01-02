use super::rogue_tests::{animate_look, points_under};
use super::*;

fn support_poses<const N: usize>(app: &App, root: Entity, joints: [J; N]) -> [(Vec3, f32); N] {
    let world = app.world();
    let rig = world.get::<Rig>(root).unwrap();
    joints.map(|joint| {
        let foot = rig.joint(joint).unwrap();
        let mut entity = foot;
        let mut frame = Affine3A::IDENTITY;
        loop {
            frame = world.get::<Transform>(entity).unwrap().compute_affine() * frame;
            if entity == root {
                break;
            }
            entity = world.get::<ChildOf>(entity).unwrap().parent();
        }
        let sole = points_under(world, world.resource::<Assets<Mesh>>(), foot)
            .into_iter()
            .map(|point| frame.transform_point3(point).y)
            .reduce(f32::min)
            .expect("visible foot mesh");
        (frame.transform_point3(Vec3::ZERO), sole)
    })
}

fn foot_poses(app: &App, root: Entity) -> [(Vec3, f32); 2] {
    support_poses(app, root, [J::FootL, J::FootR])
}

#[test]
fn moving_actor_reclaims_footing_on_the_action_expiry_frame() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    // Upper-body cues keep walking support. Grounded physical attacks
    // release their legs during late recovery; unrelated full-body cues
    // reacquire support at expiry.
    for (model, action, during, feet) in [
        (CreatureModel::Human, Move::Gesture, 2, 2),
        (CreatureModel::Human, Move::Focus, 2, 2),
        (CreatureModel::Human, Move::Heavy, 2, 2),
        (CreatureModel::Human, Move::Step, 0, 2),
        (CreatureModel::Aquator, Move::Gesture, 4, 4),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 7), 2, |_| Vec3::ZERO);
        for hz in [20, 60, 120] {
            let dt = Duration::from_secs_f64(1.0 / hz as f64);
            app.insert_resource(TimeUpdateStrategy::ManualDuration(dt));
            let phase_step = dt.as_secs_f32() / action.duration();
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.act(action);
            if action == Move::Heavy {
                anim.action = Some((action, 0.5));
                app.world_mut()
                    .get_mut::<Transform>(root)
                    .unwrap()
                    .translation
                    .x += dt.as_secs_f32();
                app.update();
                assert!(app
                    .world()
                    .get::<Anim>(root)
                    .unwrap()
                    .contacts
                    .rig
                    .is_none());
            }
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((action, 1.0 - 1.5 * phase_step));
            for expiring in [false, true] {
                app.world_mut()
                    .get_mut::<Transform>(root)
                    .unwrap()
                    .translation
                    .x += dt.as_secs_f32();
                app.update();
                let world = app.world();
                let anim = world.get::<Anim>(root).unwrap();
                assert_eq!(anim.action.is_none(), expiring);
                assert_eq!(
                    anim.contacts.feet.iter().flatten().count(),
                    if expiring { feet } else { during },
                    "{model:?} {action:?} {hz}Hz expiry={expiring}"
                );
                if expiring || during > 0 {
                    assert_eq!(
                        anim.contacts.rig,
                        world.get::<Rig>(root).unwrap().joint(J::Lift)
                    );
                }
                if expiring {
                    assert_eq!(anim.target_yaw, Some(std::f32::consts::FRAC_PI_2));
                }
            }
        }
    }
}

#[test]
fn moving_hero_strike_keeps_support_on_first_gameplay_frame() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn walking_hero(stance: usize) -> (App, Entity) {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Human, 9), 45, |f| {
            Vec3::Z * f as f32 * 0.025
        });
        for _ in 0..80 {
            if app
                .world()
                .get::<Anim>(root)
                .unwrap()
                .contacts
                .strike_entry
                .is_some_and(|seed| seed.feet[stance].planted && !seed.feet[1 - stance].planted)
            {
                return (app, root);
            }
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += 0.025;
            app.update();
        }
        panic!("moving Human did not reach one-sided support on foot {stance}");
    }

    for millis in [20, 50] {
        let dt = Duration::from_millis(millis);
        for stance in 0..2 {
            let (mut transferred, root) = walking_hero(stance);
            let (mut ordinary, control) = walking_hero(stance);
            let before = foot_poses(&transferred, root);
            assert_eq!(before, foot_poses(&ordinary, control));

            for (app, entity, allow_transfer) in [
                (&mut transferred, root, true),
                (&mut ordinary, control, false),
            ] {
                app.insert_resource(TimeUpdateStrategy::ManualDuration(dt));
                let mut anim = app.world_mut().get_mut::<Anim>(entity).unwrap();
                if !allow_transfer {
                    anim.contacts.strike_entry = None;
                }
                anim.act(Move::Strike);
                // Gameplay consumes the cue before the small follow-actor step.
                // No zero-delta pose refresh is inserted before the first update.
                app.world_mut()
                    .get_mut::<Transform>(entity)
                    .unwrap()
                    .translation
                    .z += 0.01;
                app.update();
                let anim = app.world().get::<Anim>(entity).unwrap();
                let Some((Move::Strike, phase)) = anim.action else {
                    panic!("first gameplay frame did not present the strike");
                };
                assert!(
                    (phase * Move::Strike.duration() - dt.as_secs_f32()).abs() < 1e-6,
                    "expected first strike frame at {dt:?}, got phase {phase}"
                );
            }

            let actual = foot_poses(&transferred, root);
            let without = foot_poses(&ordinary, control);
            let supported_travel = actual[stance].0.distance(before[stance].0);
            let ordinary_travel = without[stance].0.distance(before[stance].0);
            assert!(
                ordinary_travel > 0.025 && supported_travel < ordinary_travel * 0.9,
                "{millis} ms foot {stance}: support moved {supported_travel}, control moved {ordinary_travel}; sole heights {actual:?} vs {without:?}"
            );
            assert!(
                actual[stance].1 >= -0.002,
                "{millis} ms foot {stance}: supported sole went below floor: {}",
                actual[stance].1
            );

            let mut elapsed = dt;
            while elapsed < Duration::from_millis(200) {
                transferred.update();
                ordinary.update();
                elapsed += dt;
            }
            assert_eq!(
                foot_poses(&transferred, root),
                foot_poses(&ordinary, control),
                "{millis} ms foot {stance}: brief handoff must rejoin the ordinary strike"
            );
        }
    }
}

#[test]
fn aquator_keeps_its_four_solved_feet_when_corrosion_interrupts_a_step() {
    fn ankles(app: &App, root: Entity) -> [(Vec3, Quat); 4] {
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        [J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR].map(|joint| {
            let mut at = Vec3::ZERO;
            let mut facing = Quat::IDENTITY;
            let mut entity = rig.joint(joint).expect("four Aquator feet");
            loop {
                let local = world.get::<Transform>(entity).unwrap();
                at = local.transform_point(at);
                facing = local.rotation * facing;
                if entity == root {
                    return (at, facing);
                }
                entity = world.get::<ChildOf>(entity).unwrap().parent();
            }
        })
    }

    let corrode = Move::for_ability("rogue.corrode", None);
    let mut worst = (0.0f32, 0, 0);
    let mut worst_twist = (0.0f32, 0, 0);
    for cue_frame in [26, 29, 32, 35, 38, 41, 44, 47] {
        let moving = || {
            animate_look(Look::of(CreatureModel::Aquator, 42), cue_frame, |f| {
                Vec3::Z * f.min(25) as f32 * 0.026 + Vec3::X * f.saturating_sub(25) as f32 * 0.026
            })
        };
        let (mut attack, root) = moving();
        let (mut control, control_root) = moving();
        let before = ankles(&attack, root);
        assert_eq!(before, ankles(&control, control_root));
        attack
            .world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(corrode);
        control
            .world_mut()
            .get_mut::<Anim>(control_root)
            .unwrap()
            .contacts
            .strike_entry = None;
        control
            .world_mut()
            .get_mut::<Anim>(control_root)
            .unwrap()
            .act(corrode);
        attack.update();
        control.update();

        for (i, ((a, turned), (b, old))) in
            ankles(&attack, root).into_iter().zip(before).enumerate()
        {
            let jump = a.distance(b);
            let twist = turned.angle_between(old);
            if twist > worst_twist.0 {
                worst_twist = (twist, cue_frame, i);
            }
            if jump > worst.0 {
                worst = (jump, cue_frame, i);
            }
        }
        for _ in 0..12 {
            attack.update();
            control.update();
        }
        assert_eq!(
            ankles(&attack, root),
            ankles(&control, control_root),
            "transferred support rejoins the unchanged authored attack before impact"
        );
    }
    eprintln!("Worst foot displacement {worst:?}, worst turn {worst_twist:?}");
    assert!(
        worst_twist.0 < 0.32,
        "first corrosion frame twisted a foot {worst_twist:?} (radians, cue frame, leg)"
    );
    assert!(
        worst.0 < 0.052,
        "first corrosion frame moved a grounded or swinging foot {worst:?} (distance, cue frame, leg)"
    );
}

fn ankles(app: &App, root: Entity) -> [Vec3; 2] {
    let world = app.world();
    let rig = world.get::<Rig>(root).unwrap();
    [J::FootL, J::FootR].map(|joint| {
        let mut entity = rig.joint(joint).unwrap();
        let mut point = Vec3::ZERO;
        loop {
            point = world
                .get::<Transform>(entity)
                .unwrap()
                .transform_point(point);
            if entity == root {
                return point;
            }
            entity = world.get::<ChildOf>(entity).unwrap().parent();
        }
    })
}

#[test]
fn hobgoblin_keeps_its_footing_when_a_strike_interrupts_braking() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let look = Look::preview_adjusted(CreatureModel::Hobgoblin, 31, |variant| {
        *variant = Variant::default();
    });
    let braking = || {
        let (mut app, root) = animate_look(look.clone(), 1, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            20,
        )));
        {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            *anim = Anim::new(31, Vec3::ZERO);
            anim.yaw = 0.0;
            anim.target_yaw = Some(0.0);
        }
        for tick in 0..=81_u32 {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z = 0.011 * tick.clamp(4, 72).saturating_sub(4) as f32;
            app.update();
        }
        (app, root)
    };

    let (mut attack, root) = braking();
    let (mut stop, stop_root) = braking();
    let before = ankles(&attack, root);
    assert_eq!(before, ankles(&stop, stop_root));
    assert!(
        attack
            .world()
            .get::<Anim>(root)
            .unwrap()
            .contacts
            .settle
            .is_some(),
        "strike must interrupt an unfinished, supported stop"
    );
    attack
        .world_mut()
        .get_mut::<Anim>(root)
        .unwrap()
        .act(Move::Strike);
    attack.update();
    stop.update();
    let Some((Move::Strike, phase)) = attack.world().get::<Anim>(root).unwrap().action else {
        panic!("strike cue must present on the first gameplay frame");
    };
    assert!((phase * Move::Strike.duration() - 0.02).abs() < 1e-5);
    let walking = ankles(&stop, stop_root);
    let strike = ankles(&attack, root);
    for i in 0..2 {
        let control = before[i].distance(walking[i]);
        assert!(
            control < 0.055,
            "ordinary brake moved foot {i} by {control:.3}"
        );
        let jump = before[i].distance(strike[i]);
        assert!(
            jump < 0.065,
            "strike ripped foot {i} by {jump:.3} units in 20 ms from its braking pose (stop control: {control:.3})"
        );
    }
}

#[test]
fn hobgoblin_resumes_walking_during_strike_recovery_without_an_ankle_jump() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn run(strike: bool, restart: u32) -> (f32, u32) {
        let look = Look::preview_adjusted(CreatureModel::Hobgoblin, 31, |variant| {
            *variant = Variant::default();
        });
        let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            20,
        )));
        let mut initial = Anim::new(31, Vec3::ZERO);
        initial.yaw = 0.0;
        initial.target_yaw = Some(0.0);
        *app.world_mut().get_mut::<Anim>(root).unwrap() = initial;
        let mut last = ankles(&app, root);
        let mut worst = (0.0, 0);
        for tick in 0..=134_u32 {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z =
                0.011 * (tick.clamp(4, 72).saturating_sub(4) + tick.saturating_sub(restart)) as f32;
            if strike && tick == 82 {
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .act(Move::Strike);
            }
            app.update();
            if tick % 2 == 0 {
                let now = ankles(&app, root);
                if (104..=132).contains(&tick) {
                    let jump = now[0].distance(last[0]).max(now[1].distance(last[1]));
                    if jump > worst.0 {
                        worst = (jump, tick);
                    }
                }
                last = now;
            }
        }
        worst
    }

    let ordinary = run(false, 103);
    let after_strike = run(true, 116);
    assert!(
        ordinary.0 < 0.105 && after_strike.0 < 0.105,
        "control: {ordinary:?} {after_strike:?}"
    );
    let overlap = run(true, 103);
    assert!(
        overlap.0 < 0.105,
        "restarting during recovery moved an ankle by {:.3} units in 40 ms at tick {}; controls: {ordinary:?} {after_strike:?}",
        overlap.0, overlap.1
    );
}

#[test]
fn grounded_bipeds_release_the_planted_foot_without_a_stride_snap() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    // Actual gameplay transforms, not the planned ankle destinations. Human
    // and Hobgoblin are the established handoff controls; the other styles
    // use the same grounded contact solver and must not drop their support.
    let mut failures = Vec::new();
    for model in [
        CreatureModel::Human,
        CreatureModel::Hobgoblin,
        CreatureModel::Orc,
        CreatureModel::Vampire,
        CreatureModel::DarkElf,
        CreatureModel::Sentinel,
        CreatureModel::Troll,
        CreatureModel::Zombie,
    ] {
        let mut planted_count = 0;
        let mut worst = 0.0f32;
        for cue_frame in [26, 35, 44] {
            let (mut app, root) = animate_look(Look::of(model, 42), cue_frame, |frame| {
                Vec3::Z * frame as f32 * 0.025
            });
            let scale = app.world().get::<Rig>(root).unwrap().scale;
            let prior = foot_poses(&app, root);
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += 0.025;
            app.update();
            let before = foot_poses(&app, root);
            let planted = [0, 1].map(|i| prior[i].0.distance(before[i].0) / scale < 0.003);
            planted_count += planted.into_iter().filter(|p| *p).count();
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                20,
            )));
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .act(Move::Strike);
            // The moving actor has already arrived at its intended cell;
            // neither a new step nor an extra pose refresh is required.
            for frame in 1..=2 {
                app.update();
                let current = foot_poses(&app, root);
                for (i, stable) in planted.into_iter().enumerate() {
                    if !stable {
                        continue;
                    }
                    let shift = current[i].0.distance(before[i].0) / scale;
                    worst = worst.max(shift);
                    if shift > 0.080 {
                        failures.push(format!("{model:?} cue {cue_frame} {frame} foot {i}: {shift:.3} normalized metres"));
                    }
                    if current[i].1 < before[i].1.min(-0.002) - 0.004 {
                        failures.push(format!(
                            "{model:?} cue {cue_frame} {frame} foot {i}: sole below floor {:.3}",
                            current[i].1
                        ));
                    }
                }
            }
        }
        assert!(
            planted_count >= 2,
            "{model:?} must exercise actual stationary support"
        );
        println!("{model:?}: planted samples {planted_count}, maximum early shift {worst:.3}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn grounded_attack_handoff_admits_the_actual_action_not_the_creature_name() {
    for model in [
        CreatureModel::Orc,
        CreatureModel::Vampire,
        CreatureModel::Emu,
        CreatureModel::Aquator,
        CreatureModel::Centaur,
        CreatureModel::Hellhound,
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 42, |f| Vec3::Z * f as f32 * 0.025);
        let seed = app
            .world()
            .get::<Anim>(root)
            .unwrap()
            .contacts
            .strike_entry
            .expect("active grounded contacts");
        for action in [
            Move::Strike,
            Move::Thrust,
            Move::Bash,
            Move::Shove,
            Move::Heavy,
            Move::Hook,
            Move::Touch(Accent::Amber),
            Move::Bite(Accent::Teal),
            Move::Combo(false),
        ] {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.action = None;
            anim.contacts.strike_entry = Some(seed);
            anim.act(action);
            assert_eq!(
                anim.strike_entry.map(|transfer| transfer.action),
                Some(action),
                "{model:?}/{action:?}"
            );
        }
        for action in [
            Move::Gesture,
            Move::Focus,
            Move::Cast(Accent::Ember),
            Move::Hex,
            Move::Jump,
            Move::Drain,
            Move::Guard(Accent::Gold),
            Move::Projectile(ProjectileMotion::Toss),
        ] {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.action = None;
            anim.contacts.strike_entry = Some(seed);
            anim.act(action);
            assert!(
                anim.strike_entry.is_none(),
                "{model:?}/{action:?} has a separate support contract"
            );
        }
    }
}

#[test]
fn physical_attack_entry_reuses_actual_support_across_gaits() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    // Non-Strike biped actions and actual four-foot bodies traverse the same
    // fresh contact handoff. Inspect their rendered joints and real soles.
    let mut failures = Vec::new();
    for (model, action) in [
        (CreatureModel::Orc, Move::Thrust),
        (CreatureModel::Vampire, Move::Heavy),
        (CreatureModel::Sentinel, Move::Bash),
        (CreatureModel::DarkElf, Move::Combo(false)),
        (CreatureModel::Emu, Move::Strike),
        (CreatureModel::Aquator, Move::Touch(Accent::Amber)),
        (CreatureModel::Centaur, Move::Strike),
        (CreatureModel::Hellhound, Move::Strike),
        (CreatureModel::Equine, Move::Strike),
        (CreatureModel::DragonWhelp, Move::Bite(Accent::Teal)),
    ] {
        let mut count = 0;
        let mut worst = 0.0f32;
        for cue_frame in [29, 38, 44] {
            let (mut app, root) = animate_look(Look::of(model, 42), cue_frame, |f| {
                Vec3::Z * f as f32 * 0.025
            });
            let rig = app.world().get::<Rig>(root).unwrap();
            let scale = rig.scale;
            let four = matches!(rig.plan, Plan::Quadruped | Plan::Centaur);
            let read = |app: &App| -> Vec<(Vec3, f32)> {
                if four {
                    support_poses(app, root, [J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR]).into()
                } else {
                    foot_poses(app, root).into()
                }
            };
            let prior = read(&app);
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += 0.025;
            app.update();
            let before = read(&app);
            let planted: Vec<_> = prior
                .iter()
                .zip(&before)
                .map(|(a, b)| a.0.distance(b.0) / scale < 0.003)
                .collect();
            count += planted.iter().filter(|p| **p).count();
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                20,
            )));
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
            for frame in 1..=2 {
                app.update();
                let now = read(&app);
                for (i, stable) in planted.iter().enumerate() {
                    if !stable {
                        continue;
                    }
                    let shift = now[i].0.distance(before[i].0) / scale;
                    worst = worst.max(shift);
                    if shift > 0.080 || now[i].1 < before[i].1.min(-0.002) - 0.004 {
                        failures.push(format!("{model:?}/{action:?} cue {cue_frame} frame {frame} foot {i}: shift {shift:.3}, sole {} from {}",now[i].1,before[i].1));
                    }
                }
            }
            // The transfer is brief. At the attack's authored contact it
            // cannot remain in ownership or alter the ordinary contact pose.
            for _ in 0..10 {
                app.update();
            }
            assert!(
                app.world()
                    .get::<Anim>(root)
                    .unwrap()
                    .strike_entry
                    .is_none(),
                "{model:?}/{action:?} stale entry"
            );
        }
        assert!(
            count >= 2,
            "{model:?}/{action:?} must exercise planted supports"
        );
        println!("{model:?}/{action:?}: {count} planted, maximum {worst:.3}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn swing_clock_transition_retains_the_foot_that_has_not_left_its_anchor() {
    let (mut app, root) = animate_look(Look::of(CreatureModel::Orc, 42), 35, |frame| {
        Vec3::Z * frame as f32 * 0.025
    });
    app.world_mut()
        .get_mut::<Transform>(root)
        .unwrap()
        .translation
        .z += 0.025;
    app.update();
    let world = app.world();
    let scale = world.get::<Rig>(root).unwrap().scale;
    let anim = world.get::<Anim>(root).unwrap();
    let contact = anim.contacts.feet[1].expect("rear foot just entering swing");
    let seed = anim.contacts.strike_entry.expect("fresh visible support");
    let actual = foot_poses(&app, root)[1].0;
    assert!(
        contact.phase > contact.lifted && contact.phase - contact.lifted < 0.03,
        "the gait clock must have just entered swing"
    );
    assert!(
        actual.distance(contact.world) / scale < 0.005,
        "the posed ankle still sits on its actual world anchor"
    );
    assert!(
        seed.feet[1].planted,
        "the physical support, not only phase, owns the handoff"
    );
}

#[test]
fn physical_attack_handoff_preserves_contacts_during_braking_across_body_plans() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    for model in [
        CreatureModel::Orc,
        CreatureModel::Sentinel,
        CreatureModel::Troll,
        CreatureModel::Centaur,
        CreatureModel::Hellhound,
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 35, |f| Vec3::Z * f as f32 * 0.025);
        // One stationary presentation frame begins the ordinary settling path.
        app.update();
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let scale = rig.scale;
        let four = matches!(rig.plan, Plan::Quadruped | Plan::Centaur);
        let read = |app: &App| -> Vec<(Vec3, f32)> {
            if four {
                support_poses(app, root, [J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR]).into()
            } else {
                foot_poses(app, root).into()
            }
        };
        let anim = world.get::<Anim>(root).unwrap();
        assert!(
            anim.contacts.settle.is_some(),
            "{model:?} must be braking, not idle"
        );
        let seed = anim.contacts.strike_entry.expect("fresh settling support");
        let planted: Vec<_> = seed
            .feet
            .into_iter()
            .chain(seed.rear_feet.into_iter().flatten())
            .map(|foot| foot.planted)
            .collect();
        assert!(
            planted.iter().any(|flag| *flag),
            "{model:?} must retain a planted or waiting contact"
        );
        let before = read(&app);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            20,
        )));
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Strike);
        for frame in 1..=2 {
            app.update();
            let current = read(&app);
            for (i, stable) in planted.iter().enumerate() {
                if !stable {
                    continue;
                }
                let shift = current[i].0.distance(before[i].0) / scale;
                assert!(
                    shift <= 0.080,
                    "{model:?} braking frame {frame} foot {i}: {shift:.3} normalized metres"
                );
                assert!(
                    current[i].1 >= before[i].1.min(-0.002) - 0.004,
                    "{model:?} braking frame {frame} foot {i}: newly buried sole"
                );
            }
        }
    }
}

#[test]
fn grounded_bipeds_return_to_walking_without_an_expiry_snap() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[derive(Debug)]
    struct Recovery {
        expiry: [f32; 2],
        overlap_peak: [f32; 2],
        peak: [f32; 2],
        acceleration: [f32; 2],
        prior_planted: [bool; 2],
    }
    fn run(
        model: CreatureModel,
        action: Move,
        restart: usize,
        direction: Vec3,
        perform: bool,
    ) -> Recovery {
        let look = Look::preview_adjusted(model, 42, |variant| {
            variant.woman = matches!(
                model,
                CreatureModel::Human
                    | CreatureModel::Hobgoblin
                    | CreatureModel::Orc
                    | CreatureModel::Vampire
                    | CreatureModel::DarkElf
            );
            variant.build = 1;
            variant.hair = 0;
        });
        let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let mut initial = Anim::new(42, Vec3::ZERO);
        initial.yaw = 0.0;
        initial.target_yaw = Some(0.0);
        *app.world_mut().get_mut::<Anim>(root).unwrap() = initial;
        let scale = app.world().get::<Rig>(root).unwrap().scale;
        const STEP: f32 = 1.45 / 60.0;
        for _ in 0..36 {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += STEP;
            app.update();
        }
        if perform {
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
        }
        let mut last = ankles(&app, root);
        let mut prior_planted = [false; 2];
        let mut peak = [0.0_f32; 2];
        let mut overlap_peak = [0.0_f32; 2];
        let mut acceleration = [0.0_f32; 2];
        let mut old_delta = [Vec3::ZERO; 2];
        let mut expiry = None;
        let frames = (action.duration() * 60.0).ceil() as usize;
        // Slow turning witnesses follow the selected swing to actual touchdown
        // (distance-driven, not the attack timer) and one subsequent sample.
        let slow_turn = direction == Vec3::X
            && action == Move::Strike
            && restart == 34
            && matches!(model, CreatureModel::Zombie | CreatureModel::Hobgoblin);
        let follow_landing = slow_turn && perform;
        let mut swing = None;
        let mut landing = None;
        // Replay a few live frames beyond natural expiry; the contact transfer
        // must not merely move the discontinuity to the next update.
        for frame in 0..frames + if follow_landing { 75 } else { 8 } {
            if frame >= restart {
                app.world_mut()
                    .get_mut::<Transform>(root)
                    .unwrap()
                    .translation += direction * if slow_turn { 0.7 / 60.0 } else { STEP };
            }
            let active = app.world().get::<Anim>(root).unwrap().action.is_some();
            app.update();
            let now = ankles(&app, root);
            if follow_landing && frame >= restart {
                let anim = app.world().get::<Anim>(root).unwrap();
                if let [Some(left), Some(right), ..] = anim.contacts.feet {
                    if swing.is_none() {
                        let foot =
                            usize::from(right.phase.rem_euclid(1.0) > left.phase.rem_euclid(1.0));
                        swing = Some((foot, [left, right][foot].phase.floor()));
                        let before = (anim.time, anim.walk, anim.action, anim.contacts.rig);
                        // A same-rig visual refresh may not advance or stop the gait.
                        let world = app.world_mut();
                        world.entity_mut(root).insert(animation::PoseRefresh);
                        let mut refresh = Schedule::default();
                        refresh.add_systems(animation::refresh_pose);
                        refresh.run(world);
                        let anim = world.get::<Anim>(root).unwrap();
                        assert_eq!(
                            (anim.time, anim.walk, anim.action, anim.contacts.rig),
                            before
                        );
                        assert!(anim.contacts.settle.is_none());
                        let refreshed = ankles(&app, root);
                        assert!(refreshed
                            .into_iter()
                            .zip(now)
                            .all(|(a, b)| a.distance(b) / scale < 0.005));
                    }
                    if let Some((foot, cycle)) = swing {
                        if [left, right][foot].phase.floor() > cycle && landing.is_none() {
                            landing = Some(frame);
                            println!("{model:?} slow turn swing {foot} landed at frame {frame}");
                        }
                    }
                }
            }
            let dp = [0, 1].map(|i| (now[i] - last[i]) / scale);
            let delta = dp.map(Vec3::length);
            if frame + 1 == restart {
                prior_planted = delta.map(|distance| distance < 0.003);
            }
            if frame >= restart {
                for i in 0..2 {
                    peak[i] = peak[i].max(delta[i]);
                    if expiry.is_none() {
                        overlap_peak[i] = overlap_peak[i].max(delta[i]);
                    }
                    acceleration[i] = acceleration[i].max((dp[i] - old_delta[i]).length());
                }
            }
            if active && app.world().get::<Anim>(root).unwrap().action.is_none() {
                expiry = Some(delta);
            }
            if frame + 1 >= frames + 8
                && (!follow_landing || landing.is_some_and(|land| frame > land))
            {
                return Recovery {
                    expiry: if perform {
                        expiry.expect("attack finishes")
                    } else {
                        [0.0; 2]
                    },
                    overlap_peak,
                    peak,
                    acceleration,
                    prior_planted,
                };
            }
            last = now;
            old_delta = dp;
        }
        panic!("{model:?} {action:?} did not complete its recovery/landing");
    }

    let mut failures = Vec::new();
    let normal = [
        CreatureModel::Human,
        CreatureModel::Hobgoblin,
        CreatureModel::Orc,
        CreatureModel::Vampire,
        CreatureModel::DarkElf,
        CreatureModel::Sentinel,
        CreatureModel::Troll,
        CreatureModel::Zombie,
    ];
    let mut cases: Vec<_> = normal
        .into_iter()
        .map(|model| (model, Move::Strike, 34))
        .collect();
    for (model, action) in [
        (CreatureModel::Human, Move::Thrust),
        (CreatureModel::Vampire, Move::Heavy),
        (CreatureModel::Zombie, Move::Combo(true)),
        (CreatureModel::DarkElf, Move::Strike),
    ] {
        let frames = (action.duration() * 60.0).ceil() as usize;
        cases.push((model, action, frames.saturating_sub(3)));
        cases.push((model, action, frames.saturating_sub(1)));
    }
    for (model, action, restart) in cases {
        let stationary = run(model, action, restart, Vec3::ZERO, true);
        println!("{model:?} {action:?} frame {restart} stationary {stationary:?}");
        for direction in [Vec3::Z, Vec3::X] {
            let ordinary = run(model, action, restart, direction, false);
            let resumed = run(model, action, restart, direction, true);
            println!("{model:?} {action:?} frame {restart} {direction:?} resumed {resumed:?}");
            if action == Move::Strike && restart == 34 {
                assert!(
                    resumed.prior_planted.iter().any(|flag| *flag),
                    "{model:?} must exercise a previously stable foot"
                );
            }
            for i in 0..2 {
                let bound = 0.14f32.max(stationary.peak[i] + 0.055);
                // The clip handoff has a fixed displacement budget. After
                // expiry the ordinary gait may take a faster full swing:
                // compare to the matched no-attack restart, and bound the
                // vector change in displacement to catch a landing impulse.
                let travel_bound = bound.max(ordinary.peak[i] + 0.003);
                let impulse_bound = 0.10f32.max(ordinary.acceleration[i] + 0.005);
                if resumed.overlap_peak[i] > bound
                    || resumed.peak[i] > travel_bound
                    || resumed.acceleration[i] > impulse_bound
                {
                    failures.push(format!("{model:?} {action:?} frame {restart} {direction:?} foot {i} (previously planted={}): overlap {:.3} (expiry {:.3}), peak {:.3}, ordinary {:.3}, impulse {:.3} (bound {:.3})",resumed.prior_planted[i], resumed.overlap_peak[i], resumed.expiry[i], resumed.peak[i], ordinary.peak[i], resumed.acceleration[i], impulse_bound));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn alternating_ground_bird_footing_survives_attack_recovery() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[derive(Debug)]
    struct Recovery {
        expiry: [f32; 2],
        peak: [f32; 2],
        impulse: [f32; 2],
        lowest: f32,
        highest_support: f32,
    }

    fn run(
        model: CreatureModel,
        action: Move,
        hz: u32,
        late: bool,
        direction: Vec3,
        perform: bool,
    ) -> Recovery {
        let dt = 1.0 / hz as f32;
        let (mut app, root) = animate_look(Look::of(model, 42), 1, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            dt,
        )));
        let mut initial = Anim::new(42, Vec3::ZERO);
        initial.yaw = 0.0;
        initial.target_yaw = Some(0.0);
        *app.world_mut().get_mut::<Anim>(root).unwrap() = initial;
        let rig = app.world().get::<Rig>(root).unwrap();
        assert_eq!(rig.plan, Plan::Bird);
        assert!(!rig.style.flies());
        let scale = rig.scale;
        let step = 1.45 * dt;
        for _ in 0..(0.6 * hz as f32).round() as usize {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += step;
            app.update();
        }
        if perform {
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
        }
        let frames = (action.duration() * hz as f32).ceil() as usize;
        let restart = frames
            - if late {
                1
            } else {
                (0.0667 * hz as f32).round() as usize
            };
        let mut previous = foot_poses(&app, root);
        let mut old_delta = [Vec3::ZERO; 2];
        let mut sample = Recovery {
            expiry: [0.0; 2],
            peak: [0.0; 2],
            impulse: [0.0; 2],
            lowest: f32::INFINITY,
            highest_support: f32::NEG_INFINITY,
        };
        let mut expired = false;
        for frame in 0..frames + (0.32 * hz as f32).ceil() as usize {
            if frame >= restart {
                app.world_mut()
                    .get_mut::<Transform>(root)
                    .unwrap()
                    .translation += direction * step;
            }
            let active = app.world().get::<Anim>(root).unwrap().action.is_some();
            app.update();
            let now = foot_poses(&app, root);
            let world = app.world();
            let anim = world.get::<Anim>(root).unwrap();
            let ends = active && anim.action.is_none();
            if ends && direction != Vec3::ZERO {
                assert_eq!(
                    anim.contacts.rig,
                    world.get::<Rig>(root).unwrap().joint(J::Lift)
                );
                assert_eq!(anim.contacts.feet.iter().flatten().count(), 2);
            }
            expired |= ends;
            for i in 0..2 {
                let delta = (now[i].0 - previous[i].0) / scale;
                if frame >= restart {
                    sample.peak[i] = sample.peak[i].max(delta.length());
                    sample.impulse[i] = sample.impulse[i].max((delta - old_delta[i]).length());
                    sample.lowest = sample.lowest.min(now[i].1 / scale);
                }
                if ends {
                    sample.expiry[i] = delta.length();
                }
                old_delta[i] = delta;
            }
            if frame >= restart {
                sample.highest_support = sample.highest_support.max(now[0].1.min(now[1].1) / scale);
            }
            previous = now;
        }
        assert_eq!(expired, perform);
        sample
    }

    let mut failures = Vec::new();
    // The regular overlap and updates that cross expiry without a
    // preceding recovery frame must both admit the actual two-foot pose.
    for (model, action, hz, late, direction) in [
        (CreatureModel::Emu, Move::Strike, 60, false, Vec3::Z),
        (CreatureModel::Emu, Move::Strike, 60, false, Vec3::X),
        (CreatureModel::Emu, Move::Strike, 60, true, Vec3::X),
        (CreatureModel::Bird, Move::Strike, 30, true, Vec3::Z),
        (CreatureModel::Bird, Move::Strike, 20, true, Vec3::X),
        (CreatureModel::Emu, Move::Heavy, 60, false, Vec3::Z),
        (CreatureModel::Bird, Move::Heavy, 30, true, Vec3::X),
        (
            CreatureModel::Emu,
            Move::Bite(Accent::Teal),
            60,
            false,
            Vec3::X,
        ),
    ] {
        let stationary = run(model, action, hz, late, Vec3::ZERO, true);
        let ordinary = run(model, action, hz, late, direction, false);
        let resumed = run(model, action, hz, late, direction, true);
        println!("{model:?} {action:?} {hz}Hz late={late} {direction:?}: stationary={stationary:?} ordinary={ordinary:?} recovery={resumed:?}");
        let frame_scale = 60.0 / hz as f32;
        // A recovery may choose the opposite leading foot. Compare the
        // same physical roles (largest swing and acceleration of either
        // foot), not a specific side in the no-action phase clock.
        let peak = |values: [f32; 2]| values[0].max(values[1]);
        let travel_bound = (0.14 * frame_scale)
            .max(peak(ordinary.peak) + 0.015 * frame_scale)
            .max(peak(stationary.peak) + 0.04 * frame_scale);
        let impulse_bound = (0.10 * frame_scale)
            .max(peak(ordinary.impulse) + 0.012 * frame_scale)
            .max(peak(stationary.impulse) + 0.04 * frame_scale);
        let handoff_bound = (0.14 * frame_scale).max(peak(stationary.expiry) + 0.04 * frame_scale);
        if peak(resumed.peak) > travel_bound
            || peak(resumed.impulse) > impulse_bound
            || peak(resumed.expiry) > handoff_bound
        {
            failures.push(format!("{model:?} {action:?} {hz}Hz late={late} {direction:?}: peak {:.3} (limit {travel_bound:.3}), impulse {:.3} (limit {impulse_bound:.3}), expiry {:.3} (limit {handoff_bound:.3})",
                peak(resumed.peak), peak(resumed.impulse), peak(resumed.expiry)));
        }
        if resumed.lowest < ordinary.lowest.min(stationary.lowest) - 0.008
            || resumed.highest_support
                > ordinary.highest_support.max(stationary.highest_support) + 0.008
        {
            failures.push(format!("{model:?} {action:?} {hz}Hz late={late} {direction:?}: sole support {:?} vs ordinary {ordinary:?} and stationary {stationary:?}", resumed));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}


#[test]
fn zero_time_action_entry_preserves_the_actual_incoming_foot_pose() {
    let mut violations = Vec::new();
    let mut peak = 0.0_f32;
    for model in [CreatureModel::Human, CreatureModel::Sentinel] {
        // Keep the same actual rig through successive walk/cue/cancel
        // cycles. No reinstated contact seed or manually sought phase.
        let (mut app, root) = animate_look(Look::of(model, 9), 45, |f| Vec3::Z * f as f32 * 0.025);
        let step = |app: &mut App| {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += 0.025;
            app.update();
        };
        for action in [
            Move::Strike,
            Move::Gesture,
            Move::Focus,
            Move::Projectile(ProjectileMotion::Toss),
            Move::Jump,
            Move::Cast(Accent::Ember),
            Move::Hex,
            Move::Fear,
            Move::Drain,
            Move::Filch,
            Move::Gaze,
            Move::Guard(Accent::Gold),
            Move::Step,
            Move::Mend,
        ] {
            for stance in 0..2 {
                for _ in 0..80 {
                    if app
                        .world()
                        .get::<Anim>(root)
                        .unwrap()
                        .contacts
                        .strike_entry
                        .is_some_and(|seed| {
                            seed.feet[stance].planted && !seed.feet[1 - stance].planted
                        })
                    {
                        break;
                    }
                    step(&mut app);
                }
                let anim = app.world().get::<Anim>(root).unwrap();
                assert!(
                    anim.contacts
                        .strike_entry
                        .is_some_and(|s| s.feet[stance].planted && !s.feet[1 - stance].planted)
                );
                let before = ankles(&app, root);
                let scale = app.world().get::<Rig>(root).unwrap().scale;
                let facing = (stance == 1).then_some(anim.yaw + 0.8);
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .act_facing(action, facing);
                let anim = app.world().get::<Anim>(root).unwrap();
                let clock = (
                    anim.time,
                    anim.walk,
                    anim.action,
                    anim.speed,
                    anim.contacts.rig,
                );
                for repeat in 0..2 {
                    let world = app.world_mut();
                    world.entity_mut(root).insert(animation::PoseRefresh);
                    let mut refresh = Schedule::default();
                    refresh.add_systems(animation::refresh_pose);
                    refresh.run(world);
                    let anim = world.get::<Anim>(root).unwrap();
                    assert_eq!(
                        (
                            anim.time,
                            anim.walk,
                            anim.action,
                            anim.speed,
                            anim.contacts.rig
                        ),
                        clock
                    );
                    let after = ankles(&app, root);
                    let distances = [0, 1].map(|i| before[i].distance(after[i]) / scale);
                    peak = peak.max(distances[0]).max(distances[1]);
                    if distances.iter().any(|d| *d > 0.005) {
                        violations.push(format!(
                            "{model:?}/{action:?}/stance{stance}/repeat{repeat}: {distances:.3?}"
                        ));
                    }
                }
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .cancel_action();
                // Allow the real transfer and walk support to settle
                // before the next cue, without constructing another rig.
                for _ in 0..24 {
                    step(&mut app);
                }
            }
        }
    }
    eprintln!("zero-time action entry peak normalized ankle displacement {peak:.4}");
    assert!(
        violations.is_empty(),
        "a cue changed the published support without advancing time:\n{}",
        violations.join("\n")
    );
}
#[test]
fn grounded_beast_cues_preserve_the_actual_zero_time_support_pose() {
    let mut violations = Vec::new();
    for (model, action) in [
        (CreatureModel::Dragon, Move::Breath(Accent::Ember)),
        (CreatureModel::Griffin, Move::Fear),
        (CreatureModel::Centaur, Move::Gesture),
        (CreatureModel::Emu, Move::Gesture),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 29, |f| Vec3::Z * f as f32 * 0.025);
        let rig = app.world().get::<Rig>(root).unwrap();
        let scale = rig.scale;
        let joints: &[J] = if rig.plan == Plan::Bird {
            &[J::FootL, J::FootR]
        } else {
            &[J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR]
        };
        let read = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            joints
                .iter()
                .map(|&joint| {
                    let mut entity = rig.joint(joint).expect("actual support joint");
                    let mut point = Vec3::ZERO;
                    loop {
                        point = world
                            .get::<Transform>(entity)
                            .unwrap()
                            .transform_point(point);
                        if entity == root {
                            break point;
                        }
                        entity = world.get::<ChildOf>(entity).unwrap().parent();
                    }
                })
                .collect::<Vec<_>>()
        };
        let step = |app: &mut App| {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += 0.025;
            app.update();
        };
        for stance in 0..3 {
            // The current pose must actually own world support, with at
            // least one planted and one swinging foot. Seek by real gait.
            let has_mixed_support = |s: StrikeEntry| {
                let feet = s.feet.iter().chain(s.rear_feet.iter().flatten());
                feet.clone().any(|f| f.planted) && feet.clone().any(|f| !f.planted)
            };
            for _ in 0..80 {
                let a = app.world().get::<Anim>(root).unwrap();
                if a.contacts.strike_entry.is_some_and(has_mixed_support) {
                    break;
                }
                step(&mut app);
            }
            let a = app.world().get::<Anim>(root).unwrap();
            assert!(
                a.contacts.strike_entry.is_some_and(has_mixed_support),
                "{model:?} must have actual planted and swinging support"
            );
            assert_eq!(
                a.contacts.support,
                a.contacts.strike_entry.map(|s| s.support)
            );
            let before = read(&app);
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
            let a = app.world().get::<Anim>(root).unwrap();
            let clock = (
                a.time,
                a.walk,
                a.action,
                a.speed,
                a.yaw,
                a.contacts.rig,
                a.contacts.support,
            );
            for repeat in 0..2 {
                let world = app.world_mut();
                world.entity_mut(root).insert(animation::PoseRefresh);
                let mut refresh = Schedule::default();
                refresh.add_systems(animation::refresh_pose);
                refresh.run(world);
                let a = world.get::<Anim>(root).unwrap();
                assert_eq!(
                    (
                        a.time,
                        a.walk,
                        a.action,
                        a.speed,
                        a.yaw,
                        a.contacts.rig,
                        a.contacts.support
                    ),
                    clock
                );
                let after = read(&app);
                let shifts: Vec<_> = before
                    .iter()
                    .zip(after)
                    .map(|(a, b)| a.distance(b) / scale)
                    .collect();
                eprintln!("{model:?}/{action:?}/{stance}/{repeat}: {shifts:.3?}");
                if shifts.iter().any(|&shift| shift > 0.005) {
                    violations.push(format!(
                        "{model:?}/{action:?}/{stance}/{repeat}: {shifts:.3?}"
                    ));
                }
            }
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .cancel_action();
            for _ in 0..27 + stance * 3 {
                step(&mut app);
            }
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn live_ground_beast_travel_reclaims_support_while_a_compatible_cue_finishes() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut violations = Vec::new();
    for (model, action) in [
        (CreatureModel::Dragon, Move::Breath(Accent::Ember)),
        (CreatureModel::Griffin, Move::Fear),
        (CreatureModel::Centaur, Move::Gesture),
        (CreatureModel::Emu, Move::Gesture),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let rig = app.world().get::<Rig>(root).unwrap();
        let scale = rig.scale;
        let bird = rig.plan == Plan::Bird;
        let read = |app: &App| {
            if bird {
                support_poses(app, root, [J::FootL, J::FootR]).to_vec()
            } else {
                support_poses(app, root, [J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR]).to_vec()
            }
        };
        let travel = |app: &mut App| {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z += 0.025;
            app.update();
        };
        for _ in 0..35 {
            travel(&mut app);
        }
        app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
        for _ in 0..11 {
            app.update();
        }
        let before = read(&app);
        let clock = app.world().get::<Anim>(root).unwrap().action.unwrap().1;
        travel(&mut app);
        let after = read(&app);
        let a = app.world().get::<Anim>(root).unwrap();
        assert!(a.action.is_some_and(|(m, t)| m == action && t > clock));
        let distances: Vec<_> = before
            .iter()
            .zip(&after)
            .map(|(a, b)| a.0.distance(b.0) / scale)
            .collect();
        let owns = a.contacts.rig.is_some();
        eprintln!("{model:?}: support={owns}, resume shifts={distances:.3?}");
        let floor_clear = before
            .iter()
            .zip(&after)
            .all(|(a, b)| (a.1.min(0.0) - b.1) / scale <= 0.012);
        if !owns
            || !floor_clear
            || distances.iter().copied().fold(f32::INFINITY, f32::min) > 0.01
            || distances.iter().copied().fold(0.0, f32::max) > 0.075
        {
            violations.push(format!(
                "{model:?}: support={owns}, floor={floor_clear}, shifts={distances:.3?}"
            ));
        }
        let clock = (a.time, a.walk, a.action, a.contacts.rig);
        let world = app.world_mut();
        world.entity_mut(root).insert(animation::PoseRefresh);
        let mut refresh = Schedule::default();
        refresh.add_systems(animation::refresh_pose);
        refresh.run(world);
        let a = world.get::<Anim>(root).unwrap();
        assert_eq!((a.time, a.walk, a.action, a.contacts.rig), clock);
        let refreshed = read(&app);
        for (a, b) in after.iter().zip(refreshed) {
            assert!(a.0.distance(b.0) / scale < 0.005);
        }
    }
    assert!(violations.is_empty(), "{}", violations.join("\n"));
}

#[test]
fn compatible_ground_beast_cues_admit_travel_without_overriding_explicit_aim() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    for (model, action) in [
        (CreatureModel::Dragon, Move::Breath(Accent::Ember)),
        (CreatureModel::Griffin, Move::Fear),
        (CreatureModel::Centaur, Move::Gesture),
        (CreatureModel::Emu, Move::Gesture),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let rig = app.world().get::<Rig>(root).unwrap();
        let scale = rig.scale;
        let bird = rig.plan == Plan::Bird;
        let feet = if bird { 2 } else { 4 };
        let anchors = |app: &App| {
            if bird {
                support_poses(app, root, [J::FootL, J::FootR]).to_vec()
            } else {
                support_poses(app, root, [J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR]).to_vec()
            }
        };
        let travel = |app: &mut App, direction: Vec3| {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation += direction * 0.025;
            app.update();
        };
        for aim in [None, Some(0.0)] {
            for _ in 0..36 {
                travel(&mut app, Vec3::Z);
            }
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .act_facing(action, aim);
            for _ in 0..11 {
                app.update();
            }
            let a = app.world().get::<Anim>(root).unwrap();
            assert!(
                a.contacts.rig.is_none(),
                "stationary cue retains its authored support"
            );
            let expected = aim.unwrap_or(std::f32::consts::FRAC_PI_2);
            let before = anchors(&app);
            for frame in 0..6 {
                travel(&mut app, Vec3::X);
                if frame == 0 {
                    let after = anchors(&app);
                    let distances: Vec<_> = before
                        .iter()
                        .zip(&after)
                        .map(|(a, b)| a.0.distance(b.0) / scale)
                        .collect();
                    eprintln!("{model:?}/{action:?}/{aim:?}: turn entry {distances:.3?}");
                    assert!(
                        distances.iter().copied().fold(f32::INFINITY, f32::min) <= 0.012,
                        "{model:?}/{aim:?}: no retained planted foot {distances:.3?}"
                    );
                    if aim.is_none() {
                        assert!(
                            distances.iter().copied().fold(0.0, f32::max) <= 0.105,
                            "{model:?}: renewed turning step snaps {distances:.3?}"
                        );
                    }
                }
                let a = app.world().get::<Anim>(root).unwrap();
                assert!(a.action.is_some_and(|(m, _)| m == action));
                assert_eq!(a.contacts.feet.iter().flatten().count(), feet);
                assert_eq!(a.target_yaw, Some(expected), "{model:?}/{action:?}/{aim:?}");
            }
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .cancel_action();
            for _ in 0..24 {
                app.update();
            }
        }
    }
}
#[test]
fn mobile_free_support_cues_follow_travel_without_overwriting_aim() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut failures = Vec::new();
    for model in [
        CreatureModel::Bat,
        CreatureModel::Kestrel,
        CreatureModel::MagicEye,
        CreatureModel::Phantom,
        CreatureModel::Fly,
        CreatureModel::Firefly,
        CreatureModel::Rattlesnake,
        CreatureModel::Spider,
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let step = |app: &mut App, direction: Vec3| {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation += direction * 0.025;
            app.update();
        };
        for cue in [
            Move::Gesture,
            Move::Focus,
            Move::Projectile(ProjectileMotion::Toss),
        ] {
            for aim in [None, Some(0.0)] {
                for _ in 0..36 {
                    step(&mut app, Vec3::Z);
                }
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .act_facing(cue, aim);
                for _ in 0..11 {
                    app.update();
                }
                let phase = app.world().get::<Anim>(root).unwrap().action.unwrap().1;
                for _ in 0..6 {
                    step(&mut app, Vec3::X);
                }
                let a = app.world().get::<Anim>(root).unwrap();
                assert!(
                    a.action
                        .is_some_and(|(action, t)| action == cue && t > phase)
                );
                let expected = aim.unwrap_or(std::f32::consts::FRAC_PI_2);
                if a.target_yaw != Some(expected)
                    || (aim.is_none() && a.yaw < 0.6)
                    || (aim.is_some() && a.yaw.abs() > 0.02)
                {
                    failures.push(format!(
                        "{model:?}/{cue:?}/{aim:?}: yaw={:.3}, target={:?}",
                        a.yaw, a.target_yaw
                    ));
                }
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .cancel_action();
                for _ in 0..24 {
                    app.update();
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
#[test]
fn rooted_and_physical_action_facing_remain_separate_from_compatible_travel() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    for (model, cue) in [
        (CreatureModel::Flytrap, Move::Gesture),
        (CreatureModel::MagicEye, Move::Gaze),
        (CreatureModel::Rattlesnake, Move::Strike),
        (CreatureModel::Kestrel, Move::Strike),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let step = |app: &mut App, direction: Vec3| {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation += direction * 0.025;
            app.update();
        };
        for _ in 0..36 {
            step(&mut app, Vec3::Z);
        }
        app.world_mut().get_mut::<Anim>(root).unwrap().act(cue);
        for _ in 0..7 {
            app.update();
        }
        for _ in 0..6 {
            step(&mut app, Vec3::X);
        }
        let a = app.world().get::<Anim>(root).unwrap();
        assert!(a.action.is_some_and(|(action, _)| action == cue));
        assert_eq!(a.target_yaw, Some(0.0), "{model:?}/{cue:?}");
        assert!(a.yaw.abs() < 0.02, "{model:?}/{cue:?}: {}", a.yaw);
    }
}

#[test]
fn interrupted_mobile_action_preserves_the_published_pose_at_zero_time() {
    let mut failures = Vec::new();
    for model in [
        CreatureModel::Bat,
        CreatureModel::Kestrel,
        CreatureModel::MagicEye,
        CreatureModel::Ice,
        CreatureModel::Wisp,
        CreatureModel::Phantom,
        CreatureModel::Fly,
        CreatureModel::Firefly,
        CreatureModel::Snake,
        CreatureModel::Rattlesnake,
        CreatureModel::Spider,
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let action = Move::for_ability("basic_melee", None);
        let sample = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            rig.joints
                .iter()
                .copied()
                .chain(rig.segments.iter().copied().map(Some))
                .chain(
                    rig.wisp_flames
                        .iter()
                        .flat_map(|flames| flames.iter().copied().map(Some)),
                )
                .enumerate()
                .filter_map(|(i, id)| Some((i, *world.get::<Transform>(id?)?)))
                .collect::<Vec<_>>()
        };
        for replacement in [None, Some(Move::Gesture)] {
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
            for _ in 0..120 {
                app.update();
                if app
                    .world()
                    .get::<Anim>(root)
                    .unwrap()
                    .action
                    .is_some_and(|(_, phase)| phase >= action.impact())
                {
                    break;
                }
            }
            assert!(
                app.world()
                    .get::<Anim>(root)
                    .unwrap()
                    .action
                    .is_some_and(|(_, phase)| phase >= action.impact() && phase < 1.0)
            );
            let before = sample(&app);
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                match replacement {
                    Some(next) => anim.act(next),
                    None => anim.cancel_action(),
                }
            }
            let clock = app
                .world()
                .get::<Anim>(root)
                .map(|a| (a.time, a.walk, a.action))
                .unwrap();
            let scale = app.world().get::<Rig>(root).unwrap().scale;
            for repeat in 0..2 {
                let world = app.world_mut();
                world.entity_mut(root).insert(animation::PoseRefresh);
                let mut schedule = Schedule::default();
                schedule.add_systems(animation::refresh_pose);
                schedule.run(world);
                assert_eq!(
                    world
                        .get::<Anim>(root)
                        .map(|a| (a.time, a.walk, a.action))
                        .unwrap(),
                    clock
                );
                let after = sample(&app);
                let mut largest = (0.0_f32, 0.0_f32, 0, 0.0_f32);
                for ((i, old), (j, new)) in before.iter().zip(after) {
                    assert_eq!(*i, j);
                    let angle = old.rotation.angle_between(new.rotation);
                    let distance = old.translation.distance(new.translation)
                        / if j == J::Lift as usize { scale } else { 1.0 };
                    if angle > largest.0 {
                        largest.0 = angle;
                        largest.2 = j;
                    }
                    largest.1 = largest.1.max(distance);
                    largest.3 = largest.3.max(old.scale.distance(new.scale));
                }
                if largest.0 > 0.02 || largest.1 > 0.005 || largest.3 > 0.005 {
                    failures.push(format!("{model:?}/{replacement:?}/refresh {repeat}: attachment {} rotated {:.3}rad, maximum offset {:.3}m, scale delta {:.3}", largest.2, largest.0, largest.1, largest.3));
                }
            }
            // The first timed frame should release, not pause or snap.
            let first = sample(&app);
            app.update();
            let anim = app.world().get::<Anim>(root).unwrap();
            assert!(anim.time > clock.0);
            if let Some(next) = replacement {
                assert!(
                    anim.action
                        .is_some_and(|(m, phase)| m == next && phase > 0.0)
                );
            } else {
                assert!(anim.action.is_none());
            }
            for ((i, old), (j, new)) in first.iter().zip(sample(&app)) {
                assert_eq!(*i, j);
                let delta = old.translation.distance(new.translation)
                    / if j == J::Lift as usize { scale } else { 1.0 };
                let angle = old.rotation.angle_between(new.rotation);
                if delta > 0.10 || angle > 0.4 || old.scale.distance(new.scale) > 0.15 {
                    failures.push(format!("{model:?}/{replacement:?}/first timed release attachment {j}: {delta:.3}m, {angle:.3}rad"));
                }
            }
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .cancel_action();
            for _ in 0..45 {
                app.update();
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn interrupted_segmented_motion_preserves_the_native_link_lengths() {
    use super::geometry::snake_link;
    let length = snake_link(0.0, 0.0).length();
    let mut failures = Vec::new();
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let action = Move::for_ability("basic_melee", None);
        for phase in [0.2, action.impact(), 0.65] {
            for replacement in [None, Some(Move::Strike)] {
                app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
                for _ in 0..120 {
                    app.update();
                    if app
                        .world()
                        .get::<Anim>(root)
                        .unwrap()
                        .action
                        .is_some_and(|(_, t)| t >= phase)
                    {
                        break;
                    }
                }
                let sample = |app: &App| {
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    rig.segments
                        .windows(2)
                        .map(|pair| {
                            let a = world.get::<Transform>(pair[0]).unwrap().translation;
                            let b = world.get::<Transform>(pair[1]).unwrap().translation;
                            a.distance(b)
                        })
                        .collect::<Vec<_>>()
                };
                let before = sample(&app);
                assert!(
                    !before.is_empty() && before.iter().all(|d| (d - length).abs() < 0.0001),
                    "{model:?}: native path must have fixed-length links {before:?}"
                );
                {
                    let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                    if let Some(next) = replacement {
                        anim.act(next);
                    } else {
                        anim.cancel_action();
                    }
                }
                let mut peak = 0.0_f32;
                for _ in 0..12 {
                    app.update();
                    for d in sample(&app) {
                        peak = peak.max((d - length).abs());
                    }
                }
                if peak > 0.001 {
                    failures.push(format!(
                        "{model:?}/{phase:.2}/{replacement:?}: maximum link-length error {peak:.4}m"
                    ));
                }
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .cancel_action();
                for _ in 0..45 {
                    app.update();
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn stationary_biped_interruption_releases_world_pose_without_a_first_frame_jump() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut failures = Vec::new();
    for model in [
        CreatureModel::Human,
        CreatureModel::Sentinel,
        CreatureModel::Phantom,
        CreatureModel::Vampire,
        CreatureModel::Troll,
        CreatureModel::Ghost,
        CreatureModel::SolidGhost,
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let sample = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            [
                J::Head,
                J::Torso,
                J::Hips,
                J::HandL,
                J::HandR,
                J::FootL,
                J::FootR,
            ]
            .into_iter()
            .filter_map(|joint| {
                let mut id = rig.joint(joint)?;
                let mut frame = Affine3A::IDENTITY;
                loop {
                    frame = world.get::<Transform>(id)?.compute_affine() * frame;
                    if id == root {
                        break;
                    }
                    id = world.get::<ChildOf>(id)?.parent();
                }
                Some((joint, frame.transform_point3(Vec3::ZERO)))
            })
            .collect::<Vec<_>>()
        };
        let actions = if matches!(model, CreatureModel::Ghost | CreatureModel::SolidGhost) {
            &[Move::Strike, Move::Strike.for_body(model, false)][..]
        } else {
            &[Move::Strike][..]
        };
        for &action in actions {
            for phase in [0.2, action.impact(), 0.65] {
                for next in [None, Some(Move::Gesture)] {
                    app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
                    for _ in 0..120 {
                        app.update();
                        if app
                            .world()
                            .get::<Anim>(root)
                            .unwrap()
                            .action
                            .is_some_and(|(_, t)| t >= phase)
                        {
                            break;
                        }
                    }
                    let clock = app.world().get::<Anim>(root).unwrap();
                    assert!(
                        clock
                            .action
                            .is_some_and(|(m, t)| m == action && t >= phase && t < 1.0)
                    );
                    let before = sample(&app);
                    let scale = app.world().get::<Rig>(root).unwrap().scale;
                    {
                        let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                        if let Some(next) = next {
                            a.act(next);
                        } else {
                            a.cancel_action();
                        }
                    }
                    if matches!(model, CreatureModel::Ghost | CreatureModel::SolidGhost) {
                        let clock = app
                            .world()
                            .get::<Anim>(root)
                            .map(|a| (a.time, a.walk, a.action))
                            .unwrap();
                        for repeat in 0..2 {
                            let world = app.world_mut();
                            world.entity_mut(root).insert(animation::PoseRefresh);
                            let mut refresh = Schedule::default();
                            refresh.add_systems(animation::refresh_pose);
                            refresh.run(world);
                            assert_eq!(
                                world
                                    .get::<Anim>(root)
                                    .map(|a| (a.time, a.walk, a.action))
                                    .unwrap(),
                                clock
                            );
                            for ((joint, old), (actual, current)) in before.iter().zip(sample(&app))
                            {
                                assert_eq!(*joint, actual);
                                let jump = old.distance(current) / scale;
                                if jump > 0.005 {
                                    failures.push(format!("{model:?}/{action:?}/{phase:.2}/{next:?}/{joint:?}: zero time {repeat} moved {jump:.3}m"));
                                }
                            }
                        }
                    }
                    app.update();
                    for ((joint, old), (actual, current)) in before.iter().zip(sample(&app)) {
                        assert_eq!(*joint, actual);
                        let jump = old.distance(current) / scale;
                        if jump > 0.12 {
                            failures.push(format!("{model:?}/{action:?}/{phase:.2}/{next:?}/{joint:?}: normalized first-frame movement {jump:.3}m"));
                        }
                    }
                    app.world_mut()
                        .get_mut::<Anim>(root)
                        .unwrap()
                        .cancel_action();
                    for _ in 0..45 {
                        app.update();
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn interrupted_winged_actions_preserve_actual_wing_and_airborne_body_pose() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut failures = Vec::new();
    for (model, airborne) in [
        (CreatureModel::Fairy, false),
        (CreatureModel::Fairy, true),
        (CreatureModel::DarkAngel, false),
        (CreatureModel::DarkAngel, true),
        (CreatureModel::Griffin, false),
        (CreatureModel::Griffin, true),
        (CreatureModel::DragonWhelp, false),
        (CreatureModel::DragonWhelp, true),
        (CreatureModel::Kestrel, true),
    ] {
        let at = if airborne { Vec3::Y * 2.0 } else { Vec3::ZERO };
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| at);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .set_flight(airborne, false);
        for _ in 0..18 {
            app.update();
        }
        let sample = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            [
                J::Lift,
                J::Head,
                J::Torso,
                J::Hips,
                J::HandL,
                J::HandR,
                J::FootL,
                J::FootR,
                J::WingL,
                J::WingR,
                J::WingTipL,
                J::WingTipR,
            ]
            .into_iter()
            .filter_map(|joint| {
                let mut id = rig.joint(joint)?;
                let mut frame = Affine3A::IDENTITY;
                loop {
                    frame = world.get::<Transform>(id)?.compute_affine() * frame;
                    if id == root {
                        break;
                    }
                    id = world.get::<ChildOf>(id)?.parent();
                }
                Some((
                    joint,
                    frame.transform_point3(Vec3::ZERO),
                    frame.transform_vector3(Vec3::Z).normalize_or_zero(),
                ))
            })
            .collect::<Vec<_>>()
        };
        let action = Move::Strike.for_body(model, false);
        for phase in [0.2, action.impact(), 0.65] {
            for replacement in [None, Some(Move::Gesture)] {
                let world = app.world_mut();
                world.get_mut::<Anim>(root).unwrap().act(action);
                for _ in 0..120 {
                    app.update();
                    if app
                        .world()
                        .get::<Anim>(root)
                        .unwrap()
                        .action
                        .is_some_and(|(_, t)| t >= phase)
                    {
                        break;
                    }
                }
                let a = app.world().get::<Anim>(root).unwrap();
                assert!(
                    a.action
                        .is_some_and(|(mv, t)| mv == action && t >= phase && t < 1.)
                );
                assert_eq!(a.flight, if airborne { 1. } else { 0. });
                let before = sample(&app);
                let scale = app.world().get::<Rig>(root).unwrap().scale;
                {
                    let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                    match replacement {
                        Some(next) => a.act(next),
                        None => a.cancel_action(),
                    };
                }
                let clock = app
                    .world()
                    .get::<Anim>(root)
                    .map(|a| (a.time, a.walk, a.flight, a.action))
                    .unwrap();
                for repeat in 0..2 {
                    let world = app.world_mut();
                    world.entity_mut(root).insert(animation::PoseRefresh);
                    let mut refresh = Schedule::default();
                    refresh.add_systems(animation::refresh_pose);
                    refresh.run(world);
                    assert_eq!(
                        world
                            .get::<Anim>(root)
                            .map(|a| (a.time, a.walk, a.flight, a.action))
                            .unwrap(),
                        clock
                    );
                    for ((joint, old, direction), (actual, current, axis)) in
                        before.iter().zip(sample(&app))
                    {
                        assert_eq!(*joint, actual);
                        if airborne
                            || matches!(joint, J::WingL | J::WingR | J::WingTipL | J::WingTipR)
                        {
                            let shift = old.distance(current) / scale;
                            let turn = direction.angle_between(axis);
                            if shift > 0.005 || turn > 0.015 {
                                failures.push(format!("{model:?}/{airborne}/{phase:.2}/{replacement:?}/{joint:?}/{repeat}: {shift:.3}m {turn:.3}rad"));
                            }
                        }
                    }
                }
                app.update();
                for ((joint, old, _), (actual, current, _)) in before.iter().zip(sample(&app)) {
                    assert_eq!(*joint, actual);
                    let shift = old.distance(current) / scale;
                    if airborne && shift > 0.20 {
                        failures.push(format!("{model:?}/{airborne}/{phase:.2}/{replacement:?}/{joint:?} first frame: {shift:.3}m"));
                    }
                }
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .cancel_action();
                for _ in 0..45 {
                    app.update();
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} interruption jumps:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn signature_winged_actions_and_landing_release_the_actual_presented_pose() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut failures = Vec::new();
    for (model, action) in [
        (CreatureModel::Griffin, Move::Fear),
        (CreatureModel::DragonWhelp, Move::Breath(Accent::Ember)),
        (CreatureModel::Fairy, Move::Strike),
        (CreatureModel::DarkAngel, Move::Strike),
    ] {
        for (airborne, landing) in [(false, false), (true, false), (true, true)] {
            let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / 60.0,
            )));
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .set_flight(airborne, false);
            for _ in 0..18 {
                app.update();
            }
            let sample = |app: &App| {
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                [
                    J::Head,
                    J::Neck,
                    J::Jaw,
                    J::Snout,
                    J::WingL,
                    J::WingR,
                    J::WingTipL,
                    J::WingTipR,
                    J::HoofBL,
                    J::HoofBR,
                    J::FootL,
                    J::FootR,
                ]
                .into_iter()
                .filter_map(|joint| {
                    let mut id = rig.joint(joint)?;
                    let mut frame = Affine3A::IDENTITY;
                    loop {
                        frame = world.get::<Transform>(id)?.compute_affine() * frame;
                        if id == root {
                            break;
                        }
                        id = world.get::<ChildOf>(id)?.parent();
                    }
                    let axes = [Vec3::X, Vec3::Y, Vec3::Z]
                        .map(|v| frame.transform_vector3(v).normalize_or_zero());
                    Some((joint, frame.transform_point3(Vec3::ZERO), axes))
                })
                .collect::<Vec<_>>()
            };
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
            for _ in 0..120 {
                app.update();
                if app
                    .world()
                    .get::<Anim>(root)
                    .unwrap()
                    .action
                    .is_some_and(|(_, t)| t >= action.impact())
                {
                    break;
                }
            }
            if landing {
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .set_flight(false, false);
                for _ in 0..12 {
                    app.update();
                }
                let a = app.world().get::<Anim>(root).unwrap();
                assert!(
                    a.flight > 0.0 && a.flight < 0.15,
                    "landing edge {}",
                    a.flight
                );
            }
            assert!(app.world().get::<Anim>(root).unwrap().action.is_some());
            let before = sample(&app);
            let scale = app.world().get::<Rig>(root).unwrap().scale;
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .act(Move::Gesture);
            let clock = app
                .world()
                .get::<Anim>(root)
                .map(|a| (a.time, a.walk, a.flight, a.action))
                .unwrap();
            for pass in 0..3 {
                if pass < 2 {
                    let world = app.world_mut();
                    world.entity_mut(root).insert(animation::PoseRefresh);
                    let mut refresh = Schedule::default();
                    refresh.add_systems(animation::refresh_pose);
                    refresh.run(world);
                    assert_eq!(
                        world
                            .get::<Anim>(root)
                            .map(|a| (a.time, a.walk, a.flight, a.action))
                            .unwrap(),
                        clock
                    );
                } else {
                    app.update();
                }
                for ((joint, old, axes), (actual, current, after)) in
                    before.iter().zip(sample(&app))
                {
                    assert_eq!(*joint, actual);
                    let shift = old.distance(current) / scale;
                    let turn = axes
                        .iter()
                        .zip(after)
                        .map(|(old, new)| old.angle_between(new))
                        .fold(0.0_f32, f32::max);
                    if (pass < 2 && (shift > 0.005 || turn > 0.015)) || (pass == 2 && shift > 0.2) {
                        failures.push(format!("{model:?}/{action:?}/{airborne}/{landing}/{joint:?}/{pass}: {shift:.3}m {turn:.3}rad"));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} signature or landing jumps:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn interrupted_ground_actions_keep_secondary_appendages_continuous() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut failures = Vec::new();
    for (model, action, expected) in [
        (CreatureModel::Unicorn, Move::Strike, &[J::Tail][..]),
        (
            CreatureModel::Hellhound,
            Move::Strike,
            &[J::SecondHead, J::SecondJaw][..],
        ),
        (
            CreatureModel::Salamander,
            Move::Strike,
            &[J::Tail, J::TailTip][..],
        ),
        (
            CreatureModel::BileDemon,
            Move::Strike,
            &[J::FlailL, J::FlailR][..],
        ),
        (CreatureModel::Griffin, Move::Fear, &[J::Tail][..]),
        (
            CreatureModel::DragonWhelp,
            Move::Breath(Accent::Ember),
            &[J::Tail][..],
        ),
        (CreatureModel::Centaur, Move::Strike, &[J::Tail][..]),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        let sample = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            expected
                .iter()
                .filter_map(|&joint| {
                    let id = rig.joint(joint)?;
                    let transform = *world.get::<Transform>(id)?;
                    Some((joint, transform))
                })
                .collect::<Vec<_>>()
        };
        assert!(
            !sample(&app).is_empty(),
            "{model:?} lacks all expected joints"
        );
        for phase in [0.2, action.impact(), 0.65] {
            for replacement in [None, Some(Move::Gesture)] {
                app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
                for _ in 0..120 {
                    app.update();
                    if app
                        .world()
                        .get::<Anim>(root)
                        .unwrap()
                        .action
                        .is_some_and(|(_, t)| t >= phase)
                    {
                        break;
                    }
                }
                assert!(
                    app.world()
                        .get::<Anim>(root)
                        .unwrap()
                        .action
                        .is_some_and(|(mv, t)| mv == action && t >= phase && t < 1.)
                );
                let before = sample(&app);
                {
                    let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                    match replacement {
                        Some(next) => a.act(next),
                        None => a.cancel_action(),
                    };
                }
                let clock = app
                    .world()
                    .get::<Anim>(root)
                    .map(|a| (a.time, a.walk, a.flight, a.action))
                    .unwrap();
                let scale = app.world().get::<Rig>(root).unwrap().scale;
                for pass in 0..2 {
                    let world = app.world_mut();
                    world.entity_mut(root).insert(animation::PoseRefresh);
                    let mut refresh = Schedule::default();
                    refresh.add_systems(animation::refresh_pose);
                    refresh.run(world);
                    assert_eq!(
                        world
                            .get::<Anim>(root)
                            .map(|a| (a.time, a.walk, a.flight, a.action))
                            .unwrap(),
                        clock
                    );
                    for ((joint, old), (actual, next)) in before.iter().zip(sample(&app)) {
                        assert_eq!(*joint, actual);
                        let shift = old.translation.distance(next.translation) / scale;
                        let turn = old.rotation.angle_between(next.rotation);
                        if shift > 0.005 || turn > 0.015 {
                            failures.push(format!("{model:?}/{phase:.2}/{replacement:?}/{joint:?}/{pass}: {shift:.3}m {turn:.3}rad"));
                        }
                    }
                }
                app.update();
                for ((joint, old), (actual, next)) in before.iter().zip(sample(&app)) {
                    assert_eq!(*joint, actual);
                    let shift = old.translation.distance(next.translation) / scale;
                    let turn = old.rotation.angle_between(next.rotation);
                    if shift > 0.12 || turn > 0.30 {
                        failures.push(format!("{model:?}/{phase:.2}/{replacement:?}/{joint:?} first timed frame: {shift:.3}m {turn:.3}rad"));
                    }
                }
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .cancel_action();
                for _ in 0..45 {
                    app.update();
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} secondary articulation jumps:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn moving_death_entry_releases_the_last_presented_stride_without_a_snap() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let mut violations = Vec::new();
    for model in [
        CreatureModel::Human,
        CreatureModel::Orc,
        CreatureModel::Salamander,
        CreatureModel::Emu,
        CreatureModel::Quagga,
        CreatureModel::Hellhound,
        CreatureModel::Centaur,
    ] {
        for motion in [
            DeathMotion::Collapse,
            DeathMotion::Stagger,
            DeathMotion::Dramatic,
        ] {
            for (frames, preroll, delay) in [(33, false, 0.0), (39, false, 0.12), (45, true, 0.0)] {
                let (mut app, root) =
                    animate_look(Look::of(model, 42), frames, |n| Vec3::Z * n as f32 * 0.025);
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                    1.0 / 60.0,
                )));
                let sample = |app: &App| {
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    rig.joints
                        .iter()
                        .enumerate()
                        .filter_map(|(j, id)| Some((j, *world.get::<Transform>((*id)?)?)))
                        .collect::<Vec<_>>()
                };
                let a = app.world().get::<Anim>(root).unwrap();
                assert!(
                    a.speed > 0.2 && a.action.is_none(),
                    "{model:?}: active moving fixture"
                );
                let mut previous = sample(&app);
                let scale = app.world().get::<Rig>(root).unwrap().scale;
                {
                    let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                    a.start_death(motion, preroll);
                    a.death_entry.as_mut().unwrap().impact_delay = delay;
                    a.dead = a
                        .dead
                        .map(|phase| phase - delay / DeathMotion::Collapse.duration());
                }
                let mut past_impact = false;
                for frame in 0..48 {
                    app.update();
                    let now = sample(&app);
                    let phase = app.world().get::<Anim>(root).unwrap().dead.unwrap();
                    if frame == 0 || (phase >= 0.0 && !past_impact) {
                        for ((joint, old), (actual, new)) in previous.iter().zip(&now) {
                            assert_eq!(joint, actual);
                            let turn = old.rotation.angle_between(new.rotation);
                            let shift = old.translation.distance(new.translation) / scale;
                            if turn > 0.25 || shift > 0.065 {
                                violations.push(format!("{model:?}/{motion:?}/{frames}/{preroll}/{delay}/{frame}/joint {joint}: {shift:.3}m {turn:.3}rad"));
                            }
                        }
                    }
                    if phase >= 0.0 {
                        if past_impact {
                            break;
                        }
                        past_impact = true;
                    }
                    previous = now;
                }
                assert!(past_impact, "{model:?}/{motion:?}: death must advance");
            }
        }
    }
    assert!(
        violations.is_empty(),
        "{} moving death jumps:\n{}",
        violations.len(),
        violations.join("\n")
    );
}
