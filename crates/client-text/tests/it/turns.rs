//! Whole turns through the engine over a scripted server: what is sent, and
//! the one passage that comes back.
use std::collections::VecDeque;
use std::time::Duration;
use tor_client_common::test_support::equipment_slot;

use tor_client_common::{ClientState, Palette};
use tor_client_text::engine::{turn::Link, Engine, Outcome};
use tor_protocol::*;

/// What a scripted server sends in answer to a request.
#[allow(clippy::large_enum_variant)] // Test frames are few and short-lived.
enum Frame {
    Ack,
    Admitted,
    Readiness(Readiness),
    Intention(IntentionPhase),
    Reject(ErrorCode),
    RejectActionWithDetail {
        message: &'static str,
        correlated: bool,
        current_scope: bool,
    },
    ExecutionRefusal(ErrorCode),
    /// The next observation, with the action event it follows.
    View(StateView, Option<Event>),
    /// The next observation with one server-authored fact in its outcome.
    ViewWithFact(StateView, OutcomeFact),
    /// The status of the journey this request started.
    Journey(TravelPhase),
    TravelObstructed(TravelObstruction),
    /// Play stopped; whose move it is.
    Waiting(Waiting),
    Resync,
    CreatureCatalog(CreatureCatalogPage),
    WizardReport(tor_protocol::WizardReport),
    WeaponPreview(AbilityWeaponPreview),
    ProjectileChoices(ProjectileChoicePage),
    SnapshotReply,
    Control(bool),
}

impl Frame {
    fn is_view(&self) -> bool {
        matches!(self, Self::View(..) | Self::ViewWithFact(..))
    }
}

type Responder = Box<dyn FnMut(&Request, &StateView) -> Vec<Frame>>;

/// A server that answers requests from a script, through the real client
/// state so every update is validated as the real connection's would be.
struct Scripted {
    client: ClientState,
    role: AccessRole,
    palette: Palette,
    sent: Vec<Request>,
    queue: VecDeque<ServerMessage>,
    respond: Responder,
    sequence: u64,
    context: StreamContext,
    requests: u64,
    journey: Option<(EntryId, String, u64)>,
}

fn branch() -> BranchId {
    BranchId("main".into())
}

fn entry(id: String, tick: u64, content: HistoryContent) -> HistoryEntry {
    HistoryEntry {
        facts: vec![],
        id: EntryId(id),
        branch: branch(),
        actor: ActorId(1),
        tick,
        author: Author::Backend {
            component: "test".into(),
        },
        audience: Audience::Actor,
        content,
    }
}

impl Scripted {
    fn new(
        state: StateView,
        respond: impl FnMut(&Request, &StateView) -> Vec<Frame> + 'static,
    ) -> Self {
        let snapshot = Snapshot {
            readiness: tor_protocol::Readiness {
                revision: 0,
                admission: state.observation.ready,
                resume: vec![],
                cancel: vec![],
            },
            context: fixture_context(),
            intentions: Vec::new(),
            travel: None,
            actor: ActorId(1),
            branch: branch(),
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
        };
        Self {
            client: ClientState::from_snapshot(snapshot).unwrap(),
            role: AccessRole::Player,
            palette: Palette::default(),
            sent: Vec::new(),
            queue: VecDeque::new(),
            respond: Box::new(respond),
            sequence: 0,
            context: fixture_context(),
            requests: 0,
            journey: None,
        }
    }

    fn update(&mut self, tick: u64, body: UpdateBody) -> ServerMessage {
        self.sequence += 1;
        ServerMessage::Update {
            update: Box::new(StreamUpdate {
                context: self.context.clone(),
                actor: ActorId(1),
                branch: branch(),
                cursor: StreamCursor {
                    sequence: self.sequence,
                    tick,
                },
                body,
            }),
        }
    }

    fn reply_context(&self) -> ReplyContext {
        let mut projected = self.client.clone();
        for message in &self.queue {
            if let ServerMessage::Update { update } = message {
                projected.apply(*update.clone()).unwrap();
            }
        }
        projected.reply_context()
    }

    /// The tick and revision the queued messages will have reached.
    fn last(&self) -> (u64, u64) {
        let mut at = (self.client.cursor().tick, self.client.state().revision);
        for message in &self.queue {
            if let ServerMessage::Update { update } = message {
                at.0 = update.cursor.tick;
                if let UpdateBody::Observation { state, .. } = &update.body {
                    at.1 = state.revision;
                }
            }
        }
        at
    }
}

impl Link for Scripted {
    fn completed_observation_request(&self, id: &str, message: &ServerMessage) -> bool {
        matches!(message, ServerMessage::Update { update }
            if matches!(&update.body, UpdateBody::Observation { state, .. }
                if state.snapshot == SnapshotId(format!("observe-{id}"))))
    }

    fn is_synchronized(&self) -> bool {
        true
    }
    fn client(&self) -> &ClientState {
        &self.client
    }
    fn palette(&self) -> &Palette {
        &self.palette
    }
    fn role(&self) -> AccessRole {
        self.role
    }
    fn set_pace(&mut self, _: Duration) {}
    fn pace(&self) -> Duration {
        Duration::ZERO
    }
    async fn send(
        &mut self,
        request: Request,
    ) -> Result<String, tor_client_text::engine::turn::Error> {
        self.requests += 1;
        let id = format!("r{}", self.requests);
        if matches!(request, Request::Observe) {
            let mut projected = self.client.clone();
            for message in &self.queue {
                if let ServerMessage::Update { update } = message {
                    projected.apply(*update.clone()).unwrap();
                }
            }
            let mut state = projected.state().clone();
            state.snapshot = SnapshotId(format!("observe-{id}"));
            state.revision += 1;
            let message = self.update(
                projected.cursor().tick,
                UpdateBody::Observation {
                    state: state.into(),
                    event: None,
                },
            );
            self.queue.push_back(message);
            self.sent.push(request);
            return Ok(id);
        }
        let mut frames = (self.respond)(&request, self.client.state());
        // Immediate synthetic action receipts follow their committed effects.
        // Tests of queued lifecycle ordering use explicit Admitted frames.
        if matches!(
            request,
            Request::Command {
                command: Command::Act { .. },
                ..
            }
        ) && !frames.iter().any(|frame| matches!(frame, Frame::Admitted))
            && frames.iter().any(Frame::is_view)
        {
            if let Some(ack) = frames.iter().position(|frame| matches!(frame, Frame::Ack)) {
                let receipt = frames.remove(ack);
                let after_effects = frames
                    .iter()
                    .rposition(Frame::is_view)
                    .expect("view checked above")
                    + 1;
                // A later actor's frames after Waiting are not this receipt's effects.
                let before_wait = frames
                    .iter()
                    .position(|frame| matches!(frame, Frame::Waiting(_)))
                    .unwrap_or(after_effects);
                frames.insert(after_effects.min(before_wait), receipt);
            }
        }
        let destination = match &request {
            Request::Command {
                command: Command::Travel { destination, .. },
                ..
            } => Some(destination.clone()),
            _ => None,
        };
        for frame in frames {
            let message = match frame {
                Frame::SnapshotReply => {
                    let mut snapshot = self.client.reset_snapshot().unwrap();
                    snapshot.context.epoch += 1;
                    self.context = snapshot.context.clone();
                    ServerMessage::Snapshot {
                        request_id: id.clone(),
                        snapshot: Box::new(snapshot),
                    }
                }
                Frame::ProjectileChoices(page) => ServerMessage::ProjectileChoices {
                    context: self.reply_context(),
                    request_id: id.clone(),
                    page: Box::new(page),
                },
                Frame::WeaponPreview(preview) => ServerMessage::AbilityWeaponPreview {
                    context: self.reply_context(),
                    request_id: id.clone(),
                    preview: Box::new(preview),
                },
                Frame::WizardReport(report) => ServerMessage::WizardReport {
                    context: self.reply_context(),
                    request_id: id.clone(),
                    report: Box::new(report),
                },
                Frame::CreatureCatalog(page) => ServerMessage::CreatureCatalog {
                    context: self.reply_context(),
                    request_id: id.clone(),
                    page: Box::new(page),
                },
                Frame::Readiness(readiness) => {
                    let (tick, _) = self.last();
                    self.update(tick, UpdateBody::Readiness { readiness })
                }
                Frame::Admitted => ServerMessage::Ack {
                    context: self.reply_context(),
                    request_id: id.clone(),
                    receipt: RequestReceipt::Admitted {
                        actor: ActorId(1),
                        branch: branch(),
                        intention: IntentionId(format!("intent-{id}")),
                        entry_id: EntryId(format!("intent-{id}")),
                        phase: IntentionPhase::Queued,
                    },
                },
                Frame::Intention(phase) => {
                    let (tick, _) = self.last();
                    self.update(
                        tick,
                        UpdateBody::Intention {
                            failure: None,
                            status: IntentionStatus {
                                actor: ActorId(1),
                                branch: branch(),
                                intention: IntentionId(format!("intent-{id}")),
                                entry_id: EntryId(format!("intent-{id}")),
                                phase,
                            },
                        },
                    )
                }
                Frame::Ack => ServerMessage::Ack {
                    context: self.reply_context(),
                    request_id: id.clone(),
                    receipt: RequestReceipt::Immediate {
                        actor: ActorId(1),
                        branch: branch(),
                        entry_id: destination
                            .as_ref()
                            .map(|_| EntryId(format!("journey-{id}"))),
                    },
                },
                Frame::Reject(code) => ServerMessage::Error {
                    scope: ErrorScope::Attached {
                        context: self.reply_context(),
                    },
                    request_id: Some(id.clone()),
                    code,
                    message: String::new(),
                },
                Frame::RejectActionWithDetail {
                    message,
                    correlated,
                    current_scope,
                } => {
                    let mut context = self.reply_context();
                    if !current_scope {
                        context.branch = BranchId("another-branch".into());
                    }
                    ServerMessage::Error {
                        scope: ErrorScope::Attached { context },
                        request_id: Some(if correlated {
                            id.clone()
                        } else {
                            "other-action".into()
                        }),
                        code: ErrorCode::InvalidAction,
                        message: message.into(),
                    }
                }
                Frame::ExecutionRefusal(code) => ServerMessage::Error {
                    scope: ErrorScope::Attached {
                        context: self.reply_context(),
                    },
                    request_id: None,
                    code,
                    message: "Earned growth exceeds the supported resource limit. Your action is still queued. You can cancel it to choose another action.".into(),
                },
                Frame::Waiting(on) => ServerMessage::Waiting { on },
                Frame::Control(has_control) => {
                    let (tick, _) = self.last();
                    self.update(tick, UpdateBody::Control { has_control })
                }
                Frame::Resync => {
                    let mut projected = self.client.clone();
                    for message in &self.queue {
                        if let ServerMessage::Update { update } = message {
                            projected.apply(*update.clone()).unwrap();
                        }
                    }
                    let mut snapshot = projected.reset_snapshot().unwrap();
                    snapshot.context.epoch += 1;
                    self.context = snapshot.context.clone();
                    ServerMessage::Snapshot {
                        request_id: "unsolicited".into(),
                        snapshot: Box::new(snapshot),
                    }
                }
                frame @ (Frame::View(..) | Frame::ViewWithFact(..)) => {
                    let (mut state, event, fact) = match frame {
                        Frame::View(state, event) => (state, event, None),
                        Frame::ViewWithFact(state, fact) => (state, None, Some(fact)),
                        _ => unreachable!(),
                    };
                    let (tick, revision) = self.last();
                    state.revision = revision + 1;
                    state.snapshot = SnapshotId(format!("view-{id}-{}", self.sequence));
                    state.observation.tick = state.observation.tick.max(tick);
                    let tick = state.observation.tick;
                    let event = event.map(|event| {
                        Box::new(entry(
                            format!("{id}-{}", self.sequence),
                            tick,
                            HistoryContent::Action {
                                action: Action::Wait,
                                event: Box::new(event),
                            },
                        ))
                    });
                    let mut preceding = self.client.clone();
                    for message in &self.queue {
                        if let ServerMessage::Update { update } = message {
                            preceding.apply(*update.clone()).unwrap();
                        }
                    }
                    let action = event.as_deref().and_then(|entry| match &entry.content {
                        HistoryContent::Action { event, .. } => Some(event.as_ref()),
                        _ => None,
                    });
                    let mut facts = OutcomeFacts::capture(
                        &preceding.state().observation,
                        &state.observation,
                        action,
                    );
                    facts.facts.extend(fact);
                    let outcome = self.update(
                        tick,
                        UpdateBody::Outcome {
                            visual_changed: true,
                            facts,
                            event,
                        },
                    );
                    self.queue.push_back(outcome);
                    self.update(
                        tick,
                        UpdateBody::Observation {
                            state: state.into(),
                            event: None,
                        },
                    )
                }
                frame @ (Frame::Journey(_) | Frame::TravelObstructed(_)) => {
                    let (phase, obstruction) = match frame {
                        Frame::Journey(phase) => (phase, None),
                        Frame::TravelObstructed(reason) => (TravelPhase::Blocked, Some(reason)),
                        _ => unreachable!(),
                    };
                    let destination = destination.clone().expect("a journey");
                    let journey_id = EntryId(format!("journey-{id}"));
                    let (tick, _) = self.last();
                    let first = self
                        .journey
                        .as_ref()
                        .is_none_or(|(old, ..)| *old != journey_id);
                    let steps = if first {
                        0
                    } else {
                        self.journey.as_ref().unwrap().2 + u64::from(obstruction.is_none())
                    };
                    self.journey = Some((journey_id.clone(), destination.clone(), steps));
                    let entry = first.then(|| {
                        Box::new(entry(
                            journey_id.0.clone(),
                            tick,
                            HistoryContent::Travel {
                                destination: destination.clone(),
                            },
                        ))
                    });
                    self.update(
                        tick,
                        UpdateBody::Travel {
                            obstruction,
                            status: TravelStatus {
                                id: journey_id,
                                destination,
                                completed_steps: steps,
                                phase,
                            },
                            entry,
                        },
                    )
                }
            };
            self.queue.push_back(message);
        }
        self.sent.push(request);
        Ok(id)
    }
    async fn next(
        &mut self,
        _: Duration,
    ) -> Result<Option<ServerMessage>, tor_client_text::engine::turn::Error> {
        let Some(message) = self.queue.pop_front() else {
            return Ok(None);
        };
        if let ServerMessage::Update { update } = &message {
            self.client
                .apply(*update.clone())
                .map_err(|e| format!("{e:?}"))?;
        }
        if let ServerMessage::Snapshot { snapshot, .. } = &message {
            self.client.replace_snapshot(*snapshot.clone()).unwrap();
        }
        Ok(Some(message))
    }
}

fn publish_between_turns(
    link: &mut Scripted,
    engine: &mut Engine,
    mut after: StateView,
) -> Vec<tor_client_text::engine::chronicle::Beat> {
    let before = link.client.state().clone();
    after.revision = before.revision + 1;
    after.snapshot = SnapshotId(format!("between-{}", link.sequence));
    let tick = after.observation.tick;
    let facts = OutcomeFacts::capture(&before.observation, &after.observation, None);
    let mut beats = Vec::new();
    for body in [
        UpdateBody::Outcome {
            facts,
            event: None,
            visual_changed: true,
        },
        UpdateBody::Observation {
            state: after.into(),
            event: None,
        },
    ] {
        let previous = link.client.state().clone();
        let message = link.update(tick, body);
        if let ServerMessage::Update { update } = &message {
            link.client.apply(*update.clone()).unwrap();
        }
        beats.extend(engine.between_turns(link, &previous, &message));
    }
    beats
}

fn state() -> StateView {
    serde_json::from_value(serde_json::json!({
        "snapshot":"turn-fixture","wizard_game":false,"revision":"0","observation":{
        "actor":"1","self_target":super::actor_target(1),"tick":"0","position":{"x":0,"y":0,"z":0},"ready":true,
        "places":[],"visible_cells":(0..7).map(|x| serde_json::json!({
            "key":format!("cell-{x}"),"position":{"x":x,"y":0,"z":0},
            "wall":false,"material":"stone","lit":true,"place_hint":x==1 || x==6,
            "trap":null,"object_presentation":null,"stairs_up":false,"stairs_down":false
        })).collect::<Vec<_>>(),
        "ground_items":[
            {"presentation":null,"supply_reachable":false,"reachable":true,"item":{"known_currency":null,"known_supply":null,"quantity":"1","class":"misc","appearance":"item","identified":true,"identity":"item.misc.fixture","knowledge":tor_protocol::ItemKnowledge::default(),"id":super::item_target(1),"name":"copper token","description":"A small copper disc."},"position":{"x":0,"y":0,"z":0}},
            {"presentation":null,"supply_reachable":false,"reachable":false,"item":{"known_currency":null,"known_supply":null,"quantity":"1","class":"misc","appearance":"item","identified":true,"identity":"item.misc.fixture","knowledge":tor_protocol::ItemKnowledge::default(),"id":super::item_target(2),"name":"stone tablet","description":"A weathered slab of stone."},"position":{"x":6,"y":0,"z":0}}
        ],"inventory":[],"charts":[],"linked_holds":[],"public_effects":[],"visible_actors":[],
        "combat":{"own_stats":tor_client_common::test_support::stats(),"public_plan":null,"hp":"50","max_hp":"50","sequence":null,"preparation_remaining":null,"preparation_active":false,
            "recovery_remaining":"0","actors":[],"events":[],"victory":false,"dead":false,"terminal":false}}})).unwrap()
}

/// The view after walking `steps` cells east.
fn east(mut s: StateView, steps: i32) -> StateView {
    for c in &mut s.observation.visible_cells {
        c.position.x -= steps;
    }
    for g in &mut s.observation.ground_items {
        g.position.x -= steps;
        g.reachable = g.position == Position { x: 0, y: 0, z: 0 };
    }
    for a in &mut s.observation.visible_actors {
        a.position.x -= steps;
    }
    s.observation.tick += 10 * steps as u64;
    s
}

fn figure(id: u64, name: &str, x: i32) -> ActorView {
    ActorView {
        airborne: false,
        gender: None,
        appearance_seed: None,
        worn: Vec::new(),
        name: name.into(),
        description: String::new(),
        id: super::actor_target(id),
        position: Position { x, y: 0, z: 0 },
        asset: None,
    }
}

fn take(mut s: StateView, item: ItemTarget) -> StateView {
    let index = s
        .observation
        .ground_items
        .iter()
        .position(|g| g.item.id == item)
        .unwrap();
    let g = s.observation.ground_items.remove(index);
    s.observation.inventory.push(g.item);
    s
}

fn not_ready(mut s: StateView) -> StateView {
    s.observation.ready = false;
    s
}

async fn play(link: &mut Scripted, engine: &mut Engine, line: &str) -> String {
    match engine.play(link, line).await.unwrap() {
        Outcome::Passage(text) | Outcome::Quit(text) => text,
    }
}

fn is_travel(request: &Request) -> bool {
    matches!(
        request,
        Request::Command {
            command: Command::Travel { .. },
            ..
        }
    )
}

fn is_act(request: &Request, wanted: &Action) -> bool {
    matches!(request, Request::Command { command: Command::Act { action, .. }, .. } if action == wanted)
}

fn unused_item_target(now: &StateView) -> ItemTarget {
    (1..=u64::MAX)
        .map(super::item_target)
        .find(|id| {
            !now.observation.inventory.iter().any(|item| item.id == *id)
                && !now
                    .observation
                    .ground_items
                    .iter()
                    .any(|g| g.item.id == *id)
        })
        .expect("a test scene cannot use all item targets")
}

