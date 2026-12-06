//! Dedicated coexisting-planes performance workload (`planes` v1):
//! 1. `empty-r16` / `empty-r64`: streaming corridor with empty derived Ethereal shadows.
//! 2. `dense-a8` / `dense-a32`: dense native Ethereal population + range-16 mirror channel echoes.
//! 3. `shift-h100` / `shift-h1000`: repeated shift/glide/return churn with checkpointing.
//! 4. `topology-r16-p4` / `topology-r64-p4`: 4 coexisting planes (derived + rotated overlaps).
//! 5. `detach-r32`: populated two-plane corridor detach/re-attach round-trip through SQLite.
//!
//! Run `--smoke` for the fast 5-case subset (one per family), or `--case <name>` for one case.
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;
use tor_client_common::ClientState;
use tor_protocol::{
    decode_response, encode_response, ActorId, HistoryPage, ObservationEncoding, ServerMessage,
    Snapshot, StreamContext, StreamCursor, StreamId, StreamUpdate, UpdateBody, MAX_RESPONSE_BYTES,
};
use tor_server::journal::{Action, Command, Direction};
use tor_server::scenario_package::planes::{
    ChannelDecl, CheckDecl, DeriveDecl, MovementModeDecl, OverlapDecl, PlaneDecl,
};
use tor_server::scenario_package::{Manifest, Package, Portal, RegionDef};
use tor_server::{CommandProfile, Engine, SavePolicy, Scenario, Streaming};
use tor_simulation::attributes::Skill;
use tor_simulation::diagnostics::{work_counts, WorkCounts};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USER: &str = "plane-benchmark";
const FRONTEND: &str = "planes-v1";
const PLAYER: ActorId = ActorId(1);
const SEED: u64 = 42;

const ALL_CASES: &[&str] = &[
    "empty-r16",
    "empty-r64",
    "dense-a8",
    "dense-a32",
    "shift-h100",
    "shift-h1000",
    "topology-r16-p4",
    "topology-r64-p4",
    "detach-r32",
];

const SMOKE_CASES: &[&str] = &[
    "empty-r16",
    "dense-a8",
    "shift-h100",
    "topology-r16-p4",
    "detach-r32",
];

const SHIFT_SCRIPT: &str = r#"local bench = {}

function bench.shift_if_material(ctx, facts)
    local actor = facts[1].actor
    if ctx:plane(actor) == "material" then
        ctx:shift(actor, "ethereal")
    end
end

return bench
"#;

fn ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.
}

fn fixture_context() -> StreamContext {
    StreamContext {
        stream: StreamId("planes-bench".into()),
        epoch: 0,
    }
}

fn base_manifest(id: &str) -> Result<Manifest> {
    let mut manifest: Manifest =
        toml::from_str(include_str!("../../../scenarios/two-room/scenario.toml"))?;
    manifest.id = id.into();
    manifest.factions = BTreeMap::from([
        ("pilgrims".into(), BTreeSet::from(["dead".into()])),
        ("dead".into(), BTreeSet::from(["pilgrims".into()])),
        ("bystanders".into(), BTreeSet::new()),
    ]);
    manifest.ai_profiles = serde_json::from_value(json!({
        "tactical": { "flee_percent": 0 }
    }))?;
    manifest.creatures = serde_json::from_value(json!({
        "species": {
            "pilgrim": {
                "kind": "humanoid",
                "behavior": { "disposition": "mean", "idle": "explore", "memory_ticks": 1000 },
                "attributes": { "strength": 1, "speed": 0, "intellect": 0, "willpower": 2, "awareness": 1, "presence": 0 },
                "melee": {
                    "skill": "light_weaponry",
                    "bonus": 0,
                    "wind_up": 40,
                    "recovery": 60,
                    "strikes": [{
                        "offset": 0,
                        "check": { "actor": "user", "skill": { "kind": "selected_weapon" }, "against": { "kind": "defense", "defense": "physical" } },
                        "on_success": [{ "kind": "damage", "damage": { "kind": "components", "components": [{ "category": "impact", "amount": { "kind": "fixed", "amount": 1 } }] } }],
                        "on_failure": [],
                        "descriptors": [],
                        "riders": []
                    }]
                },
                "modifiers": [{ "scope": "always", "op": { "kind": "add", "stat": { "kind": "health" }, "value": 10000 } }]
            },
            "ghost": {
                "kind": "undead",
                "behavior": { "disposition": "mean", "idle": "explore", "memory_ticks": 1000 },
                "attributes": { "strength": 0, "speed": 0, "intellect": 0, "willpower": 2, "awareness": 2, "presence": 1 },
                "melee": {
                    "skill": "light_weaponry",
                    "bonus": 2,
                    "wind_up": 60,
                    "recovery": 100,
                    "strikes": [{
                        "offset": 0,
                        "check": { "actor": "user", "skill": { "kind": "natural_attack" }, "against": { "kind": "defense", "defense": "spiritual" } },
                        "on_success": [{ "kind": "damage", "damage": { "kind": "components", "components": [{ "category": "spirit", "amount": { "kind": "fixed", "amount": 1 } }] } }],
                        "on_failure": [],
                        "descriptors": [],
                        "riders": []
                    }]
                },
                "modifiers": [
                    { "scope": "always", "op": { "kind": "locomotion", "value": { "kind": "flying", "enabled": true } } },
                    { "scope": "always", "op": { "kind": "add", "stat": { "kind": "health" }, "value": 20 } }
                ],
                "displacement": { "size": "medium", "anchored": false }
            }
        }
    }))?;
    manifest.characters[0].anchor = "1/start".into();
    manifest.characters[0].turn_ticks = 100;
    manifest.characters[0].creature = Some(serde_json::from_value(json!({
        "species": "pilgrim",
        "name": "pilgrim",
        "corpse_identity": "item.corpse.bench.pilgrim",
        "faction": "pilgrims",
        "binding": "willpower",
        "starting_skills": ["discipline", "lore"],
        "restoration": "choose_again",
        "nutrition": { "kind": "exempt" },
        "hit_dice": [{ "source": "racial", "purchases": [] }]
    }))?);
    Ok(manifest)
}

