//! Asset palettes: observations name each disclosed thing's asset, and each
//! client gets a palette forecast from the themes of the regions near its
//! actor, never from what they hold. See docs/reference/protocol.md#asset-palettes.
use crate::support;
use futures_util::SinkExt;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tor_protocol::*;
use tor_server::{
    scenario_package, serve, Account, Engine, Scenario, Service, Simulation, Streaming,
};

const ROOT: &str = "../../scenarios/tests/generated-filler";

/// Two stone halls around two caves (their own theme); the far hall is a
/// vault (another). Radii of zero, so a palette covers one hop around the
/// character.
fn caves() -> Scenario {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(ROOT);
    let mut scenario = scenario_package::load(&root, 5, None, false).unwrap();
    scenario.streaming = Some(Streaming {
        active_radius: 0,
        load_radius: 0,
        release_every: 0,
    });
    scenario
}

fn set(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|v| v.to_string()).collect()
}

fn stone() -> BTreeSet<String> {
    set(&["terrain.floor.stone", "terrain.wall.stone"])
}
fn cave() -> BTreeSet<String> {
    set(&[
        "terrain.floor.cave",
        "terrain.wall.cave",
        "creature.animal.rodent.rat",
        "item.currency.coin",
    ])
}
fn vault() -> BTreeSet<String> {
    set(&["terrain.floor.marble", "terrain.wall.marble"])
}
fn union(parts: &[BTreeSet<String>]) -> BTreeSet<String> {
    parts
        .iter()
        .flatten()
        .cloned()
        .chain(["creature.humanoid.human.delver".into()])
        .collect()
}

/// Act as the character after any AI turns due first.
fn act(engine: &mut Engine, action: Action) -> Result<(), tor_server::Failure> {
    support::run_ai_turns(engine);
    support::act_disclosed(engine, ActorId(1), action).map(|_| ())
}

/// Step east along the caves' straight corridor, waiting for rats in the way.
fn east(engine: &mut Engine) {
    for _ in 0..20 {
        let moved = act(
            engine,
            Action::Move {
                direction: Direction::East,
            },
        );
        if moved.is_ok() {
            return;
        }
        act(engine, Action::Wait).unwrap();
    }
    panic!("blocked for good");
}

/// From the start into the first cave, and across it into the second.
const INTO_CAVE: usize = 18;
const ACROSS_CAVE: usize = 24;

#[test]
fn observations_name_each_things_asset_from_the_scenario() {
    let mut engine = Engine::memory(caves()).unwrap();
    let assets = |engine: &Engine| {
        let seen = engine.state(ActorId(1)).unwrap().observation;
        seen.visible_cells
            .iter()
            .filter_map(|c| c.asset.clone())
            .chain(seen.visible_actors.iter().filter_map(|a| a.asset.clone()))
            .chain(
                seen.ground_items
                    .iter()
                    .filter_map(|i| i.item.asset.clone()),
            )
            .collect::<BTreeSet<_>>()
    };
    // From the start only the stone hall's floor is in sight.
    assert_eq!(assets(&engine), set(&["terrain.floor.stone"]));
    let mut seen = BTreeSet::new();
    for _ in 0..INTO_CAVE + ACROSS_CAVE {
        east(&mut engine);
        seen.extend(assets(&engine));
    }
    // Cave terrain, and a rat or coin.
    for asset in ["terrain.floor.cave", "terrain.wall.cave"] {
        assert!(seen.contains(asset), "{asset} in {seen:?}");
    }
    assert!(
        seen.contains("creature.animal.rodent.rat") || seen.contains("item.currency.coin"),
        "{seen:?}"
    );
}