/// Move the requested quantity off a fixture stack, keeping a distinct
/// result target when the source stack is only partly transferred.
fn transfer_stack(stack: &mut ItemView, requested: Option<u64>, now: &StateView) -> ItemView {
    let n = requested.unwrap_or(stack.quantity).min(stack.quantity);
    stack.quantity -= n;
    let mut result = stack.clone();
    result.quantity = n;
    if stack.quantity != 0 {
        result.id = unused_item_target(now);
    }
    result
}

/// A server where journeys arrive and pickups succeed.
fn obliging(request: &Request, now: &StateView) -> Vec<Frame> {
    match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut frames = vec![Frame::Ack];
            for step in 1..=6 {
                frames.push(Frame::View(
                    east(now.clone(), step),
                    Some(Event::Moved {
                        direction: Direction::East,
                    }),
                ));
            }
            frames.push(Frame::Journey(TravelPhase::Arrived));
            frames
        }
        Request::Command {
            command:
                Command::Act {
                    action: Action::Take { item, quantity },
                    ..
                },
            ..
        } => {
            let mut after = now.clone();
            let index = after
                .observation
                .ground_items
                .iter()
                .position(|g| g.item.id == *item)
                .unwrap();
            let source = &mut after.observation.ground_items[index].item;
            let thing = transfer_stack(source, *quantity, now);
            if source.quantity == 0 {
                after.observation.ground_items.remove(index);
            }
            let event = Event::Taken {
                item: *item,
                result: thing.id,
                quantity: thing.quantity,
            };
            after.observation.inventory.push(thing);
            vec![Frame::View(after, Some(event)), Frame::Ack]
        }
        Request::Command {
            command:
                Command::Act {
                    action: Action::Drop { item, quantity },
                    ..
                },
            ..
        } => {
            let mut after = now.clone();
            let index = after
                .observation
                .inventory
                .iter()
                .position(|i| i.id == *item)
                .unwrap();
            let source = &mut after.observation.inventory[index];
            let thing = transfer_stack(source, *quantity, now);
            if source.quantity == 0 {
                after.observation.inventory.remove(index);
            }
            let event = Event::Dropped {
                item: *item,
                result: thing.id,
                quantity: thing.quantity,
            };
            after.observation.ground_items.push(GroundItemView {
                presentation: None,
                reachable: true,
                item: thing,
                position: Position { x: 0, y: 0, z: 0 },
                supply_reachable: false,
            });
            vec![Frame::View(after, Some(event)), Frame::Ack]
        }
        _ => vec![Frame::Ack],
    }
}

#[tokio::test]
async fn an_approach_and_a_pickup_are_one_sentence() {
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "get tablet").await;
    let (told, arrival) = text.split_once('\n').unwrap();
    assert_eq!(told, "You walk over to the stone tablet and pick it up.");
    // The tablet was in another place, so that place is described: the
    // character was walked into it. Unnamed, it's titled by what it is.
    assert!(
        arrival.starts_with("Open, drafty space\nYou are in an open"),
        "{arrival}"
    );
    assert!(
        arrival.contains("A copper token lies to the west."),
        "{arrival}"
    );
    assert!(is_travel(&link.sent[0]));
    assert!(is_act(
        &link.sent[1],
        &Action::Take {
            item: super::item_target(2),
            quantity: None
        }
    ));
    // "It" is what was just taken.
    assert_eq!(
        play(&mut link, &mut engine, "x it").await,
        "A weathered slab of stone. You're carrying it."
    );
}

#[tokio::test]
async fn equipment_goal_sends_matching_socket_and_tells_preparation() {
    let mut initial = state();
    let mut ring = initial.observation.ground_items.remove(0).item;
    ring.name = "silver ring".into();
    ring.class = ItemClass::Ring;
    if !ring.identified {
        ring.identity = ring.class.unknown_identity();
    }
    let item = ring.id;
    initial.observation.inventory.push(ring);
    initial.observation.interactions = Some(InteractionView {
        refused: vec![],
        curse_blocked: vec![],
        identification: None,
        completed: Vec::new(),
        slots: vec![
            equipment_slot("ring", "on a finger", false),
            equipment_slot("ring", "on a finger", false),
        ],
        preparation: None,
        inventory: vec![ItemInteractionView {
            item,
            slot: Some(equipment_slot("ring", "on a finger", false)),
            equipped_slot: None,
            known_cursed: None,
            known_protected: None,
            known_projectile_bonus: None,
            known_equipment: None,
            drinkable: false,
            edible: false,
            readable: false,
            zappable: false,
            portable_light: None,
            device_activation: None,
            charges: None,
        }],
    });
    let mut link = Scripted::new(initial, move |request, now| {
        assert!(is_act(request, &Action::Equip { item, slot: 0 }));
        let mut after = now.clone();
        after.observation.interactions.as_mut().unwrap().inventory[0].equipped_slot = Some(0);
        after
            .observation
            .interactions
            .as_mut()
            .unwrap()
            .completed
            .push(Action::Equip { item, slot: 0 });
        vec![
            Frame::View(
                after,
                Some(Event::ItemStarted {
                    action: Action::Equip { item, slot: 0 },
                }),
            ),
            Frame::Ack,
        ]
    });
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "wear silver ring").await,
        "You begin to equip the silver ring. You finish equipping the silver ring."
    );
    assert_eq!(link.sent.len(), 1);
    assert_eq!(
        play(&mut link, &mut engine, "wear silver ring").await,
        "That item is already equipped."
    );
    assert_eq!(link.sent.len(), 1, "refusal spends no turn");
}

#[tokio::test]
async fn ability_goals_submit_once_from_the_current_position_and_tell_preparation() {
    let target = super::actor_target(42);
    for (verb, ability, technique) in [
        (
            "powerstrike",
            "power_strike",
            tor_client_common::test_support::ability("power_strike"),
        ),
        (
            "magic bolt",
            "magic_bolt",
            tor_client_common::test_support::ability("magic_bolt"),
        ),
        (
            "fear",
            "fear",
            tor_client_common::test_support::ability("fear"),
        ),
    ] {
        let mut initial = state();
        initial.observation.combat = Some(super::creature_combat(vec![
            tor_client_common::test_support::ability("basic_melee"),
            technique,
        ]));
        initial.observation.visible_actors.push(ActorView {
            airborne: false,
            gender: None,
            appearance_seed: None,
            worn: Vec::new(),
            asset: None,
            id: target,
            name: "goblin".into(),
            description: String::new(),
            position: Position { x: 6, y: 0, z: 0 },
        });
        let mut link = Scripted::new(initial, move |request, now| {
            assert!(
                is_act(
                    request,
                    &Action::UseAbility {
                        id: ability.into(),
                        invocation: tor_protocol::AbilityInvocation {
                            aim: tor_protocol::AbilityAim::ActorTarget { target },
                            weapon: tor_protocol::WeaponSelection::Default
                        },
                        supplies: Default::default(),
                    }
                ),
                "ability invocation must not walk toward the target"
            );
            vec![
                Frame::View(
                    now.clone(),
                    Some(Event::AbilityStarted {
                        ability: tor_client_common::test_support::content(ability),
                        target,
                    }),
                ),
                Frame::Ack,
            ]
        });
        let mut engine = Engine::default();
        let text = play(&mut link, &mut engine, &format!("{verb} goblin")).await;
        assert!(
            text.contains(&format!(
                "You prepare to use {}.",
                tor_client_common::test_support::content(ability).name
            )),
            "{text}"
        );
        assert_eq!(link.sent.len(), 1);
        assert_eq!(link.client.state().observation.position.x, 0);
    }
}

#[tokio::test]
async fn a_pickup_waits_for_the_character_to_be_ready_after_the_journey() {
    // The corpse bug: arriving while still recovering dropped the pickup.
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => vec![
            Frame::Ack,
            Frame::View(
                not_ready(east(now.clone(), 6)),
                Some(Event::Moved {
                    direction: Direction::East,
                }),
            ),
            Frame::Journey(TravelPhase::Arrived),
            // Others act; then it's the character's turn again.
            Frame::View(east(now.clone(), 6), None),
        ],
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "take tablet").await;
    assert_eq!(
        text.lines().next(),
        Some("You walk over to the stone tablet and pick it up.")
    );
    assert!(
        matches!(
            link.sent.as_slice(),
            [
                Request::Command {
                    command: Command::Travel { .. },
                    ..
                },
                Request::Observe,
                Request::Command {
                    command: Command::Act {
                        action: Action::Take { .. }
                    },
                    ..
                },
            ]
        ),
        "one journey, one demanded picture, and one pickup: {:?}",
        link.sent
    );
    assert_eq!(link.client.state().observation.inventory.len(), 1);
}

#[tokio::test]
async fn a_figure_coming_into_view_stops_the_journey_and_the_purpose_is_told() {
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut there = east(now.clone(), 1);
            there
                .observation
                .visible_actors
                .push(figure(2, "ruin scout", 4));
            vec![
                Frame::Ack,
                Frame::View(
                    there,
                    Some(Event::Moved {
                        direction: Direction::East,
                    }),
                ),
                Frame::Journey(TravelPhase::Hazard),
            ]
        }
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "take tablet").await;
    assert_eq!(
        text,
        "You head toward the stone tablet, intent on picking it up. A ruin scout comes into view to the east, and you stop warily."
    );
    assert_eq!(link.sent.len(), 1, "no pickup after the journey stopped");
    // The narration's newcomer is "it".
    let text = play(&mut link, &mut engine, "examine it").await;
    assert_eq!(text, "The ruin scout is to the east.");
}

#[tokio::test]
async fn arriving_as_a_figure_appears_stops_short_of_the_pickup() {
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut there = east(now.clone(), 6);
            there.observation.visible_actors.push(figure(2, "rat", 1));
            vec![
                Frame::Ack,
                Frame::View(there, None),
                Frame::Journey(TravelPhase::Arrived),
            ]
        }
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "take the tablet").await;
    // The sighting is why the pickup waits, so it's told even though the
    // new place's description names the rat too.
    assert_eq!(
        text.lines().next(),
        Some("You walk over to the stone tablet, but stop short of picking it up as a rat comes into view to the east.")
    );
    assert!(text.contains("There is a rat to the east."), "{text}");
    assert_eq!(link.sent.len(), 1);
}

/// Travel has ended, but the character is still recovering when play yields.
/// Keep the real server's travel/permission/wait ordering, including admission
/// being enabled before the character's next turn.
fn yielded_journey(there: StateView, phase: TravelPhase, on: Waiting) -> Vec<Frame> {
    vec![
        Frame::Journey(TravelPhase::Active),
        Frame::Readiness(Readiness {
            revision: 1,
            admission: false,
            resume: vec![],
            cancel: vec![],
        }),
        Frame::Ack,
        Frame::View(
            not_ready(there),
            Some(Event::Moved {
                direction: Direction::East,
            }),
        ),
        Frame::Journey(phase),
        Frame::Readiness(Readiness {
            revision: 2,
            admission: true,
            resume: vec![],
            cancel: vec![],
        }),
        Frame::Waiting(on),
    ]
}

#[tokio::test]
async fn a_yielded_hazard_keeps_the_journey_purpose_and_stops_the_chain() {
    for on in [Waiting::Others, Waiting::Unclaimed, Waiting::Paused] {
        for (command, expected) in [
            (
                "go east, then wait",
                "You set off east. A ruin scout comes into view to the east, and you stop warily.",
            ),
            (
                "take tablet, then wait",
                "You head toward the stone tablet, intent on picking it up. A ruin scout comes into view to the east, and you stop warily.",
            ),
        ] {
            let mut first = true;
            let mut link = Scripted::new(state(), move |request, now| {
                assert!(first && is_travel(request), "a yielded journey must stop the chain");
                first = false;
                let mut there = east(now.clone(), 1);
                there.observation.visible_actors.push(figure(2, "ruin scout", 4));
                yielded_journey(there, TravelPhase::Hazard, on)
            });
            assert_eq!(play(&mut link, &mut Engine::default(), command).await, expected);
            assert_eq!(link.sent.len(), 1);
            assert!(link.queue.is_empty());
        }
    }
}

#[tokio::test]
async fn a_yielded_arrival_keeps_newcomer_caution_and_stops_the_chain() {
    for on in [Waiting::Others, Waiting::Unclaimed, Waiting::Paused] {
        let mut first = true;
        let mut link = Scripted::new(state(), move |request, now| {
            assert!(
                first && is_travel(request),
                "a yielded arrival must not pick up"
            );
            first = false;
            let mut there = east(now.clone(), 6);
            there.observation.visible_actors.push(figure(2, "rat", 1));
            yielded_journey(there, TravelPhase::Arrived, on)
        });
        let text = play(&mut link, &mut Engine::default(), "take tablet, then wait").await;
        assert_eq!(text.lines().next(), Some("You walk over to the stone tablet, but stop short of picking it up as a rat comes into view to the east."));
        assert!(link.client.state().observation.inventory.is_empty());
        assert_eq!(link.sent.len(), 1);
        assert!(link.queue.is_empty());
    }
}

#[tokio::test]
async fn a_yielded_arrival_never_starts_another_leg_or_pickup() {
    for command in ["go east, then wait", "take tablet, then wait"] {
        let mut link = open_ground(usize::MAX);
        if command.starts_with("take") {
            link = Scripted::new(state(), obliging);
        }
        let mut respond = link.respond;
        let mut first = true;
        link.respond = Box::new(move |request, now| {
            assert!(
                first && is_travel(request),
                "arrival cannot bypass WaitingOthers"
            );
            first = false;
            let there = respond(request, now)
                .into_iter()
                .rev()
                .find_map(|frame| match frame {
                    Frame::View(there, _) => Some(there),
                    _ => None,
                })
                .unwrap();
            yielded_journey(there, TravelPhase::Arrived, Waiting::Others)
        });
        let text = play(&mut link, &mut Engine::default(), command).await;
        assert!(!text.contains("pick"), "the pickup did not happen: {text}");
        assert_eq!(link.sent.len(), 1);
        assert!(link.queue.is_empty());
    }
}

#[tokio::test]
async fn a_yielded_blocked_journey_does_not_attack_a_reachable_figure() {
    let mut start = state();
    start
        .observation
        .visible_actors
        .push(figure(2, "ruin scout", 4));
    let mut first = true;
    let mut link = Scripted::new(start, move |request, now| {
        assert!(
            first && is_travel(request),
            "a yielded journey must not attack"
        );
        first = false;
        yielded_journey(east(now.clone(), 3), TravelPhase::Blocked, Waiting::Others)
    });
    let text = play(&mut link, &mut Engine::default(), "attack scout, then wait").await;
    assert!(text.contains("the way is blocked"), "{text}");
    assert!(!text.contains("bars the way"), "{text}");
    assert_eq!(link.sent.len(), 1);
    assert!(link.queue.is_empty());
}

fn combat(mut s: StateView, hp: u64, events: Vec<CombatEventView>) -> StateView {
    let c = s.observation.combat.as_mut().unwrap();
    c.hp = hp;
    c.events = events;
    s
}

#[tokio::test]
async fn an_exchange_of_blows_is_told_in_order_and_a_death_ends_it() {
    let mut start = state();
    start
        .observation
        .visible_actors
        .push(figure(2, "ruin scout", 1));
    let blows = std::cell::Cell::new(0);
    let mut link = Scripted::new(start, move |request, now| {
        let Request::Command {
            command:
                Command::Act {
                    action: Action::UseAbility { .. },
                    ..
                },
            ..
        } = request
        else {
            return vec![Frame::Ack];
        };
        blows.set(blows.get() + 1);
        let results = if blows.get() == 1 {
            vec![
                Frame::View(
                    not_ready(now.clone()),
                    Some(Event::AbilityStarted {
                        ability: tor_client_common::test_support::content("basic_melee"),
                        target: super::actor_target(2),
                    }),
                ),
                Frame::View(
                    combat(
                        now.clone(),
                        46,
                        vec![
                            CombatEventView::Ability {
                                strike: None,
                                ability: tor_client_common::test_support::content("basic_melee"),
                                caster: Some(super::actor_target(2)),
                                target: Some(super::actor_target(1)),
                                outcome: AbilityOutcome::Applied,
                                prose: None,
                            },
                            CombatEventView::Interrupted {
                                actor: super::actor_target(1),
                            },
                        ],
                    ),
                    None,
                ),
            ]
        } else {
            let mut after = combat(
                now.clone(),
                46,
                vec![
                    CombatEventView::Ability {
                        strike: None,
                        ability: tor_client_common::test_support::content("basic_melee"),
                        caster: Some(super::actor_target(1)),
                        target: Some(super::actor_target(2)),
                        outcome: AbilityOutcome::Applied,
                        prose: None,
                    },
                    CombatEventView::Died {
                        actor: super::actor_target(2),
                        cause: tor_protocol::DeathCause::Injury,
                    },
                ],
            );
            after.observation.visible_actors.clear();
            vec![Frame::View(
                after,
                Some(Event::AbilityStarted {
                    ability: tor_client_common::test_support::content("basic_melee"),
                    target: super::actor_target(2),
                }),
            )]
        };
        // Act is admitted work, not an immediate completed request. Visual
        // readiness is presentation only; execution and fresh permissions own
        // settlement even when intermediate views arrive before the last blow.
        let mut frames = vec![
            Frame::Admitted,
            // An admission receipt is not an Intention stream update. The
            // attachment must first learn this ID in its Queued phase.
            Frame::Intention(IntentionPhase::Queued),
            Frame::Intention(IntentionPhase::Started),
            Frame::Readiness(Readiness {
                revision: blows.get() * 2 - 1,
                admission: false,
                resume: vec![],
                cancel: vec![],
            }),
        ];
        frames.extend(results);
        frames.push(Frame::Intention(IntentionPhase::Resolved));
        frames.push(Frame::Readiness(Readiness {
            revision: blows.get() * 2,
            admission: true,
            resume: vec![],
            cancel: vec![],
        }));
        frames
    });
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "attack scout").await,
        "You ready yourself to strike. The ruin scout turns Basic Melee on you. Your attack is interrupted.\nHP 46/50"
    );
    assert_eq!(
        play(&mut link, &mut engine, "kill it").await,
        "Your attack connects with the ruin scout. It falls dead."
    );
    assert_eq!(
        play(&mut link, &mut engine, "attack it").await,
        "You can't see it any more."
    );
}

#[tokio::test]
async fn a_question_pauses_the_chain_and_its_answer_resumes_it() {
    let mut start = state();
    let mut silver = start.observation.ground_items[0].clone();
    silver.item.id = super::item_target(3);
    silver.item.name = "silver token".into();
    silver.item.description = "A polished silver disc.".into();
    start.observation.ground_items.push(silver);
    let mut link = Scripted::new(start, obliging);
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "take token. examine it").await,
        "Which do you mean, the copper token or the silver token?"
    );
    assert!(link.sent.is_empty(), "asking takes no time");
    assert_eq!(
        play(&mut link, &mut engine, "nonsense").await,
        "Please choose the copper token or the silver token, or type a new command."
    );
    assert_eq!(
        play(&mut link, &mut engine, "the silver one").await,
        "You pick up the silver token.\nA polished silver disc. You're carrying it."
    );
    // A new command abandons a question.
    assert_eq!(
        play(&mut link, &mut engine, "drop token. take token").await,
        "You drop the silver token.\nWhich do you mean, the copper token or the silver token?"
    );
    assert_eq!(
        play(&mut link, &mut engine, "inventory").await,
        "You are empty-handed."
    );
    assert_eq!(
        play(&mut link, &mut engine, "2").await,
        "There's no question to answer."
    );
}