fn ethereal_decl(dc: i32, range: u8) -> PlaneDecl {
    PlaneDecl {
        mysterious: "a grey, sourceless mist".into(),
        revealed: "the Border Ethereal".into(),
        lore_dc: Some(14),
        gravity: Some([0, 0, 0]),
        lit: true,
        movement_modes: vec![MovementModeDecl {
            mode: "ether_glide".into(),
            check: CheckDecl {
                skill: Skill::Discipline,
                dc,
            },
        }],
        channels: vec![ChannelDecl {
            to: "material".into(),
            range,
            perception: "mirror".into(),
            light: "fixed".into(),
        }],
        cross_plane_reach: Vec::new(),
        regions: Vec::new(),
        overlaps: Vec::new(),
        derive: Vec::new(),
        derive_families: Vec::new(),
    }
}

fn corridor_halls(halls: u64, size: [i32; 3], populated: bool) -> Result<Vec<RegionDef>> {
    let mut regions = Vec::with_capacity(halls as usize);
    for id in 1..=halls {
        let mut anchors = BTreeMap::from([
            ("west".into(), [0, 0, 0]),
            ("east".into(), [size[0] - 1, 0, 0]),
        ]);
        if id == 1 {
            anchors.insert("start".into(), [1, 1, 0]);
        }
        let mut portals = Vec::new();
        if id < halls {
            portals.push(Portal {
                rotation: None,
                kind: None,
                at: [size[0] - 1, 0, 0],
                direction: "east".into(),
                to: format!("{}/west", id + 1),
                turns: 0,
                width: size[1] as u16,
                height: size[2] as u16,
            });
        }
        if id > 1 {
            portals.push(Portal {
                rotation: None,
                kind: None,
                at: [0, 0, 0],
                direction: "west".into(),
                to: format!("{}/east", id - 1),
                turns: 0,
                width: size[1] as u16,
                height: size[2] as u16,
            });
        }
        let items = if populated {
            vec![serde_json::from_value(json!({
                "identity": "item.misc.pebble",
                "id": 10000 + id,
                "at": [size[0] / 2, 1, 0],
                "name": format!("pebble {id}")
            }))?]
        } else {
            Vec::new()
        };
        regions.push(RegionDef {
            lit: true,
            lighting: Vec::new(),
            id,
            name: format!("Hall {id}"),
            size,
            chamber: false,
            zone: None,
            gravity: Some([0, 0, -1]),
            gravity_overrides: Vec::new(),
            anchors,
            walls: Vec::new(),
            openings: Vec::new(),
            places: Vec::new(),
            portals,
            doors: Vec::new(),
            traps: Vec::new(),
            trapdoor_destination: None,
            items,
            actors: Vec::new(),
            generate: None,
            areas: Vec::new(),
            face_overrides: Vec::new(),
        });
    }
    Ok(regions)
}

fn empty_corridor_scenario(halls: u64) -> Result<(Scenario, usize, usize, usize)> {
    let mut manifest = base_manifest(&format!("plane-empty-r{halls}"))?;
    let mut eth = ethereal_decl(0, 12);
    eth.derive = (1..=halls)
        .map(|from| DeriveDecl {
            from,
            id: 1000 + from,
            volume: None,
        })
        .collect();
    manifest.planes.insert("ethereal".into(), eth);
    let regions = corridor_halls(halls, [10, 3, 2], false)?;
    let package = Package::from_parts(
        manifest,
        regions,
        tor_simulation::rules::DEFAULT_RULESET_TOML,
    )?;
    Ok((
        Scenario {
            seed: SEED,
            actors: vec![],
            regions: halls,
            workload_version: None,
            package: Some(Arc::new(package)),
            streaming: Some(Streaming::default()),
        },
        halls as usize,
        2,
        1,
    ))
}

