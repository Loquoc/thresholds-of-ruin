use super::*;
use crate::{props::PropMaterials, ActorBody, Game};
use tor_client_3d_model::{Actor, Happening};
use tor_protocol::{AbilityOutcome, ActorTarget, Position};

fn body(app: &mut App, at: Vec3) -> Entity {
    let label = app.world_mut().spawn_empty().id();
    let ring = app.world_mut().spawn_empty().id();
    app.world_mut()
        .spawn((
            ActorBody {
                appearance: crate::creatures::BodyAppearance::new(
                    CreatureModel::Placeholder,
                    None,
                    None,
                ),
                appearance_key: "fixture".into(),
                wearing: Default::default(),
                hostile: false,
                goal: at,
                walk: default(),
                own: false,
                label,
                ring,
                name: String::new(),
                height: 1.0,
            },
            Anim::new(0, at),
        ))
        .id()
}

fn scene(id: &str, name: &str, show_target: bool, disclose_target: bool) -> (App, Entity, Entity) {
    let mut app = App::new();
    let mut materials = Assets::<StandardMaterial>::default();
    let library = PropLibrary::new(PropMaterials::new(&mut materials));
    app.init_resource::<Game>()
        .init_resource::<Assets<Mesh>>()
        .insert_resource(materials)
        .insert_resource(library)
        .add_systems(Update, crate::scene::react);
    let caster = ActorTarget::from_digest([11; 32]);
    let target = ActorTarget::from_digest([12; 32]);
    let caster_entity = body(&mut app, Vec3::ZERO);
    let target_entity = body(&mut app, Vec3::X);
    let mut view = crate::test_support::view(1);
    view.hp = Some((12, 12));
    view.actors = [(caster, 0), (target, 1)]
        .into_iter()
        .filter(|(id, _)| show_target || *id == caster)
        .map(|(id, x)| Actor {
            airborne: false,
            appearance_seed: None,
            gender: None,
            model: CreatureModel::Placeholder,
            wearing: Default::default(),
            attire: Default::default(),
            id,
            name: String::new(),
            description: String::new(),
            position: Position { x, y: 0, z: 0 },
            hostile: false,
            injury: None,
            is_self: id == caster,
        })
        .collect();
    {
        let mut game = app.world_mut().resource_mut::<Game>();
        game.view = Some(view);
        game.actors.insert(caster, caster_entity);
        if show_target {
            game.actors.insert(target, target_entity);
        }
        game.pending.push(
            Happening::Ability {
                caster: Some(caster),
                target: disclose_target.then_some(target),
                id: id.into(),
                name: name.into(),
                outcome: AbilityOutcome::Applied,
                strike: None,
            }
            .into(),
        );
    }
    (app, caster_entity, target_entity)
}

#[test]
fn an_applied_effect_without_a_harm_witness_does_not_invent_a_flinch() {
    let (mut app, caster_entity, target_entity) =
        scene("fixture_support", "Gentle benediction", true, true);
    app.update();
    assert!(
        app.world()
            .get::<Anim>(caster_entity)
            .unwrap()
            .action
            .is_some(),
        "the applied effect must still animate its caster"
    );
    assert!(
        app.world()
            .get::<Anim>(target_entity)
            .unwrap()
            .hurt
            .is_none(),
        "applied is not evidence of damage or an injury change"
    );
}

#[test]
fn an_undisclosed_target_does_not_get_a_fabricated_projectile_endpoint() {
    let (mut app, caster, _) = scene("spark_lance_fire", "Spark Lance (Fire)", false, false);
    app.update();
    assert!(app.world().get::<Anim>(caster).unwrap().action.is_some());
    let mut bolts = app.world_mut().query::<&Bolt>();
    assert_eq!(
        bolts.iter(app.world()).count(),
        0,
        "no target position was disclosed"
    );
}

fn pose(id: &str, name: &str) -> Move {
    let (mut app, caster, _) = scene(id, name, true, true);
    app.update();
    app.world().get::<Anim>(caster).unwrap().action.unwrap().0
}

#[test]
fn renaming_a_disclosed_ability_does_not_change_its_motion_recipe() {
    assert_eq!(
        pose("basic_melee", "Spark Lance (Fire)"),
        pose("basic_melee", "Bind Wounds")
    );
}

#[test]
fn known_techniques_keep_distinct_motions_even_with_the_same_caption() {
    assert_ne!(
        pose("basic_melee", "A technique"),
        pose("bind_wounds", "A technique")
    );
}