#[tokio::test]
async fn drop_disambiguates_disclosed_item_facts_without_submitting() {
    let mut start = state();
    let mut known = start.observation.ground_items[0].item.clone();
    known.id = super::item_target(73);
    known.name = "wand".into();
    known.description = "A slender wand.".into();
    known.class = ItemClass::Wand;
    known.identity = "item.wand.fixture".parse().unwrap();
    let mut unknown = known.clone();
    unknown.id = super::item_target(74);
    let known_id = known.id;
    start.observation.inventory = vec![known, unknown];
    start.observation.remembered_charge_facts = vec![RememberedChargeFact {
        item: known_id,
        charges: 0,
    }];
    let mut link = Scripted::new(start, obliging);
    let mut engine = Engine::default();
    let prompt = play(&mut link, &mut engine, "drop wand").await;
    assert!(link.sent.is_empty(), "asking takes no time: {prompt}");
    let choices = prompt
        .strip_prefix("Which do you mean, ")
        .and_then(|s| s.strip_suffix('?'))
        .expect("distinguishable wands should prompt for clarification");
    let (left, right) = choices.split_once(" or ").unwrap();
    let answer = match (left, right) {
        ("the wand [last known charges: 0]", "the wand") => "1",
        ("the wand", "the wand [last known charges: 0]") => "2",
        _ => panic!("unexpected choices: {choices}"),
    };
    play(&mut link, &mut engine, answer).await;
    assert!(link.sent.iter().any(|request| matches!(request,
        Request::Command { command: Command::Act { action: Action::Drop { item, .. }, .. }, .. }
            if *item == known_id
    )));
}

#[tokio::test]
async fn drop_keeps_physically_distinct_items_with_equal_disclosed_facts_interchangeable() {
    let mut start = state();
    let mut first = start.observation.ground_items[0].item.clone();
    first.id = super::item_target(73);
    first.name = "wand".into();
    first.class = ItemClass::Wand;
    first.identity = "item.wand.fixture".parse().unwrap();
    let mut twin = first.clone();
    twin.id = super::item_target(74);
    for item in [&first, &twin] {
        start
            .observation
            .remembered_charge_facts
            .push(RememberedChargeFact {
                item: item.id,
                charges: 0,
            });
    }
    start.observation.inventory = vec![first, twin];
    let mut link = Scripted::new(start, obliging);
    let mut engine = Engine::default();
    let reply = play(&mut link, &mut engine, "drop wand").await;
    assert!(reply.starts_with("You drop the wand"), "{reply}");
    assert_eq!(
        link.sent
            .iter()
            .filter(|request| matches!(
                request,
                Request::Command {
                    command: Command::Act {
                        action: Action::Drop { .. },
                        ..
                    },
                    ..
                }
            ))
            .count(),
        1
    );
}

#[tokio::test]
async fn drop_prefers_the_spare_ring_without_redirecting_an_explicit_selector() {
    for worn_first in [true, false] {
        let mut start = state();
        let mut worn = start.observation.ground_items[0].item.clone();
        worn.id = super::item_target(73);
        worn.name = "silver ring".into();
        worn.class = ItemClass::Ring;
        worn.identity = "item.ring.fixture".parse().unwrap();
        let mut spare = worn.clone();
        spare.id = super::item_target(74);
        let (worn_id, spare_id) = (worn.id, spare.id);
        start.observation.inventory = if worn_first {
            vec![worn, spare]
        } else {
            vec![spare, worn]
        };
        let slot = equipment_slot("ring", "on a finger", false);
        start.observation.interactions = Some(InteractionView {
            refused: vec![],
            curse_blocked: vec![],
            identification: None,
            completed: vec![],
            slots: vec![slot.clone()],
            preparation: None,
            inventory: vec![ItemInteractionView {
                item: worn_id,
                slot: Some(slot),
                equipped_slot: Some(0),
                known_equipment: None,
                known_cursed: None,
                known_protected: None,
                known_projectile_bonus: None,
                drinkable: false,
                edible: false,
                readable: false,
                zappable: false,
                portable_light: None,
                device_activation: None,
                charges: None,
            }],
        });
        let mut link = Scripted::new(start, obliging);
        let mut engine = Engine::default();
        // An ordinal still counts every matching ring, even if it cannot be dropped.
        let explicit = if worn_first {
            "drop first ring"
        } else {
            "drop second ring"
        };
        let refusal = play(&mut link, &mut engine, explicit).await;
        assert!(refusal.contains("have to remove"), "{explicit}: {refusal}");
        assert!(link.sent.is_empty());
        let reply = play(&mut link, &mut engine, "drop ring").await;
        assert!(
            link.sent.iter().any(|request| is_act(
                request,
                &Action::Drop {
                    item: spare_id,
                    quantity: None,
                }
            )),
            "worn first: {worn_first}; {reply}"
        );
    }
}

#[tokio::test]
async fn drop_prefers_a_matching_stack_that_can_satisfy_the_amount() {
    for small_first in [true, false] {
        let mut start = state();
        let mut small = start.observation.ground_items[0].item.clone();
        small.id = super::item_target(73);
        small.name = "token".into();
        small.quantity = 1;
        let mut large = small.clone();
        large.id = super::item_target(74);
        large.quantity = 4;
        let large_id = large.id;
        start.observation.inventory = if small_first {
            vec![small, large]
        } else {
            vec![large, small]
        };
        let mut link = Scripted::new(start, obliging);
        let mut engine = Engine::default();
        let reply = play(&mut link, &mut engine, "drop 2 tokens").await;
        assert!(
            link.sent.iter().any(|request| is_act(
                request,
                &Action::Drop {
                    item: large_id,
                    quantity: Some(2),
                }
            )),
            "small first: {small_first}; {reply}"
        );
    }
}

#[tokio::test]
async fn a_refusal_stops_the_chain_and_says_why() {
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command:
                Command::Act {
                    action: Action::Take { .. },
                    ..
                },
            ..
        } => vec![Frame::Reject(ErrorCode::InvalidAction)],
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "take token, then take tablet").await,
        "You can't pick that up from here."
    );
    assert_eq!(link.sent.len(), 1);
}

#[tokio::test]
async fn gameplay_chains_wait_for_disclosed_permissions_after_action_and_travel() {
    for travel in [false, true] {
        let mut first = true;
        let mut link = Scripted::new(state(), move |request, now| {
            if !first {
                let Request::Command { context, .. } = request else {
                    panic!("gameplay command required")
                };
                assert_eq!(
                    context.readiness_revision, 2,
                    "next command must wait for the permission boundary after the first effect"
                );
                return obliging(request, now);
            }
            first = false;
            let disabled = Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: if travel {
                    vec![]
                } else {
                    vec![IntentionId("intent-r1".into())]
                },
            });
            let enabled = Frame::Readiness(Readiness {
                revision: 2,
                admission: true,
                resume: vec![],
                cancel: vec![],
            });
            if travel {
                assert!(is_travel(request));
                vec![
                    Frame::Journey(TravelPhase::Active),
                    disabled,
                    Frame::Ack,
                    Frame::View(
                        east(now.clone(), 6),
                        Some(Event::Moved {
                            direction: Direction::East,
                        }),
                    ),
                    Frame::Journey(TravelPhase::Arrived),
                    enabled,
                ]
            } else {
                assert!(matches!(
                    request,
                    Request::Command {
                        command: Command::Act {
                            action: Action::Take { item, .. },
                            ..
                        },
                        ..
                    } if *item == super::item_target(1)
                ));
                vec![
                    Frame::Intention(IntentionPhase::Queued),
                    disabled,
                    Frame::Admitted,
                    Frame::View(
                        take(now.clone(), super::item_target(1)),
                        Some(Event::Taken {
                            item: super::item_target(1),
                            result: super::item_target(1),
                            quantity: 1,
                        }),
                    ),
                    Frame::Intention(IntentionPhase::Resolved),
                    enabled,
                ]
            }
        });
        let mut engine = Engine::default();
        play(
            &mut link,
            &mut engine,
            if travel {
                "get tablet"
            } else {
                "take token, then drop token"
            },
        )
        .await;
        assert_eq!(link.sent.len(), 2);
        assert_eq!(link.client.readiness().revision, 2);
    }
}

#[tokio::test]
async fn timed_attack_finishes_its_lifecycle_before_chained_pickup_or_refusal() {
    for ready_before_resolution in [true, false] {
        for refuse_pickup in [false, true] {
            let mut initial = state();
            initial
                .observation
                .visible_actors
                .push(figure(2, "ruin guard", 1));
            let mut first = true;
            let mut link = Scripted::new(initial, move |request, now| {
                if !first {
                    let Request::Command { context, .. } = request else {
                        panic!("gameplay command required")
                    };
                    assert_eq!(
                        context.readiness_revision, 3,
                        "pickup must use permissions after attack resolution"
                    );
                    return if refuse_pickup {
                        vec![Frame::Reject(ErrorCode::InvalidAction)]
                    } else {
                        obliging(request, now)
                    };
                }
                first = false;
                assert!(matches!(
                    request,
                    Request::Command {
                        command: Command::Act {
                            action: Action::UseAbility { .. },
                            ..
                        },
                        ..
                    }
                ));
                let mut after = combat(
                    now.clone(),
                    50,
                    vec![CombatEventView::Died {
                        actor: super::actor_target(2),
                        cause: tor_protocol::DeathCause::Injury,
                    }],
                );
                after.observation.visible_actors.clear();
                after.observation.ready = ready_before_resolution;
                let mut frames = vec![
                    Frame::Intention(IntentionPhase::Queued),
                    Frame::Readiness(Readiness {
                        revision: 1,
                        admission: false,
                        resume: vec![],
                        cancel: vec![IntentionId("intent-r1".into())],
                    }),
                    Frame::Admitted,
                    Frame::View(
                        not_ready(now.clone()),
                        Some(Event::AbilityStarted {
                            ability: tor_client_common::test_support::content("basic_melee"),
                            target: super::actor_target(2),
                        }),
                    ),
                    Frame::Intention(IntentionPhase::Started),
                    Frame::Readiness(Readiness {
                        revision: 2,
                        admission: true,
                        resume: vec![],
                        cancel: vec![IntentionId("intent-r1".into())],
                    }),
                    Frame::View(after.clone(), None),
                    Frame::Intention(IntentionPhase::Resolved),
                    Frame::Readiness(Readiness {
                        revision: 3,
                        admission: true,
                        resume: vec![],
                        cancel: vec![],
                    }),
                ];
                if !ready_before_resolution {
                    after.observation.ready = true;
                    frames.push(Frame::View(after, None));
                }
                frames
            });
            let mut engine = Engine::default();
            let text = play(
                &mut link,
                &mut engine,
                "attack ruin guard, then take token, then drop token",
            )
            .await;
            assert!(text.contains("falls dead"), "{text}");
            let picture_demands = link
                .sent
                .iter()
                .filter(|request| matches!(request, Request::Observe))
                .count();
            assert_eq!(picture_demands, usize::from(!ready_before_resolution));
            assert!(link
                .sent
                .iter()
                .all(|request| matches!(request, Request::Observe | Request::Command { .. })));
            let gameplay_requests = link.sent.len() - picture_demands;
            if refuse_pickup {
                assert!(text.contains("can't pick that up"), "{text}");
                assert_eq!(
                    gameplay_requests, 2,
                    "genuine refusal stops the chain without retrying"
                );
                assert!(link.client.state().observation.inventory.is_empty());
            } else {
                assert!(text.contains("pick"), "{text}");
                assert!(text.contains("drop"), "{text}");
                assert_eq!(gameplay_requests, 3);
            }
            assert!(
                link.queue.is_empty(),
                "no attack lifecycle or permission frame left unread"
            );
        }
    }
}

#[tokio::test]
async fn ordinary_action_silence_before_final_permissions_is_uncertain() {
    let mut link = Scripted::new(state(), |_, now| {
        vec![
            Frame::Intention(IntentionPhase::Queued),
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![IntentionId("intent-r1".into())],
            }),
            Frame::Admitted,
            Frame::View(
                take(now.clone(), super::item_target(1)),
                Some(Event::Taken {
                    item: super::item_target(1),
                    result: super::item_target(1),
                    quantity: 1,
                }),
            ),
            Frame::Intention(IntentionPhase::Resolved),
        ]
    });
    let error = Engine::default()
        .play(&mut link, "take token")
        .await
        .expect_err("silence must not settle an action without its final permissions");
    assert!(error
        .to_string()
        .contains("may have completed; reconnect and check history"));
    assert_eq!(
        link.sent.len(),
        1,
        "an uncertain action must never be retried"
    );
}

#[tokio::test]
async fn ordinary_journey_silence_before_final_permissions_is_uncertain() {
    let mut first = true;
    let mut link = Scripted::new(state(), move |_, now| {
        if !first {
            return vec![];
        }
        first = false;
        vec![
            Frame::Journey(TravelPhase::Active),
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![],
            }),
            Frame::Ack,
            Frame::View(
                east(now.clone(), 6),
                Some(Event::Moved {
                    direction: Direction::East,
                }),
            ),
            Frame::Journey(TravelPhase::Arrived),
        ]
    });
    let error = Engine::default()
        .play(&mut link, "take tablet")
        .await
        .expect_err("silence must not settle arrival without its final permissions");
    assert!(error
        .to_string()
        .contains("may have completed; reconnect and check history"));
    assert_eq!(
        link.sent.len(),
        1,
        "an uncertain arrival cannot submit the pickup"
    );
}

#[tokio::test]
async fn failed_action_waits_for_permission_boundary_before_returning_control() {
    let mut link = Scripted::new(state(), |request, _| {
        assert!(matches!(
            request,
            Request::Command {
                command: Command::Act { .. },
                ..
            }
        ));
        vec![
            Frame::Intention(IntentionPhase::Queued),
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![IntentionId("intent-r1".into())],
            }),
            Frame::Admitted,
            Frame::Intention(IntentionPhase::Failed),
            Frame::Readiness(Readiness {
                revision: 2,
                admission: true,
                resume: vec![],
                cancel: vec![],
            }),
        ]
    });
    let mut engine = Engine::default();
    play(&mut link, &mut engine, "take token, then drop token").await;
    assert_eq!(
        link.sent.len(),
        1,
        "execution failure still stops the chain"
    );
    assert_eq!(
        link.client.readiness().revision,
        2,
        "returning control must consume the permission update after failure"
    );
    assert!(!link.client.has_pending_intention());
}