#[test]
fn a_palette_forecasts_nearby_themes_never_what_regions_hold() {
    // The same caves with different hidden contents: other counts of rats
    // and coins in the second cave.
    let directory = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(ROOT);
    let package = scenario_package::load(&root, 5, None, false)
        .unwrap()
        .package
        .unwrap();
    let mut regions = package.region_defs().unwrap();
    let recipe = regions[2].generate.as_mut().unwrap();
    recipe.actors.as_mut().unwrap().count = [2, 2];
    recipe.items.as_mut().unwrap().count = [3, 3];
    scenario_package::write_package_scripted(
        directory.path(),
        &package.manifest,
        &regions,
        &package.rules_source,
        &package.scripts,
    )
    .unwrap();
    let mut other = scenario_package::load(directory.path(), 5, None, true).unwrap();
    other.streaming = caves().streaming;

    let mut first = Engine::memory(caves()).unwrap();
    let mut second = Engine::memory(other).unwrap();
    // One hop from the start hall: the hall and the first cave.
    assert_eq!(first.palette(ActorId(1)), Some(union(&[stone(), cave()])));
    for step in 0..INTO_CAVE + ACROSS_CAVE {
        east(&mut first);
        east(&mut second);
        assert_eq!(
            first.palette(ActorId(1)),
            second.palette(ActorId(1)),
            "step {step}"
        );
    }
    // In the second cave: both caves and the vault, and no longer stone.
    assert_eq!(first.palette(ActorId(1)), Some(union(&[cave(), vault()])));
}

#[test]
fn portable_assets_are_forecast_without_region_reads_or_selected_inventory() {
    let scenario = caves();
    let mut package = Arc::unwrap_or_clone(scenario.package.unwrap());
    let reads = package.sources.files_read();
    // The empty local-theme set still forecasts every portable archetype.
    // Canonical archetypes are dual-use, so rat is a conservative extra.
    assert_eq!(
        package.palette(std::iter::empty()),
        set(&[
            "creature.humanoid.human.delver",
            "creature.animal.rodent.rat",
            "item.currency.coin"
        ])
    );
    assert_eq!(package.sources.files_read(), reads);
    let mut preset = package.manifest.characters[0].clone();
    preset.id = 99;
    preset.asset = Some("creature.humanoid.human.common".into());
    preset.loadout.push(scenario_package::CharacterLoadout {
        archetype: "coin".into(),
        quantity: scenario_package::QuantityExpression::Fixed(1),
        equipped_slot: None,
    });
    package.manifest.characters.push(preset);
    let first = package.palette(std::iter::empty());
    package.selected = 99;
    assert_eq!(package.palette(std::iter::empty()), first);
    assert!(first.contains("creature.humanoid.human.common"));
    assert!(first.contains("item.currency.coin"));
    assert_eq!(package.sources.files_read(), reads);
}

#[test]
fn global_portable_forecasts_never_include_a_concealed_identity_asset() {
    let mut package = Arc::unwrap_or_clone(caves().package.unwrap());
    let mut concealed = package.manifest.archetypes["coin"].clone();
    concealed.asset = Some("item.secret".into());
    concealed.appearance_pool = Some("shared".into());
    package
        .manifest
        .archetypes
        .insert("concealed".into(), concealed);
    package.manifest.appearance_pools.insert(
        "shared".into(),
        scenario_package::AppearancePool {
            appearances: vec![scenario_package::AppearanceEntry {
                name: "cloudy vial".into(),
                asset: Some("item.consumable.potion".into()),
            }],
            confounding: false,
        },
    );
    let forecast = package.palette(std::iter::empty());
    assert!(forecast.contains("item.consumable.potion"));
    assert!(!forecast.contains("item.secret"));
    package
        .manifest
        .appearance_pools
        .get_mut("shared")
        .unwrap()
        .appearances[0]
        .asset = None;
    assert!(!package.palette(std::iter::empty()).contains("item.secret"));
}

#[test]
fn character_or_portable_assets_alone_enable_the_palette() {
    let mut package = Arc::unwrap_or_clone(caves().package.unwrap());
    package.manifest.assets.clear();
    assert!(package.has_assets());
    package
        .manifest
        .characters
        .iter_mut()
        .for_each(|character| character.asset = None);
    assert!(package.has_assets());
    package
        .manifest
        .archetypes
        .values_mut()
        .for_each(|archetype| archetype.asset = None);
    assert!(!package.has_assets());
}

#[test]
fn a_game_that_doesnt_stream_gets_the_whole_packages_palette() {
    let mut scenario = caves();
    scenario.streaming = None;
    let engine = Engine::memory(scenario).unwrap();
    assert_eq!(
        engine.palette(ActorId(1)),
        Some(union(&[stone(), cave(), vault()]))
    );
}