#[test]
fn slow_gaze_reaches_the_player_before_the_torch_flashes() {
    let (mut app, _, target) = scene("rogue.confusing_gaze", "Gaze", true, true);
    app.world_mut().get_mut::<ActorBody>(target).unwrap().own = true;
    app.world_mut()
        .resource_mut::<Game>()
        .pending
        .push(Happening::Hurt(ActorTarget::from_digest([12; 32])).into());
    app.init_resource::<Time>()
        .insert_resource(crate::playback::Pace(0.5))
        .add_systems(
            Update,
            (effects, crate::camera::torch_flicker)
                .chain()
                .after(crate::scene::react),
        );
    let mut bolts = app.world_mut().query::<&Bolt>();
    // Each 100 ms frame advances the presentation by 50 ms. The gaze
    // launches at 500 ms and arrives at 820 ms.
    for frame in 1..=17 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        app.update();
        let game = app.world().resource::<Game>();
        if frame < 17 {
            assert_eq!(bolts.iter(app.world()).count(), 1);
            assert_eq!(game.hurt, 0.0, "early flash on frame {frame}");
        } else {
            assert_eq!(bolts.iter(app.world()).count(), 0);
            assert!((game.hurt - 0.32).abs() < 1e-5);
        }
    }
}

#[test]
fn a_disclosed_harm_witness_animates_at_the_effects_arrival() {
    let (mut app, _, target_entity) = scene("spark_lance_fire", "A technique", true, true);
    let target = ActorTarget::from_digest([12; 32]);
    app.world_mut()
        .resource_mut::<Game>()
        .pending
        .push(Happening::Hurt(target).into());
    app.update();
    assert!(app
        .world()
        .get::<Anim>(target_entity)
        .unwrap()
        .hurt
        .is_some_and(|t| t < -0.32));
    let mut bolts = app.world_mut().query::<&Bolt>();
    assert_eq!(
        bolts.iter(app.world()).count(),
        1,
        "known target keeps its projectile"
    );
}

#[test]
fn an_unfamiliar_technique_keeps_a_neutral_motion_regardless_of_caption() {
    assert_eq!(pose("custom_support", "Spark Lance (Fire)"), Move::Gesture);
    assert_eq!(pose("custom_support", "Bind Wounds"), Move::Gesture);
}

#[test]
fn fey_theft_uses_the_filch_pose_without_inventing_an_item_or_hit_cue() {
    for id in ["filch_charm", "filch_gold"] {
        let (mut app, caster, target) = scene(id, "A technique", true, true);
        app.update();
        assert_eq!(
            app.world().get::<Anim>(caster).unwrap().action.unwrap().0,
            Move::Filch
        );
        assert!(app.world().get::<Anim>(target).unwrap().hurt.is_none());
        let mut cues = app
            .world_mut()
            .query_filtered::<Entity, Or<(With<Fade>, With<Bolt>, With<Mesh3d>)>>();
        assert_eq!(cues.iter(app.world()).count(), 0);
    }
}

#[test]
fn live_breath_does_not_fabricate_a_path_without_authoritative_geometry() {
    let (mut app, caster, _) = scene("rogue.breath_weapon", "Breath Weapon", true, true);
    app.update();
    assert!(app.world().get::<Anim>(caster).unwrap().action.is_some());
    let mut bolts = app.world_mut().query::<&Bolt>();
    assert_eq!(bolts.iter(app.world()).count(), 0);
}

#[test]
fn authoritative_geometry_renders_without_an_actor_or_a_hidden_gap_connector() {
    use tor_protocol::{EffectAppearance, EffectCue, EffectDelivery, EffectTiming};
    let (mut app, _, _) = scene("fixture", "Fixture", false, false);
    app.world_mut().resource_mut::<Game>().pending = vec![Happening::Effect {
        caster: None,
        source: None,
        ability: None,
        tick: 1,
        timing: EffectTiming::Instant,
        presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Bolt),
        object_model: None,
        delivery: EffectDelivery::Ray,
        cue: EffectCue::Neutral,
        segments: vec![
            vec![Position { x: 0, y: 0, z: 0 }, Position { x: 1, y: 0, z: 0 }],
            vec![Position { x: 5, y: 0, z: 0 }, Position { x: 6, y: 0, z: 0 }],
        ],
    }
    .into()];
    app.update();
    let mut bolts = app.world_mut().query::<&Bolt>();
    assert_eq!(
        bolts.iter(app.world()).count(),
        2,
        "never connect hidden gap"
    );
}