fn dense_scenario(ghosts: usize) -> Result<(Scenario, usize, usize, usize)> {
    let mut manifest = base_manifest(&format!("plane-dense-a{ghosts}"))?;
    let mut eth = ethereal_decl(0, 16);
    eth.cross_plane_reach = vec!["ghost".into()];
    eth.regions = vec![1001];
    eth.overlaps = vec![OverlapDecl {
        from: 1,
        min: [0, 0, 0],
        max: [17, 9, 1],
        to: 1001,
        origin: [0, 0, 0],
        rotation: 0,
        scale: 1,
    }];
    manifest.planes.insert("ethereal".into(), eth);
    manifest.scripting = Some(serde_json::from_value(json!({
        "scripts": ["scripts/bench.luau"],
        "hooks": [{ "on": "waited", "anchor": "1/altar", "handler": "bench.shift_if_material" }]
    }))?);

    let mut material_actors = Vec::new();
    for index in 0..4usize {
        material_actors.push(serde_json::from_value(json!({
            "id": 2 + index,
            "at": [3 + (index as i32) * 3, 5, 0],
            "turn_ticks": 100000,
            "controller": "external",
            "creature": {
                "species": "pilgrim",
                "name": format!("bystander {}", index + 1),
                "corpse_identity": "item.corpse.bench.bystander",
                "faction": "bystanders",
                "binding": "willpower",
                "starting_skills": ["perception", "lore"],
                "restoration": "choose_again",
                "nutrition": { "kind": "exempt" },
                "hit_dice": [{ "source": "racial", "purchases": [] }]
            }
        }))?);
    }

    let mut ghost_actors = Vec::new();
    for index in 0..ghosts {
        let x = 2 + (index % 8) as i32 * 2;
        let y = 2 + (index / 8) as i32 * 2;
        ghost_actors.push(serde_json::from_value(json!({
            "id": 10 + index,
            "at": [x, y, 1],
            "turn_ticks": 100,
            "controller": "ai",
            "ai": "tactical",
            "creature": {
                "species": "ghost",
                "name": format!("ghost {}", index + 1),
                "corpse_identity": "item.corpse.bench.ghost",
                "faction": "dead",
                "binding": "willpower",
                "starting_skills": ["light_weaponry", "perception"],
                "restoration": "choose_again",
                "nutrition": { "kind": "exempt" },
                "hit_dice": [{ "source": "racial", "purchases": [] }]
            }
        }))?);
    }

    let material = RegionDef {
        lit: true,
        lighting: Vec::new(),
        id: 1,
        name: "Nave".into(),
        size: [18, 10, 2],
        chamber: true,
        zone: None,
        gravity: Some([0, 0, -1]),
        gravity_overrides: Vec::new(),
        anchors: BTreeMap::from([("start".into(), [1, 1, 0]), ("altar".into(), [1, 1, 0])]),
        walls: Vec::new(),
        openings: Vec::new(),
        places: Vec::new(),
        portals: Vec::new(),
        doors: Vec::new(),
        traps: Vec::new(),
        trapdoor_destination: None,
        items: Vec::new(),
        actors: material_actors,
        generate: None,
        areas: Vec::new(),
        face_overrides: Vec::new(),
    };
    let ethereal = RegionDef {
        lit: true,
        lighting: Vec::new(),
        id: 1001,
        name: "Grey Nave".into(),
        size: [18, 10, 2],
        chamber: false,
        zone: None,
        gravity: Some([0, 0, 0]),
        gravity_overrides: Vec::new(),
        anchors: BTreeMap::new(),
        walls: Vec::new(),
        openings: Vec::new(),
        places: Vec::new(),
        portals: Vec::new(),
        doors: Vec::new(),
        traps: Vec::new(),
        trapdoor_destination: None,
        items: Vec::new(),
        actors: ghost_actors,
        generate: None,
        areas: Vec::new(),
        face_overrides: Vec::new(),
    };

    let scripts = BTreeMap::from([("scripts/bench.luau".into(), SHIFT_SCRIPT.into())]);
    let package = Package::from_parts_scripted(
        manifest,
        vec![material, ethereal],
        tor_simulation::rules::DEFAULT_RULESET_TOML,
        scripts,
    )?;
    Ok((
        Scenario {
            seed: SEED,
            actors: vec![],
            regions: 1,
            workload_version: None,
            package: Some(Arc::new(package)),
            streaming: None,
        },
        1,
        2,
        1 + 4 + ghosts,
    ))
}

