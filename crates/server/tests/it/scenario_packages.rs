use crate::support;
use std::path::Path;
use tor_server::{scenario_package, Engine};

fn copied_package() -> tempfile::TempDir {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
    let temp = tempfile::tempdir().unwrap();
    support::copy_package(&root, temp.path());
    temp
}

#[test]
fn combat_fixtures_declare_owned_builds_without_flat_profiles() {
    let mut builds = 0;
    let mut cave_rats = 0;
    for path in support::all_packages() {
        let name = path.file_name().unwrap().to_str().unwrap();
        let scenario = scenario_package::load(&path, 42, None, false).unwrap();
        let package = scenario.package.as_ref().unwrap();
        let catalog = package
            .manifest
            .creatures
            .compile(package.rules().unwrap())
            .unwrap();
        let mut check = |creature: Option<&tor_server::creature_authoring::BuildSpec>| {
            if let Some(source) = creature {
                let build = catalog.prepare(source).unwrap().instantiate(42).unwrap();
                assert!(build.ledger().total_hd() > tor_simulation::HdCount(0));
                if name == "generated-filler" && source.species == "cave_rat" {
                    cave_rats += 1;
                    let derived = build.derive().unwrap();
                    assert_eq!(
                        derived.kind,
                        tor_simulation::content_ids::TypeId::new("animal").unwrap()
                    );
                    assert_eq!(
                        derived.selected_attack.attack.skill(),
                        tor_simulation::attributes::Skill::LightWeaponry
                    );
                    assert!(derived.anatomy.slots.is_empty());
                    assert_eq!(derived.maximum_health, 8);
                }
                builds += 1;
            }
        };
        for character in &package.manifest.characters {
            check(character.creature.as_ref());
        }
        for archetype in package.manifest.archetypes.values() {
            check(archetype.creature.as_ref());
        }
        for region in package.region_defs().unwrap() {
            for actor in &region.actors {
                check(actor.creature.as_ref());
            }
        }
    }
    assert!(builds > 0, "owned-build validation must be exercised");
    assert!(
        cave_rats > 0,
        "the cave-rat semantic fixture must remain covered"
    );
}

#[test]
fn all_converted_packages_have_current_validation_and_start_without_wizard() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/tests");
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let scenario = scenario_package::load(&path, 42, None, false)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let actor = scenario.package.as_ref().unwrap().selected;
        let engine = Engine::memory(scenario).unwrap();
        assert!(
            !engine
                .state(tor_protocol::ActorId(actor))
                .unwrap()
                .wizard_game
        );
        assert_eq!(engine.scenario_validation(), Some(true));
    }
}

#[test]
fn selecting_character_omits_other_inventory_and_resolves_zone_theme_replacement() {
    let temp = copied_package();
    edit(
        temp.path(),
        "scenario.toml",
        "characters = [",
        "characters = [{ id = 7, anchor = \"2/landing\", turn_ticks = 50 }, ",
    );
    edit(
        temp.path(),
        "regions",
        "\"archetype\" = \"tablet\"",
        "\"archetype\" = \"tablet\", carried_by = 7",
    );
    scenario_package::validate(temp.path()).unwrap();
    let scenario = scenario_package::load(temp.path(), 42, Some(7), false).unwrap();
    assert_eq!(
        scenario.package.as_ref().unwrap().region_themes(1).unwrap(),
        &["stone"]
    );
    let engine = Engine::memory(scenario).unwrap();
    assert_eq!(engine.actors(), vec![tor_protocol::ActorId(7)]);
    assert_eq!(
        engine
            .state(tor_protocol::ActorId(7))
            .unwrap()
            .observation
            .inventory
            .len(),
        1
    );
    let other =
        Engine::memory(scenario_package::load(temp.path(), 42, None, false).unwrap()).unwrap();
    assert_eq!(other.actors(), vec![tor_protocol::ActorId(1)]);
    assert!(scenario_package::load(temp.path(), 42, Some(999), false).is_err());
    edit(
        temp.path(),
        "scenario.toml",
        "\"entry\" = {  }",
        "\"entry\" = { themes = [\"moss\"] }",
    );
    scenario_package::validate(temp.path()).unwrap();
    let scenario = scenario_package::load(temp.path(), 42, None, false).unwrap();
    let package = scenario.package.as_ref().unwrap();
    assert_eq!(package.region_themes(1).unwrap(), &["moss"]);
    assert_eq!(package.region_themes(2).unwrap(), &["stone"]);
}