#[test]
fn authoritative_target_effect_replaces_canned_visual_but_keeps_actor_motion() {
    use tor_protocol::{ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectTiming};
    let (mut app, caster_entity, _) = scene("spark_lance_fire", "Spark Lance", true, true);
    app.world_mut().resource_mut::<Game>().pending.push(
        Happening::Effect {
            caster: Some(ActorTarget::from_digest([11; 32])),
            source: None,
            ability: Some(ContentRef {
                id: "spark_lance_fire".into(),
                name: "Spark Lance".into(),
            }),
            tick: 1,
            timing: EffectTiming::Instant,
            presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Flash),
            object_model: None,
            delivery: EffectDelivery::Target,
            cue: EffectCue::Fire,
            segments: vec![vec![Position { x: 1, y: 0, z: 0 }]],
        }
        .into(),
    );
    app.update();
    assert!(app
        .world()
        .get::<Anim>(caster_entity)
        .unwrap()
        .action
        .is_some());
    let mut bolts = app.world_mut().query::<&Bolt>();
    assert_eq!(
        bolts.iter(app.world()).count(),
        0,
        "no guessed caster-to-target path"
    );
    let mut fades = app.world_mut().query::<&Fade>();
    assert_eq!(
        fades.iter(app.world()).count(),
        1,
        "only authoritative target effect"
    );
}

#[test]
fn a_death_waits_for_the_disclosed_flight_that_caused_it() {
    // A fire bolt flies four cells to a kestrel that dies at once: the fall
    // must wait for the bolt, never precede it.
    let mut app = App::new();
    let mut materials = Assets::<StandardMaterial>::default();
    let library = PropLibrary::new(PropMaterials::new(&mut materials));
    app.init_resource::<Game>()
        .init_resource::<Assets<Mesh>>()
        .insert_resource(materials)
        .insert_resource(library)
        .add_systems(Update, crate::scene::react);
    let caster = ActorTarget::from_digest([11; 32]);
    let kestrel = ActorTarget::from_digest([13; 32]);
    let caster_entity = body(&mut app, crate::scene::stand(IVec3::ZERO));
    let kestrel_entity = body(&mut app, crate::scene::stand(IVec3::new(4, 0, 0)));
    {
        let mut game = app.world_mut().resource_mut::<Game>();
        game.actors.insert(caster, caster_entity);
        game.actors.insert(kestrel, kestrel_entity);
        game.pending.push(
            Happening::Effect {
                caster: Some(caster),
                source: None,
                ability: Some(tor_protocol::ContentRef {
                    id: "fire_bolt".into(),
                    name: "Fire bolt".into(),
                }),
                tick: 10,
                timing: tor_protocol::EffectTiming::Instant,
                presentation: tor_protocol::EffectPresentation::neutral(
                    tor_protocol::EffectAppearance::Bolt,
                ),
                object_model: None,
                delivery: tor_protocol::EffectDelivery::Ray,
                cue: tor_protocol::EffectCue::Fire,
                segments: vec![(0..=4).map(|x| Position { x, y: 0, z: 0 }).collect()],
            }
            .into(),
        );
        game.pending.push(Happening::Died(kestrel).into());
    }
    app.update();
    let travel = 4.0 / MISSILE_CELLS_PER_SECOND as f32;
    let dead = app
        .world()
        .get::<Anim>(kestrel_entity)
        .unwrap()
        .dead
        .unwrap();
    assert!(
        (DeathMotion::Collapse.advance(dead, travel) + 0.35).abs() < 1e-5,
        "death phase {dead} must wait {travel}s for the bolt"
    );
    // A death that follows in a later batch still waits for the flight.
    app.world_mut()
        .resource_mut::<Game>()
        .pending
        .push(Happening::Hurt(kestrel).into());
    app.update();
    let hurt = app
        .world()
        .get::<Anim>(kestrel_entity)
        .unwrap()
        .hurt
        .unwrap();
    assert!(hurt < 0.0, "a later hurt still waits for the bolt");
}