fn shift_scenario(commands: usize) -> Result<(Scenario, usize, usize, usize)> {
    let mut manifest = base_manifest(&format!("plane-shift-h{commands}"))?;
    let mut eth = ethereal_decl(0, 12);
    eth.derive = vec![DeriveDecl {
        from: 1,
        id: 1001,
        volume: None,
    }];
    manifest.planes.insert("ethereal".into(), eth);
    manifest.scripting = Some(serde_json::from_value(json!({
        "scripts": ["scripts/bench.luau"],
        "hooks": [{ "on": "waited", "handler": "bench.shift_if_material" }]
    }))?);
    let room = RegionDef {
        lit: true,
        lighting: Vec::new(),
        id: 1,
        name: "Sanctum".into(),
        size: [8, 5, 2],
        chamber: true,
        zone: None,
        gravity: Some([0, 0, -1]),
        gravity_overrides: Vec::new(),
        anchors: BTreeMap::from([("start".into(), [2, 2, 0])]),
        walls: Vec::new(),
        openings: Vec::new(),
        places: Vec::new(),
        portals: Vec::new(),
        doors: Vec::new(),
        traps: Vec::new(),
        trapdoor_destination: None,
        items: Vec::new(),
        actors: Vec::new(),
        generate: None,
        areas: Vec::new(),
        face_overrides: Vec::new(),
    };
    let scripts = BTreeMap::from([("scripts/bench.luau".into(), SHIFT_SCRIPT.into())]);
    let package = Package::from_parts_scripted(
        manifest,
        vec![room],
        tor_simulation::rules::DEFAULT_RULESET_TOML,
        scripts,
    )?;
    Ok((
        Scenario {
            seed: SEED,
            actors: vec![],
            regions: 1,
            workload_version: None,
            package: Some(Arc::new(package)),
            streaming: None,
        },
        1,
        2,
        1,
    ))
}

fn topology_scenario(halls: u64) -> Result<(Scenario, usize, usize, usize)> {
    let mut manifest = base_manifest(&format!("plane-topology-r{halls}-p4"))?;
    let mut regions = corridor_halls(halls, [10, 3, 2], false)?;

    // Place 7 parked external actors in distinct halls so multi-actor residency runs too.
    for index in 0..7u64 {
        let hall = ((index * 2) % halls) as usize;
        regions[hall].actors.push(serde_json::from_value(json!({
            "id": 2 + index,
            "at": [4, 2, 0],
            "turn_ticks": 100000,
            "controller": "ai",
            "ai": "tactical",
            "creature": {
                "species": "pilgrim",
                "name": format!("watcher {}", index + 1),
                "corpse_identity": "item.corpse.bench.watcher",
                "faction": "bystanders",
                "binding": "willpower",
                "starting_skills": ["perception", "lore"],
                "restoration": "choose_again",
                "nutrition": { "kind": "exempt" },
                "hit_dice": [{ "source": "racial", "purchases": [] }]
            }
        }))?);
    }

    // Plane 1: Ethereal (derived linked shadows).
    let mut eth = ethereal_decl(0, 12);
    eth.derive = (1..=halls)
        .map(|from| DeriveDecl {
            from,
            id: 1000 + from,
            volume: None,
        })
        .collect();
    manifest.planes.insert("ethereal".into(), eth);

    // Plane 2: Shadow (derived linked shadows).
    let mut shadow = ethereal_decl(0, 8);
    shadow.mysterious = "a dim, charcoal stillness".into();
    shadow.revealed = "the Plane of Shadow".into();
    shadow.derive = (1..=halls)
        .map(|from| DeriveDecl {
            from,
            id: 2000 + from,
            volume: None,
        })
        .collect();
    manifest.planes.insert("shadow".into(), shadow);

    // Plane 3: Astral (unlinked authored empty rooms with 90-degree rotated overlaps,
    // exercising both non-zero overlap rotation and the empty-slice fast path).
    let mut astral = ethereal_decl(0, 10);
    astral.mysterious = "a silver-threaded void".into();
    astral.revealed = "the Astral Sea".into();
    for from in 1..=halls {
        let to = 3000 + from;
        astral.regions.push(to);
        astral.overlaps.push(OverlapDecl {
            from,
            min: [0, 0, 0],
            max: [9, 2, 1],
            to,
            origin: [2, 0, 0],
            rotation: 1,
            scale: 1,
        });
        regions.push(RegionDef {
            lit: true,
            lighting: Vec::new(),
            id: to,
            name: format!("Astral {from}"),
            size: [3, 10, 2],
            chamber: false,
            zone: None,
            gravity: Some([0, 0, 0]),
            gravity_overrides: Vec::new(),
            anchors: BTreeMap::new(),
            walls: Vec::new(),
            openings: Vec::new(),
            places: Vec::new(),
            portals: Vec::new(),
            doors: Vec::new(),
            traps: Vec::new(),
            trapdoor_destination: None,
            items: Vec::new(),
            actors: Vec::new(),
            generate: None,
            areas: Vec::new(),
            face_overrides: Vec::new(),
        });
    }
    manifest.planes.insert("astral".into(), astral);

    let package = Package::from_parts(
        manifest,
        regions,
        tor_simulation::rules::DEFAULT_RULESET_TOML,
    )?;
    Ok((
        Scenario {
            seed: SEED,
            actors: vec![],
            regions: halls,
            workload_version: None,
            package: Some(Arc::new(package)),
            streaming: Some(Streaming::default()),
        },
        halls as usize,
        4,
        8,
    ))
}