#[test]
fn an_actor_shows_its_archetypes_asset_and_validation_checks_that_one() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(ROOT);
    let temp = tempfile::tempdir().unwrap();
    crate::support::copy_package(&root, temp.path());
    let manifest = temp.path().join("scenario.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    // The rat's appearance pool names a forecast asset, but the rat itself
    // shows creature.bat, which no theme names.
    let mut declaration: toml::Value = toml::from_str(&text).unwrap();
    let rat = declaration["archetypes"]["rat"].as_table_mut().unwrap();
    rat.insert(
        "asset".into(),
        toml::Value::String("creature.animal.bat.common".into()),
    );
    rat.insert("name".into(), toml::Value::String("rat".into()));
    rat.insert(
        "identity".into(),
        toml::Value::String("item.misc.fixture.rat".into()),
    );
    rat.insert("appearance_pool".into(), toml::Value::String("furs".into()));
    let mut pool = toml::map::Map::new();
    pool.insert(
        "appearances".into(),
        toml::Value::Array(vec![toml::Value::Table(toml::map::Map::from_iter([
            ("name".into(), toml::Value::String("grey fur".into())),
            (
                "asset".into(),
                toml::Value::String("creature.animal.rodent.rat".into()),
            ),
        ]))]),
    );
    declaration
        .as_table_mut()
        .unwrap()
        .entry("appearance_pools")
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .unwrap()
        .insert("furs".into(), toml::Value::Table(pool));
    std::fs::write(&manifest, toml::to_string_pretty(&declaration).unwrap()).unwrap();
    let error = scenario_package::validate(temp.path()).unwrap_err();
    assert!(
        error.message.contains("creature.animal.bat.common"),
        "{error}"
    );
}

#[test]
fn scenarios_without_assets_have_no_palette() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
    let engine = Engine::memory(scenario_package::load(&root, 5, None, false).unwrap()).unwrap();
    assert_eq!(engine.palette(ActorId(1)), None);
    let state = engine.state(ActorId(1)).unwrap();
    assert!(state
        .observation
        .visible_cells
        .iter()
        .all(|c| c.asset.is_none()));
}

#[test]
fn a_region_must_forecast_the_assets_it_shows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(ROOT);
    let temp = tempfile::tempdir().unwrap();
    crate::support::copy_package(&root, temp.path());
    // Rats in the stone hall, whose theme doesn't name their asset.
    let manifest = temp.path().join("scenario.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace(
            "stone = [\"terrain.floor.stone\", \"terrain.wall.stone\"]",
            "stone = [\"terrain.floor.stone\"]",
        ),
    )
    .unwrap();
    let error = scenario_package::validate(temp.path()).unwrap_err();
    assert!(error.message.contains("terrain.wall.stone"), "{error}");
    std::fs::write(
        &manifest,
        text.replace("asset = \"item.currency.coin\"", "asset = \"Item Coin\""),
    )
    .unwrap();
    let error = scenario_package::validate(temp.path()).unwrap_err();
    assert!(
        error.message.contains("Invalid asset identifier"),
        "{error}"
    );
    std::fs::write(
        &manifest,
        text.replace("vault = [", "unknown = [\"x\"]\nvault = ["),
    )
    .unwrap();
    let error = scenario_package::validate(temp.path()).unwrap_err();
    assert!(error.message.contains("unknown theme"), "{error}");
}

// ----- Over WebSocket -----

use crate::wire_client::WireClient as Client;

async fn receive(client: &mut Client) -> Option<ServerMessage> {
    client.receive().await
}
async fn connect(address: &str, token: &str) -> Client {
    let (socket, _) = connect_async(address).await.unwrap();
    let mut client = Client::new(socket);
    let hello = ClientMessage::Hello {
        protocol: PROTOCOL_VERSION,
        token: token.into(),
        frontend: "test".into(),
    };
    client
        .send(Message::Text(serde_json::to_string(&hello).unwrap().into()))
        .await
        .unwrap();
    assert!(matches!(
        receive(&mut client).await,
        Some(ServerMessage::Welcome { .. })
    ));
    client
}