#[test]
fn an_attributed_lethal_hit_does_not_wait_for_a_later_crossing() {
    use tor_protocol::{ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectTiming};

    for attributed in [false, true] {
        let ability = "spark_lance_fire";
        let (mut app, caster_body, victim_body) = scene(ability, "Spark Lance", true, true);
        let caster = ActorTarget::from_digest([11; 32]);
        let victim = ActorTarget::from_digest([12; 32]);
        for (entity, x) in [(caster_body, 0), (victim_body, 4)] {
            app.world_mut().get_mut::<ActorBody>(entity).unwrap().goal =
                crate::scene::stand(IVec3::new(x, 0, 0));
        }
        let bolt = |caster, ability, cells: std::ops::RangeInclusive<i32>| Happening::Effect {
            caster,
            source: None,
            ability,
            tick: 10,
            timing: EffectTiming::Instant,
            presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Bolt),
            object_model: None,
            delivery: EffectDelivery::Ray,
            cue: EffectCue::Fire,
            segments: vec![cells.map(|x| Position { x, y: 0, z: 0 }).collect()],
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let applied = std::mem::take(&mut game.pending).pop().unwrap();
        game.pending.push(
            bolt(
                Some(caster),
                Some(ContentRef {
                    id: ability.into(),
                    name: "Spark Lance".into(),
                }),
                0..=4,
            )
            .into(),
        );
        // An unrelated projectile crosses the same cell later.
        game.pending.push(bolt(None, None, -12..=5).into());
        if attributed {
            game.pending.push(applied);
        }
        // As in scene ingestion, observed harm follows the disclosed combat events.
        game.pending.push(Happening::Died(victim).into());
        game.pending.push(Happening::Hurt(victim).into());
        app.update();

        let world = app.world_mut();
        assert_eq!(world.query::<&Bolt>().iter(world).count(), 2);
        let crossing = world.resource_mut::<Game>().playback.until_struck(victim);
        assert!(
            (crossing - 1.28).abs() < 1e-5,
            "crossing remains available as fallback"
        );
        let motion = Move::for_ability(ability, None);
        let expected = if attributed {
            motion.duration() * motion.impact() + 0.32
        } else {
            1.28
        };
        assert!(
            !attributed || expected + 0.1 < crossing,
            "the causal flight must arrive earlier"
        );
        let anim = world.get::<Anim>(victim_body).unwrap();
        let hurt_at = -anim.hurt.unwrap();
        let death_at = anim.death_entry.unwrap().impact_delay;
        assert!(
            (hurt_at - expected).abs() < 1e-5,
            "attributed={attributed}: hurt at {hurt_at}, expected {expected}"
        );
        assert!(
            (death_at - expected).abs() < 1e-5,
            "attributed={attributed}: death at {death_at}, expected {expected}"
        );
    }
}

#[test]
fn disclosed_bolt_and_griffin_reaction_stay_aligned_across_a_long_frame() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    use tor_protocol::{
        EffectAppearance, EffectCue, EffectDelivery, EffectPresentation, EffectTiming,
    };

    let run = |steps_after_approach: &[u64]| {
        let at = crate::scene::stand(IVec3::new(4, 0, 0));
        let (mut app, griffin) =
            rogue_tests::animate_look(Look::of(CreatureModel::Griffin, 42), 12, |_| at);
        let mut materials = Assets::<StandardMaterial>::default();
        let library = PropLibrary::new(PropMaterials::new(&mut materials));
        app.insert_resource(materials)
            .insert_resource(library)
            .init_resource::<Game>()
            .add_systems(
                Update,
                (crate::scene::react.before(animate), effects.after(animate)),
            );
        let target = ActorTarget::from_digest([13; 32]);
        let caster = ActorTarget::from_digest([11; 32]);
        let caster_entity = body(&mut app, crate::scene::stand(IVec3::ZERO));
        let template = body(&mut app, at);
        let target_body = app
            .world_mut()
            .entity_mut(template)
            .take::<ActorBody>()
            .unwrap();
        app.world_mut().despawn(template);
        app.world_mut().entity_mut(griffin).insert(target_body);
        let mut game = app.world_mut().resource_mut::<Game>();
        game.actors.insert(caster, caster_entity);
        game.actors.insert(target, griffin);
        game.pending.push(
            Happening::Effect {
                caster: Some(caster),
                source: None,
                ability: None,
                tick: 10,
                timing: EffectTiming::Instant,
                presentation: EffectPresentation::neutral(EffectAppearance::Bolt),
                object_model: None,
                delivery: EffectDelivery::Ray,
                cue: EffectCue::Fire,
                segments: vec![(0..=4).map(|x| Position { x, y: 0, z: 0 }).collect()],
            }
            .into(),
        );
        game.pending.push(Happening::Hurt(target).into());
        game.pending.push(Happening::Died(target).into());
        let motion = Move::for_ability("rogue.fear", None);
        app.world_mut().get_mut::<Anim>(griffin).unwrap().action = Some((motion, 0.28));
        let update = |app: &mut App, ms| {
            *app.world_mut().resource_mut::<TimeUpdateStrategy>() =
                TimeUpdateStrategy::ManualDuration(Duration::from_millis(ms));
            app.update();
        };
        update(&mut app, 0);
        let bolt = {
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<Bolt>>()
                .single(world)
                .unwrap()
        };
        for _ in 0..14 {
            update(&mut app, 16);
        }
        let before = app.world().get::<Anim>(griffin).unwrap();
        assert!(app.world().get::<Bolt>(bolt).is_some());
        assert!(before.hurt.unwrap() < 0.0, "no hurt before contact");
        let before_death = before.dead.unwrap();
        for &ms in steps_after_approach {
            update(&mut app, ms);
        }
        assert!(
            app.world().get::<Bolt>(bolt).is_none(),
            "the staged projectile reached the Griffin"
        );
        let anim = app.world().get::<Anim>(griffin).unwrap();
        let wing = app
            .world()
            .get::<Rig>(griffin)
            .unwrap()
            .joint(J::WingL)
            .unwrap();
        let rotation = app.world().get::<Transform>(wing).unwrap().rotation;
        (
            anim.hurt.unwrap(),
            anim.dead.unwrap() - before_death,
            rotation,
        )
    };
    let steady = run(&[16, 16, 16, 16, 16, 16, 16, 8]);
    let hitch = run(&[120]);
    assert!(
        (steady.0 - 0.024).abs() < 0.002,
        "steady impact age {}",
        steady.0
    );
    assert!(
        (hitch.0 - steady.0).abs() < 0.002,
        "at bolt arrival the Griffin's hurt clock was {}s, expected {}s",
        hitch.0,
        steady.0
    );
    assert!(
        (hitch.1 - steady.1).abs() < 0.002,
        "death pre-roll follows the same clock as impact"
    );
    assert!(
        hitch.2.angle_between(steady.2) < 0.002,
        "wing release on impact stays in phase"
    );
}