fn detach_scenario(halls: u64) -> Result<(Scenario, usize, usize, usize)> {
    let mut manifest = base_manifest(&format!("plane-detach-r{halls}"))?;
    let mut regions = corridor_halls(halls, [5, 3, 2], true)?;
    let mut eth = ethereal_decl(0, 12);
    let mut actor_count = 1usize;
    for from in 1..=halls {
        let to = 1000 + from;
        eth.regions.push(to);
        eth.overlaps.push(OverlapDecl {
            from,
            min: [0, 0, 0],
            max: [4, 2, 1],
            to,
            origin: [0, 0, 0],
            rotation: 0,
            scale: 1,
        });
        let mut actors = Vec::new();
        if from % 2 == 0 {
            actor_count += 1;
            actors.push(serde_json::from_value(json!({
                "id": 100 + from,
                "at": [3, 2, 0],
                "turn_ticks": 100000,
                "controller": "ai",
                "ai": "tactical",
                "creature": {
                    "species": "ghost",
                    "name": format!("shade {from}"),
                    "corpse_identity": "item.corpse.bench.shade",
                    "faction": "bystanders",
                    "binding": "willpower",
                    "starting_skills": ["perception", "lore"],
                    "restoration": "choose_again",
                    "nutrition": { "kind": "exempt" },
                    "hit_dice": [{ "source": "racial", "purchases": [] }]
                }
            }))?);
        }
        regions.push(RegionDef {
            lit: true,
            lighting: Vec::new(),
            id: to,
            name: format!("Grey Hall {from}"),
            size: [5, 3, 2],
            chamber: false,
            zone: None,
            gravity: Some([0, 0, 0]),
            gravity_overrides: Vec::new(),
            anchors: BTreeMap::new(),
            walls: Vec::new(),
            openings: Vec::new(),
            places: Vec::new(),
            portals: Vec::new(),
            doors: Vec::new(),
            traps: Vec::new(),
            trapdoor_destination: None,
            items: vec![serde_json::from_value(json!({
                "identity": "item.misc.pebble",
                "id": 20000 + from,
                "at": [2, 1, 0],
                "name": format!("ether mote {from}")
            }))?],
            actors,
            generate: None,
            areas: Vec::new(),
            face_overrides: Vec::new(),
        });
    }
    manifest.planes.insert("ethereal".into(), eth);
    let package = Package::from_parts(
        manifest,
        regions,
        tor_simulation::rules::DEFAULT_RULESET_TOML,
    )?;
    Ok((
        Scenario {
            seed: SEED,
            actors: vec![],
            regions: halls,
            workload_version: None,
            package: Some(Arc::new(package)),
            streaming: Some(Streaming::default()),
        },
        halls as usize,
        2,
        actor_count,
    ))
}

struct Metrics {
    client: ClientState,
    sequence: u64,
    attempt: usize,
    command_ms: Vec<f64>,
    disclosure_projection_ms: Vec<f64>,
    wire_encode_ms: Vec<f64>,
    wire_decode_ms: Vec<f64>,
    simulation_ms: f64,
    perception_ms: f64,
    navigation_ms: f64,
    region_transition_ms: f64,
    region_fallback_read_ms: f64,
    region_fallback_build_ms: f64,
    checkpoint_capture_ms: f64,
    player_commands: usize,
    ai_commands: usize,
    regions_built: usize,
    region_records_read: usize,
    prepared_builds: usize,
    fallback_builds: usize,
    prepared_reads: usize,
    fallback_reads: usize,
    wire_observations: usize,
    wire_deltas: usize,
    wire_full_bytes: usize,
    wire_sent_bytes: usize,
}

impl Metrics {
    fn new(engine: &Engine) -> Result<Self> {
        let state = engine.state(PLAYER)?;
        let snapshot = Snapshot {
            readiness: tor_protocol::Readiness {
                revision: 0,
                admission: false,
                resume: vec![],
                cancel: vec![],
            },
            context: fixture_context(),
            intentions: Vec::new(),
            actor: PLAYER,
            branch: engine.branch().clone(),
            cursor: StreamCursor {
                sequence: 0,
                tick: state.observation.tick,
            },
            state: state.into(),
            has_control: true,
            history: HistoryPage {
                entries: vec![],
                older_before: None,
            },
            travel: None,
        };
        Ok(Self {
            client: ClientState::from_snapshot(snapshot).map_err(|e| format!("{e:?}"))?,
            sequence: 0,
            attempt: 0,
            command_ms: Vec::new(),
            disclosure_projection_ms: Vec::new(),
            wire_encode_ms: Vec::new(),
            wire_decode_ms: Vec::new(),
            simulation_ms: 0.,
            perception_ms: 0.,
            navigation_ms: 0.,
            region_transition_ms: 0.,
            region_fallback_read_ms: 0.,
            region_fallback_build_ms: 0.,
            checkpoint_capture_ms: 0.,
            player_commands: 0,
            ai_commands: 0,
            regions_built: 0,
            region_records_read: 0,
            prepared_builds: 0,
            fallback_builds: 0,
            prepared_reads: 0,
            fallback_reads: 0,
            wire_observations: 0,
            wire_deltas: 0,
            wire_full_bytes: 0,
            wire_sent_bytes: 0,
        })
    }