/// A client's view, kept current from snapshots and updates, with every
/// palette message it got.
struct Viewer {
    client: Client,
    state: StateView,
    branch: BranchId,
    palettes: Vec<(Option<String>, PaletteUpdate)>,
    palette_positions: Vec<(u64, usize)>,
    outcome_sequences: Vec<u64>,
    step: usize,
}

impl Viewer {
    /// Attach, taking the snapshot and the palette that follows it.
    async fn attach(address: &str, token: &str) -> Self {
        let mut client = connect(address, token).await;
        client
            .request("attach", Request::Attach { actor: ActorId(1) })
            .await;
        let Some(ServerMessage::Snapshot { snapshot, .. }) = receive(&mut client).await else {
            panic!("expected a snapshot")
        };
        let mut viewer = Self {
            client,
            state: Arc::unwrap_or_clone(snapshot.state),
            branch: snapshot.branch,
            palettes: Vec::new(),
            palette_positions: Vec::new(),
            outcome_sequences: Vec::new(),
            step: 0,
        };
        viewer.until(|v| !v.palettes.is_empty()).await;
        viewer
    }

    fn take(&mut self, message: ServerMessage) -> Option<ServerMessage> {
        match message {
            ServerMessage::Update { update } => {
                match update.body {
                    UpdateBody::Outcome { .. } => {
                        self.outcome_sequences.push(update.cursor.sequence);
                    }
                    UpdateBody::Observation { state, .. } => {
                        self.state = Arc::unwrap_or_clone(state)
                    }
                    UpdateBody::ObservationDelta { state, .. } => {
                        self.state = state.apply(&self.state).unwrap()
                    }
                    _ => {}
                }
                None
            }
            ServerMessage::Palette {
                request_id,
                palette,
                context,
            } => {
                self.palette_positions
                    .push((context.cursor.sequence, self.outcome_sequences.len()));
                self.palettes.push((request_id, palette));
                None
            }
            other => Some(other),
        }
    }

    async fn until(&mut self, done: impl Fn(&Self) -> bool) {
        while !done(self) {
            let message = receive(&mut self.client).await.expect("connected");
            self.take(message);
        }
    }

    /// Act, returning the error if it was refused.
    async fn act(&mut self, action: Action) -> Option<ErrorCode> {
        self.step += 1;
        let id = format!("step-{}", self.step);
        let request = Request::Command {
            context: self.client.input_context(),
            branch: self.branch.clone(),
            command: Command::Act { action },
        };
        self.client.request(&id, request).await;
        let mut admitted = None;
        loop {
            let message = receive(&mut self.client).await.expect("connected");
            let resolved = match &message {
                ServerMessage::Update { update } => match &update.body {
                    UpdateBody::Intention { status, .. }
                        if admitted.as_ref() == Some(&status.intention) =>
                    {
                        match status.phase {
                            IntentionPhase::Resolved => Some(None),
                            IntentionPhase::Failed => Some(Some(ErrorCode::InvalidAction)),
                            _ => None,
                        }
                    }
                    _ => None,
                },
                _ => None,
            };
            match self.take(message) {
                Some(ServerMessage::Ack {
                    request_id,
                    receipt,
                    ..
                }) if request_id == id => {
                    let RequestReceipt::Admitted { intention, .. } = receipt else {
                        panic!("gameplay admission receipt required")
                    };
                    admitted = Some(intention);
                }
                Some(ServerMessage::Error {
                    request_id: Some(request_id),
                    code,
                    ..
                }) if request_id == id => return Some(code),
                _ => {}
            }
            if let Some(result) = resolved {
                self.client.resolution_readiness().await;
                return result;
            }
        }
    }

    /// Step east. The server runs rats between the character's turns, so
    /// wait for the character to be ready; while it's ready, time waits for
    /// it, so a refused step then means a rat is in the way.
    async fn east(&mut self) {
        for _ in 0..200 {
            if !self.state.observation.ready {
                let message = receive(&mut self.client).await.expect("connected");
                self.take(message);
                continue;
            }
            let moved = self
                .act(Action::Move {
                    direction: Direction::East,
                })
                .await;
            if moved.is_none() {
                return;
            }
            if self.state.observation.ready {
                self.act(Action::Wait).await;
            }
        }
        panic!("blocked for good");
    }
}