#[test]
fn flytrap_bite_stays_live_until_a_lethal_bolt_reaches_it() {
    use crate::props::Accent;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    use tor_protocol::{
        EffectAppearance, EffectCue, EffectDelivery, EffectPresentation, EffectTiming,
    };

    let run = |attack: Move, cells: i32, contact_ms: u64, lethal: bool| {
        let at = crate::scene::stand(IVec3::new(cells, 0, 0));
        let (mut app, plant) =
            rogue_tests::animate_look(Look::of(CreatureModel::Flytrap, 42), 12, |_| at);
        let mut materials = Assets::<StandardMaterial>::default();
        let library = PropLibrary::new(PropMaterials::new(&mut materials));
        app.insert_resource(materials)
            .insert_resource(library)
            .init_resource::<Game>()
            .add_systems(
                Update,
                (crate::scene::react.before(animate), effects.after(animate)),
            );
        let target = ActorTarget::from_digest([13; 32]);
        let caster = ActorTarget::from_digest([11; 32]);
        let caster_entity = body(&mut app, crate::scene::stand(IVec3::ZERO));
        let template = body(&mut app, at);
        let actor = app
            .world_mut()
            .entity_mut(template)
            .take::<ActorBody>()
            .unwrap();
        app.world_mut().despawn(template);
        app.world_mut().entity_mut(plant).insert(actor);
        let mut game = app.world_mut().resource_mut::<Game>();
        game.actors.insert(caster, caster_entity);
        game.actors.insert(target, plant);
        game.pending.push(
            Happening::Effect {
                caster: Some(caster),
                source: None,
                ability: None,
                tick: 10,
                timing: EffectTiming::Instant,
                presentation: EffectPresentation::neutral(EffectAppearance::Bolt),
                object_model: None,
                delivery: EffectDelivery::Ray,
                cue: EffectCue::Fire,
                segments: vec![(0..=cells).map(|x| Position { x, y: 0, z: 0 }).collect()],
            }
            .into(),
        );
        game.pending.push(Happening::Hurt(target).into());
        if lethal {
            game.pending.push(Happening::Died(target).into());
        }
        let mut anim = app.world_mut().get_mut::<Anim>(plant).unwrap();
        anim.quiet = true;
        anim.action = Some((attack, 0.10));
        let update = |app: &mut App, ms| {
            *app.world_mut().resource_mut::<TimeUpdateStrategy>() =
                TimeUpdateStrategy::ManualDuration(Duration::from_millis(ms));
            app.update();
        };
        let sample = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(plant).unwrap();
            [J::Neck, J::Torso, J::Head, J::Jaw].map(|joint| {
                world
                    .get::<Transform>(rig.joint(joint).unwrap())
                    .unwrap()
                    .rotation
            })
        };
        update(&mut app, 0);
        let bolt = {
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<Bolt>>()
                .single(world)
                .unwrap()
        };
        // The actual queued death captured the flight; keep the reaction
        // deterministic without overriding that delay or corridor pre-roll.
        if lethal {
            app.world_mut().get_mut::<Anim>(plant).unwrap().death_motion = DeathMotion::Collapse;
        }
        for _ in 1..contact_ms / 16 {
            update(&mut app, 16);
        }
        assert!(app.world().get::<Bolt>(bolt).is_some());
        let before = sample(&app);
        update(&mut app, 16);
        let contact = sample(&app);
        update(&mut app, 16);
        assert!(app.world().get::<Bolt>(bolt).is_none());
        if !lethal {
            assert_eq!(
                app.world().get::<Anim>(plant).unwrap().action.is_some(),
                cells == 4
            );
        }
        update(&mut app, 80);
        [before, contact, sample(&app)]
    };
    for attack in [Move::Strike, Move::Bite(Accent::Teal)] {
        for (cells, contact_ms) in [(4, 320), (8, 640)] {
            let live = run(attack, cells, contact_ms, false);
            let lethal = run(attack, cells, contact_ms, true);
            for (frame, label) in ["before", "at"].into_iter().enumerate() {
                for (joint, (living, dying)) in
                    live[frame].into_iter().zip(lethal[frame]).enumerate()
                {
                    let difference = living.angle_between(dying);
                    assert!(
                        difference < 0.003,
                        "{attack:?}, {cells} cells, joint {joint}: changed {difference} radians {label} impact"
                    );
                }
            }
            assert!(
                lethal[1][3].angle_between(lethal[2][3]) > 0.02,
                "{attack:?}, {cells} cells: the jaw should release from its contact pose after impact"
            );
        }
    }
}