/// Edit the manifest, or with `file` "regions", the region file holding `from`.
fn edit(dir: &Path, file: &str, from: &str, to: &str) {
    if file == "regions" {
        return support::edit_region(dir, from, to);
    }
    let path = dir.join(file);
    let before = std::fs::read_to_string(&path).unwrap();
    assert!(before.contains(from), "Missing test edit: {from}");
    std::fs::write(path, before.replace(from, to)).unwrap();
}

#[test]
fn invalid_references_geometry_versions_and_unsupported_mechanics_have_diagnostics() {
    for (file, from, to, expected) in [
        (
            "scenario.toml",
            "version = \"1.1\"",
            "version = \"latest\"",
            "major.minor",
        ),
        (
            "scenario.toml",
            "rules.toml",
            "missing.toml",
            "missing.toml",
        ),
        ("scenario.toml", "1/start", "1/missing", "anchor"),
        ("regions", "size = [6, 3, 2]", "size = [0, 3, 2]", "bounds"),
        (
            "regions",
            "size = [6, 3, 2]",
            "size = [6, 3, 2]\nlighting = [{at=[99,0,0],lit=true}]",
            "lighting",
        ),
        (
            "regions",
            "size = [6, 3, 2]",
            "size = [6, 3, 2]\nlighting = [{at=[1,1,0],lit=true},{at=[1,1,0],lit=false}]",
            "lighting",
        ),
        ("regions", "2/landing", "999/landing", "anchor"),
        (
            "regions",
            "\"archetype\" = \"tablet\"",
            "\"archetype\" = \"missing\"",
            "archetype",
        ),
        // Every declared body names its eye cell, and it must be a body cell.
        ("scenario.toml", "eye = [0,0,1], ", "", "eye"),
        (
            "scenario.toml",
            "eye = [0,0,1]",
            "eye = [0,0,2]",
            "eye must be one of its cells",
        ),
        // Doors fit their space and don't leave a walled doorway open above.
        (
            "regions",
            "\"open\" = true, \"height\" = 2",
            "\"open\" = true, \"height\" = 3",
            "at most 2 cells tall",
        ),
        (
            "regions",
            "\"open\" = true, \"height\" = 2",
            "\"open\" = true, \"height\" = 1",
            "shorter than its doorway",
        ),
    ] {
        let temp = copied_package();
        edit(temp.path(), file, from, to);
        let error = scenario_package::validate(temp.path()).unwrap_err();
        assert!(error.message.contains(expected), "{error}");
    }
    {
        let (file, text, expected) = (
            "scenario.toml",
            "\n[scripting]\nscripts = [\"scripts/outcome.luau\"]\n\n[[scripting.hooks]]\non = \"run_started\"\nhandler = \"outcome.start\"\n",
            "a script can win at the run's start",
        );
        let temp = copied_package();
        std::fs::create_dir_all(temp.path().join("scripts")).unwrap();
        std::fs::write(
            temp.path().join("scripts/outcome.luau"),
            "local outcome = {}\nfunction outcome.start(ctx, facts)\n    ctx:win(ctx:selected())\nend\nreturn outcome\n",
        )
        .unwrap();
        let path = temp.path().join(file);
        let mut data = std::fs::read_to_string(&path).unwrap();
        data.push_str(text);
        let mut manifest: scenario_package::Manifest = toml::from_str(&data).unwrap();
        let definitions: scenario_package::Manifest = toml::from_str(include_str!(
            "../../../../scenarios/tests/interactions/scenario.toml"
        ))
        .unwrap();
        manifest.creatures = definitions.creatures;
        manifest.characters[0].creature = definitions.characters[0].creature.clone();
        std::fs::write(path, toml::to_string(&manifest).unwrap()).unwrap();
        scenario_package::validate(temp.path()).unwrap();
        let scenario = scenario_package::load(temp.path(), 42, None, false).unwrap();
        let engine = Engine::memory(scenario).unwrap();
        assert!(
            !engine
                .state(tor_protocol::ActorId(1))
                .unwrap()
                .observation
                .ready
        );
        assert!(
            engine
                .state(tor_protocol::ActorId(1))
                .unwrap()
                .observation
                .combat
                .unwrap()
                .victory,
            "{expected}"
        );
    }
}

