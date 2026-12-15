//! Plane shifting, stays, returns and the plane movement mode, through the
//! public action and setup boundaries.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

use tor_world::{Direction, Extent, Location, Overlap, PlaneId, Position, Region, RegionId, World};

use super::*;
use crate::checkpoint::SharedState;
use crate::{Action, Game, GameError, OutcomeKind};

const ETHEREAL: PlaneId = PlaneId(1);

fn cell(region: u64, x: i32, y: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y, z: 0 },
    }
}

fn spec(glide: Option<i32>) -> PlaneSpec {
    PlaneSpec {
        name: "ethereal".into(),
        mysterious: "a grey mist".into(),
        revealed: "the Ethereal Plane".into(),
        channels: vec![ChannelSpec {
            to: PlaneId::MATERIAL,
            range: 12,
        }],
        cross_plane_reach: vec![crate::content_ids::SpeciesId::new("unit_subject").unwrap()],
        glide: glide.map(|dc| GlideRule {
            skill: crate::attributes::Skill::Discipline,
            dc,
        }),
    }
}

/// Material room 1 and Ethereal room 2, 6x4x2 each, the same place over
/// x = 0..=3 only. The Ethereal room has explicit zero gravity.
fn game(glide: Option<i32>) -> (Game, ActorId) {
    let region = |id| Region {
        id: RegionId(id),
        name: format!("room {id}"),
        bounds: Extent::new(6, 4, 2).unwrap(),
    };
    let world = World::new(vec![region(1), region(2)], vec![]).unwrap();
    let mut game = Game::new(world, 42, crate::test_creatures::content());
    game.install_planes(BTreeMap::from([(ETHEREAL, spec(glide))]))
        .unwrap();
    game.set_region_plane(RegionId(2), ETHEREAL).unwrap();
    game.world.set_gravity(RegionId(2), [0, 0, 0]).unwrap();
    game.add_overlap(Overlap {
        from: RegionId(1),
        min: Position { x: 0, y: 0, z: 0 },
        max: Position { x: 3, y: 3, z: 1 },
        to: RegionId(2),
        origin: Position { x: 0, y: 0, z: 0 },
        rotation: 0,
        scale: 1,
    })
    .unwrap();
    let actor = game
        .spawn_actor(cell(1, 1, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    (game, actor)
}

fn place(game: &Game, actor: ActorId) -> Option<Location> {
    game.actors.get(&actor).map(|a| a.location)
}

fn creature(game: &mut Game, actor: ActorId) {
    crate::test_creatures::configure(game, actor, "party", crate::test_creatures::species());
}

#[test]
fn a_shift_moves_to_the_counterpart_records_home_and_returns_by_action() {
    let (mut game, actor) = game(Some(0));
    let shifted = game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    assert_eq!(
        shifted,
        ShiftResult::Shifted {
            from: cell(1, 1, 1),
            to: cell(2, 1, 1)
        }
    );
    assert_eq!(game.actor_plane(actor), Some(ETHEREAL));
    assert_eq!(
        game.plane_stay(actor),
        Some(PlaneStay {
            home: PlaneId::MATERIAL,
            returns: ReturnPolicy::Action,
            expires_at: None,
        })
    );
    let outcome = game.act(actor, Action::ReturnPlane).unwrap();
    assert_eq!(
        outcome.kind,
        OutcomeKind::PlaneReturned {
            from: cell(2, 1, 1),
            to: cell(1, 1, 1)
        }
    );
    // A return is an ordinary timed action.
    assert_eq!(outcome.next_tick, 100);
    assert_eq!(place(&game, actor), Some(cell(1, 1, 1)));
    assert_eq!(game.plane_stay(actor), None);
    // Home again: there is nothing to return from.
    assert_eq!(
        game.act(actor, Action::ReturnPlane).unwrap_err(),
        GameError::NoPlaneReturn
    );
}

#[test]
fn shifts_without_a_counterpart_or_room_are_rejected_and_move_nothing() {
    let (mut game, actor) = game(Some(0));
    // Outside the overlap's volume there is no counterpart.
    game.teleport(actor, cell(1, 5, 1)).unwrap();
    assert_eq!(
        game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap(),
        ShiftResult::Blocked
    );
    assert_eq!(place(&game, actor), Some(cell(1, 5, 1)));
    assert_eq!(game.plane_stay(actor), None);
    // An occupied counterpart blocks the shift too.
    game.teleport(actor, cell(1, 2, 2)).unwrap();
    let other = game
        .spawn_actor(cell(2, 2, 2), NonZeroU64::new(100).unwrap())
        .unwrap();
    assert_eq!(
        game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap(),
        ShiftResult::Blocked
    );
    assert_eq!(place(&game, actor), Some(cell(1, 2, 2)));
    assert_eq!(place(&game, other), Some(cell(2, 2, 2)));
    // Shifting to the plane one is already on is not a shift.
    assert_eq!(
        game.shift_actor(other, ShiftRequest::to(ETHEREAL)).unwrap(),
        ShiftResult::Blocked
    );
}

#[test]
fn a_return_into_solid_material_is_rejected_without_spending_time() {
    let (mut game, actor) = game(Some(0));
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    game.world.set_wall(cell(1, 1, 1), true).unwrap();
    assert_eq!(
        game.act(actor, Action::ReturnPlane).unwrap_err(),
        GameError::PlaneShiftBlocked
    );
    assert_eq!(place(&game, actor), Some(cell(2, 1, 1)));
    assert_eq!(game.tick(), 0);
    assert!(game.plane_stay(actor).is_some());
}

#[test]
fn expiry_only_stays_end_at_the_next_boundary_after_their_duration() {
    let (mut game, actor) = game(Some(0));
    game.shift_actor(
        actor,
        ShiftRequest {
            plane: ETHEREAL,
            returns: ReturnPolicy::ExpiryOnly,
            duration: NonZeroU64::new(150),
            reveals: false,
        },
    )
    .unwrap();
    assert_eq!(
        game.act(actor, Action::ReturnPlane).unwrap_err(),
        GameError::NoPlaneReturn
    );
    game.act(actor, Action::Wait).unwrap();
    // Tick 0: the first wait's boundary is before expiry.
    assert_eq!(game.actor_plane(actor), Some(ETHEREAL));
    game.act(actor, Action::Wait).unwrap();
    // Tick 100: still before expiry at 150.
    assert_eq!(game.actor_plane(actor), Some(ETHEREAL));
    game.act(actor, Action::Wait).unwrap();
    // Tick 200: past expiry, so the forced return happened.
    assert_eq!(game.actor_plane(actor), Some(PlaneId::MATERIAL));
    assert_eq!(game.plane_stay(actor), None);
}

#[test]
fn a_blocked_forced_return_keeps_the_stay_and_retries() {
    let (mut game, actor) = game(Some(0));
    game.shift_actor(
        actor,
        ShiftRequest {
            plane: ETHEREAL,
            returns: ReturnPolicy::None,
            duration: NonZeroU64::new(1),
            reveals: false,
        },
    )
    .unwrap();
    game.world.set_wall(cell(1, 1, 1), true).unwrap();
    game.act(actor, Action::Wait).unwrap();
    game.act(actor, Action::Wait).unwrap();
    assert_eq!(game.actor_plane(actor), Some(ETHEREAL));
    assert!(game.plane_stay(actor).is_some());
    game.world.set_wall(cell(1, 1, 1), false).unwrap();
    game.act(actor, Action::Wait).unwrap();
    assert_eq!(game.actor_plane(actor), Some(PlaneId::MATERIAL));
}

#[test]
fn the_plane_movement_mode_lets_walkers_move_unsupported_after_a_check() {
    // Without a movement mode, zero gravity strands a walker.
    let (mut stranded, actor) = game(None);
    creature(&mut stranded, actor);
    stranded
        .shift_actor(actor, ShiftRequest::to(ETHEREAL))
        .unwrap();
    assert_eq!(
        stranded
            .act(actor, Action::Move(Direction::East))
            .unwrap_err(),
        GameError::StepNeedsSupport
    );

    // An easy check always passes.
    let (mut easy, actor) = game(Some(0));
    creature(&mut easy, actor);
    easy.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let before = crate::diagnostics::work_counts().plane_glide_checks;
    let moved = easy.act(actor, Action::Move(Direction::East)).unwrap();
    assert!(matches!(moved.kind, OutcomeKind::Moved { .. }));
    assert_eq!(place(&easy, actor), Some(cell(2, 2, 1)));
    assert_eq!(
        crate::diagnostics::work_counts().plane_glide_checks,
        before + 1
    );

    // An impossible check always fails: time passes, the actor stays put.
    let (mut hard, actor) = game(Some(crate::planes::MAX_PLANE_DC));
    creature(&mut hard, actor);
    hard.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let failed = hard.act(actor, Action::Move(Direction::East)).unwrap();
    assert_eq!(failed.kind, OutcomeKind::Waited);
    assert_eq!(place(&hard, actor), Some(cell(2, 1, 1)));
    assert!(failed.next_tick > 0);
}

#[test]
fn overlap_groups_are_active_and_loaded_together() {
    let (game, _) = game(Some(0));
    let settled = game.settle_region_transition(&crate::streaming::RegionTransition {
        active: BTreeSet::from([RegionId(1)]),
        loaded: BTreeSet::from([RegionId(1)]),
    });
    assert!(settled.active.contains(&RegionId(2)));
    assert!(settled.loaded.contains(&RegionId(2)));
}

#[test]
fn plane_state_round_trips_and_single_plane_games_save_none() {
    let (mut game, actor) = game(Some(15));
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let json = serde_json::to_value(&snapshot).unwrap();
    assert!(json.get("planes").is_some());
    let restored = Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
    assert_eq!(restored.plane_stay(actor), game.plane_stay(actor));
    assert_eq!(restored.actor_plane(actor), Some(ETHEREAL));
    assert_eq!(restored.world.overlaps(), game.world.overlaps());

    let mut plain = Game::two_room(42, crate::test_creatures::content());
    plain
        .spawn_actor(cell(1, 1, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    let json = serde_json::to_value(plain.checkpoint(&mut SharedState::default())).unwrap();
    assert!(json.get("planes").is_none());
}

#[test]
fn plane_rules_reject_malformed_declarations() {
    let (mut game, _) = game(Some(0));
    for bad in [
        BTreeMap::from([(PlaneId::MATERIAL, spec(None))]),
        BTreeMap::from([(
            ETHEREAL,
            PlaneSpec {
                name: "material".into(),
                mysterious: String::new(),
                revealed: String::new(),
                glide: None,
                channels: Vec::new(),
                cross_plane_reach: Vec::new(),
            },
        )]),
        BTreeMap::from([(ETHEREAL, spec(Some(MAX_PLANE_DC + 1)))]),
        BTreeMap::from([(PlaneId(1), spec(None)), (PlaneId(2), spec(None))]),
    ] {
        assert_eq!(game.install_planes(bad), Err(GameError::InvalidLocation));
    }
    assert_eq!(game.plane_by_name("ethereal"), Some(ETHEREAL));
    assert_eq!(game.plane_by_name("material"), Some(PlaneId::MATERIAL));
    assert_eq!(game.plane_name(ETHEREAL), Some("ethereal"));
}

#[test]
fn two_cell_bodies_glide_in_zero_gravity() {
    let (mut game, actor) = game(Some(0));
    game.world.set_gravity(RegionId(1), [0, 0, -1]).unwrap();
    game.set_body(
        actor,
        crate::BodySpec {
            cells: vec![[0, 0, 0], [0, 0, 1]],
            eye: [0, 0, 1],
            mass: 80,
        },
    )
    .unwrap();
    creature(&mut game, actor);
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let moved = game.act(actor, Action::Move(Direction::West));
    assert!(moved.is_ok(), "{moved:?}");
}

#[test]
fn the_channel_shows_the_material_plane_from_the_counterpart_eye() {
    let (mut game, actor) = game(Some(0));
    let walker = game
        .spawn_actor(cell(1, 3, 2), NonZeroU64::new(100).unwrap())
        .unwrap();
    creature(&mut game, walker);
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let views = game.plane_channel_views(actor);
    assert_eq!(views.len(), 1);
    let view = &views[0];
    assert_eq!(view.plane, PlaneId::MATERIAL);
    // Every echo cell is a material cell, relative to the observer's feet.
    assert!(view.cells.iter().all(|c| c.location.region == RegionId(1)));
    assert!(view
        .cells
        .iter()
        .any(|c| c.location == cell(1, 1, 1) && c.offset == Position { x: 0, y: 0, z: 0 }));
    // The material walker is seen across the planes, two east and one north.
    assert!(
        view.actors
            .iter()
            .any(|a| a.actor == walker && a.offset == Position { x: 2, y: 1, z: 0 }),
        "{:?}",
        view.actors
    );
    // A material observer has no channel in this fixture.
    assert!(game.plane_channel_views(walker).is_empty());
}

#[test]
fn an_eye_inside_solid_material_sees_nothing_of_it() {
    let (mut game, actor) = game(Some(0));
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    game.world.set_wall(cell(1, 1, 1), true).unwrap();
    let views = game.plane_channel_views(actor);
    assert!(views[0].cells.is_empty());
}

#[test]
fn plane_knowledge_changes_the_description_and_survives_saves() {
    let game_fixture = game;
    let (mut game, actor) = game_fixture(Some(0));
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let seen = game.plane_observation(actor).unwrap();
    assert!(!seen.known);
    assert_eq!(seen.description, "a grey mist");
    assert_eq!(seen.echoes[0].2, "the material world");
    assert!(game.reveal_plane(actor, ETHEREAL));
    assert!(!game.reveal_plane(actor, ETHEREAL), "already known");
    let known = game.plane_observation(actor).unwrap();
    assert!(known.known);
    assert_eq!(known.description, "the Ethereal Plane");
    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let restored = Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
    assert!(restored.knows_plane(actor, ETHEREAL));

    // A revealing shift teaches the plane on arrival.
    let (mut taught, other) = game_fixture(Some(0));
    taught
        .shift_actor(
            other,
            ShiftRequest {
                reveals: true,
                ..ShiftRequest::to(ETHEREAL)
            },
        )
        .unwrap();
    assert!(taught.knows_plane(other, ETHEREAL));
}

#[test]
fn a_cross_plane_striker_reaches_what_it_sees_and_glimpses_let_victims_strike_back() {
    let (mut game, ghost) = game(Some(0));
    creature(&mut game, ghost);
    game.shift_actor(ghost, ShiftRequest::to(ETHEREAL)).unwrap();
    // A material creature standing beside the ghost's counterpart.
    let victim = game
        .spawn_actor(cell(1, 2, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(
        &mut game,
        victim,
        "villagers",
        crate::test_creatures::species(),
    );
    assert!(game.reaches_across(ghost));
    assert!(
        !game.reaches_across(victim),
        "the material plane grants no reach"
    );
    // The ghost perceives the victim as if it stood at its counterpart.
    let seen = game.observe(ghost).unwrap();
    assert!(seen
        .visible_actors
        .iter()
        .any(|row| row.id == victim && row.location == cell(2, 2, 1)));
    assert!(game.attack_available(ghost, victim));
    // Give this projection fixture a distinctive visible body. It is not
    // a configured species choice, so remove it before checkpointing.
    let female = Some(crate::creatures::Gender::Female);
    game.actors.get_mut(&ghost).unwrap().birth_gender = female;
    // The victim can neither see nor strike the ghost yet.
    assert!(!game
        .observe(victim)
        .unwrap()
        .visible_actors
        .iter()
        .any(|row| row.id == ghost));
    assert!(!game.attack_available(victim, ghost));
    // A glimpse lets it, until the ghost next acts.
    assert!(game.open_glimpse(victim, ghost));
    let glimpse = game.observe(victim).unwrap();
    let ghost_row = glimpse
        .visible_actors
        .iter()
        .find(|row| row.id == ghost && row.location == cell(1, 1, 1))
        .expect("the glimpse discloses the real ghost");
    assert_eq!(ghost_row.gender, female);
    game.actors.get_mut(&ghost).unwrap().birth_gender = None;
    assert!(game.attack_available(victim, ghost));
    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let restored = Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
    assert!(restored.glimpses(victim, ghost), "glimpses are saved");
    game.close_glimpses_of(ghost);
    assert!(!game.glimpses(victim, ghost));
    assert!(!game.attack_available(victim, ghost));
    // Across planes the same place is contact: nothing stops a ghost from
    // standing where its victim's counterpart stands.
    game.teleport(victim, cell(1, 1, 1)).unwrap();
    assert!(game.attack_available(ghost, victim));
    assert!(game.attack_available_in_scene(ghost, victim, &[]));
}

#[test]
fn only_magical_weapons_harm_across_the_planes() {
    use crate::abilities::FrozenWeaponSelection;
    let (mut game, ghost) = game(Some(0));
    creature(&mut game, ghost);
    game.shift_actor(ghost, ShiftRequest::to(ETHEREAL)).unwrap();
    let victim = game
        .spawn_actor(cell(1, 2, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    creature(&mut game, victim);
    // The ghost reaches across by its nature; any weapon of its harms.
    assert!(!game.strike_intangible(ghost, victim, &FrozenWeaponSelection::Natural));
    // A glimpsing victim's bare hands pass through the ghost.
    assert!(game.strike_intangible(victim, ghost, &FrozenWeaponSelection::Natural));
    // On one plane nothing is intangible.
    assert!(!game.strike_intangible(victim, victim, &FrozenWeaponSelection::Natural));
    let plain = game
        .place_item(
            cell(1, 4, 1),
            "item.weapon.dagger".parse().unwrap(),
            "dagger".into(),
        )
        .unwrap();
    let cold_iron = game
        .place_item(
            cell(1, 4, 2),
            "item.weapon.cold-iron".parse().unwrap(),
            "cold iron".into(),
        )
        .unwrap();
    let enchanted = game
        .place_item(
            cell(1, 5, 2),
            "item.weapon.blade".parse().unwrap(),
            "blade".into(),
        )
        .unwrap();
    game.items.edit(cold_iron, |item| {
        let mut spec = (*item.spec).clone();
        spec.magical = true;
        item.spec = tor_world::Shared::new(spec);
    });
    game.items
        .edit(enchanted, |item| item.condition.hit_enchantment = 1);
    assert!(!game.is_magical(plain));
    assert!(game.is_magical(cold_iron), "authored magical");
    assert!(
        game.is_magical(enchanted),
        "an enchantment counts, known or not"
    );
}

#[test]
fn plane_channel_and_empty_shadow_counters_record_actual_work() {
    let (mut game, actor) = game(Some(0));
    creature(&mut game, actor);
    let bystander = game
        .spawn_actor(cell(1, 3, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    creature(&mut game, bystander);

    // On the material plane (no outgoing channels), observing records no channel work.
    let before = crate::diagnostics::work_counts();
    let material_views = game.plane_channel_views(actor);
    let after = crate::diagnostics::work_counts();
    assert!(material_views.is_empty());
    assert_eq!(after.plane_channel_cells, before.plane_channel_cells);
    assert_eq!(
        after.plane_channel_actor_scans,
        before.plane_channel_actor_scans
    );

    // On the Ethereal plane (with a mirror channel to material), channel cells
    // and scanned actors are counted accurately.
    game.shift_actor(actor, ShiftRequest::to(ETHEREAL)).unwrap();
    let before = crate::diagnostics::work_counts();
    let views = game.plane_channel_views(actor);
    let after = crate::diagnostics::work_counts();
    assert_eq!(views.len(), 1);
    assert_eq!(
        after.plane_channel_cells - before.plane_channel_cells,
        views[0].cells.len()
    );
    assert!(!views[0].cells.is_empty());
    assert!(after.plane_channel_actor_scans > before.plane_channel_actor_scans);

    // Empty-slice fast path records its own build counter.
    let before = crate::diagnostics::work_counts();
    let meta = Region {
        id: RegionId(99),
        name: "Shadow".into(),
        bounds: Extent::new(4, 4, 2).unwrap(),
    };
    let _record = crate::RegionRecord::from_empty_slice(
        tor_world::RegionSlice::empty_box(meta, Some([0, 0, 0]), true).unwrap(),
    );
    let after = crate::diagnostics::work_counts();
    assert_eq!(
        after.plane_empty_shadow_builds - before.plane_empty_shadow_builds,
        1
    );
}

#[test]
fn channel_queries_filter_by_target_plane_and_avoid_duplicate_observation_passes() {
    let (mut game, ghost) = game(Some(0));
    creature(&mut game, ghost);
    game.shift_actor(ghost, ShiftRequest::to(ETHEREAL)).unwrap();

    // One material bystander (on channel.to, inside overlap) and two extra
    // Ethereal peers (same plane as ghost) plus one material actor outside the overlap.
    let victim = game
        .spawn_actor(cell(1, 3, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    creature(&mut game, victim);
    for x in [4, 5] {
        let peer = game
            .spawn_actor(cell(2, x, 1), NonZeroU64::new(100).unwrap())
            .unwrap();
        creature(&mut game, peer);
    }

    // plane_channel_views scans only actors on channel.to (victim), never same-plane peers.
    let before = crate::diagnostics::work_counts();
    let views = game.plane_channel_views(ghost);
    let after = crate::diagnostics::work_counts();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].actors.len(), 1);
    assert_eq!(views[0].actors[0].actor, victim);
    assert_eq!(
        after.plane_channel_actor_scans - before.plane_channel_actor_scans,
        1,
        "only actors on the channel's target plane are scanned"
    );

    // observe() reuses view.plane echoes rather than running plane_channel_views twice.
    let before = crate::diagnostics::work_counts();
    let observed = game.observe(ghost).unwrap();
    let after = crate::diagnostics::work_counts();
    assert!(observed.visible_actors.iter().any(|seen| seen.id == victim));
    assert_eq!(
        after.plane_channel_cells - before.plane_channel_cells,
        views[0].cells.len(),
        "observe must project channel cells once, not twice"
    );
    assert_eq!(
        after.plane_channel_actor_scans - before.plane_channel_actor_scans,
        1
    );

    // Single-subject cross_plane_sees_actor does zero channel cell materialization
    // and probes only the single target.
    let before = crate::diagnostics::work_counts();
    let disclosure = game.actor_disclosure(ghost, victim).unwrap();
    let after = crate::diagnostics::work_counts();
    assert_eq!(disclosure, crate::perception::ActorDisclosure::Creature);
    assert_eq!(after.plane_channel_cells, before.plane_channel_cells);
    assert_eq!(
        after.plane_channel_actor_scans - before.plane_channel_actor_scans,
        1
    );

    // cross_plane_perceived_actors matches cross_plane_rows without building ChannelCells.
    let before = crate::diagnostics::work_counts();
    let perceived = game.cross_plane_perceived_actors(ghost);
    let after = crate::diagnostics::work_counts();
    assert_eq!(perceived, vec![victim]);
    assert_eq!(after.plane_channel_cells, before.plane_channel_cells);
    assert_eq!(
        after.plane_channel_actor_scans - before.plane_channel_actor_scans,
        1
    );

    // A material actor outside the overlap box (x=5 > 3) has no counterpart on Ethereal.
    let outside = game
        .spawn_actor(cell(1, 5, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    creature(&mut game, outside);
    assert_eq!(
        game.actor_disclosure(ghost, outside).unwrap(),
        crate::perception::ActorDisclosure::Hidden
    );
    assert_eq!(game.cross_plane_perceived_actors(ghost), vec![victim]);
}

#[test]
fn a_glimpse_affects_its_observer_without_publishing_actors() {
    let (mut game, ghost) = game(Some(0));
    creature(&mut game, ghost);
    game.shift_actor(ghost, ShiftRequest::to(ETHEREAL)).unwrap();
    let victim = game
        .spawn_actor(cell(1, 2, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(
        &mut game,
        victim,
        "villagers",
        crate::test_creatures::species(),
    );
    game.note_observer_footprints([victim]).unwrap();
    let before = game.clone();
    assert!(game.open_glimpse(victim, ghost));
    assert!(
        game.actors.shares_actor_payload(&before.actors, victim)
            && game.actors.shares_actor_payload(&before.actors, ghost),
        "the glimpse lives outside actor payloads"
    );
    assert!(game
        .observe(victim)
        .unwrap()
        .visible_actors
        .iter()
        .any(|row| row.id == ghost));
    // Cross-plane perception reaches beyond footprints, so planes prove
    // nothing unaffected.
    assert_eq!(game.affected_observers(&before, &[victim]), vec![victim]);
}