#[test]
fn rattling_blow_lands_one_contact_ring_at_the_end_of_the_windup() {
    let (mut app, caster, target) = scene("rattling_blow", "Rattling Blow", true, true);
    app.world_mut()
        .resource_mut::<Game>()
        .pending
        .push(Happening::Hurt(ActorTarget::from_digest([12; 32])).into());
    app.update();
    let world = app.world_mut();
    assert_eq!(
        world.get::<Anim>(caster).unwrap().action.unwrap().0,
        Move::Heavy
    );
    assert!((world.get::<Anim>(target).unwrap().hurt.unwrap() + 0.495).abs() < 1e-5);
    assert_eq!(
        world.query::<&Fade>().iter(world).count(),
        1,
        "only the low impact ring, not a chest flash, is staged"
    );
}

#[test]
fn rattling_blow_does_not_stage_contact_on_a_miss_or_at_an_undisclosed_target() {
    for disclose in [true, false] {
        let (mut app, caster, target) = scene("rattling_blow", "Rattling Blow", true, disclose);
        if disclose {
            let mut game = app.world_mut().resource_mut::<Game>();
            let Happening::Ability { outcome, .. } = &mut game.pending[0].fact else {
                panic!("expected technique");
            };
            *outcome = AbilityOutcome::Miss;
        }
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world.get::<Anim>(caster).unwrap().action.unwrap().0,
            Move::Heavy
        );
        assert!(world.get::<Anim>(target).unwrap().hurt.is_none());
        assert_eq!(world.query::<&Fade>().iter(world).count(), 0);
    }
}