#[test]
fn pinned_inputs_survive_source_edits_and_checkpoint_restart() {
    let temp = copied_package();
    let scenario = scenario_package::load(temp.path(), 42, None, false).unwrap();
    let save = temp.path().join("save.db");
    let policy = tor_server::SavePolicy {
        checkpoint_interval: 1,
        ..Default::default()
    };
    let mut engine = Engine::open_with_policy(&save, scenario, policy.clone()).unwrap();
    let actor = tor_protocol::ActorId(1);
    engine
        .command(
            "test",
            "test",
            actor,
            "wait",
            &engine.branch().clone(),
            tor_server::journal::Command::Act {
                expected_boundary: 0,
                action: tor_server::journal::Action::Wait,
            },
        )
        .unwrap();
    let expected = engine.state(actor).unwrap();
    engine.flush().unwrap();
    drop(engine);
    edit(temp.path(), "scenario.toml", "1/start", "1/missing");
    let engine =
        Engine::open_with_policy(&save, tor_server::Scenario::two_room(999), policy).unwrap();
    assert_eq!(engine.state(actor).unwrap(), expected);
    assert_eq!(engine.scenario_validation(), Some(true));
}

#[test]
fn wizard_lineage_is_independent_of_structural_validation_and_rewind() {
    use tor_server::journal::{Command, Position, WizardOperation};
    let temp = copied_package();
    let scenario = scenario_package::load(temp.path(), 42, None, false).unwrap();
    let mut engine = Engine::memory(scenario).unwrap();
    engine.enable_wizard().unwrap();
    assert_eq!(engine.scenario_validation(), Some(true));
    let actor = tor_protocol::ActorId(1);
    let mut apply = |operation| {
        engine
            .command(
                "wizard",
                "test",
                actor,
                &uuid::Uuid::new_v4().to_string(),
                &engine.branch().clone(),
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    operation,
                },
            )
            .unwrap();
        engine.scenario_validation()
    };
    assert_eq!(
        apply(WizardOperation::SetWall {
            position: Position {
                region: 2,
                x: 0,
                y: 1,
                z: 0
            },
            wall: true
        }),
        Some(false)
    );
    assert_eq!(apply(WizardOperation::Rewind { target: None }), Some(true));
    assert!(engine.state(actor).unwrap().wizard_game);
}

#[test]
fn ordinary_package_has_no_wizard_history_and_rejects_stale_validation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
    let scenario = scenario_package::load(&root, 42, None, false).unwrap();
    let engine = Engine::memory(scenario).unwrap();
    assert!(!engine.state(tor_protocol::ActorId(1)).unwrap().wizard_game);
    let temp = tempfile::tempdir().unwrap();
    support::copy_package(&root, temp.path());
    // A region file edited since validation is refused when its region is
    // built, without reading the rest of the package first.
    let path = temp.path().join("regions/1.toml");
    let mut contents = std::fs::read_to_string(&path).unwrap();
    contents.push_str("\n# authored edit\n");
    std::fs::write(path, contents).unwrap();
    let scenario = scenario_package::load(temp.path(), 42, None, false).unwrap();
    let error = Engine::memory(scenario).unwrap_err();
    assert!(error.message.contains("changed since"), "{error}");
    scenario_package::validate(temp.path()).unwrap();
    assert!(Engine::memory(scenario_package::load(temp.path(), 42, None, false).unwrap()).is_ok());
    // An edited manifest is refused when the package loads.
    let path = temp.path().join("scenario.toml");
    let mut contents = std::fs::read_to_string(&path).unwrap();
    contents.push_str("\n# authored edit\n");
    std::fs::write(path, contents).unwrap();
    assert!(scenario_package::load(temp.path(), 42, None, false).is_err());
}

#[test]
fn an_authored_place_name_is_disclosed_with_its_origin_and_validated() {
    use tor_protocol::{ActorId, PlaceNameOrigin};
    // The minimal example names its rooms.
    let root = support::package("two-room");
    let engine = Engine::memory(scenario_package::load(&root, 42, None, false).unwrap()).unwrap();
    let places = engine.state(ActorId(1)).unwrap().observation.places;
    assert!(places
        .iter()
        .any(|p| p.name == "Entry chamber" && p.origin == PlaceNameOrigin::Authored));
    // A name must be a valid place name.
    let temp = copied_package();
    edit(
        temp.path(),
        "regions",
        "name = \"Gallery\" }",
        "name = \" \" }",
    );
    let error = scenario_package::validate(temp.path()).unwrap_err();
    assert!(error.message.contains("place"), "{error}");
}