    fn record_profile(&mut self, elapsed_ms: f64, profile: &CommandProfile) {
        self.command_ms.push(elapsed_ms);
        self.simulation_ms += profile.simulation_transition.as_secs_f64() * 1000.;
        self.perception_ms += profile.perception.as_secs_f64() * 1000.;
        self.navigation_ms += profile.navigation_refresh.as_secs_f64() * 1000.;
        self.region_transition_ms += profile.region_transition.as_secs_f64() * 1000.;
        self.region_fallback_read_ms +=
            profile.region_acquisition.fallback_read.as_secs_f64() * 1000.;
        self.region_fallback_build_ms +=
            profile.region_acquisition.fallback_build.as_secs_f64() * 1000.;
        self.checkpoint_capture_ms += profile.checkpoint_capture.as_secs_f64() * 1000.;
        self.regions_built += profile.regions_built;
        self.region_records_read += profile.region_records_read;
        self.prepared_builds += profile.region_acquisition.prepared_builds;
        self.fallback_builds += profile.region_acquisition.fallback_builds;
        self.prepared_reads += profile.region_acquisition.prepared_reads;
        self.fallback_reads += profile.region_acquisition.fallback_reads;
    }

    fn drain_other_actors(&mut self, engine: &mut Engine) -> Result<()> {
        while let Some(actor) = engine.next_actor().filter(|&id| id != PLAYER) {
            if engine.is_ai(actor) {
                let started = Instant::now();
                let (_, profile) = engine.advance_ai_profiled(actor)?;
                let elapsed_ms = ms(started);
                self.ai_commands += 1;
                self.record_profile(elapsed_ms, &profile);
            } else {
                // External NPCs park for 100,000 ticks on their first Wait.
                self.attempt += 1;
                let request = format!("ext-{}", self.attempt);
                let branch = engine.branch().clone();
                let command = Command::Act {
                    expected_boundary: engine.causal_boundary(actor)?,
                    action: Action::Wait,
                };
                let started = Instant::now();
                let (_, profile) =
                    engine.command_profiled(USER, FRONTEND, actor, &request, &branch, command)?;
                let elapsed_ms = ms(started);
                self.ai_commands += 1;
                self.record_profile(elapsed_ms, &profile);
            }
        }
        Ok(())
    }

    fn player_step(&mut self, engine: &mut Engine, action: Action) -> Result<()> {
        self.drain_other_actors(engine)?;
        self.attempt += 1;
        let request = format!("step-{}", self.attempt);
        let branch = engine.branch().clone();
        let command = Command::Act {
            expected_boundary: engine.causal_boundary(PLAYER)?,
            action: action.clone(),
        };
        let started = Instant::now();
        let (elapsed_ms, profile) =
            match engine.command_profiled(USER, FRONTEND, PLAYER, &request, &branch, command) {
                Ok((_, profile)) => (ms(started), profile),
                Err(_) if !matches!(action, Action::Wait) => {
                    // If a native creature occupies the destination cell on a coexisting plane,
                    // Wait instead so the step still records full projection and wire timings.
                    self.attempt += 1;
                    let fallback_request = format!("step-{}", self.attempt);
                    let fallback = Command::Act {
                        expected_boundary: engine.causal_boundary(PLAYER)?,
                        action: Action::Wait,
                    };
                    let retry_started = Instant::now();
                    let (_, profile) = engine.command_profiled(
                        USER,
                        FRONTEND,
                        PLAYER,
                        &fallback_request,
                        &branch,
                        fallback,
                    )?;
                    (ms(retry_started), profile)
                }
                Err(err) => return Err(err.into()),
            };
        self.player_commands += 1;
        self.record_profile(elapsed_ms, &profile);

        // Measure disclosure projection (which executes plane_channel_views) and wire delta encoding.
        let generation = self.client.state().revision + 1;
        let boundary = engine.presentation_boundary();
        let started = Instant::now();
        let mut state = engine.state_at(&boundary, PLAYER, generation)?;
        self.disclosure_projection_ms.push(ms(started));

        self.sequence += 1;
        state.snapshot = tor_protocol::SnapshotId(format!("planes-pic-{}", self.sequence));
        let tick = state.observation.tick;
        let message = ServerMessage::Update {
            update: Box::new(StreamUpdate {
                context: fixture_context(),
                actor: PLAYER,
                branch,
                cursor: StreamCursor {
                    sequence: self.sequence,
                    tick,
                },
                body: UpdateBody::Observation {
                    state: state.into(),
                    event: None,
                },
            }),
        };
        let full_bytes = serde_json::to_vec(&message)?.len();
        let started = Instant::now();
        let encoded = encode_response(
            &message,
            Some((self.client.observation_base(), self.client.state())),
            MAX_RESPONSE_BYTES,
        )?;
        self.wire_encode_ms.push(ms(started));
        let sent_bytes = encoded.text.len();
        let delta = encoded.observation == Some(ObservationEncoding::Delta);
        let started = Instant::now();
        let decoded = decode_response(&encoded.text)?;
        self.wire_decode_ms.push(ms(started));
        let ServerMessage::Update { update } = decoded else {
            return Err("unexpected wire response kind".into());
        };
        self.client.apply(*update).map_err(|e| format!("{e:?}"))?;
        self.wire_observations += 1;
        self.wire_deltas += usize::from(delta);
        self.wire_full_bytes += full_bytes;
        self.wire_sent_bytes += sent_bytes;
        Ok(())
    }
}