#[test]
fn a_disclosed_single_cell_bolt_fragment_waits_for_contact() {
    use tor_protocol::{ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectTiming};

    let ability = "spark_lance_fire";
    let contact_fragment = 8..=8;
    for (fragments, travel, linked) in [
        (vec![0..=4, contact_fragment.clone()], 0.64_f32, false),
        (vec![0..=4, contact_fragment.clone()], 0.64_f32, true),
        (vec![contact_fragment], 0.0_f32, false),
    ] {
        let (mut app, _, target_entity) = scene(ability, "Spark Lance", true, true);
        let caster = ActorTarget::from_digest([11; 32]);
        let target = ActorTarget::from_digest([12; 32]);
        app.world_mut()
            .get_mut::<ActorBody>(target_entity)
            .unwrap()
            .goal = crate::scene::stand(IVec3::new(8, 0, 0));
        app.insert_resource(Time::<()>::default());
        let mut game = app.world_mut().resource_mut::<Game>();
        let applied = game.pending.pop().unwrap();
        game.pending.push(
            Happening::Effect {
                caster: linked.then_some(caster),
                source: None,
                ability: linked.then(|| ContentRef {
                    id: ability.into(),
                    name: "Spark Lance".into(),
                }),
                tick: 1,
                timing: EffectTiming::Instant,
                presentation: tor_protocol::EffectPresentation::neutral(EffectAppearance::Bolt),
                object_model: None,
                delivery: EffectDelivery::Ray,
                cue: EffectCue::Fire,
                segments: fragments
                    .into_iter()
                    .map(|run| run.map(|x| Position { x, y: 0, z: 0 }).collect())
                    .collect(),
            }
            .into(),
        );
        if linked {
            game.pending.push(applied);
        }
        game.pending.push(Happening::Hurt(target).into());
        app.update();

        let motion = Move::for_ability(ability, None);
        let expected = travel
            + if linked {
                motion.duration() * motion.impact()
            } else {
                0.0
            };
        let hurt = app
            .world()
            .get::<Anim>(target_entity)
            .unwrap()
            .hurt
            .unwrap();
        let start = -hurt;
        assert!(
            (start - expected).abs() < 1e-5,
            "hurt at {start}, expected {expected}"
        );
        app.add_systems(Update, effects::effects);
        for tick in 1..=((expected / 0.02).ceil() as u32 + 2) {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(20));
            app.update();
            let world = app.world_mut();
            let visible: Vec<_> = world
                .query_filtered::<&Transform, Or<(With<Bolt>, With<Fade>)>>()
                .iter(world)
                .filter(|pose| pose.scale.x > 0.0)
                .map(|pose| pose.translation.x)
                .collect();
            if travel > 0.0 {
                assert!(
                    visible.iter().all(|&x| !(4.01..7.99).contains(&x)),
                    "hidden gap at tick {tick}: {visible:?}"
                );
                let time = tick as f32 * 0.02;
                // Don't assert one side of the float/Duration equality boundary.
                if (time - expected).abs() > 1e-6 {
                    assert_eq!(
                        visible.contains(&8.0),
                        time > expected,
                        "endpoint at tick {tick}"
                    );
                }
            } else if tick == 1 {
                assert_eq!(visible, [8.0], "an isolated no-lead effect is immediate");
            }
        }
    }
}

#[test]
fn a_linked_target_flash_waits_for_cast_contact() {
    use tor_protocol::{
        ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectTiming, Injury,
    };

    let ability = "spark_lance_fire";
    for (linked, form, visible_before, visible_after) in [
        (true, EffectAppearance::Flash, false, true),
        (false, EffectAppearance::Flash, true, false),
        (true, EffectAppearance::StatusIndicator, false, false),
    ] {
        let (mut app, _, victim) = scene(ability, "Spark Lance", true, true);
        let caster = ActorTarget::from_digest([11; 32]);
        let target = ActorTarget::from_digest([12; 32]);
        app.insert_resource(Time::<()>::default());
        let mut game = app.world_mut().resource_mut::<Game>();
        let applied = game.pending.pop().unwrap();
        game.pending.push(
            Happening::Effect {
                caster: linked.then_some(caster),
                source: None,
                ability: linked.then(|| ContentRef {
                    id: ability.into(),
                    name: "Spark Lance".into(),
                }),
                tick: 1,
                timing: EffectTiming::Instant,
                presentation: tor_protocol::EffectPresentation::neutral(form),
                object_model: None,
                delivery: EffectDelivery::Target,
                cue: EffectCue::Neutral,
                segments: vec![vec![Position { x: 1, y: 0, z: 0 }]],
            }
            .into(),
        );
        if linked {
            // The service publishes the target effect before the resolved
            // ability; the scene appends observed harm after outcome events.
            game.pending.push(applied);
            let mut before = game.view.clone().unwrap();
            before
                .actors
                .iter_mut()
                .find(|a| a.id == target)
                .unwrap()
                .injury = Some(Injury::Healthy);
            let mut after = before.clone();
            after
                .actors
                .iter_mut()
                .find(|a| a.id == target)
                .unwrap()
                .injury = Some(Injury::Wounded);
            game.pending.extend(
                tor_client_3d_model::observed_harm(&before, &after)
                    .into_iter()
                    .map(|id| Happening::Hurt(id).into()),
            );
        }
        app.update();
        if linked {
            let hurt = app.world().get::<Anim>(victim).unwrap().hurt.unwrap();
            assert!(
                (hurt + 0.3825).abs() < 1e-6,
                "expected Spark Lance contact, got {hurt}"
            );
        }
        app.add_systems(Update, effects::effects);
        for tick in 1..=20 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(20));
            app.update();
            let world = app.world_mut();
            let visible = world
                .query_filtered::<&Transform, With<Fade>>()
                .iter(world)
                .any(|pose| pose.scale.x > 0.0);
            let expected = if tick == 20 {
                visible_after
            } else {
                visible_before && tick < 15
            };
            // No need to fix rounding at the anonymous fade's expiry boundary.
            if linked || tick != 15 {
                assert_eq!(visible, expected, "linked={linked}, {form:?}, frame {tick}");
            }
            assert_eq!(world.query::<&Bolt>().iter(world).count(), 0);
        }
    }
}