#[test]
fn rogue_selected_presets_publish_real_equipped_kits_and_four_ordinary_foes() {
    for selected in [1, 2] {
        let scenario = scenario_package::load(
            &support::package("rogue-exploration"),
            42,
            Some(selected),
            false,
        )
        .unwrap();
        let save = tempfile::tempdir().unwrap();
        let path = save.path().join("rogue.sqlite");
        let engine = Engine::open(&path, scenario).unwrap();
        let archive = tor_server::inspect_save(&path).unwrap();
        let records = archive["initial_activations"].as_array().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["entrant"], selected);
        let species = records[0]["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|stage| stage["id"] == "rogue.eight_species_foes")
            .unwrap();
        let attempts = species["result"]["attempts"].as_array().unwrap();
        assert_eq!(
            attempts.len(),
            4,
            "seed 42 must attempt all four authored foes"
        );
        // Residency depends on the selected character's view. The initial
        // activation receipt also counts foes outside the loaded neighborhood.
        assert!(attempts.iter().all(|attempt| attempt["kind"] == "placed"));
        assert!(engine.actors().contains(&tor_protocol::ActorId(selected)));
        assert!(
            !engine
                .actors()
                .contains(&tor_protocol::ActorId(if selected == 1 { 2 } else { 1 })),
            "an omitted preset identity cannot be reused for a foe"
        );
        let state = engine.state(tor_protocol::ActorId(selected)).unwrap();
        assert!(!state.wizard_game);
        let view = serde_json::to_value(state.observation).unwrap();
        let items = view["inventory"].as_array().unwrap();
        assert_eq!(items.len(), 4);
        let quantities: std::collections::BTreeMap<_, _> = items
            .iter()
            .map(|item| {
                (
                    item["name"].as_str().unwrap(),
                    item["quantity"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            quantities,
            std::collections::BTreeMap::from([
                ("mace", "1"),
                ("ring mail", "1"),
                ("clean bandage", "3"),
                ("food ration", "1")
            ])
        );
        assert!(view["combat"].is_object());
        assert_eq!(
            view["interactions"]["inventory"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| !row["equipped_slot"].is_null())
                .count(),
            2
        );
    }
}

#[test]
fn rogue_projectile_content_is_default_available_and_expertise_is_an_ordinary_choice() {
    use tor_simulation::{
        abilities::InvocationKind,
        content_ids::{AbilityId, ExpertiseId},
        creatures::composition::HdOwner,
        expertise::ExpertiseCategory,
        projectile_profiles::ProjectileDeliveryKind,
        rules::{Reach, StrikeSource, ThreatSource, TimingSource},
        HdIndex,
    };

    // Qualify the current source in an isolated package; published certificate
    // regeneration belongs to the final coherent schema freeze.
    let source = tempfile::tempdir().unwrap();
    support::copy_package(&support::package("rogue-exploration"), source.path());
    scenario_package::validate(source.path()).unwrap();
    let scenario = scenario_package::load(source.path(), 42, Some(1), false).unwrap();
    let package = scenario.package.as_ref().unwrap();
    let rules = package.rules().unwrap();
    for (name, delivery) in [
        ("rogue.throw", ProjectileDeliveryKind::Throw),
        ("rogue.launch", ProjectileDeliveryKind::Launch),
    ] {
        let id = AbilityId::new(name).unwrap();
        let ability = rules.ability(&id).unwrap();
        assert!(rules.constants().default_abilities.contains(&id));
        assert_eq!(ability.invocation, InvocationKind::DirectionalProjectile);
        assert_eq!(ability.reach, Reach::Projectile);
        assert_eq!(ability.strikes, StrikeSource::Projectile { delivery });
        assert_eq!(ability.timing.source, TimingSource::SelectedWeapon);
        assert!(!ability.basic_attack);
        assert!(ability.cost.is_none() && ability.supply_costs.is_empty());
    }
    let catalog = package.manifest.creatures.compile(rules.clone()).unwrap();
    for character in &package.manifest.characters {
        let initial = catalog
            .prepare(character.creature.as_ref().unwrap())
            .unwrap()
            .instantiate(42)
            .unwrap();
        assert_eq!(initial.unspent_points(), 1);
        assert_eq!(initial.ledger().entries().len(), 2);
        assert_eq!(initial.personal_hd_count().get(), 1);
        assert!(matches!(
            initial.ledger().entries()[0].owner(),
            Some(HdOwner::Body { ordinal: 0, .. })
        ));
        assert!(matches!(
            initial.ledger().entries()[1].owner(),
            Some(HdOwner::Personal { .. })
        ));
        for ability in ["rogue.throw", "rogue.launch", "rogue.search"] {
            assert!(initial
                .derive()
                .unwrap()
                .abilities
                .contains(&AbilityId::new(ability).unwrap()));
        }
        for name in ["rogue.knife", "rogue.shortbow", "rogue.spear"] {
            let id = ExpertiseId::new(name).unwrap();
            assert_eq!(
                rules.expertise(&id).unwrap().category,
                ExpertiseCategory::Equipment
            );
            assert_eq!(
                rules
                    .document()
                    .growth
                    .threat
                    .contribution(&ThreatSource::Expertise { id: id.clone() }),
                10
            );
            assert!(!initial.derive().unwrap().expertises.owns(&id));
            let mut paid = initial.clone();
            paid.select_expertise(HdIndex(1), id.clone()).unwrap();
            assert_eq!(paid.unspent_points(), 0);
            assert!(paid.derive().unwrap().expertises.active(&id));
            let mut intellect = initial.clone();
            let (threshold, choice) = intellect.intellect_expertise_choices().next().unwrap();
            assert!(choice.is_none());
            intellect
                .select_intellect_expertise(threshold, id.clone())
                .unwrap();
            assert_eq!(intellect.unspent_points(), 1);
            assert!(intellect.derive().unwrap().expertises.active(&id));
        }
    }
}

#[test]
fn rogue_geometry_fixture_stays_population_free_for_exploration_and_performance() {
    let engine = Engine::memory(support::load("rogue-geometry", 42)).unwrap();
    assert_eq!(engine.actors(), vec![tor_protocol::ActorId(1)]);
    let state = engine.state(tor_protocol::ActorId(1)).unwrap();
    assert!(state.observation.inventory.is_empty());
    assert!(state.observation.combat.is_none());
}

#[test]
fn declared_remote_character_roots_resume_and_traverse_the_selected_bounded_closure() {
    use tor_protocol::ActorId;
    use tor_server::journal::{Action, Direction};
    use tor_server::{Scenario, Streaming};

    let template =
        scenario_package::load(&support::package("rogue-geometry"), 42, None, true).unwrap();
    let mut manifest = template.package.as_ref().unwrap().manifest.clone();
    manifest.characters[0].anchor = "dungeon/26/up".into();
    let mut alternate = manifest.characters[0].clone();
    alternate.id = 2;
    alternate.anchor = "dungeon/999999/down".into();
    manifest.characters.push(alternate);
    let directory = tempfile::tempdir().unwrap();
    let package = directory.path().join("package");
    let rules =
        std::fs::read_to_string(support::package("rogue-geometry").join("rules.toml")).unwrap();
    scenario_package::write_package(&package, &manifest, &[], &rules).unwrap();
    let certificate = scenario_package::validate(&package).unwrap();
    assert_eq!(certificate.regions, 0);
    let mut saved = Vec::new();
    for (selected, direction) in [(1, Direction::Up), (2, Direction::Down)] {
        let mut scenario = scenario_package::load(&package, 42, Some(selected), false).unwrap();
        scenario.streaming = Some(Streaming {
            active_radius: 0,
            load_radius: 0,
            release_every: 0,
        });
        let save = directory.path().join(format!("character-{selected}.db"));
        let engine = Engine::open(&save, scenario).unwrap();
        assert_eq!(engine.actors(), vec![ActorId(selected)]);
        let counts = engine.region_counts().unwrap();
        // Named-stair awareness may pin either adjacent floor even with a
        // zero-hop horizon. The remote omitted character must not add a root.
        assert!((9..=27).contains(&(counts.active + counts.frozen + counts.detached)));
        assert!(counts.unbuilt <= 6);
        let state = engine.state(ActorId(selected)).unwrap();
        engine.flush().unwrap();
        drop(engine);
        saved.push((selected, direction, save, state, counts));
    }
    std::fs::remove_dir_all(package).unwrap();
    for (selected, direction, save, state, counts) in saved {
        let mut restored = Engine::open(&save, Scenario::two_room(0)).unwrap();
        assert_eq!(restored.actors(), vec![ActorId(selected)]);
        assert_eq!(restored.state(ActorId(selected)).unwrap(), state);
        assert_eq!(restored.region_counts().unwrap(), counts);
        support::act_as(&mut restored, ActorId(selected), Action::Move { direction }).unwrap();
        let traveled = restored.state(ActorId(selected)).unwrap();
        assert_ne!(traveled.observation, state.observation);
        let counts = restored.region_counts().unwrap();
        assert!((18..=36).contains(&(counts.active + counts.frozen + counts.detached)));
        assert!(counts.unbuilt <= 6);
        restored.flush().unwrap();
        drop(restored);
        let reopened = Engine::open(&save, Scenario::two_room(0)).unwrap();
        assert_eq!(reopened.state(ActorId(selected)).unwrap(), traveled);
    }
}

#[test]
fn a_script_hook_on_an_unknown_anchor_is_rejected() {
    // Outcome scripts bind exits through hook anchors, which replace the
    // removed objective anchor and must name a real anchor.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/first-dungeon");
    let temp = tempfile::tempdir().unwrap();
    support::copy_package(&root, temp.path());
    scenario_package::validate(temp.path()).unwrap();
    edit(
        temp.path(),
        "scenario.toml",
        "anchor = \"1/exit\"\nhandler = \"outcome.check\"",
        "anchor = \"1/missing\"\nhandler = \"outcome.check\"",
    );
    let error = scenario_package::validate(temp.path()).unwrap_err();
    assert!(
        error.message.contains("unknown anchor 1/missing"),
        "{error}"
    );
}

fn teleport_level_package(allow_destination: bool) -> tempfile::TempDir {
    use tor_server::scenario_levels::LevelLabels;

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/tests/magic-items");
    let package = scenario_package::load(&fixture, 5, None, false)
        .unwrap()
        .package
        .unwrap();
    let mut manifest = package.manifest.clone();
    manifest.scripting = None;
    manifest.archetypes.insert(
        "escape".into(),
        toml::from_str(
            r#"
            class = "scroll"
            name = "scroll of escape"
            identity = "item.scroll.fixture-escape"
            readable = { effects = [{ kind = "teleport_random" }], discovery = "self_effect" }
        "#,
        )
        .unwrap(),
    );
    manifest.levels = Some(LevelLabels {
        names: [
            ("allowed".into(), "The Mine".into()),
            ("other".into(), "The Mine".into()),
        ]
        .into(),
        regions: [
            ("1".into(), "allowed".into()),
            ("2".into(), "allowed".into()),
            ("3".into(), "other".into()),
        ]
        .into(),
        procedural: Default::default(),
    });
    let mut source = package.region_defs().unwrap().remove(0);
    source.size = [1, 1, 1];
    source.anchors = [("start".into(), [0, 0, 0])].into();
    let marker = source.items.remove(0);
    let mut scroll = source.items.remove(0);
    scroll.archetype = Some("escape".into());
    scroll.at = [0, 0, 0];
    scroll.carried_by = Some(1);
    scroll.quantity = 1;
    source.items = vec![scroll];
    let destination = |region, item_id| {
        let mut room = source.clone();
        room.id = region;
        room.anchors.clear();
        let mut marker = marker.clone();
        marker.id = item_id;
        marker.at = [0, 0, 0];
        marker.quantity = 1;
        room.items = vec![marker];
        room
    };
    let decoy = destination(3, 301);
    let allowed = allow_destination.then(|| destination(2, 201));
    let mut regions = vec![source, decoy];
    if let Some(room) = allowed {
        regions.insert(1, room);
    } else {
        manifest.levels.as_mut().unwrap().regions.remove("2");
    }
    let temp = tempfile::tempdir().unwrap();
    scenario_package::write_package(temp.path(), &manifest, &regions, &package.rules_source)
        .unwrap();
    scenario_package::validate(temp.path()).unwrap();
    temp
}

fn read_level_teleport(
    allow_destination: bool,
    streaming: bool,
) -> (Engine, tor_protocol::Observation) {
    let temp = teleport_level_package(allow_destination);
    let scenario = teleport_level_scenario(temp.path(), streaming);
    let mut engine = Engine::memory(scenario).unwrap();
    if streaming {
        assert_eq!(
            engine.region_counts().unwrap().unbuilt,
            if allow_destination { 2 } else { 1 },
            "the landing rooms must not be resident before the spell"
        );
    }
    let after = pay_teleport(&mut engine);
    (engine, after)
}

fn teleport_level_scenario(path: &Path, streaming: bool) -> tor_server::Scenario {
    let mut scenario = scenario_package::load(path, 5, None, false).unwrap();
    scenario.streaming = streaming.then_some(tor_server::Streaming {
        active_radius: 0,
        load_radius: 0,
        release_every: 0,
    });
    scenario
}

fn pay_teleport(engine: &mut Engine) -> tor_protocol::Observation {
    use tor_server::journal::{Action, Command};

    let actor = support::CHARACTER;
    let before = engine.observation(actor).unwrap();
    assert_eq!(before.level_name.as_deref(), Some("The Mine"));
    assert!(before.ground_items.is_empty());
    assert_eq!(before.inventory.len(), 1);
    let expected_boundary = engine.causal_boundary(actor).unwrap();
    support::submit(
        engine,
        actor,
        Command::AdmitIntention {
            expected_boundary,
            action: Action::Read { item: 20 },
        },
    )
    .unwrap();
    engine.execute_next_intention().unwrap().unwrap();
    for _ in 0..8 {
        if engine.observation(actor).unwrap().inventory.is_empty() {
            break;
        }
        support::act(engine, Action::Wait).unwrap();
    }
    let after = engine.observation(actor).unwrap();
    assert!(after.inventory.is_empty(), "the scroll is spent");
    after
}

fn assert_same_level_teleport(streaming: bool) {
    let (engine, after) = read_level_teleport(true, streaming);
    assert_level_landing(&engine, &after);
    if streaming {
        assert_eq!(
            engine.region_counts().unwrap().unbuilt,
            1,
            "the other level stays unbuilt"
        );
    }
}

fn assert_level_landing(engine: &Engine, after: &tor_protocol::Observation) {
    let target = engine
        .target_scope(support::CHARACTER)
        .item(tor_simulation::ItemId(201));
    assert!(
        after.ground_items.iter().any(|item| item.item.id == target),
        "the only legal landing is in the other room with the same level ID"
    );
}

#[test]
fn teleport_scroll_can_land_in_another_authored_room_with_the_same_level_id() {
    assert_same_level_teleport(false);
}

#[test]
fn teleport_scroll_can_load_a_landing_room_with_the_same_level_id() {
    assert_same_level_teleport(true);
}

#[test]
fn teleport_scroll_cannot_land_on_a_different_level_with_the_same_name() {
    let (_, after) = read_level_teleport(false, false);
    assert!(
        after.ground_items.is_empty(),
        "the only other room has the wrong ID"
    );
}

#[test]
fn teleport_scroll_replays_source_free_and_still_uses_levels_after_rewind() {
    use tor_server::{
        journal::{Action, Command, WizardOperation},
        SavePolicy, Scenario,
    };

    for checkpoint_interval in [0, 1] {
        let temp = teleport_level_package(true);
        let save_dir = tempfile::tempdir().unwrap();
        let save = save_dir.path().join("teleport.db");
        let policy = SavePolicy {
            checkpoint_interval,
            ..SavePolicy::default()
        };
        let actor = support::CHARACTER;
        let mut engine = Engine::open_with_policy(
            &save,
            teleport_level_scenario(temp.path(), true),
            policy.clone(),
        )
        .unwrap();
        engine.enable_wizard().unwrap();
        let before_read = support::act(&mut engine, Action::Wait).unwrap().entry.id;
        let landed = pay_teleport(&mut engine);
        assert_level_landing(&engine, &landed);
        let expected = engine.state(actor).unwrap();
        engine.flush().unwrap();
        drop(engine);
        temp.close().unwrap();

        let mut restored = Engine::open_with_policy(&save, Scenario::two_room(0), policy).unwrap();
        assert_eq!(restored.state(actor).unwrap(), expected);
        assert_eq!(
            restored.recovery_profile().checkpoint_sequence > 0,
            checkpoint_interval != 0
        );
        restored.enable_wizard().unwrap();
        let expected_boundary = restored.causal_boundary(actor).unwrap();
        support::submit(
            &mut restored,
            actor,
            Command::Wizard {
                expected_boundary,
                display_basis: None,
                operation: WizardOperation::Rewind {
                    target: Some(before_read),
                },
            },
        )
        .unwrap();
        let landed = pay_teleport(&mut restored);
        assert_level_landing(&restored, &landed);
    }
}