fn full(update: &PaletteUpdate) -> &BTreeSet<String> {
    match &update.body {
        PaletteBody::Full { assets } => assets,
        body => panic!("expected a full palette, got {body:?}"),
    }
}

#[tokio::test]
async fn clients_get_a_full_palette_then_deltas_and_can_ask_for_it_again() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("ws://{}", listener.local_addr().unwrap());
    let service = Simulation::start(Service::new(Engine::memory(caves()).unwrap()));
    let accounts = vec![
        Account {
            role: AccessRole::Player,
            user: "alice".into(),
            token: "alice-test-token".into(),
            actors: BTreeSet::from([ActorId(1)]),
        },
        Account {
            role: AccessRole::Spectator,
            user: "bob".into(),
            token: "bob-test-token".into(),
            actors: BTreeSet::from([ActorId(1)]),
        },
    ];
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(serve(listener, service, accounts, async {
        let _ = stopped.await;
    }));

    // Attaching sends the whole palette, unasked.
    let mut player = Viewer::attach(&address, "alice-test-token").await;
    player.client.acquire_control("control").await;
    let (request, first) = &player.palettes[0];
    assert_eq!(*request, None);
    assert_eq!(first.revision, 1);
    assert_eq!(*full(first), union(&[stone(), cave()]));
    let mut spectator = Viewer::attach(&address, "bob-test-token").await;
    assert_eq!(*full(&spectator.palettes[0].1), union(&[stone(), cave()]));

    // One forecast change brackets its causal Outcome with additions then
    // removals. Clients must receive and apply both ordered deltas.
    for _ in 0..INTO_CAVE + ACROSS_CAVE {
        player.east().await;
    }
    player.until(|v| v.palettes.len() >= 3).await;
    assert_eq!(
        player.palettes.len(),
        3,
        "one two-phase change: {:?}",
        player.palettes
    );
    let expected_additions = PaletteUpdate {
        revision: 2,
        body: PaletteBody::Delta {
            base: 1,
            added: vault(),
            removed: BTreeSet::new(),
        },
    };
    let expected_removals = PaletteUpdate {
        revision: 3,
        body: PaletteBody::Delta {
            base: 2,
            added: BTreeSet::new(),
            removed: stone(),
        },
    };
    spectator.until(|v| v.palettes.len() >= 3).await;
    for viewer in [&player, &spectator] {
        assert_eq!(viewer.palettes[1], (None, expected_additions.clone()));
        assert_eq!(viewer.palettes[2], (None, expected_removals.clone()));
        let (before_sequence, before_outcomes) = viewer.palette_positions[1];
        let (after_sequence, after_outcomes) = viewer.palette_positions[2];
        assert_eq!(after_sequence, before_sequence + 1);
        assert_eq!(after_outcomes, before_outcomes + 1);
        assert_eq!(
            viewer.outcome_sequences[before_outcomes], after_sequence,
            "exactly one ordered Outcome separates forecast additions and removals"
        );
        let mut held = full(&viewer.palettes[0].1).clone();
        let PaletteBody::Delta { added, removed, .. } = &viewer.palettes[1].1.body else {
            unreachable!()
        };
        for asset in removed {
            held.remove(asset);
        }
        held.extend(added.iter().cloned());
        assert_eq!(held, union(&[stone(), cave(), vault()]));
        let PaletteBody::Delta { added, removed, .. } = &viewer.palettes[2].1.body else {
            unreachable!()
        };
        for asset in removed {
            held.remove(asset);
        }
        held.extend(added.iter().cloned());
        assert_eq!(held, union(&[cave(), vault()]));
    }

    // Asking gets the whole final palette at the next exact revision.
    spectator.client.request("palette", Request::Palette).await;
    spectator.until(|v| v.palettes.len() >= 4).await;
    let (request, again) = &spectator.palettes[3];
    assert_eq!(request.as_deref(), Some("palette"));
    assert_eq!(again.revision, 4);
    assert_eq!(*full(again), union(&[cave(), vault()]));

    // Reconnecting starts over with the whole palette.
    drop(spectator);
    let reconnected = Viewer::attach(&address, "bob-test-token").await;
    let (_, fresh) = &reconnected.palettes[0];
    assert_eq!(fresh.revision, 1);
    assert_eq!(*full(fresh), union(&[cave(), vault()]));
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[test]
fn rogue_recipes_and_both_presets_forecast_disclosed_assets_including_the_potion_pool() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue-exploration");
    let manifest = scenario_package::resolve_source(&root).unwrap().manifest;
    let forecast: BTreeSet<_> = manifest
        .themes
        .iter()
        .flat_map(|theme| manifest.assets[theme].iter().map(String::as_str))
        .collect();
    assert_eq!(manifest.characters.len(), 2);
    for character in &manifest.characters {
        assert_eq!(
            character.asset.as_deref(),
            Some("creature.humanoid.human.common")
        );
    }
    let mut assetless = BTreeSet::new();
    for (key, archetype) in &manifest.archetypes {
        let assets: Vec<_> = if let Some(pool) = &archetype.appearance_pool {
            manifest.appearance_pools[pool]
                .appearances
                .iter()
                .map(|entry| entry.asset.as_deref())
                .collect()
        } else {
            vec![archetype.asset.as_deref()]
        };
        for asset in assets {
            if let Some(asset) = asset {
                assert!(
                    forecast.contains(asset),
                    "missing theme forecast for {key}: {asset}"
                );
            } else {
                assetless.insert(key.as_str());
            }
        }
    }
    // Every current Rogue recipe, including the opt-in physical torch, now
    // names an explicit disclosed cosmetic asset forecast by the package.
    assert!(assetless.is_empty());
    assert_eq!(
        manifest.archetypes["rogue.torch"].asset.as_deref(),
        Some("item.tool.torch")
    );
    assert!(manifest.archetypes["rogue.torch"].appearance_pool.is_none());
    assert_eq!(
        manifest.appearance_pools["rogue.potions"].appearances[0]
            .asset
            .as_deref(),
        Some("item.consumable.potion.amber")
    );
    assert!(serde_json::to_vec(&forecast).unwrap().len() + 4096 < MAX_RESPONSE_BYTES);
}