#[tokio::test]
async fn known_execution_failure_is_not_success_when_permission_delivery_times_out() {
    for (phase, waiting) in [
        (IntentionPhase::Failed, false),
        (IntentionPhase::Cancelled, false),
        (IntentionPhase::Failed, true),
        (IntentionPhase::Cancelled, true),
    ] {
        let mut first = true;
        let mut link = Scripted::new(state(), move |_, _| {
            assert!(first, "a known failed action must stop the command chain");
            first = false;
            let mut frames = vec![
                Frame::Intention(IntentionPhase::Queued),
                Frame::Readiness(Readiness {
                    revision: 1,
                    admission: false,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
                Frame::Admitted,
                Frame::Intention(phase),
            ];
            if waiting {
                frames.push(Frame::Waiting(Waiting::Others));
            }
            frames
        });
        let error = Engine::default()
            .play(&mut link, "take token, then wait")
            .await
            .expect_err("a failed action with missing permissions cannot offer stale input");
        assert_eq!(error.to_string(), "The action failed, but the server did not finish updating input permissions. Reconnect before acting again.");
        assert_eq!(link.sent.len(), 1);
        assert_eq!(link.client.state(), &state());
    }
}

#[tokio::test]
async fn failed_or_cancelled_started_work_consumes_permissions_before_the_next_manual_command() {
    for (phase, admission_enabled) in [
        (IntentionPhase::Failed, true),
        (IntentionPhase::Cancelled, true),
        (IntentionPhase::Failed, false),
        (IntentionPhase::Cancelled, false),
    ] {
        let mut first = true;
        let mut link = Scripted::new(state(), move |request, now| {
            if !first {
                let Request::Command { context, .. } = request else {
                    panic!("gameplay command required")
                };
                assert_eq!(context.readiness_revision, 3);
                return obliging(request, now);
            }
            first = false;
            vec![
                Frame::Intention(IntentionPhase::Queued),
                Frame::Readiness(Readiness {
                    revision: 1,
                    admission: false,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
                Frame::Admitted,
                Frame::View(not_ready(now.clone()), None),
                Frame::Intention(IntentionPhase::Started),
                Frame::Readiness(Readiness {
                    revision: 2,
                    admission: true,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
                Frame::View(now.clone(), None),
                Frame::Intention(phase),
                Frame::Readiness(Readiness {
                    revision: 3,
                    admission: admission_enabled,
                    resume: vec![],
                    cancel: vec![],
                }),
            ]
        });
        let mut engine = Engine::default();
        assert_eq!(
            play(&mut link, &mut engine, "take token").await,
            "You can't pick that up from here."
        );
        assert!(link.queue.is_empty());
        assert_eq!(link.client.can_admit_intention(), admission_enabled);
        if admission_enabled {
            play(&mut link, &mut engine, "wait").await;
            assert_eq!(link.sent.len(), 2);
        } else {
            assert_eq!(link.sent.len(), 1);
        }
    }
}

#[tokio::test]
async fn waiting_for_another_actor_never_completes_a_pending_pickup_or_chains_input() {
    for on in [Waiting::Others, Waiting::Unclaimed, Waiting::Paused] {
        let mut first = true;
        let mut link = Scripted::new(state(), move |_, _| {
            assert!(
                first,
                "waiting for another actor must stop the command chain"
            );
            first = false;
            vec![
                Frame::Intention(IntentionPhase::Queued),
                Frame::Readiness(Readiness {
                    revision: 1,
                    admission: false,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
                Frame::Admitted,
                Frame::Waiting(on),
            ]
        });
        let text = play(&mut link, &mut Engine::default(), "take token, then wait").await;
        assert!(
            !text.contains("pick"),
            "a queued pickup has not happened: {text}"
        );
        assert!(text.contains("Your action is still pending."), "{text}");
        assert_eq!(link.sent.len(), 1);
        assert!(link.client.has_pending_intention());
        assert!(link.queue.is_empty());
    }
}

#[tokio::test]
async fn resumed_play_explains_waiting_when_no_effects_were_observed() {
    for (on, explanation) in [
        (Waiting::Others, "Someone else is to act first."),
        (
            Waiting::Unclaimed,
            "Another character is to act first, and no one is controlling it.",
        ),
        (Waiting::Stopped, "Nothing more can happen in this game."),
    ] {
        let mut link = Scripted::new(not_ready(state()), move |request, _| {
            assert!(matches!(request, Request::Continue));
            vec![Frame::Ack, Frame::Waiting(on)]
        });
        assert_eq!(
            play(&mut link, &mut Engine::default(), "wait, then take token").await,
            explanation
        );
        assert_eq!(link.sent.len(), 1);
    }
}

#[tokio::test]
async fn started_or_paused_work_waits_without_running_the_remaining_command_chain() {
    for paused in [false, true] {
        let mut first = true;
        let mut link = Scripted::new(state(), move |_, now| {
            assert!(
                first,
                "paid work waiting for another actor must not start another request"
            );
            first = false;
            let mut frames = vec![
                Frame::Intention(IntentionPhase::Queued),
                Frame::Readiness(Readiness {
                    revision: 1,
                    admission: false,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
                Frame::Admitted,
                Frame::View(not_ready(now.clone()), Some(Event::Waited)),
                Frame::Intention(IntentionPhase::Started),
                Frame::Readiness(Readiness {
                    revision: 2,
                    admission: true,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
            ];
            if paused {
                frames.extend([
                    Frame::Intention(IntentionPhase::Paused),
                    Frame::Readiness(Readiness {
                        revision: 3,
                        admission: true,
                        resume: vec![IntentionId("intent-r1".into())],
                        cancel: vec![IntentionId("intent-r1".into())],
                    }),
                ]);
            }
            frames.push(Frame::Waiting(Waiting::Others));
            frames
        });
        assert_eq!(
            play(&mut link, &mut Engine::default(), "wait, then take token").await,
            "Time passes."
        );
        assert_eq!(link.sent.len(), 1);
        assert_eq!(link.client.intentions().len(), 1);
        assert!(link.queue.is_empty());
    }
}

#[tokio::test]
async fn execution_failure_after_admission_stops_the_command_chain() {
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command:
                Command::Act {
                    action: Action::Take { .. },
                    ..
                },
            ..
        } => vec![
            Frame::Intention(IntentionPhase::Queued),
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![IntentionId("intent-r1".into())],
            }),
            Frame::Admitted,
            Frame::Intention(IntentionPhase::Failed),
            Frame::Readiness(Readiness {
                revision: 2,
                admission: true,
                resume: vec![],
                cancel: vec![],
            }),
            Frame::Waiting(Waiting::You),
        ],
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "take token, then take tablet").await,
        "You can't pick that up from here."
    );
    assert_eq!(link.sent.len(), 1);
    assert!(!link.client.has_pending_intention());
}

#[tokio::test]
async fn simple_pickups_in_a_row_are_one_sentence_and_again_repeats() {
    let mut start = state();
    let mut twin = start.observation.ground_items[0].clone();
    twin.item.id = super::item_target(3);
    start.observation.ground_items.push(twin);
    let mut link = Scripted::new(start, obliging);
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "take tokens").await,
        "You pick up the two copper tokens."
    );
    assert_eq!(
        play(&mut link, &mut engine, "again").await,
        "You already have the copper token."
    );
    assert_eq!(
        play(&mut link, &mut engine, "i").await,
        "You are carrying two copper tokens."
    );
}

#[tokio::test]
async fn what_happens_between_turns_is_one_passage() {
    let link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    engine.learn(&link);
    let before = link.client.state().clone();
    let mut link = link;
    let mut after = before.clone();
    after
        .observation
        .visible_actors
        .push(figure(5, "stone guardian", 3));
    let beats = publish_between_turns(&mut link, &mut engine, after);
    assert_eq!(
        engine.passage(&link, beats),
        "You notice a stone guardian to the east."
    );
    assert_eq!(
        play(&mut link, &mut engine, "x it").await,
        "The stone guardian is to the east."
    );
}

#[tokio::test]
async fn unavailable_actions_are_refused_without_sending_work() {
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    for (line, answer) in [
        ("wear the token", "You aren't carrying that item."),
        ("eat lamp", "You aren't carrying any lamp."),
        ("talk to me", "No one here seems inclined to talk."),
        ("jump", "You jump on the spot. Nothing comes of it."),
        ("push", "What do you want to push?"),
        (
            "frobnicate the token",
            "I don't know the word \"frobnicate\". Type help for things you can try.",
        ),
    ] {
        assert_eq!(play(&mut link, &mut engine, line).await, answer, "{line}");
    }
    // Listening is answered by the place's atmosphere, and takes no time.
    let heard = play(&mut link, &mut engine, "listen").await;
    assert!(
        !heard.is_empty() && !heard.starts_with("You can't"),
        "{heard}"
    );
    assert!(link.sent.is_empty());
}

#[tokio::test]
async fn stacks_of_alike_things_are_counted_together() {
    // Regression: three stacks of arrows were "the ten arrows, the five
    // arrows, the two arrows", and two stacks of three potions "the two
    // three red potionses".
    let mut s = state();
    let stack = |id: u64, name: &str, quantity: u64| {
        serde_json::from_value::<GroundItemView>(serde_json::json!({"presentation":null,"supply_reachable":false,
            "reachable": true, "position": {"x": 0, "y": 0, "z": 0},
            "item": {"known_currency":null,"known_supply":null,"quantity": quantity.to_string(), "class":"misc","appearance": "item", "identified": true,"identity":"item.misc.fixture","knowledge":tor_protocol::ItemKnowledge::default(),
                "id": super::item_target(id), "name": name, "description": ""}}))
        .unwrap()
    };
    s.observation.ground_items = vec![
        stack(10, "arrow", 10),
        stack(11, "arrow", 5),
        stack(12, "arrow", 2),
        stack(13, "red potion", 3),
        stack(14, "red potion", 3),
    ];
    let mut link = Scripted::new(s, obliging);
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "take all").await,
        "You pick up the 17 arrows and the six red potions."
    );
}

#[tokio::test]
async fn a_place_is_described_in_full_once_and_then_named_unless_verbose() {
    // Journeys go east to the second hinted place and back west.
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let there = now.observation.visible_cells[0].position.x != 0;
            let (view, direction) = if there {
                let mut back = now.clone();
                for c in &mut back.observation.visible_cells {
                    c.position.x += 6;
                }
                for g in &mut back.observation.ground_items {
                    g.position.x += 6;
                    g.reachable = g.position == Position { x: 0, y: 0, z: 0 };
                }
                back.observation.tick += 60;
                back.observation
                    .combat
                    .as_mut()
                    .unwrap()
                    .own_stats
                    .as_mut()
                    .unwrap()
                    .nutrition = NutritionView::Required {
                    reserve: 0,
                    maximum: 2000,
                    hunger: Hunger::Empty,
                    unit_ticks: 100,
                    elapsed: 0,
                    starve_at: -852,
                    fainting: false,
                };
                (back, Direction::West)
            } else {
                (east(now.clone(), 6), Direction::East)
            };
            vec![
                Frame::Ack,
                Frame::View(view, Some(Event::Moved { direction })),
                Frame::Journey(TravelPhase::Arrived),
            ]
        }
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    assert!(engine.welcome(&link).contains("You are in an open"));
    let there = play(&mut link, &mut engine, "east").await;
    assert!(
        there.starts_with("You walk east.\nOpen, drafty space\nYou are in an open"),
        "{there}"
    );
    // Back where the game began: already described, so only named.
    let back = play(&mut link, &mut engine, "west").await;
    assert!(
        back.starts_with("You walk west.\nYou are back in the open"),
        "{back}"
    );
    assert!(back.contains("A copper token lies at your feet"), "{back}");
    assert!(back.contains("You are starving."), "{back}");
    assert!(!there.contains("You are starving."), "{there}");
    assert_eq!(
        play(&mut link, &mut engine, "verbose").await,
        "Places are described in full every time you arrive."
    );
    let again = play(&mut link, &mut engine, "east").await;
    assert!(
        again.starts_with("You walk east.\nOpen, drafty space\nYou are in an open"),
        "{again}"
    );
    play(&mut link, &mut engine, "superbrief").await;
    let named = play(&mut link, &mut engine, "west").await;
    assert!(
        named.starts_with("You walk west.\nYou are back in"),
        "{named}"
    );
    assert!(!named.contains("You can head"), "{named}");
    // Looking always describes in full.
    assert!(play(&mut link, &mut engine, "look")
        .await
        .contains("You are in an open"));
}

#[tokio::test]
async fn a_remembered_place_is_travelled_to_by_name() {
    let mut s = state();
    s.observation.places = vec![PlaceView {
        key: "cell-6".into(),
        name: "Far Hall".into(),
        origin: PlaceNameOrigin::Authored,
    }];
    let mut link = Scripted::new(s, obliging);
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "go to far hall").await;
    assert!(
        text.starts_with(
            "You make your way to Far Hall.
Far Hall
You are in "
        ),
        "{text}"
    );
    assert!(matches!(
        &link.sent[0],
        Request::Command { command: Command::Travel { destination, .. }, .. } if destination == "cell-6"
    ));
}

#[tokio::test]
async fn walking_across_open_ground_stays_in_one_place() {
    // No walls or hints: all of it is one open place, so arriving isn't a
    // new place to describe, and a creature seen on the way is still told.
    let mut s = state();
    for cell in &mut s.observation.visible_cells {
        cell.place_hint = false;
    }
    let mut link = Scripted::new(s, |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut there = east(now.clone(), 6);
            there.observation.visible_actors.push(figure(2, "rat", 3));
            vec![
                Frame::Ack,
                Frame::View(
                    there,
                    Some(Event::Moved {
                        direction: Direction::East,
                    }),
                ),
                Frame::Journey(TravelPhase::Arrived),
            ]
        }
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "east").await;
    assert!(text.starts_with("You walk east."), "{text}");
    assert!(text.contains("rat"), "{text}");
    assert!(!text.contains("You are"), "{text}");
}

#[tokio::test]
async fn a_figure_that_steps_up_to_meet_an_attack_is_attacked() {
    // Regression: closing in on a figure that stepped into the way ended the
    // turn with "the way is blocked", though it was right there.
    let mut start = state();
    start
        .observation
        .visible_actors
        .push(figure(2, "ruin scout", 4));
    let mut link = Scripted::new(start, |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut met = now.clone();
            met.observation.visible_actors[0].position.x = 1;
            vec![
                Frame::Ack,
                Frame::View(met, None),
                Frame::Journey(TravelPhase::Blocked),
            ]
        }
        Request::Command {
            command:
                Command::Act {
                    action: Action::UseAbility { .. },
                    ..
                },
            ..
        } => {
            let mut after = combat(
                now.clone(),
                50,
                vec![
                    CombatEventView::Ability {
                        strike: None,
                        ability: tor_client_common::test_support::content("basic_melee"),
                        caster: Some(super::actor_target(1)),
                        target: Some(super::actor_target(2)),
                        outcome: AbilityOutcome::Applied,
                        prose: None,
                    },
                    CombatEventView::Died {
                        actor: super::actor_target(2),
                        cause: tor_protocol::DeathCause::Injury,
                    },
                ],
            );
            after.observation.visible_actors.clear();
            vec![
                Frame::Ack,
                Frame::View(
                    after,
                    Some(Event::AbilityStarted {
                        ability: tor_client_common::test_support::content("basic_melee"),
                        target: super::actor_target(2),
                    }),
                ),
            ]
        }
        _ => vec![Frame::Ack],
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "attack scout").await;
    assert!(!text.contains("blocked"), "{text}");
    assert!(
        text.starts_with("You close in on the ruin scout."),
        "{text}"
    );
    assert!(text.contains("falls dead"), "{text}");
    assert_eq!(link.sent.len(), 2);
}

#[tokio::test]
async fn a_figure_that_backs_away_keeps_out_of_reach() {
    // Regression: "You walk over to the ember wisp. You can't reach it from
    // here." when it had moved off while the character closed in.
    let mut start = state();
    start
        .observation
        .visible_actors
        .push(figure(2, "ember wisp", 4));
    let mut link = Scripted::new(start, |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut there = east(now.clone(), 2);
            there.observation.visible_actors[0].position.x = 3;
            vec![
                Frame::Ack,
                Frame::View(
                    there,
                    Some(Event::Moved {
                        direction: Direction::East,
                    }),
                ),
                Frame::Journey(TravelPhase::Arrived),
            ]
        }
        Request::Command {
            command: Command::Act { .. },
            ..
        } => vec![Frame::Reject(ErrorCode::InvalidAction)],
        _ => vec![Frame::Ack],
    });
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "attack wisp").await,
        "You go after the ember wisp. It keeps out of reach."
    );
}

#[tokio::test]
async fn generic_blockage_does_not_name_a_possible_obstruction_or_attempt_pickup() {
    // A visible figure may appear to be in the way, but the generic terminal
    // status does not identify an attempted next step or what blocked it.
    let mut start = state();
    start
        .observation
        .visible_actors
        .push(figure(2, "ruin guard", 1));
    let mut link = Scripted::new(start, |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => vec![Frame::Ack, Frame::Journey(TravelPhase::Blocked)],
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "take tablet").await,
        "You head toward the stone tablet, intent on picking it up, but the way is blocked."
    );
    assert_eq!(link.sent.len(), 1, "blocked travel must not send a pickup");
    assert!(link.client.state().observation.inventory.is_empty());
}

#[tokio::test]
async fn a_proven_closed_door_explains_why_travel_stopped_instead_of_attacking() {
    let mut start = state();
    start
        .observation
        .visible_actors
        .push(figure(2, "ruin scout", 4));
    let mut link = Scripted::new(start, |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            let mut met = now.clone();
            met.observation.visible_actors[0].position.x = 1;
            vec![
                Frame::Ack,
                Frame::Journey(TravelPhase::Active),
                Frame::View(met, None),
                Frame::TravelObstructed(TravelObstruction::ClosedDoor),
            ]
        }
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "attack ruin scout").await;
    assert!(text.contains("a closed door blocks the way"), "{text}");
    assert_eq!(
        link.sent.len(),
        1,
        "the reachable figure is not the reason Travel stopped"
    );
}

/// A server for walks across open ground: each journey goes six cells east
/// and reveals six more cells beyond, and on the `find`th journey a pebble
/// comes into view ahead.
fn open_ground(find: usize) -> Scripted {
    let mut start = state();
    for cell in &mut start.observation.visible_cells {
        cell.place_hint = false;
    }
    start.observation.ground_items.clear();
    let legs = std::cell::Cell::new(0usize);
    Scripted::new(start, move |request, now| match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => {
            legs.set(legs.get() + 1);
            let mut there = east(now.clone(), 6);
            let mut far = there.observation.visible_cells[0].clone();
            for x in 1..=6 {
                far.key = format!("far-{}-{x}", legs.get());
                far.position.x = x;
                there.observation.visible_cells.push(far.clone());
            }
            if legs.get() == find {
                there.observation.ground_items.push(
                    serde_json::from_value(serde_json::json!({"presentation":null,"supply_reachable":false,
                        "reachable": false, "position": {"x": 5, "y": 0, "z": 0},
                        "item": {"known_currency":null,"known_supply":null,"quantity": "1", "class":"misc","appearance": "item", "identified": true,"identity":"item.misc.fixture","knowledge":tor_protocol::ItemKnowledge::default(),
                            "id":super::item_target(7), "name": "pebble", "description": ""}}))
                    .unwrap(),
                );
            }
            vec![
                Frame::Ack,
                Frame::View(
                    there,
                    Some(Event::Moved {
                        direction: Direction::East,
                    }),
                ),
                Frame::Journey(TravelPhase::Arrived),
            ]
        }
        other => obliging(other, now),
    })
}

#[tokio::test]
async fn a_walk_into_darkness_goes_on_until_something_comes_into_view() {
    let mut link = open_ground(3);
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "east").await,
        "You walk east until you see a pebble to the east."
    );
    assert_eq!(link.sent.len(), 3);
    assert!(link.sent.iter().all(is_travel));
}

#[tokio::test]
async fn a_walk_with_nothing_to_find_stops_in_the_end() {
    let mut link = open_ground(usize::MAX);
    let mut engine = Engine::default();
    assert_eq!(play(&mut link, &mut engine, "east").await, "You walk east.");
    assert_eq!(link.sent.len(), 12);
}

#[tokio::test]
async fn a_turn_ends_when_the_server_says_another_player_is_next() {
    // The server's word ends the turn at once; what comes after it is
    // another player's doing, told between turns.
    let mut link = Scripted::new(state(), |request, now| match request {
        Request::Command {
            command: Command::Act { .. },
            ..
        } => {
            let mut later = not_ready(now.clone());
            later.observation.visible_actors.push(figure(2, "rat", 3));
            vec![
                Frame::View(not_ready(now.clone()), Some(Event::Waited)),
                Frame::Ack,
                Frame::Waiting(Waiting::Others),
                Frame::View(later, None),
            ]
        }
        other => obliging(other, now),
    });
    let mut engine = Engine::default();
    assert_eq!(play(&mut link, &mut engine, "wait").await, "Time passes.");
    assert_eq!(
        link.queue.len(),
        2,
        "the rat's outcome and picture wait for between turns"
    );
}

#[tokio::test]
async fn a_doorway_out_of_sight_a_moment_later_is_still_a_way_out() {
    // Regression: beside the wall, only the head-height cell of a doorway
    // was in sight, so the room had no way out until the character moved.
    let room = ["#####", "#.@.'..", "#####"];
    let start = crate::adventure::walled(&room);
    let mut hidden = start.clone();
    // The doorway's floor drops out of sight.
    hidden
        .observation
        .visible_cells
        .retain(|c| !(c.position.x == 2 && c.position.y == 0 && c.position.z == 0));
    let mut link = Scripted::new(start, move |request, _| match request {
        Request::Command {
            command: Command::Act { .. },
            ..
        } => vec![Frame::View(hidden.clone(), Some(Event::Waited)), Frame::Ack],
        _ => vec![Frame::Ack],
    });
    let mut engine = Engine::default();
    engine.welcome(&link);
    play(&mut link, &mut engine, "wait").await;
    let look = play(&mut link, &mut engine, "look").await;
    assert!(look.contains("An open oak door leads east."), "{look}");
    let seen = tor_client_text::engine::seen(&link.client);
    let scene = tor_client_text::engine::scene::Scene::new(&seen, &link.palette);
    assert_eq!(
        scene.state,
        link.client.state(),
        "actions retain the live observation"
    );
    assert!(
        scene
            .get(tor_client_text::engine::scene::Key::Door(
                super::door_target(9)
            ))
            .is_none(),
        "the remembered doorway cannot recreate a live door target"
    );
    let before = link.sent.len();
    play(&mut link, &mut engine, "close oak door").await;
    assert_eq!(
        link.sent.len(),
        before,
        "memory cannot authorize a door action"
    );
}

#[tokio::test]
async fn a_count_from_alike_stacks_is_some_of_them_not_the_ones() {
    // Regression: with a stack of two among 17 arrows carried, "drop 2
    // arrows" said "You drop the two arrows".
    let mut s = state();
    let arrows = |id: u64, quantity: u64| {
        serde_json::from_value::<ItemView>(serde_json::json!({"known_currency":null,"known_supply":null,
            "quantity": quantity.to_string(), "class":"misc","appearance": "item", "identified": true,"identity":"item.misc.fixture","knowledge":tor_protocol::ItemKnowledge::default(),
            "id": super::item_target(id), "name": "arrow", "description": ""}))
        .unwrap()
    };
    s.observation.inventory = vec![arrows(20, 2), arrows(21, 15)];
    let mut link = Scripted::new(s, obliging);
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "drop 2 arrows").await,
        "You drop two arrows."
    );
}

#[tokio::test]
async fn a_move_told_between_turns_describes_where_it_arrives() {
    // Regression: a spectator saw "You move east." but never the room the
    // watched character walked into.
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    engine.welcome(&link);
    let before = link.client.state().clone();
    let after = east(before, 6);
    let beats = publish_between_turns(&mut link, &mut engine, after);
    let passage = engine.passage(&link, beats);
    assert!(passage.contains("You are in an open"), "{passage}");
}

#[tokio::test]
async fn a_look_after_a_move_in_one_line_describes_the_place_once() {
    // Regression: "go east. look" described the new place in full, then
    // again as the arrival.
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    engine.welcome(&link);
    let text = play(&mut link, &mut engine, "go east. look").await;
    assert_eq!(text.matches("You are in").count(), 1, "{text}");
    assert!(!text.contains("You are back in"), "{text}");
}