fn diff(after: WorkCounts, before: WorkCounts) -> WorkCounts {
    WorkCounts {
        plane_shifts: after.plane_shifts - before.plane_shifts,
        plane_glide_checks: after.plane_glide_checks - before.plane_glide_checks,
        plane_coactivated_regions: after.plane_coactivated_regions
            - before.plane_coactivated_regions,
        plane_channel_cells: after.plane_channel_cells - before.plane_channel_cells,
        plane_channel_actor_scans: after.plane_channel_actor_scans
            - before.plane_channel_actor_scans,
        plane_empty_shadow_builds: after.plane_empty_shadow_builds
            - before.plane_empty_shadow_builds,
        hook_facts_noted: after.hook_facts_noted - before.hook_facts_noted,
        hook_handler_calls: after.hook_handler_calls - before.hook_handler_calls,
        ..WorkCounts::default()
    }
}

fn run_case(case: &str, directory: &std::path::Path) -> Result<()> {
    let (scenario, regions, planes, actors, checkpoint_interval) = match case {
        "empty-r16" => {
            let (s, r, p, a) = empty_corridor_scenario(16)?;
            (s, r, p, a, 128)
        }
        "empty-r64" => {
            let (s, r, p, a) = empty_corridor_scenario(64)?;
            (s, r, p, a, 128)
        }
        "dense-a8" => {
            let (s, r, p, a) = dense_scenario(8)?;
            (s, r, p, a, 256)
        }
        "dense-a32" => {
            let (s, r, p, a) = dense_scenario(32)?;
            (s, r, p, a, 256)
        }
        "shift-h100" => {
            let (s, r, p, a) = shift_scenario(100)?;
            (s, r, p, a, 64)
        }
        "shift-h1000" => {
            let (s, r, p, a) = shift_scenario(1000)?;
            (s, r, p, a, 128)
        }
        "topology-r16-p4" => {
            let (s, r, p, a) = topology_scenario(16)?;
            (s, r, p, a, 128)
        }
        "topology-r64-p4" => {
            let (s, r, p, a) = topology_scenario(64)?;
            (s, r, p, a, 128)
        }
        "detach-r32" => {
            let (s, r, p, a) = detach_scenario(32)?;
            (s, r, p, a, 128)
        }
        _ => return Err(format!("unknown planes case {case}").into()),
    };

    let path = directory.join(format!("{case}.db"));
    let policy = SavePolicy {
        checkpoint_interval,
        ..SavePolicy::default()
    };
    let mut engine =
        Engine::memory(scenario.clone())?.attach_profile_save_with_policy(&path, policy)?;
    if scenario.streaming.is_some() {
        engine.start_preloading();
    }
    let mut metrics = Metrics::new(&engine)?;
    let counts_before = work_counts();

    match case {
        "empty-r16" | "empty-r64" => {
            for _ in 0..50 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::East,
                    },
                )?;
            }
            for _ in 0..50 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::West,
                    },
                )?;
            }
        }
        "dense-a8" | "dense-a32" => {
            // Phase 1: walk on Material while native Ethereal ghosts take AI turns.
            for _ in 0..5 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::East,
                    },
                )?;
            }
            for _ in 0..5 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::West,
                    },
                )?;
            }
            // Shift onto Ethereal at the altar.
            metrics.player_step(&mut engine, Action::Wait)?;
            assert_eq!(engine.palette_region(PLAYER), Some(1001));
            // Phase 2: move and observe through the range-16 mirror channel.
            for _ in 0..5 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::East,
                    },
                )?;
            }
            for _ in 0..5 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::West,
                    },
                )?;
            }
        }
        "shift-h100" | "shift-h1000" => {
            let cycles = if case == "shift-h100" { 25 } else { 250 };
            for _ in 0..cycles {
                metrics.player_step(&mut engine, Action::Wait)?;
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::East,
                    },
                )?;
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::West,
                    },
                )?;
                metrics.player_step(&mut engine, Action::ReturnPlane)?;
            }
        }
        "topology-r16-p4" | "topology-r64-p4" => {
            for _ in 0..30 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::East,
                    },
                )?;
            }
            for _ in 0..30 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::West,
                    },
                )?;
            }
        }
        "detach-r32" => {
            for _ in 0..110 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::East,
                    },
                )?;
            }
            // Flush detached populated overlap groups (> CACHED_RECORDS = 32)
            // to SQLite TORR rows and evict excess durable entries before returning.
            engine.flush()?;
            for _ in 0..110 {
                metrics.player_step(
                    &mut engine,
                    Action::Move {
                        direction: Direction::West,
                    },
                )?;
            }
        }
        _ => unreachable!(),
    }

    let counts = diff(work_counts(), counts_before);
    let final_state = engine.state(PLAYER)?;
    let started = Instant::now();
    engine.flush()?;
    let flush_ms = ms(started);
    let save_status = engine.save_status();
    let final_save_bytes = std::fs::metadata(&path)?.len();
    drop(engine);

    let started = Instant::now();
    let resumed = Engine::open(&path, scenario)?;
    let reopen_ms = ms(started);
    let exact_reopen = resumed.state(PLAYER)? == final_state;
    assert!(exact_reopen, "reopened state must match for {case}");
    let recovery = resumed.recovery_profile();

    let row = PlaneRow {
        workload: "planes",
        version: 1,
        case,
        sample: 0,
        seed: SEED,
        regions,
        planes,
        actors,
        commands: metrics.command_ms.len(),
        player_commands: metrics.player_commands,
        ai_commands: metrics.ai_commands,
        command_ms: metrics.command_ms,
        disclosure_projection_ms: metrics.disclosure_projection_ms,
        wire_encode_ms: metrics.wire_encode_ms,
        wire_decode_ms: metrics.wire_decode_ms,
        simulation_ms: metrics.simulation_ms,
        perception_ms: metrics.perception_ms,
        navigation_ms: metrics.navigation_ms,
        region_transition_ms: metrics.region_transition_ms,
        region_fallback_read_ms: metrics.region_fallback_read_ms,
        region_fallback_build_ms: metrics.region_fallback_build_ms,
        checkpoint_capture_ms: metrics.checkpoint_capture_ms,
        flush_ms,
        reopen_ms,
        plane_shifts: counts.plane_shifts,
        plane_glide_checks: counts.plane_glide_checks,
        plane_coactivated_regions: counts.plane_coactivated_regions,
        plane_channel_cells: counts.plane_channel_cells,
        plane_channel_actor_scans: counts.plane_channel_actor_scans,
        plane_empty_shadow_builds: counts.plane_empty_shadow_builds,
        hook_facts_noted: counts.hook_facts_noted,
        hook_handler_calls: counts.hook_handler_calls,
        regions_built: metrics.regions_built,
        region_records_read: metrics.region_records_read,
        prepared_builds: metrics.prepared_builds,
        fallback_builds: metrics.fallback_builds,
        prepared_reads: metrics.prepared_reads,
        fallback_reads: metrics.fallback_reads,
        wire_observations: metrics.wire_observations,
        wire_deltas: metrics.wire_deltas,
        wire_full_bytes: metrics.wire_full_bytes,
        wire_sent_bytes: metrics.wire_sent_bytes,
        final_save_bytes,
        checkpoint_bytes: save_status.checkpoint_bytes,
        journal_bytes: save_status.journal_bytes,
        checkpoints: save_status.checkpoints,
        records_loaded: recovery.records_loaded,
        records_replayed: recovery.records_replayed,
        checkpoint_sequence: recovery.checkpoint_sequence,
        exact_reopen,
    };
    println!("{}", serde_json::to_string(&row)?);
    Ok(())
}