#[test]
fn authored_assetless_torch_discloses_no_asset_and_does_not_change_the_palette() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue-exploration");
    let production = scenario_package::resolve_source(&root).unwrap().manifest;
    let mut torch = production.archetypes["rogue.torch"].clone();
    assert_eq!(torch.asset.as_deref(), Some("item.tool.torch"));
    // Preserve the optional-asset boundary witness independently of the
    // production art choice: absence must never invent a cosmetic asset.
    torch.asset = None;
    assert!(torch.appearance_pool.is_none());
    assert!(torch.held_light.is_some());

    let expected = Engine::memory(caves()).unwrap().palette(ActorId(1));
    let mut scenario = caves();
    let source = scenario.package.as_ref().unwrap();
    let mut manifest = source.manifest.clone();
    manifest.archetypes.insert("rogue.torch".into(), torch);
    manifest.characters[0]
        .loadout
        .push(scenario_package::CharacterLoadout {
            archetype: "rogue.torch".into(),
            quantity: scenario_package::QuantityExpression::Fixed(1),
            equipped_slot: None,
        });
    let package = scenario_package::Package::from_parts_scripted(
        manifest,
        source.region_defs().unwrap(),
        &source.rules_source,
        source.scripts.clone(),
    )
    .unwrap();
    package.check().unwrap();
    let reads = package.sources.files_read();
    assert_eq!(
        package.palette(std::iter::empty()),
        source.palette(std::iter::empty()),
        "declaring an assetless portable item adds no synthetic asset"
    );
    assert_eq!(package.sources.files_read(), reads);
    scenario.package = Some(Arc::new(package));
    let engine = Engine::memory(scenario).unwrap();
    let state = engine.state(ActorId(1)).unwrap();
    let tools: Vec<_> = state
        .observation
        .inventory
        .iter()
        .filter(|item| item.class == ItemClass::Tool)
        .collect();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "torch");
    assert_eq!(tools[0].quantity, 1);
    assert!(
        tools[0].asset.is_none(),
        "observation preserves authored absence"
    );
    assert_eq!(
        engine.palette(ActorId(1)),
        expected,
        "carrying an explicitly assetless torch cannot invent palette authority"
    );
}