#[tokio::test]
async fn a_look_before_a_move_still_leaves_the_arrival_told() {
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    engine.welcome(&link);
    let text = play(&mut link, &mut engine, "look. go east").await;
    assert_eq!(text.matches("You are in").count(), 2, "{text}");
}

/// Context for one synthetic attachment used by this fixture/workload.
fn fixture_context() -> tor_protocol::StreamContext {
    tor_protocol::StreamContext {
        stream: tor_protocol::StreamId("fixture-attachment".into()),
        epoch: 0,
    }
}

#[tokio::test]
async fn ordered_strikes_text_escape_uses_current_permission_and_exact_preparation_identity() {
    for permitted in [true, false] {
        let state = StateView {
            snapshot: SnapshotId("sequence-fixture".into()),
            wizard_game: false,
            revision: 0,
            observation: tor_client_common::test_support::observation(),
        };
        let mut link = Scripted::new(state, |_, _| vec![Frame::Ack]);
        let mut snapshot = link.client.reset_snapshot().unwrap();
        let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
        let mut combat = serde_json::to_value(view.combat.as_ref().unwrap()).unwrap();
        combat["preparation_remaining"] = serde_json::json!("5");
        combat["preparation_active"] = serde_json::json!(false);
        combat["sequence"] = serde_json::json!({"completed":1,"total":3,
            "next_strike_remaining":"5","cancel_recovery_remaining":"35"});
        view.combat = Some(serde_json::from_value(combat).unwrap());
        snapshot.readiness.admission = false;
        snapshot.readiness.cancel = if permitted {
            vec![IntentionId("sequence".into())]
        } else {
            vec![]
        };
        snapshot.intentions = vec![IntentionStatus {
            actor: snapshot.actor,
            branch: snapshot.branch.clone(),
            intention: IntentionId("sequence".into()),
            entry_id: EntryId("admitted".into()),
            phase: IntentionPhase::Paused,
        }];
        link.client = ClientState::from_snapshot(snapshot).unwrap();
        let before = link.client.session().clone();
        let output = Engine::default()
            .play(&mut link, "escape west")
            .await
            .unwrap();
        if permitted {
            assert_eq!(link.sent.len(), 1, "{output:?}");
            let value = serde_json::to_value(&link.sent[0]).unwrap();
            assert_eq!(value["command"]["type"], "cancel_intention");
            assert_eq!(value["command"]["intention"], "sequence");
            assert_eq!(value["command"]["step"], "west");
        } else {
            assert!(link.sent.is_empty(), "no permission means no request");
        }
        assert_eq!(
            link.client.session().clone(),
            before,
            "a request spends nothing locally"
        );
    }
}

#[tokio::test]
async fn ordered_strikes_adventure_source_navigation_checks_wizard_authority_before_querying() {
    let mut link = Scripted::new(state(), |_, _| {
        panic!("ordinary role cannot send private detail query")
    });
    let result = Engine::default()
        .play(&mut link, "strikes natural")
        .await
        .unwrap();
    assert!(
        matches!(result, Outcome::Passage(ref text) if text.contains("Wizard authority")),
        "{result:?}"
    );
    assert!(link.sent.is_empty());
}

fn growth_source_request(link: &Scripted) -> Request {
    link.client.command_request(Command::Act {
        action: Action::ChooseGrowthSource {
            basis: Box::new(AdvancementBasis {
                actor: ActorId(1),
                branch: branch(),
                stream: fixture_context().stream,
                reset: 0,
                build_epoch: 0,
            }),
            source: GrowthSource::Racial {},
        },
    })
}

#[tokio::test]
async fn admitted_tool_request_waits_for_execution_and_its_permission_boundary() {
    for phase in [
        IntentionPhase::Started,
        IntentionPhase::Resolved,
        IntentionPhase::Failed,
        IntentionPhase::Cancelled,
        IntentionPhase::Suspended,
    ] {
        let mut link = Scripted::new(state(), move |_, now| {
            vec![
                Frame::Intention(IntentionPhase::Queued),
                Frame::Readiness(Readiness {
                    revision: 1,
                    admission: false,
                    resume: vec![],
                    cancel: vec![IntentionId("intent-r1".into())],
                }),
                Frame::Admitted,
                Frame::View(
                    if phase == IntentionPhase::Started {
                        not_ready(now.clone())
                    } else {
                        now.clone()
                    },
                    None,
                ),
                Frame::Intention(phase),
                Frame::Readiness(Readiness {
                    revision: 2,
                    admission: !matches!(phase, IntentionPhase::Suspended),
                    resume: if phase == IntentionPhase::Suspended {
                        vec![IntentionId("intent-r1".into())]
                    } else {
                        vec![]
                    },
                    cancel: if phase.active() {
                        vec![IntentionId("intent-r1".into())]
                    } else {
                        vec![]
                    },
                }),
            ]
        });
        let request = growth_source_request(&link);
        let done = tor_client_text::engine::turn::run_request(
            &mut link,
            &mut Default::default(),
            &mut Default::default(),
            request,
        )
        .await
        .unwrap();
        assert_eq!(
            link.client.readiness().revision,
            2,
            "the next prompt must not use the queued or pre-permission context: {phase:?}"
        );
        assert_eq!(
            done,
            !matches!(phase, IntentionPhase::Failed | IntentionPhase::Cancelled),
            "failed execution cannot be reported as successful admission"
        );
        assert!(link.queue.is_empty());
        if phase == IntentionPhase::Started {
            assert!(
                !link.client.state().observation.ready,
                "the prompt must not wait out preparation or recovery"
            );
        }
    }
}

fn retained_refusal_frames(code: ErrorCode, waiting: bool) -> Vec<Frame> {
    let mut frames = vec![
        Frame::Intention(IntentionPhase::Queued),
        Frame::Readiness(Readiness {
            revision: 1,
            admission: false,
            resume: vec![],
            cancel: vec![IntentionId("intent-r1".into())],
        }),
        Frame::Admitted,
        Frame::ExecutionRefusal(code),
    ];
    if waiting {
        frames.push(Frame::Waiting(Waiting::You));
    }
    frames
}

#[tokio::test]
async fn an_admitted_tool_discloses_a_retained_execution_refusal_without_settling_its_queue() {
    for code in [ErrorCode::InvalidAction, ErrorCode::ResourceLimit] {
        for waiting in [false, true] {
            let mut link =
                Scripted::new(state(), move |_, _| retained_refusal_frames(code, waiting));
            let request = growth_source_request(&link);
            let mut record = Default::default();
            let done = tor_client_text::engine::turn::run_request(
                &mut link,
                &mut Default::default(),
                &mut record,
                request,
            )
            .await
            .expect("a disclosed execution refusal is not an unknown outcome");
            assert!(!done, "a retained queue is not completed or cancelled");
            let told = tor_client_text::engine::narrate::compose(&record);
            assert!(
                told.contains("Earned growth exceeds the supported resource limit"),
                "{told}"
            );
            assert!(told.contains("still queued"), "{told}");
            assert_eq!(link.sent.len(), 1);
            assert!(link.client.has_pending_intention());
            assert_eq!(link.client.intentions()[0].phase, IntentionPhase::Queued);
            assert!(!link.client.can_admit_intention());
            assert_eq!(link.client.readiness().revision, 1);
        }
    }
}

#[tokio::test]
async fn an_asynchronous_execution_refusal_stops_the_goal_and_remaining_chain() {
    let mut link = Scripted::new(state(), |_, _| {
        retained_refusal_frames(ErrorCode::InvalidAction, true)
    });
    let told = play(&mut link, &mut Engine::default(), "take token, then wait").await;
    assert!(
        told.contains("Earned growth exceeds the supported resource limit"),
        "{told}"
    );
    assert!(told.contains("still queued"), "{told}");
    assert!(!told.contains("You take"), "{told}");
    assert_eq!(
        link.sent.len(),
        1,
        "the queued action must not be retried or followed"
    );
    assert_eq!(link.client.intentions()[0].phase, IntentionPhase::Queued);
}

#[tokio::test]
async fn a_retained_execution_refusal_between_turns_is_not_silent() {
    let mut link = Scripted::new(state(), |_, _| {
        retained_refusal_frames(ErrorCode::InvalidAction, false)
    });
    link.send(growth_source_request(&link)).await.unwrap();
    let mut engine = Engine::default();
    let mut beats = Vec::new();
    loop {
        let before = link.client.state().clone();
        let Some(message) = link.next(Duration::ZERO).await.unwrap() else {
            break;
        };
        beats.extend(engine.between_turns(&link, &before, &message));
    }
    let told = engine.passage(&link, beats);
    assert!(
        told.contains("Earned growth exceeds the supported resource limit"),
        "{told}"
    );
    assert!(told.contains("still queued"), "{told}");
    assert_eq!(link.client.intentions()[0].phase, IntentionPhase::Queued);
    assert_eq!(link.sent.len(), 1);
}

#[tokio::test]
async fn a_queued_execution_refusal_requires_current_disclosed_queue_and_context() {
    for case in [
        "no queue",
        "request scoped",
        "stale epoch",
        "wrong attachment",
    ] {
        let mut link = Scripted::new(state(), |_, _| {
            retained_refusal_frames(ErrorCode::InvalidAction, false)
        });
        if case != "no queue" {
            link.send(growth_source_request(&link)).await.unwrap();
            for _ in 0..3 {
                link.next(Duration::ZERO).await.unwrap();
            }
        }
        let mut context = link.client.reply_context();
        if case == "stale epoch" {
            context.input.stream.epoch += 1;
        } else if case == "wrong attachment" {
            context.input.stream.stream = StreamId("another-attachment".into());
        }
        let message = ServerMessage::Error {
            scope: ErrorScope::Attached { context },
            request_id: (case == "request scoped").then(|| "another-request".into()),
            code: ErrorCode::InvalidAction,
            message: "A refusal from another boundary must not be narrated".into(),
        };
        let beats = Engine::default().between_turns(&link, link.client.state(), &message);
        assert!(
            beats.is_empty(),
            "no invented queue or stale refusal: {beats:?}"
        );
    }
}

#[tokio::test]
async fn admitted_tool_request_can_return_while_waiting_for_another_player() {
    let mut link = Scripted::new(state(), |_, _| {
        vec![
            Frame::Intention(IntentionPhase::Queued),
            Frame::Admitted,
            Frame::Waiting(Waiting::Others),
        ]
    });
    let request = growth_source_request(&link);
    assert!(tor_client_text::engine::turn::run_request(
        &mut link,
        &mut Default::default(),
        &mut Default::default(),
        request,
    )
    .await
    .unwrap());
    assert!(link.queue.is_empty(), "consume the actual waiting boundary");
    assert!(link.client.has_pending_intention());
}

async fn assert_admitted_tool_silence_is_uncertain(executed: bool) {
    let mut link = Scripted::new(state(), move |_, _| {
        let mut frames = vec![
            Frame::Intention(IntentionPhase::Queued),
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![IntentionId("intent-r1".into())],
            }),
            Frame::Admitted,
        ];
        if executed {
            frames.push(Frame::Intention(IntentionPhase::Resolved));
        }
        frames
    });
    let request = growth_source_request(&link);
    let error = tor_client_text::engine::turn::run_request(
        &mut link,
        &mut Default::default(),
        &mut Default::default(),
        request,
    )
    .await
    .expect_err("silence cannot settle an incomplete admitted tool request");
    assert_eq!(error.to_string(), "The server did not answer. The action may have completed; reconnect and check history before trying again.");
    assert_eq!(link.sent.len(), 1, "uncertain admission is never retried");
    assert_eq!(link.client.readiness().revision, 1);
    assert_eq!(link.client.has_pending_intention(), !executed);
    assert!(link.queue.is_empty());
}

#[tokio::test]
async fn admitted_tool_silence_before_execution_reports_an_uncertain_outcome() {
    assert_admitted_tool_silence_is_uncertain(false).await;
}

#[tokio::test]
async fn admitted_tool_silence_before_permissions_reports_an_uncertain_outcome() {
    assert_admitted_tool_silence_is_uncertain(true).await;
}

#[tokio::test]
async fn immediate_tool_reply_needs_no_later_execution_or_permission_frame() {
    let mut link = Scripted::new(state(), |_, _| vec![Frame::Ack]);
    assert!(tor_client_text::engine::turn::run_request(
        &mut link,
        &mut Default::default(),
        &mut Default::default(),
        Request::Save,
    )
    .await
    .unwrap());
    assert_eq!(link.sent.len(), 1);
    assert!(link.queue.is_empty());
}

#[tokio::test]
async fn rename_confirmation_waits_for_the_correlated_picture() {
    for ack_first in [true, false] {
        let mut initial = state();
        initial.observation.places.push(PlaceView {
            key: "cell-1".into(),
            name: "Entry chamber".into(),
            origin: PlaceNameOrigin::Authored,
        });
        let mut link = Scripted::new(initial, move |request, before| {
            assert!(matches!(request, Request::Command {
                command: Command::RenamePlace { key, name, .. }, ..
            } if key == "cell-1" && name == "Vault of Whispers"));
            let mut after = before.clone();
            after.revision += 1;
            after.observation.places[0].name = "Vault of Whispers".into();
            after.observation.places[0].origin = PlaceNameOrigin::Player;
            if ack_first {
                vec![Frame::Ack, Frame::View(after, None)]
            } else {
                vec![Frame::View(after, None), Frame::Ack]
            }
        });
        let mut engine = Engine::default();
        assert!(play(&mut link, &mut engine, "places")
            .await
            .contains("Entry chamber"));
        let confirmation = play(&mut link, &mut engine, "name 1 Vault of Whispers").await;
        assert!(
            confirmation.contains("You name the place Vault of Whispers."),
            "{confirmation}"
        );
        assert_eq!(
            link.client.state().observation.places[0].name,
            "Vault of Whispers"
        );
        assert!(play(&mut link, &mut engine, "places")
            .await
            .contains("Vault of Whispers"));
        assert_eq!(
            link.sent.len(),
            2,
            "one rename and one correlated picture demand"
        );
        assert!(matches!(link.sent[1], Request::Observe));
        assert!(link.queue.is_empty());
    }
}

#[tokio::test]
async fn rejected_rename_does_not_confirm_or_request_a_picture() {
    let mut initial = state();
    initial.observation.places.push(PlaceView {
        key: "cell-1".into(),
        name: "Entry chamber".into(),
        origin: PlaceNameOrigin::Authored,
    });
    let mut link = Scripted::new(initial, |_, _| {
        vec![Frame::Reject(ErrorCode::InvalidRequest)]
    });
    let passage = play(
        &mut link,
        &mut Engine::default(),
        "name 1 Vault of Whispers",
    )
    .await;
    assert!(!passage.contains("You name the place"));
    assert_eq!(
        link.client.state().observation.places[0].name,
        "Entry chamber"
    );
    assert_eq!(link.sent.len(), 1);
}

// Conversation: repeating, asking back, confirming, fighting on, going back.

/// The targets of the attacks sent so far.
fn attacked(link: &Scripted) -> Vec<ActorTarget> {
    link.sent
        .iter()
        .filter_map(|r| match r {
            Request::Command {
                command:
                    Command::Act {
                        action:
                            Action::UseAbility {
                                invocation:
                                    tor_protocol::AbilityInvocation {
                                        aim: tor_protocol::AbilityAim::ActorTarget { target },
                                        weapon: tor_protocol::WeaponSelection::Default,
                                    },
                                ..
                            },
                        ..
                    },
                ..
            } => Some(*target),
            _ => None,
        })
        .collect()
}

/// A server where attacks miss, or kill on the blow numbered `kill`.
fn sparring(kill: usize) -> impl FnMut(&Request, &StateView) -> Vec<Frame> {
    let blows = std::cell::Cell::new(0);
    move |request, now| {
        let Request::Command {
            command:
                Command::Act {
                    action:
                        Action::UseAbility {
                            invocation:
                                tor_protocol::AbilityInvocation {
                                    aim: tor_protocol::AbilityAim::ActorTarget { target },
                                    weapon: tor_protocol::WeaponSelection::Default,
                                },
                            ..
                        },
                    ..
                },
            ..
        } = request
        else {
            return obliging(request, now);
        };
        blows.set(blows.get() + 1);
        let dies = blows.get() == kill;
        let mut events = vec![CombatEventView::Ability {
            strike: None,
            ability: tor_client_common::test_support::content("basic_melee"),
            caster: Some(super::actor_target(1)),
            target: Some(*target),
            outcome: if dies {
                AbilityOutcome::Applied
            } else {
                AbilityOutcome::Miss
            },
            prose: None,
        }];
        let mut after = combat(now.clone(), 50, vec![]);
        if dies {
            events.push(CombatEventView::Died {
                actor: *target,
                cause: tor_protocol::DeathCause::Injury,
            });
            after.observation.visible_actors.retain(|a| a.id != *target);
        }
        after.observation.combat.as_mut().unwrap().events = events;
        vec![Frame::View(after, None), Frame::Ack]
    }
}

fn with_figures(figures: &[(u64, &str, i32)]) -> StateView {
    let mut s = state();
    for (id, name, x) in figures {
        s.observation.visible_actors.push(figure(*id, name, *x));
    }
    s
}

#[tokio::test]
async fn attack_again_repeats_the_last_attack_on_the_same_figure() {
    // Regression: "attack again" answered "You can't see any again here."
    let s = with_figures(&[(2, "ruin scout", 1), (3, "stone guardian", 1)]);
    let mut link = Scripted::new(s, sparring(99));
    let mut engine = Engine::default();
    play(&mut link, &mut engine, "attack the scout").await;
    let text = play(&mut link, &mut engine, "attack again").await;
    assert!(!text.contains("can't see"), "{text}");
    play(&mut link, &mut engine, "hit it once more").await;
    assert_eq!(
        attacked(&link),
        [super::actor_target(2); 3],
        "every attack is on the scout"
    );
}

#[tokio::test]
async fn a_question_about_what_to_attack_is_answered_by_naming_it() {
    // Regression: the answer lost its verb, asking what to do with it.
    let s = with_figures(&[(2, "ruin scout", 1), (3, "stone guardian", 1)]);
    let mut link = Scripted::new(s, sparring(99));
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "attack").await,
        "Who do you want to attack?"
    );
    assert!(link.sent.is_empty());
    play(&mut link, &mut engine, "the guardian").await;
    assert_eq!(attacked(&link), [super::actor_target(3)]);
    // Naming something on its own asks what to do with it; a verb answers.
    assert_eq!(
        play(&mut link, &mut engine, "scout").await,
        "What do you want to do with the ruin scout?"
    );
    play(&mut link, &mut engine, "attack").await;
    assert_eq!(
        attacked(&link),
        [super::actor_target(3), super::actor_target(2)]
    );
}

#[tokio::test]
async fn one_foe_in_sight_is_the_one_attacked() {
    let s = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(s, sparring(99));
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "attack").await;
    assert!(text.starts_with("(the ruin scout)\n"), "{text}");
    assert_eq!(attacked(&link), [super::actor_target(2)]);
}

#[tokio::test]
async fn fight_keeps_attacking_until_the_figure_falls() {
    let s = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(s, sparring(3));
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "fight the scout").await;
    assert_eq!(attacked(&link), [super::actor_target(2); 3]);
    assert!(text.contains("falls dead"), "{text}");
    // "Until it dies" asks for the same.
    let s = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(s, sparring(2));
    play(&mut link, &mut engine, "attack the scout until it dies").await;
    assert_eq!(attacked(&link), [super::actor_target(2); 2]);
}