#[test]
fn committed_projectile_owns_one_body_cue_and_the_flight_clock() {
    use tor_client_3d_model::ItemModel;
    use tor_protocol::{
        ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation, EffectTiming,
    };
    for (linked, changed_grip) in [(false, false), (true, false), (false, true)] {
        let (mut app, caster_entity, target_entity) =
            scene("rogue.launch", "Launch", linked, linked);
        let caster = ActorTarget::from_digest([11; 32]);
        let origin = Position { x: 0, y: 0, z: 0 };
        let impact = Position { x: 1, y: 0, z: 0 };
        for (entity, x) in [(caster_entity, 0.0), (target_entity, 1.0)] {
            let mut body = app.world_mut().get_mut::<ActorBody>(entity).unwrap();
            body.goal = Vec3::new(x, -0.5, 0.0);
            if entity == caster_entity {
                body.wearing.weapons[0] = Some(ItemModel::Shortbow);
            }
        }
        let mut fact = Happening::Effect {
            caster: Some(caster),
            source: None,
            ability: Some(ContentRef {
                id: "rogue.launch".into(),
                name: "Launch".into(),
            }),
            tick: 10,
            timing: EffectTiming::Instant,
            presentation: EffectPresentation::neutral(EffectAppearance::Missile),
            object_model: Some(ItemModel::Arrow),
            delivery: EffectDelivery::Projectile,
            cue: EffectCue::Physical,
            segments: vec![vec![origin, impact]],
        };
        let release = {
            let mut game = app.world_mut().resource_mut::<Game>();
            let view = game.view.as_mut().unwrap();
            view.actors[0].wearing.weapons[0] = Some(ItemModel::Shortbow);
            if let Happening::Effect { source, .. } = &mut fact {
                *source = tor_client_3d_model::EffectSource::from_picture(
                    Some(caster),
                    origin,
                    &view.actors,
                );
            }
            crate::presentation::release_for(&fact, IVec3::ZERO).unwrap()
        };
        if changed_grip {
            app.world_mut()
                .get_mut::<ActorBody>(caster_entity)
                .unwrap()
                .wearing
                .weapons[0] = Some(ItemModel::Mace);
        }
        {
            let mut game = app.world_mut().resource_mut::<Game>();
            let ability = game.pending.pop().unwrap();
            game.pending.push(crate::presentation::Event {
                fact,
                release: Some(release),
            });
            if linked {
                game.pending.push(ability);
            }
        }
        app.update();
        let anim = app.world().get::<Anim>(caster_entity).unwrap();
        if changed_grip {
            assert!(
                anim.action.is_none(),
                "changed launcher must not be animated"
            );
        } else {
            assert_eq!(anim.action, Some((release.motion, 0.0)));
            assert_eq!(anim.target_yaw, Some(std::f32::consts::FRAC_PI_2));
        }
        let world = app.world_mut();
        assert_eq!(world.query::<&Bolt>().iter(world).count(), 1);
        let mut game = world.resource_mut::<Game>();
        assert!((game.playback.until_struck(caster) - release.lead()).abs() < 1e-6);
        if linked {
            let target = ActorTarget::from_digest([12; 32]);
            let expected = release.lead() + (1.0 / MISSILE_CELLS_PER_SECOND) as f32;
            assert!((game.playback.until_struck(target) - expected).abs() < 1e-6);
        }
        assert!(!game.playback.drained());
    }
}