#[derive(serde::Serialize)]
struct PlaneRow<'a> {
    workload: &'static str,
    version: u32,
    case: &'a str,
    sample: usize,
    seed: u64,
    regions: usize,
    planes: usize,
    actors: usize,
    commands: usize,
    player_commands: usize,
    ai_commands: usize,
    command_ms: Vec<f64>,
    disclosure_projection_ms: Vec<f64>,
    wire_encode_ms: Vec<f64>,
    wire_decode_ms: Vec<f64>,
    simulation_ms: f64,
    perception_ms: f64,
    navigation_ms: f64,
    region_transition_ms: f64,
    region_fallback_read_ms: f64,
    region_fallback_build_ms: f64,
    checkpoint_capture_ms: f64,
    flush_ms: f64,
    reopen_ms: f64,
    plane_shifts: usize,
    plane_glide_checks: usize,
    plane_coactivated_regions: usize,
    plane_channel_cells: usize,
    plane_channel_actor_scans: usize,
    plane_empty_shadow_builds: usize,
    hook_facts_noted: usize,
    hook_handler_calls: usize,
    regions_built: usize,
    region_records_read: usize,
    prepared_builds: usize,
    fallback_builds: usize,
    prepared_reads: usize,
    fallback_reads: usize,
    wire_observations: usize,
    wire_deltas: usize,
    wire_full_bytes: usize,
    wire_sent_bytes: usize,
    final_save_bytes: u64,
    checkpoint_bytes: u64,
    journal_bytes: u64,
    checkpoints: u64,
    records_loaded: usize,
    records_replayed: usize,
    checkpoint_sequence: u64,
    exact_reopen: bool,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let smoke = args.iter().any(|arg| arg == "--smoke");
    let selected = args
        .windows(2)
        .find(|w| w[0] == "--case")
        .map(|w| w[1].as_str());
    let cases: Vec<&str> = if let Some(case) = selected {
        if !ALL_CASES.contains(&case) {
            return Err(
                format!("unknown planes case {case}; expected one of {ALL_CASES:?}").into(),
            );
        }
        vec![case]
    } else if smoke {
        SMOKE_CASES.to_vec()
    } else {
        ALL_CASES.to_vec()
    };
    let directory = tempfile::tempdir()?;
    for case in cases {
        run_case(case, directory.path())?;
    }
    Ok(())
}