#[tokio::test]
async fn a_fight_breaks_off_when_someone_new_appears() {
    let s = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(s, |request, now| {
        let mut after = combat(now.clone(), 50, vec![]);
        if matches!(
            request,
            Request::Command {
                command: Command::Act { .. },
                ..
            }
        ) {
            after
                .observation
                .visible_actors
                .push(figure(4, "ember wisp", 4));
        }
        vec![Frame::View(after, None), Frame::Ack]
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "fight scout").await;
    assert_eq!(attacked(&link).len(), 1);
    assert!(text.contains("You notice an ember wisp"), "{text}");
    assert!(
        text.contains("You break off the fight to take stock."),
        "{text}"
    );
}

#[tokio::test]
async fn a_fight_that_loses_its_target_while_waiting_stops_the_chain() {
    let start = with_figures(&[(2, "ruin scout", 1)]);
    let mut first = true;
    let mut link = Scripted::new(start, move |request, now| {
        if !first {
            return obliging(request, now);
        }
        first = false;
        let mut after = combat(now.clone(), 50, vec![]);
        after.observation.visible_actors.clear();
        vec![
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![],
            }),
            Frame::Ack,
            Frame::View(after, None),
            Frame::Waiting(Waiting::Others),
        ]
    });
    let result = Engine::default()
        .play(&mut link, "fight scout then wait")
        .await;
    assert_eq!(attacked(&link), [super::actor_target(2)]);
    assert_eq!(
        link.sent.len(),
        1,
        "WaitingOthers stops even a defeated-target chain"
    );
    result.unwrap();
}

#[tokio::test]
async fn a_fight_checks_inter_round_newcomers_before_another_attack() {
    let start = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(start, |_, now| {
        let settled = combat(now.clone(), 50, vec![]);
        let mut changed = settled.clone();
        changed
            .observation
            .visible_actors
            .push(figure(4, "ember wisp", 4));
        vec![
            Frame::View(settled, None),
            Frame::Ack,
            Frame::View(changed, None),
        ]
    });
    let text = play(&mut link, &mut Engine::default(), "fight scout then wait").await;
    assert_eq!(attacked(&link).len(), 1, "{text}");
    assert_eq!(link.sent.len(), 1);
    assert!(text.contains("break off the fight to take stock"), "{text}");
}

#[tokio::test]
async fn a_fight_checks_inter_round_wounds_before_another_attack() {
    let start = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(start, |_, now| {
        let settled = combat(
            now.clone(),
            now.observation.combat.as_ref().unwrap().hp,
            vec![],
        );
        let wounded = combat(settled.clone(), 12, vec![]);
        vec![
            Frame::View(settled, None),
            Frame::Ack,
            Frame::View(wounded, None),
        ]
    });
    let text = play(&mut link, &mut Engine::default(), "fight scout then wait").await;
    assert_eq!(attacked(&link).len(), 1, "{text}");
    assert_eq!(link.sent.len(), 1);
    assert!(
        text.contains("Badly hurt, you break off the fight"),
        "{text}"
    );
}

#[tokio::test]
async fn inter_round_waiting_resync_and_control_loss_stop_the_fight() {
    for boundary in 0..5 {
        let start = with_figures(&[(2, "ruin scout", 1)]);
        let mut first = true;
        let mut link = Scripted::new(start, move |_, now| {
            let mut settled = combat(now.clone(), 50, vec![]);
            if !first {
                settled.observation.visible_actors.clear();
                return vec![Frame::View(settled, None), Frame::Ack];
            }
            first = false;
            let mut frames = vec![Frame::View(settled, None), Frame::Ack];
            frames.push(match boundary {
                0 => Frame::Waiting(Waiting::Others),
                1 => Frame::Waiting(Waiting::Unclaimed),
                2 => Frame::Waiting(Waiting::Stopped),
                3 => Frame::Resync,
                _ => Frame::Control(false),
            });
            // A later permission or control update cannot erase a stop boundary.
            frames.extend([
                Frame::Control(true),
                Frame::Readiness(Readiness {
                    revision: 1,
                    admission: true,
                    resume: vec![],
                    cancel: vec![],
                }),
            ]);
            frames
        });
        let text = play(&mut link, &mut Engine::default(), "fight scout then wait").await;
        assert_eq!(attacked(&link).len(), 1, "boundary {boundary}: {text}");
        assert_eq!(link.sent.len(), 1, "boundary {boundary}: {text}");
    }
}

#[tokio::test]
async fn a_follow_budget_stops_before_the_remaining_command_chain() {
    let start = with_figures(&[(2, "ruin scout", 4)]);
    let mut link = Scripted::new(start, |request, now| {
        if !is_travel(request) {
            return obliging(request, now);
        }
        let mut after = now.clone();
        after.observation.tick += 10;
        vec![
            Frame::Ack,
            Frame::View(after, None),
            Frame::Journey(TravelPhase::Arrived),
        ]
    });
    let text = play(&mut link, &mut Engine::default(), "follow scout then wait").await;
    assert_eq!(
        link.sent.iter().filter(|r| is_travel(r)).count(),
        6,
        "{text}"
    );
    assert_eq!(
        link.sent.len(),
        6,
        "exhausting the pursuit budget is not success: {text}"
    );
}

#[tokio::test]
async fn reaching_a_follow_target_on_the_last_leg_allows_the_chain() {
    let start = with_figures(&[(2, "ruin scout", 4)]);
    let mut legs = 0;
    let mut link = Scripted::new(start, move |request, now| {
        if !is_travel(request) {
            return obliging(request, now);
        }
        legs += 1;
        let mut after = now.clone();
        after.observation.tick += 10;
        if legs == 6 {
            after.observation.visible_actors[0].position.x = 1;
        }
        vec![
            Frame::Ack,
            Frame::View(after, None),
            Frame::Journey(TravelPhase::Arrived),
        ]
    });
    let text = play(&mut link, &mut Engine::default(), "follow scout then wait").await;
    assert_eq!(link.sent.len(), 7, "{text}");
    assert!(is_act(link.sent.last().unwrap(), &Action::Wait));
}

#[tokio::test]
async fn inter_leg_waiting_or_resync_stops_follow_and_its_chain() {
    for reset in [false, true] {
        let start = with_figures(&[(2, "ruin scout", 4)]);
        let mut link = Scripted::new(start, move |request, now| {
            assert!(is_travel(request));
            let mut after = now.clone();
            after.observation.tick += 10;
            vec![
                Frame::Ack,
                Frame::View(after, None),
                Frame::Journey(TravelPhase::Arrived),
                if reset {
                    Frame::Resync
                } else {
                    Frame::Waiting(Waiting::Others)
                },
            ]
        });
        play(&mut link, &mut Engine::default(), "follow scout then wait").await;
        assert_eq!(link.sent.len(), 1);
    }
}

#[tokio::test]
async fn following_stops_on_an_inter_leg_wound_even_after_recovery() {
    let start = with_figures(&[(2, "ruin scout", 4)]);
    let mut link = Scripted::new(start, |request, now| {
        if !is_travel(request) {
            return obliging(request, now);
        }
        let after = combat(now.clone(), 50, vec![]);
        let wounded = combat(after.clone(), 49, vec![]);
        let recovered = combat(wounded.clone(), 50, vec![]);
        vec![
            Frame::Ack,
            Frame::View(after, None),
            Frame::Journey(TravelPhase::Arrived),
            Frame::View(wounded, None),
            Frame::View(recovered, None),
        ]
    });
    let text = play(&mut link, &mut Engine::default(), "follow scout then wait").await;
    assert_eq!(
        link.sent.len(),
        1,
        "the disclosed wound stops before another approach: {text}"
    );
    assert_eq!(
        link.client.state().observation.combat.as_ref().unwrap().hp,
        50
    );
}

#[tokio::test]
async fn following_stops_on_an_inter_leg_newcomer_even_after_it_leaves() {
    let start = with_figures(&[(2, "ruin scout", 4)]);
    let mut link = Scripted::new(start, |request, now| {
        if !is_travel(request) {
            return obliging(request, now);
        }
        let after = combat(now.clone(), 50, vec![]);
        let mut appeared = after.clone();
        appeared
            .observation
            .visible_actors
            .push(figure(4, "ember wisp", 3));
        vec![
            Frame::Ack,
            Frame::View(after.clone(), None),
            Frame::Journey(TravelPhase::Arrived),
            Frame::View(appeared, None),
            Frame::View(after, None),
        ]
    });
    let text = play(&mut link, &mut Engine::default(), "follow scout then wait").await;
    assert_eq!(
        link.sent.len(),
        1,
        "the disclosed newcomer stops before another approach: {text}"
    );
}

#[tokio::test]
async fn a_fight_never_uses_quiet_as_missing_input_permission() {
    let start = with_figures(&[(2, "ruin scout", 1)]);
    let mut first = true;
    let mut link = Scripted::new(start, move |request, now| {
        if !first {
            return obliging(request, now);
        }
        first = false;
        vec![
            Frame::View(combat(now.clone(), 50, vec![]), None),
            Frame::Ack,
            Frame::Readiness(Readiness {
                revision: 1,
                admission: false,
                resume: vec![],
                cancel: vec![],
            }),
        ]
    });
    play(&mut link, &mut Engine::default(), "fight scout then wait").await;
    assert_eq!(link.sent.len(), 1);
}

#[tokio::test]
async fn a_fight_bounds_a_continuous_inter_round_stream_without_another_action() {
    let start = with_figures(&[(2, "ruin scout", 1)]);
    let mut link = Scripted::new(start, |_, now| {
        let mut frames = vec![
            Frame::View(combat(now.clone(), 50, vec![]), None),
            Frame::Ack,
        ];
        frames.extend((0..1000).map(|_| Frame::Waiting(Waiting::You)));
        frames
    });
    let text = play(&mut link, &mut Engine::default(), "fight scout then wait").await;
    assert_eq!(link.sent.len(), 1, "{text}");
    assert!(
        !link.queue.is_empty(),
        "remaining updates are left for the prompt"
    );
}

fn with_corpse(mut s: StateView, x: i32) -> StateView {
    s.observation.ground_items.push(
        serde_json::from_value(serde_json::json!({
            "presentation":null,"supply_reachable":false,"reachable":x == 0,
            "item":{"known_currency":null,"known_supply":null,"quantity":"1","class":"corpse","appearance":"item","identified":true,"identity":"item.corpse.fixture","knowledge":tor_protocol::ItemKnowledge::default(),
                "id":super::item_target(7),"name":"ruin scout corpse","description":""},
            "position":{"x":x,"y":0,"z":0}}))
        .unwrap(),
    );
    s
}

fn taken(link: &Scripted) -> Vec<ItemTarget> {
    link.sent
        .iter()
        .filter_map(|r| match r {
            Request::Command {
                command:
                    Command::Act {
                        action: Action::Take { item, .. },
                        ..
                    },
                ..
            } => Some(*item),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn take_all_leaves_bodies_and_says_so() {
    let mut link = Scripted::new(with_corpse(state(), 0), obliging);
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "take all").await;
    assert_eq!(taken(&link), [super::item_target(1)]);
    assert!(
        text.ends_with("You leave the ruin scout corpse where it lies."),
        "{text}"
    );
    // Only the body left: asked first, and nothing is done on a no.
    assert_eq!(
        play(&mut link, &mut engine, "take all").await,
        "There's only the ruin scout corpse here, and take all leaves corpses alone. Take it anyway?"
    );
    assert_eq!(play(&mut link, &mut engine, "no").await, "All right.");
    assert_eq!(taken(&link).len(), 1);
    play(&mut link, &mut engine, "take all").await;
    play(&mut link, &mut engine, "yes").await;
    assert_eq!(taken(&link), [super::item_target(1), super::item_target(7)]);
}

#[tokio::test]
async fn the_take_all_setting_is_the_players() {
    let mut link = Scripted::new(with_corpse(state(), 0), obliging);
    let mut engine = Engine::default();
    assert_eq!(
        play(&mut link, &mut engine, "all skips nothing").await,
        "Take all gathers everything it can."
    );
    play(&mut link, &mut engine, "take all").await;
    assert_eq!(taken(&link), [super::item_target(1), super::item_target(7)]);
    assert!(play(&mut link, &mut engine, "options")
        .await
        .contains("Take all gathers everything it can."));
    assert!(play(&mut link, &mut engine, "all skips sandwiches")
        .await
        .starts_with("I don't know a kind of thing called \"sandwiches\"."));
    // Naming a body always takes it, whatever take all leaves.
    let mut link = Scripted::new(with_corpse(state(), 0), obliging);
    let mut engine = Engine::default();
    play(&mut link, &mut engine, "take the body").await;
    assert_eq!(taken(&link), [super::item_target(7)]);
}

#[tokio::test]
async fn back_returns_to_the_place_before() {
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    engine.welcome(&link);
    play(&mut link, &mut engine, "east").await;
    let text = play(&mut link, &mut engine, "back").await;
    let destination = link.sent.iter().rev().find_map(|r| match r {
        Request::Command {
            command: Command::Travel { destination, .. },
            ..
        } => Some(destination.clone()),
        _ => None,
    });
    assert_eq!(destination.as_deref(), Some("cell-1"), "{text}");
    assert!(text.starts_with("You make your way back to"), "{text}");
}

#[tokio::test]
async fn a_wound_stops_a_plan_partway() {
    let mut link = Scripted::new(state(), |request, now| {
        let mut frames = obliging(request, now);
        for frame in &mut frames {
            if let Frame::View(view, _) = frame {
                view.observation.combat.as_mut().unwrap().hp = 40;
            }
        }
        frames
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "take the token, then wait").await;
    assert_eq!(link.sent.len(), 1, "{text}");
    assert!(text.contains("Hurt, you stop to take stock."), "{text}");
}

#[tokio::test]
async fn falling_hp_warns_and_a_death_is_told_once_with_an_account() {
    let hp = std::cell::Cell::new(50u32);
    let mut link = Scripted::new(state(), move |_, now| {
        hp.set(hp.get().saturating_sub(15));
        let mut after = combat(now.clone(), u64::from(hp.get()), vec![]);
        let c = after.observation.combat.as_mut().unwrap();
        if hp.get() == 0 {
            c.dead = true;
            c.terminal = true;
            c.events = vec![CombatEventView::Died {
                actor: super::actor_target(1),
                cause: tor_protocol::DeathCause::Injury,
            }];
        }
        vec![Frame::View(after, Some(Event::Waited)), Frame::Ack]
    });
    let mut engine = Engine::default();
    assert!(play(&mut link, &mut engine, "wait")
        .await
        .ends_with("HP 35/50"));
    assert!(play(&mut link, &mut engine, "wait")
        .await
        .ends_with("HP 20/50 - You are badly wounded."));
    assert!(play(&mut link, &mut engine, "wait")
        .await
        .ends_with("HP 5/50 - You are close to death!"));
    let died = play(&mut link, &mut engine, "wait").await;
    assert!(died.contains("You die."), "{died}");
    assert!(died.contains("*** You have died ***"), "{died}");
    assert!(
        died.contains("This session"),
        "the tally is local to this client: {died}"
    );
    assert!(
        died.contains("4 goals"),
        "goals may contain several paid actions: {died}"
    );
    assert!(
        !died.contains("no foe fell before you"),
        "absence of a local beat proves no whole-run absence: {died}"
    );
    let after = play(&mut link, &mut engine, "look").await;
    assert!(!after.contains("***"), "{after}");
    assert!(play(&mut link, &mut engine, "restart")
        .await
        .starts_with("This run has ended."));
}

#[tokio::test]
async fn observed_loss_account_remains_exact_above_one_health_domain() {
    let mut initial = state();
    let view = initial.observation.combat.as_mut().unwrap();
    view.hp = u64::MAX;
    view.max_hp = u64::MAX;
    view.own_stats = None;
    let mut health = [1, u64::MAX, 0].into_iter();
    let mut link = Scripted::new(initial, move |_, now| {
        let hp = health.next().unwrap();
        let mut after = combat(now.clone(), hp, vec![]);
        if hp == 0 {
            let view = after.observation.combat.as_mut().unwrap();
            view.dead = true;
            view.terminal = true;
            view.events = vec![CombatEventView::Died {
                actor: super::actor_target(1),
                cause: tor_protocol::DeathCause::Injury,
            }];
        }
        vec![Frame::View(after, Some(Event::Waited)), Frame::Ack]
    });
    let mut engine = Engine::default();
    play(&mut link, &mut engine, "wait").await;
    play(&mut link, &mut engine, "wait").await;
    let died = play(&mut link, &mut engine, "wait").await;
    assert!(died.contains("*** You have died ***"), "{died}");
    assert!(
        died.contains("36893488147419103229 points of observed HP loss"),
        "the two losses must add exactly without counting the intervening recovery: {died}"
    );
}

#[tokio::test]
async fn commands_joined_by_commas_and_and_run_in_turn() {
    let mut link = Scripted::new(state(), obliging);
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "inventory, look").await;
    assert!(text.starts_with("You are empty-handed.\n"), "{text}");
    assert!(text.contains("You are in"), "{text}");
    let text = play(&mut link, &mut engine, "take the token and drop it").await;
    assert_eq!(
        text,
        "You pick up the copper token. You drop the copper token."
    );
}

#[tokio::test]
async fn wizard_report_text_turn_prints_rows_and_finishes_correlated_query() {
    let mut initial = state();
    initial.wizard_game = true;
    let mut link = Scripted::new(initial, |request, _| {
        assert!(matches!(request, Request::Command {
            command: Command::Wizard { operation, .. }, ..
        } if operation == "where"));
        vec![Frame::WizardReport(tor_protocol::WizardReport {
            title: "Wizard location".into(),
            lines: vec!["Actor 1: region 3 cell 1 2 0".into()],
        })]
    });
    link.role = AccessRole::Wizard;
    let before = link.client.session().clone();
    let result = Engine::default()
        .play(&mut link, "wizard where")
        .await
        .unwrap();
    let Outcome::Passage(text) = result else {
        panic!("wizard report passage: {result:?}")
    };
    assert!(text.contains("Wizard location"), "{text}");
    assert!(text.contains("Actor 1: region 3 cell 1 2 0"), "{text}");
    assert_eq!(link.sent.len(), 1);
    assert_eq!(link.client.session().clone(), before);
}

#[tokio::test]
async fn creature_catalog_text_turn_prints_rows_and_finishes_correlated_query() {
    let mut initial = state();
    initial.wizard_game = true;
    let mut link = Scripted::new(initial, |request, _| {
        assert!(
            matches!(request, Request::Command { command: Command::Wizard { operation, .. }, .. }
            if operation == "creature list depth 27")
        );
        vec![Frame::CreatureCatalog(CreatureCatalogPage {
            depth: Some(27),
            entries: vec![CreatureCatalogEntry {
                selector: "rogue:vampire".into(),
                name: "Vampire".into(),
                details: "Racial growth".into(),
            }],
            next: Some("rogue:vampire".into()),
        })]
    });
    link.role = AccessRole::Wizard;
    let before = link.client.session().clone();
    let result = Engine::default()
        .play(&mut link, "wizard creature list depth 27")
        .await
        .unwrap();
    let Outcome::Passage(text) = result else {
        panic!("catalog passage: {result:?}")
    };
    assert!(text.contains("Creature catalog (depth 27)"), "{text}");
    assert!(
        text.contains("rogue:vampire: Vampire - Racial growth"),
        "{text}"
    );
    assert!(
        text.contains("Next: wizard creature list depth 27 after rogue:vampire"),
        "{text}"
    );
    assert_eq!(link.sent.len(), 1);
    assert_eq!(link.client.session().clone(), before);
}

#[test]
fn a_cold_hydrated_doorway_is_descriptive_and_current_sight_wins() {
    use tor_client_text::engine::{
        place,
        scene::{Key, Scene},
        scenery::ScenicView,
    };
    let full = crate::adventure::walled(&["#####", "#.@.'..", "#####"]);
    let door_cell = full
        .observation
        .visible_cells
        .iter()
        .find(|c| c.door.is_some())
        .unwrap()
        .clone();
    let mut hidden = full;
    hidden
        .observation
        .visible_cells
        .retain(|c| c.position != door_cell.position);
    let mut link = Scripted::new(hidden, obliging);
    let query = link
        .client
        .next_map_query()
        .expect("new attachment hydrates");
    link.client.bind_map_query(&query, "cold-map").unwrap();
    let remembered = RememberedMapCell {
        object_presentation: None,
        key: door_cell.key.clone(),
        position: door_cell.position,
        wall: door_cell.wall,
        material: door_cell.material.clone(),
        asset: Some("remembered-doorway".into()),
        place_hint: door_cell.place_hint,
        stairs_up: false,
        stairs_down: false,
        trap: None,
        door: Some(MapDoorAppearance {
            name: "oak door".into(),
            description: "Last seen open.".into(),
            open: true,
            asset: None,
        }),
        ground_items: vec![MapItemAppearance {
            knowledge: Default::default(),
            last_known_charges: None,
            presentation: None,
            class: ItemClass::Potion,
            description: "Last seen flask.".into(),
            name: "red potion".into(),
            appearance: "red potion".into(),
            identified: false,
            quantity: 3,
            asset: None,
        }],
    };
    let page = MapPage {
        transfer: "cold-transfer".into(),
        actor: link.client.actor(),
        branch: query.branch.clone(),
        base: query.base.clone(),
        window: query.window,
        start: 0,
        page: 0,
        total_cells: 1,
        complete: true,
        ambiguous: false,
        limited: false,
        cells: vec![remembered],
        next: None,
    };
    let context = link.client.reply_context();
    let message = ServerMessage::MapPage {
        context: context.clone(),
        request_id: "cold-map".into(),
        page: Box::new(page.clone()),
    };
    let bytes = encode_response(&message, None, MAX_MAP_PAGE_BYTES)
        .unwrap()
        .text
        .len();
    link.client
        .accept_map_page(&context, "cold-map", &page, bytes)
        .unwrap();
    assert!(link.client.map_hydration().complete);
    let seen = tor_client_text::engine::seen(&link.client);
    assert_eq!(seen.current(), link.client.state());
    assert_eq!(
        seen.scenery()
            .observation
            .visible_cells
            .iter()
            .find(|c| c.position == door_cell.position)
            .unwrap()
            .asset
            .as_deref(),
        Some("remembered-doorway")
    );
    let prose = tor_client_text::adventure::describe(&seen);
    assert!(prose.contains("An open oak door leads east."), "{prose}");
    assert!(
        !prose.contains("red potion"),
        "stale ground things are not current contents"
    );
    let scene = Scene::new(&seen, &link.palette);
    assert!(scene.get(Key::Door(super::door_target(9))).is_none());
    assert!(scene.state.observation.ground_items.is_empty());
    assert!(place::survey(&seen)
        .ways
        .iter()
        .any(|way| matches!(&way.kind, place::Opening::RememberedDoor { open: true, .. })));

    let mut snapshot = link.client.reset_snapshot().unwrap();
    snapshot.context.epoch += 1;
    std::sync::Arc::make_mut(&mut snapshot.state)
        .observation
        .visible_cells
        .push(CellView {
            object_presentation: None,
            trap: None,

            door: None,
            ..door_cell.clone()
        });
    link.client.replace_snapshot(snapshot).unwrap();
    let seen = tor_client_text::engine::seen(&link.client);
    assert!(
        seen.remembered_door(door_cell.position).is_none(),
        "seen emptiness replaces old door appearance"
    );
    assert!(!place::survey(&seen)
        .ways
        .iter()
        .any(|way| matches!(way.kind, place::Opening::RememberedDoor { .. })));
    assert!(!tor_client_text::adventure::describe(&seen).contains("oak door"));
}

#[tokio::test]
async fn adventure_escape_chooses_exact_hold_before_the_flee_idiom() {
    let first = HoldTarget::from_digest([1; 32]);
    let second = HoldTarget::from_digest([2; 32]);
    let mut initial = state();
    initial.observation.linked_holds = vec![
        LinkedHold {
            target: first,
            holder: None,
        },
        LinkedHold {
            target: second,
            holder: None,
        },
        LinkedHold {
            target: HoldTarget::from_digest([3; 32]),
            holder: None,
        },
    ];
    let mut link = Scripted::new(initial, move |request, now| {
        assert!(is_act(request, &Action::Escape { hold: second }));
        let mut next = now.clone();
        next.observation.tick += 1;
        next.observation
            .linked_holds
            .retain(|offer| offer.target != second);
        next.observation.combat.as_mut().unwrap().events = vec![CombatEventView::EscapeResolved {
            hold: second,
            success: true,
        }];
        vec![
            Frame::Ack,
            Frame::View(next, Some(Event::EscapeStarted { hold: second })),
        ]
    });
    let mut engine = Engine::default();
    let ambiguous = play(&mut link, &mut engine, "escape").await;
    assert!(ambiguous.contains("Choose a hold"), "{ambiguous}");
    assert!(link.sent.is_empty());
    let done = play(&mut link, &mut engine, "escape hold 2").await;
    assert!(
        done.contains("You begin trying to escape a hold."),
        "{done}"
    );
    assert!(done.contains("You escape one hold."), "{done}");
    assert_eq!(link.sent.len(), 1);
    let again = play(&mut link, &mut engine, "again").await;
    assert!(again.contains("no longer available"), "{again}");
    assert_eq!(
        link.sent.len(),
        1,
        "again must not rebind index 2 or select the remaining hold"
    );
}

#[tokio::test]
async fn adventure_bare_escape_uses_the_sole_hold_and_respects_control() {
    let hold = HoldTarget::from_digest([1; 32]);
    let mut initial = state();
    initial.observation.linked_holds = vec![LinkedHold {
        target: hold,
        holder: None,
    }];
    let mut link = Scripted::new(initial, move |request, now| {
        assert!(is_act(request, &Action::Escape { hold }));
        let mut next = now.clone();
        next.observation.tick += 1;
        next.observation.combat.as_mut().unwrap().events = vec![CombatEventView::EscapeResolved {
            hold,
            success: false,
        }];
        vec![
            Frame::Ack,
            Frame::View(next, Some(Event::EscapeStarted { hold })),
        ]
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "escape").await;
    assert!(text.contains("You fail to escape the hold."), "{text}");
    assert_eq!(link.sent.len(), 1);
    let mut snapshot = link.client.reset_snapshot().unwrap();
    snapshot.has_control = false;
    snapshot.readiness.admission = false;
    link.client = ClientState::from_snapshot(snapshot).unwrap();
    let text = play(&mut link, &mut engine, "escape").await;
    assert!(text.contains("observing"), "{text}");
    assert_eq!(link.sent.len(), 1);
}

#[tokio::test]
async fn adventure_chained_escape_repetition_keeps_the_original_hold_token() {
    let first = HoldTarget::from_digest([1; 32]);
    let second = HoldTarget::from_digest([2; 32]);
    let mut initial = state();
    initial.observation.linked_holds = vec![
        LinkedHold {
            target: first,
            holder: None,
        },
        LinkedHold {
            target: second,
            holder: None,
        },
    ];
    let mut link = Scripted::new(initial, move |request, now| {
        assert!(is_act(request, &Action::Escape { hold: first }));
        let mut next = now.clone();
        next.observation.tick += 1;
        next.observation
            .linked_holds
            .retain(|offer| offer.target != first);
        next.observation.combat.as_mut().unwrap().events = vec![CombatEventView::EscapeResolved {
            hold: first,
            success: true,
        }];
        vec![
            Frame::Ack,
            Frame::View(next, Some(Event::EscapeStarted { hold: first })),
        ]
    });
    let mut engine = Engine::default();
    let done = play(&mut link, &mut engine, "escape hold 1 then look").await;
    assert!(done.contains("You escape one hold."), "{done}");
    assert_eq!(link.sent.len(), 1);
    let again = play(&mut link, &mut engine, "again").await;
    assert!(again.contains("no longer available"), "{again}");
    assert_eq!(
        link.sent.len(),
        1,
        "the remaining hold moved to row 1 but was never selected"
    );
}

fn magic_turn_state() -> StateView {
    let mut state = state();
    let mut scroll = state.observation.ground_items.remove(0).item;
    scroll.name = "amber scroll".into();
    scroll.class = ItemClass::Scroll;
    if !scroll.identified {
        scroll.identity = scroll.class.unknown_identity();
    }
    scroll.identified = false;
    scroll.identity = scroll.class.unknown_identity();
    let mut wand = scroll.clone();
    wand.id = super::item_target(73);
    wand.name = "ivory wand".into();
    wand.class = ItemClass::Wand;
    if !wand.identified {
        wand.identity = wand.class.unknown_identity();
    }
    state.observation.inventory = vec![scroll.clone(), wand.clone()];
    state.observation.interactions = Some(InteractionView {
        refused: vec![],
        curse_blocked: vec![],
        completed: vec![],
        slots: vec![],
        preparation: None,
        identification: None,
        inventory: vec![
            ItemInteractionView {
                item: scroll.id,
                slot: None,
                equipped_slot: None,
                known_cursed: None,
                known_protected: None,
                known_projectile_bonus: None,
                known_equipment: None,
                drinkable: false,
                edible: false,
                readable: true,
                zappable: false,
                portable_light: None,
                device_activation: None,
                charges: None,
            },
            ItemInteractionView {
                item: wand.id,
                slot: None,
                equipped_slot: None,
                known_cursed: None,
                known_protected: None,
                known_projectile_bonus: None,
                known_equipment: None,
                drinkable: false,
                edible: false,
                readable: false,
                zappable: true,
                portable_light: None,
                device_activation: Some(tor_protocol::DeviceActivation::Direction),
                charges: None,
            },
        ],
    });
    state
}

#[tokio::test]
async fn ordinary_read_discloses_paid_choice_then_identifies_without_another_scroll() {
    const CUE: &str = "You identify the ivory wand: Wand of sparks.";
    let initial = magic_turn_state();
    let scroll = initial.observation.inventory[0].id;
    let wand = initial.observation.inventory[1].id;
    let choice = IntentionId("owner-paid-choice".into());
    let bound = choice.clone();
    let mut link = Scripted::new(initial, move |request, now| {
        let mut after = now.clone();
        if is_act(request, &Action::Read { item: scroll }) {
            after.observation.inventory.remove(0);
            let interactions = after.observation.interactions.as_mut().unwrap();
            interactions.inventory.remove(0);
            interactions.completed = vec![Action::Read { item: scroll }];
            interactions.identification = Some(IdentificationChoiceView {
                choice: bound.clone(),
                classes: vec![ItemClass::Wand],
                items: vec![wand],
            });
            after.observation.tick += 10;
            vec![
                Frame::View(
                    after,
                    Some(Event::ItemStarted {
                        action: Action::Read { item: scroll },
                    }),
                ),
                Frame::Ack,
            ]
        } else {
            assert!(is_act(
                request,
                &Action::Identify {
                    choice: bound.clone(),
                    item: Some(wand)
                }
            ));
            after.observation.inventory[0].name = "Wand of sparks".into();
            after.observation.inventory[0].identified = true;
            after.observation.inventory[0].identity = format!(
                "{}.fixture",
                after.observation.inventory[0].class.identity_family()
            )
            .parse()
            .unwrap();
            let interactions = after.observation.interactions.as_mut().unwrap();
            interactions.identification = None;
            interactions.completed.clear();
            interactions.inventory[0].charges = Some(3);
            vec![
                Frame::ViewWithFact(
                    after,
                    OutcomeFact::Perceived {
                        perceived: Perceived::Identified {
                            before: "ivory wand".into(),
                            item: OutcomeName::physical(
                                "Wand of sparks".into(),
                                ItemKnowledge::default(),
                                None,
                            ),
                            unprotected: false,
                        },
                    },
                ),
                Frame::Ack,
            ]
        }
    });
    let mut engine = Engine::default();
    let read = play(&mut link, &mut engine, "read amber scroll").await;
    assert!(read.contains("finish reading"), "{read}");
    assert!(
        read.contains("identify <item> or identify cancel"),
        "{read}"
    );
    assert!(read.contains("already been used"), "{read}");
    assert_eq!(link.sent.len(), 1);
    let tick = link.client.state().observation.tick;
    let identified = play(&mut link, &mut engine, "identify ivory wand").await;
    assert_eq!(identified.matches(CUE).count(), 1, "{identified}");
    assert_eq!(link.sent.len(), 2);
    assert_eq!(link.client.state().observation.tick, tick);
    assert_eq!(link.client.state().observation.inventory.len(), 1);
    let inventory = play(&mut link, &mut engine, "inventory").await;
    assert!(inventory.contains("3 charges"), "{inventory}");
    let stale = play(&mut link, &mut engine, "identify cancel").await;
    assert!(stale.contains("no identification choice"), "{stale}");
    assert_eq!(link.sent.len(), 2);
}

#[tokio::test]
async fn ordinary_zap_and_paid_abort_use_current_authority_and_no_hidden_names() {
    let mut initial = magic_turn_state();
    let wand = initial.observation.inventory[1].id;
    initial
        .observation
        .interactions
        .as_mut()
        .unwrap()
        .identification = Some(IdentificationChoiceView {
        choice: IntentionId("cancel-choice".into()),
        classes: vec![ItemClass::Wand],
        items: vec![wand],
    });
    let mut link = Scripted::new(initial, move |request, now| {
        let mut after = now.clone();
        if is_act(
            request,
            &Action::Identify {
                choice: IntentionId("cancel-choice".into()),
                item: None,
            },
        ) {
            after
                .observation
                .interactions
                .as_mut()
                .unwrap()
                .identification = None;
            vec![Frame::View(after, None), Frame::Ack]
        } else {
            let action = Action::Zap {
                item: wand,
                aim: DeviceAim::Direction {
                    direction: Direction::East,
                },
            };
            assert!(is_act(request, &action));
            after.observation.tick += 10;
            after.observation.interactions.as_mut().unwrap().completed = vec![action.clone()];
            vec![
                Frame::View(after, Some(Event::ItemStarted { action })),
                Frame::Ack,
            ]
        }
    });
    let mut engine = Engine::default();
    assert!(engine.welcome(&link).contains("already been used"));
    let aborted = play(&mut link, &mut engine, "identify cancel").await;
    assert!(
        aborted.contains("leave the identification choice"),
        "{aborted}"
    );
    let zapped = play(&mut link, &mut engine, "zap the ivory wand east").await;
    assert_eq!(
        zapped.matches("You zap the ivory wand.").count(),
        1,
        "{zapped}"
    );
    assert!(!zapped.contains("begin to zap"), "{zapped}");
    assert!(!zapped.contains("finish zapping"), "{zapped}");
    assert!(!zapped.contains("charges"));
    assert_eq!(link.sent.len(), 2);
    link.role = AccessRole::Spectator;
    let refused = play(&mut link, &mut engine, "zap ivory wand east").await;
    assert!(refused.to_lowercase().contains("spectator"), "{refused}");
    assert_eq!(link.sent.len(), 2);
}

fn weapon_preview_state() -> StateView {
    let mut state = with_figures(&[(2, "ruin scout", 1)]);
    let mut weapon = state.observation.ground_items[0].item.clone();
    weapon.id = super::item_target(81);
    weapon.name = "secondary sword".into();
    weapon.class = ItemClass::Weapon;
    if !weapon.identified {
        weapon.identity = weapon.class.unknown_identity();
    }
    weapon.identified = false;
    weapon.identity = weapon.class.unknown_identity();
    state.observation.inventory.push(weapon.clone());
    let slot = equipment_slot("weapon", "in hand", true);
    state.observation.interactions = Some(InteractionView {
        identification: None,
        completed: vec![],
        refused: vec![],
        curse_blocked: vec![],
        slots: vec![slot.clone(); 11],
        preparation: None,
        inventory: vec![ItemInteractionView {
            item: weapon.id,
            slot: Some(slot),
            equipped_slot: Some(10),
            known_projectile_bonus: None,
            known_equipment: None,
            known_cursed: None,
            known_protected: None,
            drinkable: false,
            edible: false,
            readable: false,
            zappable: false,
            portable_light: None,
            device_activation: None,
            charges: None,
        }],
    });
    state
}
fn weapon_preview_response(request: &Request) -> Option<AbilityWeaponPreview> {
    let Request::Command {
        command:
            Command::PreviewAbilityWeapon {
                ability,
                invocation,
                supplies,
                ..
            },
        ..
    } = request
    else {
        return None;
    };
    Some(AbilityWeaponPreview {
        ability: ability.clone(),
        invocation: *invocation,
        supplies: supplies.clone(),
        phase: AbilityWeaponPreviewPhase::Fresh,
        cost: Some(DiagnosticCostBundle {
            stamina: None,
            focus: Some(DiagnosticCost {
                resource: tor_client_common::test_support::content("focus"),
                start: 0,
                resolution: 2,
            }),
            mana: Some(DiagnosticCost {
                resource: tor_client_common::test_support::content("mana"),
                start: 1,
                resolution: 2,
            }),
        }),
        preparation: 300,
        recovery: 100,
    })
}
fn ability_actions(link: &Scripted) -> Vec<Action> {
    link.sent
        .iter()
        .filter_map(|request| match request {
            Request::Command {
                command:
                    Command::Act {
                        action: action @ Action::UseAbility { .. },
                        ..
                    },
                ..
            } => Some(action.clone()),
            _ => None,
        })
        .collect()
}
#[tokio::test]
async fn explicit_weapon_text_shows_exact_terms_then_yes_sends_one_original_action() {
    let mut link = Scripted::new(weapon_preview_state(), |request, now| {
        if let Some(preview) = weapon_preview_response(request) {
            vec![Frame::WeaponPreview(preview)]
        } else {
            vec![Frame::View(now.clone(), None), Frame::Ack]
        }
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "attack scout with secondary sword").await;
    assert!(text.contains("Time to next strike: 300 ticks"), "{text}");
    assert!(text.contains("Focus"));
    assert!(text.contains("Mana"));
    assert!(text.contains("yes/no"));
    assert!(ability_actions(&link).is_empty());
    let expected = link.sent.iter().find_map(weapon_preview_response).unwrap();
    play(&mut link, &mut engine, "yes").await;
    assert_eq!(
        ability_actions(&link),
        vec![Action::UseAbility {
            id: expected.ability,
            invocation: expected.invocation,
            supplies: expected.supplies
        }]
    );
}
#[tokio::test]
async fn explicit_weapon_text_no_wrong_echo_and_changed_revision_send_no_action() {
    for failure in 0..3 {
        let mut link = Scripted::new(weapon_preview_state(), move |request, _| {
            let mut preview = weapon_preview_response(request).expect("only preview query");
            if failure == 1 {
                preview.invocation.weapon = WeaponSelection::Default;
            }
            vec![Frame::WeaponPreview(preview)]
        });
        let mut engine = Engine::default();
        let text = play(&mut link, &mut engine, "attack scout with secondary sword").await;
        if failure == 1 {
            assert!(text.contains("does not match"), "{text}");
        } else if failure == 2 {
            let mut snapshot = link.client.reset_snapshot().unwrap();
            std::sync::Arc::make_mut(&mut snapshot.state).revision += 1;
            std::sync::Arc::make_mut(&mut snapshot.state)
                .snapshot
                .0
                .push_str("-next");
            link.client = ClientState::from_snapshot(snapshot).unwrap();
            let text = play(&mut link, &mut engine, "yes").await;
            assert!(text.contains("changed"), "{text}");
        } else {
            play(&mut link, &mut engine, "no").await;
        }
        assert!(ability_actions(&link).is_empty());
        assert_eq!(link.sent.len(), 1);
    }
}
#[tokio::test]
async fn omitted_weapon_keeps_immediate_default_text_action() {
    let mut link = Scripted::new(weapon_preview_state(), sparring(99));
    play(&mut link, &mut Engine::default(), "attack scout").await;
    assert!(link
        .sent
        .iter()
        .all(|request| weapon_preview_response(request).is_none()));
    assert!(matches!(
        ability_actions(&link).as_slice(),
        [Action::UseAbility {
            invocation: AbilityInvocation {
                weapon: WeaponSelection::Default,
                ..
            },
            ..
        }]
    ));
}

#[tokio::test]
async fn stale_weapon_preview_refreshes_snapshot_without_rebinding_or_action() {
    let mut link = Scripted::new(weapon_preview_state(), |request, _| match request {
        Request::Command {
            command: Command::PreviewAbilityWeapon { .. },
            ..
        } => vec![Frame::Reject(ErrorCode::StaleRevision)],
        Request::Snapshot => vec![Frame::SnapshotReply],
        _ => panic!("stale preview must not retry gameplay"),
    });
    let text = play(
        &mut link,
        &mut Engine::default(),
        "attack scout with secondary sword",
    )
    .await;
    assert!(text.contains("Observation refreshed"), "{text}");
    assert!(ability_actions(&link).is_empty());
    assert_eq!(link.sent.len(), 2);
    assert_eq!(link.sent[1], Request::Snapshot);
}

fn projectile_state() -> StateView {
    let mut state = weapon_preview_state();
    let mut ability = tor_client_common::test_support::ability("fixture_projectile");
    ability.name = "Fixture Projectile".into();
    ability.target_kind = AbilityTargetKind::DirectionalProjectile;
    ability.reach = AbilityReach::Projectile;
    state
        .observation
        .combat
        .as_mut()
        .unwrap()
        .own_stats
        .as_mut()
        .unwrap()
        .abilities
        .push(ability);
    let weapon = state
        .observation
        .inventory
        .iter_mut()
        .find(|item| item.id == super::item_target(81))
        .unwrap();
    weapon.identified = true;
    weapon.identity = format!("{}.fixture", weapon.class.identity_family())
        .parse()
        .unwrap();
    let mut ammunition = weapon.clone();
    ammunition.id = super::item_target(82);
    ammunition.name = "known arrows".into();
    state.observation.inventory.push(ammunition);
    let mut interaction = state.observation.interactions.as_ref().unwrap().inventory[0].clone();
    interaction.item = super::item_target(82);
    interaction.equipped_slot = None;
    state
        .observation
        .interactions
        .as_mut()
        .unwrap()
        .inventory
        .push(interaction);
    state
}
fn projectile_page(request: &Request, launch: bool) -> Option<ProjectileChoicePage> {
    let Request::Command {
        command: Command::ProjectileChoices { query, .. },
        ..
    } = request
    else {
        return None;
    };
    let choices = match query.phase {
        ProjectileChoicePhase::Sources {} if launch => vec![ProjectileChoice::Launcher {
            launcher: EquippedProjectileWeapon {
                item: super::item_target(81),
                socket: 10,
            },
        }],
        ProjectileChoicePhase::Sources {} => vec![ProjectileChoice::Throw {
            source: ThrownSourceSelection::Carried {
                item: super::item_target(82),
                socket: 0,
            },
        }],
        ProjectileChoicePhase::Ammunition { .. } => vec![ProjectileChoice::Ammunition {
            item: super::item_target(82),
        }],
    };
    Some(ProjectileChoicePage {
        query: query.clone(),
        choices,
        next_offset: None,
    })
}
fn projectile_link(launch: bool) -> Scripted {
    Scripted::new(projectile_state(), move |request, now| {
        if let Some(page) = projectile_page(request, launch) {
            vec![Frame::ProjectileChoices(page)]
        } else if let Some(preview) = weapon_preview_response(request) {
            vec![Frame::WeaponPreview(preview)]
        } else {
            vec![Frame::View(now.clone(), None), Frame::Ack]
        }
    })
}
#[tokio::test]
async fn projectile_text_throw_and_launch_show_terms_before_one_identical_confirmed_action() {
    for launch in [false, true] {
        let mut link = projectile_link(launch);
        let mut engine = Engine::default();
        let text = play(&mut link, &mut engine, "fixture projectile").await;
        assert!(
            text.contains(if launch {
                "secondary sword"
            } else {
                "known arrows"
            }),
            "{text}"
        );
        assert!(ability_actions(&link).is_empty());
        let text = play(&mut link, &mut engine, "1").await;
        if launch {
            assert!(text.contains("compatible ammunition"));
            assert!(text.contains("known arrows"));
            assert!(
                matches!(link.sent.last().unwrap(), Request::Command { command: Command::ProjectileChoices { query: ProjectileChoiceQuery { phase: ProjectileChoicePhase::Ammunition { launcher: EquippedProjectileWeapon { item, socket: 10 } }, offset: 0, .. }, .. }, .. } if *item == super::item_target(81))
            );
            play(&mut link, &mut engine, "1").await;
        } else {
            assert!(text.contains("Which direction?"), "{text}");
        }
        let text = play(&mut link, &mut engine, "n").await;
        assert!(text.contains("Time to next strike: 300 ticks"), "{text}");
        assert!(text.contains("recovery: 100 ticks"));
        assert!(text.contains("Focus"));
        assert!(text.contains("Mana"));
        assert!(text.contains("yes/no"));
        assert!(ability_actions(&link).is_empty());
        let expected = link.sent.iter().find_map(weapon_preview_response).unwrap();
        assert_eq!(expected.invocation.weapon, WeaponSelection::Default);
        assert_eq!(expected.supplies, SupplySelection::Carried);
        assert!(matches!(
            expected.invocation.aim,
            AbilityAim::DirectionalProjectile {
                direction: Direction::North,
                ..
            }
        ));
        play(&mut link, &mut engine, "yes").await;
        assert_eq!(
            ability_actions(&link),
            vec![Action::UseAbility {
                id: expected.ability,
                invocation: expected.invocation,
                supplies: expected.supplies
            }]
        );
        play(&mut link, &mut engine, "yes").await;
        assert_eq!(ability_actions(&link).len(), 1);
    }
}
#[tokio::test]
async fn confirmed_launch_keeps_only_its_own_current_refusal_detail() {
    const DETAIL: &str = "Choose available, compatible ammunition before firing.";
    for (correlated, current_scope) in [(true, true), (false, true), (true, false)] {
        let mut link = Scripted::new(projectile_state(), move |request, _| {
            if let Some(page) = projectile_page(request, true) {
                vec![Frame::ProjectileChoices(page)]
            } else if let Some(preview) = weapon_preview_response(request) {
                vec![Frame::WeaponPreview(preview)]
            } else if matches!(
                request,
                Request::Command {
                    command: Command::Act {
                        action: Action::UseAbility { .. }
                    },
                    ..
                }
            ) {
                let mut frames = vec![Frame::RejectActionWithDetail {
                    message: DETAIL,
                    correlated,
                    current_scope,
                }];
                if !correlated {
                    frames.push(Frame::Reject(ErrorCode::InvalidAction));
                }
                frames
            } else {
                panic!("unexpected request: {request:?}");
            }
        });
        let mut engine = Engine::default();
        for line in ["fixture projectile", "1", "1", "north"] {
            play(&mut link, &mut engine, line).await;
        }
        assert!(
            ability_actions(&link).is_empty(),
            "confirmation is required"
        );
        let text = play(&mut link, &mut engine, "yes").await;
        assert_eq!(ability_actions(&link).len(), 1);
        assert_eq!(text.contains(DETAIL), correlated && current_scope, "{text}");
        if !correlated || !current_scope {
            assert!(
                text.contains("You can't use that ability right now."),
                "{text}"
            );
        }
    }
}

#[tokio::test]
async fn projectile_text_empty_pages_navigation_and_cancel_never_send_gameplay() {
    let mut link = Scripted::new(projectile_state(), |request, _| {
        let mut page = projectile_page(request, false).expect("only read-only menu queries");
        if page.query.offset == 0 {
            page.choices.clear();
            page.next_offset = Some(128);
        }
        vec![Frame::ProjectileChoices(page)]
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "fixture projectile").await;
    assert!(text.contains("No choices on this page"));
    assert!(text.contains("next"));
    let requests = link.sent.len();
    play(&mut link, &mut engine, "1").await;
    assert_eq!(link.sent.len(), requests);
    let text = play(&mut link, &mut engine, "next").await;
    assert!(text.contains("known arrows"));
    assert!(text.contains("previous"));
    let text = play(&mut link, &mut engine, "previous").await;
    assert!(text.contains("No choices on this page"));
    play(&mut link, &mut engine, "cancel").await;
    let requests = link.sent.len();
    play(&mut link, &mut engine, "1").await;
    assert_eq!(link.sent.len(), requests);
    assert!(ability_actions(&link).is_empty());
}
#[tokio::test]
async fn projectile_text_stale_or_mismatched_choice_pages_do_not_retry_or_proceed() {
    for fault in 0..4 {
        let mut link = Scripted::new(projectile_state(), move |request, now| {
            let mut page = projectile_page(request, false).expect("one source query");
            match fault {
                0 => {
                    page.query.ability = "another".into();
                    vec![Frame::ProjectileChoices(page)]
                }
                1 => {
                    page.query.offset += 1;
                    vec![Frame::ProjectileChoices(page)]
                }
                2 => vec![Frame::Control(false), Frame::ProjectileChoices(page)],
                _ => {
                    let mut next = now.clone();
                    next.revision += 1;
                    vec![Frame::View(next, None), Frame::ProjectileChoices(page)]
                }
            }
        });
        let mut engine = Engine::default();
        play(&mut link, &mut engine, "fixture projectile").await;
        play(&mut link, &mut engine, "1").await;
        assert_eq!(link.sent.len(), 1, "no retry for fault {fault}");
        assert!(ability_actions(&link).is_empty());
    }
}
#[tokio::test]
async fn projectile_text_cancel_wrong_preview_and_changed_inventory_never_commit() {
    for fault in 0..5 {
        let mut link = Scripted::new(projectile_state(), move |request, now| {
            if let Some(page) = projectile_page(request, false) {
                return vec![Frame::ProjectileChoices(page)];
            }
            if let Some(mut preview) = weapon_preview_response(request) {
                if fault == 1 {
                    preview.invocation = AbilityInvocation::directional_projectile(
                        Direction::South,
                        ProjectileDeliverySelection::Throw {
                            source: ThrownSourceSelection::Carried {
                                item: super::item_target(82),
                                socket: 0,
                            },
                        },
                    );
                }
                if fault == 2 {
                    preview.invocation = AbilityInvocation::directional_projectile(
                        Direction::North,
                        ProjectileDeliverySelection::Throw {
                            source: ThrownSourceSelection::Carried {
                                item: super::item_target(82),
                                socket: 1,
                            },
                        },
                    );
                }
                return vec![Frame::WeaponPreview(preview)];
            }
            vec![Frame::View(now.clone(), None), Frame::Ack]
        });
        let mut engine = Engine::default();
        play(&mut link, &mut engine, "fixture projectile").await;
        play(&mut link, &mut engine, "1").await;
        play(&mut link, &mut engine, "north").await;
        if fault == 3 || fault == 4 {
            let mut snapshot = link.client.reset_snapshot().unwrap();
            let view = &mut std::sync::Arc::make_mut(&mut snapshot.state).observation;
            if fault == 3 {
                view.inventory
                    .retain(|item| item.id != super::item_target(82));
                view.interactions
                    .as_mut()
                    .unwrap()
                    .inventory
                    .retain(|row| row.item != super::item_target(82));
            } else {
                view.interactions
                    .as_mut()
                    .unwrap()
                    .inventory
                    .iter_mut()
                    .find(|row| row.item == super::item_target(82))
                    .unwrap()
                    .equipped_slot = Some(0);
            }
            link.client = ClientState::from_snapshot(snapshot).unwrap();
        }
        play(
            &mut link,
            &mut engine,
            if fault == 0 { "no" } else { "yes" },
        )
        .await;
        assert!(ability_actions(&link).is_empty(), "fault {fault}");
        assert_eq!(
            link.sent
                .iter()
                .filter(|r| weapon_preview_response(r).is_some())
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn examine_discovered_adjacent_trap_is_one_zero_time_action_and_known_family_is_readonly() {
    let target = TrapTarget::from_digest([61; 32]);
    let mut initial = state();
    initial.observation.visible_cells[1].trap = Some(TrapView {
        id: target,
        family: None,
        reachable: true,
    });
    let mut link = Scripted::new(initial, move |request, now| {
        assert!(is_act(request, &Action::ExamineTrap { trap: target }));
        let mut after = now.clone();
        after.observation.visible_cells[1]
            .trap
            .as_mut()
            .unwrap()
            .family = Some(TrapFamily::Rust);
        vec![Frame::View(after, None), Frame::Ack]
    });
    let mut engine = Engine::default();
    let text = play(&mut link, &mut engine, "examine trap").await;
    assert!(text.contains("rust trap"), "{text}");
    assert_eq!(link.sent.len(), 1);
    assert_eq!(link.client.state().observation.tick, 0);
    let text = play(&mut link, &mut engine, "examine trap").await;
    assert!(text.contains("not disarmed"), "{text}");
    assert_eq!(link.sent.len(), 1, "known examination is presentation only");
}

#[tokio::test]
async fn examining_distant_trap_does_not_approach_or_query_a_hidden_family() {
    let mut initial = state();
    initial.observation.visible_cells[5].trap = Some(TrapView {
        id: TrapTarget::from_digest([62; 32]),
        family: None,
        reachable: false,
    });
    let mut link = Scripted::new(initial, |_, _| panic!("distant examination must not send"));
    let mut engine = Engine::default();
    assert!(play(&mut link, &mut engine, "examine trap")
        .await
        .contains("within reach"));
    assert!(link.sent.is_empty());
}

#[tokio::test]
async fn portable_light_engine_sends_one_current_action_and_narrates_paid_completion() {
    let mut initial = state();
    initial.observation = tor_client_common::test_support::portable_light_observation(false);
    let item = initial.observation.inventory[0].id;
    let mut link = Scripted::new(initial, move |request, now| {
        let lit = now.observation.interactions.as_ref().unwrap().inventory[0]
            .portable_light
            .as_ref()
            .unwrap()
            .lit;
        let action = if lit {
            Action::Extinguish { item }
        } else {
            Action::Ignite { item }
        };
        assert!(is_act(request, &action));
        let mut after = now.clone();
        after.observation.tick += 100;
        let interactions = after.observation.interactions.as_mut().unwrap();
        interactions.inventory[0].portable_light = Some(PortableLightView {
            remaining: if lit { 99_900 } else { 100_000 },
            lit: !lit,
            ignitable: lit,
            extinguishable: !lit,
        });
        interactions.completed = vec![action.clone()];
        vec![
            Frame::View(after, Some(Event::ItemStarted { action })),
            Frame::Ack,
        ]
    });
    let mut engine = Engine::default();
    let ignited = play(&mut link, &mut engine, "ignite torch").await;
    assert!(
        ignited.contains("You finish igniting the torch."),
        "{ignited}"
    );
    assert_eq!(link.sent.len(), 1);
    assert!(play(&mut link, &mut engine, "ignite torch")
        .await
        .contains("can't ignite"));
    assert_eq!(
        link.sent.len(),
        1,
        "stale eligibility does not send another paid action"
    );
    let off = play(&mut link, &mut engine, "extinguish torch").await;
    assert!(off.contains("You finish extinguishing the torch."), "{off}");
    assert_eq!(link.sent.len(), 2);
    assert!(play(&mut link, &mut engine, "inventory")
        .await
        .contains("fuel: 99900 ticks"));
}

#[tokio::test]
async fn report_body_is_not_executed_as_a_command_chain() {
    let mut link = Scripted::new(state(), |request, _| {
        assert!(matches!(
            request,
            Request::Command {
                command: Command::Annotate { .. },
                ..
            }
        ));
        vec![Frame::Ack]
    });
    play(
        &mut link,
        &mut Engine::default(),
        "report Door stuck. Then wait; and LOOK!",
    )
    .await;
    assert_eq!(link.sent.len(), 1);
    assert!(matches!(&link.sent[0], Request::Command {
        command: Command::Annotate { text, category: AnnotationCategory::Note, audience: Audience::Actor, .. }, ..
    } if text == "PLAY TEST REPORT\n\nDoor stuck. Then wait; and LOOK!"));
}

#[tokio::test]
async fn explicit_status_reports_recovery_without_adding_it_to_normal_exploration() {
    let mut current = state();
    current.observation.ready = false;
    current
        .observation
        .combat
        .as_mut()
        .unwrap()
        .recovery_remaining = 37;
    let mut link = Scripted::new(current, |request, _| {
        panic!("Local status should not advance time: {request:?}")
    });
    let mut engine = Engine::default();

    let ambient = play(&mut link, &mut engine, "look").await;
    assert!(!ambient.contains("37 ticks"), "{ambient}");
    let inspected = play(&mut link, &mut engine, "status").await;
    assert!(inspected.contains("37 ticks"), "{inspected}");
    assert!(link.sent.is_empty());
}

#[tokio::test]
async fn initial_and_repeated_descriptions_distinguish_starving_from_active_fainting() {
    for (hunger, phase, expected) in [
        (Hunger::Empty, None, Some("You are starving.")),
        (
            Hunger::Empty,
            Some(ConditionPhase::Active),
            Some("You are fainting from hunger."),
        ),
        (
            Hunger::Empty,
            Some(ConditionPhase::Protection),
            Some("You are starving."),
        ),
        (Hunger::Weak, None, None),
    ] {
        let mut current = state();
        let stats = current
            .observation
            .combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap();
        stats.nutrition = NutritionView::Required {
            reserve: if hunger == Hunger::Empty { -7 } else { 100 },
            maximum: 2000,
            hunger,
            fainting: phase == Some(ConditionPhase::Active),
            unit_ticks: 100,
            elapsed: 0,
            starve_at: -852,
        };
        if let Some(phase) = phase {
            stats.conditions.push(PersonalCondition {
                condition: ContentRef {
                    id: "rogue.faint".into(),
                    name: "Fainted".into(),
                },
                phase,
                remaining_ticks: Some(17),
                appearance: EffectAppearance::StatusIndicator,
                cue: EffectCue::Status,
                bear_trap: false,
            });
        }
        let mut link = Scripted::new(current, |request, _| {
            panic!("local description sent {request:?}")
        });
        let mut engine = Engine::default();
        let initial = engine.welcome(&link);
        let first = play(&mut link, &mut engine, "look").await;
        let again = play(&mut link, &mut engine, "look").await;
        let condition = play(&mut link, &mut engine, "condition").await;
        for description in [&initial, &first, &again, &condition] {
            for line in ["You are starving.", "You are fainting from hunger."] {
                assert_eq!(
                    description.contains(line),
                    expected == Some(line),
                    "{description}"
                );
            }
        }
        assert!(link.sent.is_empty());
    }
}
