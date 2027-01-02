//! Bounded transport. One worker owns shared state and admits one UI command.
use std::{
    fmt,
    net::SocketAddr,
    sync::mpsc::{self, Receiver, SyncSender},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tokio::{sync::mpsc as async_mpsc, time::timeout};
use tor_client_3d_model::{request_from, view, Activity};
pub use tor_client_3d_model::{Cmd, Happening, Input, View};
use tor_client_common::compositor::{
    BeatPolicy, Compositor, Pushed, SettleBoundary, SpanEnd, Until,
};
use tor_client_common::{Connection, PendingRequest, RequestCompletion};
use tor_protocol::*;

#[cfg(test)]
mod composer_tests;
mod journey;
mod projectile;
#[cfg(test)]
mod projectile_tests;
mod startup;
pub use projectile::ProjectilePrompt;
use startup::InitialPresentation;

type Error = Box<dyn std::error::Error + Send + Sync>;
const EVENT_CAPACITY: usize = 64;
const EVENTS_PER_FRAME: usize = 16;

pub enum Event {
    View(Box<View>),
    /// A projectile choice in progress, or `None` once it ends.
    Projectile(Option<ProjectilePrompt>),
    /// The advancement pages as the player reads them.
    Advancement(Box<tor_client_3d_model::AdvancementView>),
    /// The detection charts: the catalog, or the chosen chart's rows.
    Charts(super::charts::Presentation),
    /// An unanswered gameplay request is still outstanding. It may
    /// already have spent a turn. Keep the original settlement boundary.
    Delayed(tor_client_common::compositor::Silence),
    /// The original walk is still in flight. No new input or automatic
    /// follow-up is authorized until a real settlement arrives.
    JourneyDelayed,
    /// The turn settled but a visual outcome still lacks its picture.
    PictureDelayed,
    /// Acknowledgement of this particular preference change, before Ready.
    /// None means the server's choice could not be confirmed.
    AutoPickup {
        revision: u64,
        applied: Option<bool>,
    },
    /// Saving was reported independently of any input from this window.
    StorageWarning(String),
    /// This particular turn was refused before it could start.
    SaveRefused(String),
    Status(String),
    Ready,
    /// Releases input like Ready, and identifies a newly settled journey
    /// whose arrival was uninterrupted. It never starts a second action.
    Arrived(EntryId),
    Fatal(String),
}

pub struct Network {
    commands: async_mpsc::Sender<Input>,
    events: Receiver<Event>,
    /// An event read while folding views, delivered first next frame.
    held: Option<Event>,
    /// A view carrying the observer's own step, gathering the same turn's
    /// updates that follow it, and when it began waiting.
    stepping: Option<(Box<View>, Instant)>,
    /// Give each travel picture time to gather the other actors' turns.
    travelling: bool,
    ready: bool,
    capturing: bool,
    closed: bool,
    fatal_reported: bool,
    failure: Option<String>,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl Network {
    fn channels() -> (Self, async_mpsc::Receiver<Input>, SyncSender<Event>) {
        let (commands, rx) = async_mpsc::channel(1);
        let (tx, events) = mpsc::sync_channel(EVENT_CAPACITY);
        (
            Self {
                commands,
                events,
                held: None,
                stepping: None,
                travelling: false,
                ready: false,
                capturing: false,
                closed: false,
                fatal_reported: false,
                failure: None,
                worker: None,
            },
            rx,
            tx,
        )
    }

    pub(crate) fn reserve_capture(&mut self) -> Result<(), &'static str> {
        if self.closed || !self.ready || self.capturing {
            return Err("Wait for the current request before capturing.");
        }
        self.capturing = true;
        Ok(())
    }

    pub(crate) fn release_capture(&mut self) {
        self.capturing = false;
    }

    pub fn try_command(&mut self, command: Input) -> Result<(), &'static str> {
        if self.capturing {
            return Err("Screenshot readback pending; Escape cancels.");
        }
        if self.closed {
            return Err("Connection closed");
        }
        if !self.ready {
            return Err("Waiting for the current request");
        }
        self.ready = false;
        self.travelling = matches!(command.command, Cmd::Travel(_));
        self.commands
            .try_send(command)
            .map_err(|_| "Connection is not accepting input")
    }

    fn next_event(&mut self) -> Result<Event, mpsc::TryRecvError> {
        let event = self.events.try_recv()?;
        Ok(self.deliver(event))
    }

    /// Apply an event's input-authority effects as it is handed to the scene,
    /// never earlier: readiness must follow the views that precede it.
    fn deliver(&mut self, event: Event) -> Event {
        match &event {
            Event::Ready | Event::Arrived(_) => {
                self.travelling = false;
                self.ready = true;
            }
            Event::Fatal(_) => {
                self.travelling = false;
                self.ready = false;
                self.fatal_reported = true;
            }
            _ => {}
        }
        event
    }

    /// Preserve ordering, limit work, and let deferred scene entities materialize
    /// before another view can refer to them.
    ///
    /// Views already waiting fold into the newest one, so every update that
    /// arrived together is timed together: a turn of many mobs walks at once
    /// instead of one mob per frame.
    pub fn frame_events(&mut self) -> Vec<Event> {
        // Do not consume even one newer View while GPU pixels retain the
        // previous disclosure. Bounded channel backpressure preserves ordering.
        if self.capturing {
            return Vec::new();
        }
        let started = Instant::now();
        let mut batch = Vec::new();
        // An own step's view waits for what follows it in the same turn.
        if let Some((view, since)) = self.stepping.take() {
            let (view, ended) = self.gather(view);
            let limit = if self.travelling {
                TRAVEL_GATHER
            } else {
                STEP_GATHER
            };
            if ended || since.elapsed() >= limit {
                batch.push(Event::View(view));
            } else {
                self.stepping = Some((view, since));
            }
            return batch;
        }
        for _ in 0..EVENTS_PER_FRAME {
            if started.elapsed() >= Duration::from_millis(4) {
                break;
            }
            let next = match self.held.take() {
                Some(event) => Ok(self.deliver(event)),
                None => self.next_event(),
            };
            match next {
                Ok(Event::View(view)) => {
                    let (view, ended) = self.gather(view);
                    // The observer's step moves the frame, but the picture that
                    // shows the shift often arrives in the updates after it.
                    // Handing it over alone would place every body against the
                    // old frame and correct it a view later, without a walk.
                    // (When the picture lags further, own legs still follow
                    // the step's disclosed direction.)
                    if !ended && carries_own_step(&view) {
                        self.stepping = Some((view, Instant::now()));
                    } else {
                        batch.push(Event::View(view));
                    }
                    break;
                }
                Ok(event) => batch.push(event),
                Err(mpsc::TryRecvError::Disconnected) if !self.closed && !self.fatal_reported => {
                    self.ready = false;
                    self.fatal_reported = true;
                    batch.push(Event::Fatal("Network worker stopped unexpectedly".into()));
                    break;
                }
                Err(_) => break,
            }
        }
        batch
    }

    /// Fold waiting views into `view`. Read ahead without delivering: a held
    /// event takes effect only when it is handed over, after this view.
    /// Returns whether something that cannot fold in has ended the gathering.
    fn gather(&mut self, mut view: Box<View>) -> (Box<View>, bool) {
        loop {
            match self.events.try_recv() {
                Ok(Event::View(newer)) if mergeable(&view, &newer) => {
                    view = merge(view, newer);
                }
                // Start the next turn's deadline at read-ahead, including
                // the time spent presenting this one. Readiness stays ordered.
                Ok(Event::View(next)) if self.travelling && carries_own_step(&next) => {
                    self.stepping = Some((next, Instant::now()));
                    return (view, true);
                }
                Ok(other) => {
                    self.held = Some(other);
                    return (view, true);
                }
                Err(mpsc::TryRecvError::Empty) => return (view, false),
                Err(mpsc::TryRecvError::Disconnected) => return (view, true),
            }
        }
    }

    /// No game yet: the menu holds this until one starts, and it reports
    /// nothing, not even a lost connection.
    pub fn idle() -> Self {
        let (mut network, _, _) = Self::channels();
        network.closed = true;
        network.fatal_reported = true;
        network
    }

    pub fn start(address: SocketAddr, token: String, actor: ActorId, observe: bool) -> Self {
        Self::open(address, token, actor, observe, false)
    }

    pub(crate) fn open(
        address: SocketAddr,
        token: String,
        actor: ActorId,
        observe: bool,
        travel_pictures: bool,
    ) -> Self {
        let (mut network, rx, tx) = Self::channels();
        network.worker = Some(std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(Error::from)
                .and_then(|rt| {
                    rt.block_on(run(
                        address,
                        token,
                        actor,
                        observe,
                        travel_pictures,
                        rx,
                        &tx,
                    ))
                })
                .map_err(|error| error.to_string());
            if let Err(error) = &result {
                let _ = tx.send(Event::Fatal(format!("Connection ended: {error}")));
            }
            result
        }));
        network
    }

    /// Drop the window's receiver before joining: a worker waiting for render
    /// backpressure must wake up and execute the shared durable close barrier.
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.closed = true;
        self.ready = false;
        let (closed, _) = async_mpsc::channel(1);
        drop(std::mem::replace(&mut self.commands, closed));
        let (_, disconnected) = mpsc::channel();
        drop(std::mem::replace(&mut self.events, disconnected));
        if let Some(worker) = self.worker.take() {
            self.failure = match worker.join() {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error),
                Err(_) => Some("Network worker panicked; save completion is unconfirmed".into()),
            };
        }
        self.failure.clone().map_or(Ok(()), Err)
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// The longest an own step's view waits for the rest of its turn. The worker
/// relays a turn's updates back to back, so this is only a bound for a stalled
/// stream; it stays well inside the presentation lookahead.
const STEP_GATHER: Duration = Duration::from_millis(60);
/// Each travel step can precede several partial observations. Gather
/// until the following step or Ready, with a hard bound for a stalled stream.
const TRAVEL_GATHER: Duration = Duration::from_millis(500);

fn carries_own_step(view: &View) -> bool {
    view.activity.spans.iter().any(|(_, span)| {
        matches!(
            span.kind,
            tor_client_common::compositor::SpanKind::OwnStep { .. }
        )
    })
}

/// Two views may fold together only within one scope, one timeline
/// generation and one observer frame. The observer's own step moves the frame,
/// so a newer view that carries one starts its own picture.
fn mergeable(older: &View, newer: &View) -> bool {
    older.context == newer.context
        && older.branch == newer.branch
        && older.activity.generation == newer.activity.generation
        && !carries_own_step(newer)
}

/// The newer picture wins; earlier happenings, spans and narration are kept in order.
fn merge(older: Box<View>, mut newer: Box<View>) -> Box<View> {
    let older = *older;
    let mut events = older.events;
    // An own step can arrive before the picture that shifts the observer's
    // origin. Only the accumulated effects still use the previous picture.
    if older.picture_sequence != newer.picture_sequence {
        Happening::reframe_effects(&mut events, &older.visible, &newer.visible);
    }
    events.append(&mut newer.events);
    newer.events = events;
    let mut work = older.work;
    work.append(&mut newer.work);
    newer.work = work;
    let mut narration = older.narration;
    narration.append(&mut newer.narration);
    newer.narration = narration;
    let mut perceived = older.perceived;
    perceived.append(&mut newer.perceived);
    newer.perceived = perceived;
    let mut spans = older.activity.spans;
    for (index, span) in std::mem::take(&mut newer.activity.spans) {
        // A later span carries all previously seen strikes plus any new
        // strikes or end. Replace the stale version even while still open.
        spans.retain(|(existing, _)| *existing != index);
        spans.push((index, span));
    }
    newer.activity.spans = spans;
    newer.activity.tick = newer.activity.tick.or(older.activity.tick);
    newer
}

#[derive(Debug)]
struct WindowClosed;
impl fmt::Display for WindowClosed {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("Window closed")
    }
}
impl std::error::Error for WindowClosed {}

/// Where the worker hands presentation to the window. It owns the shared beat
/// timeline, so every applied message is recorded once, in stream order,
/// whichever request loop received it.
struct Outlet<'a> {
    tx: &'a SyncSender<Event>,
    composer: std::cell::RefCell<Composer>,
}

impl<'a> Outlet<'a> {
    fn new(tx: &'a SyncSender<Event>) -> Self {
        Self {
            tx,
            composer: std::cell::RefCell::new(Composer::new()),
        }
    }
}

fn publish(tx: &Outlet<'_>, event: Event) -> Result<(), Error> {
    tx.tx
        .send(event)
        .map_err(|_| Box::new(WindowClosed) as Error)
}

fn present(connection: &Connection, message: &ServerMessage, tx: &Outlet<'_>) -> Result<(), Error> {
    deliver_presentation(connection, message, tx, |event| publish(tx, event))
}

fn deliver_presentation(
    connection: &Connection,
    message: &ServerMessage,
    tx: &Outlet<'_>,
    mut deliver: impl FnMut(Event) -> Result<(), Error>,
) -> Result<(), Error> {
    if let Some(event) = presentation_event(connection, message, tx) {
        deliver(event)?;
    }
    if let ServerMessage::Update { update } = message {
        if let UpdateBody::Outcome {
            event: Some(entry), ..
        } = &update.body
        {
            if connection.state.has_control()
                && entry.actor == connection.state.actor()
                && stayed_after_move(&entry.content)
            {
                deliver(Event::Status("You try to move but stay in place.".into()))?;
            }
        }
        if let UpdateBody::Intention {
            failure: Some(reason),
            ..
        } = &update.body
        {
            deliver(Event::Status(reason.message()))?;
        }
    }
    Ok(())
}

/// A move can consume time without changing position, for example after a
/// failed plane movement check. Do not guess which rule caused it.
fn stayed_after_move(content: &HistoryContent) -> bool {
    matches!(content, HistoryContent::Action { action: Action::Move { .. }, event }
        if matches!(event.as_ref(), tor_protocol::Event::Waited))
}

/// Spans retained before the shared timeline starts a fresh generation.
const TIMELINE_SPANS: usize = 512;

/// The 3D client decides interruptions in the scene, from the player's
/// settings. Its timeline ends a beat only where the server alone does: a
/// decision, lost control, another's turn or a replacement state.
struct ServerBoundaries;
impl BeatPolicy for ServerBoundaries {}

/// The shared beat timeline, fed every message the connection has applied.
struct Composer {
    compositor: Compositor<ServerBoundaries>,
    generation: u64,
    reported: Vec<(SpanEnd, usize)>,
}

impl Composer {
    fn new() -> Self {
        Self {
            compositor: Compositor::new(ServerBoundaries),
            generation: 0,
            reported: Vec::new(),
        }
    }

    /// Record one applied message and report what it added or changed.
    fn record(
        &mut self,
        state: &tor_client_common::ClientState,
        message: &ServerMessage,
    ) -> Activity {
        let pushed = self.compositor.push(state, message);
        let spans = self.compositor.timeline().spans();
        let changed = spans
            .iter()
            .enumerate()
            // A strike can be appended while a span remains open.
            .filter(|(index, span)| {
                self.reported.get(*index) != Some(&(span.end, span.strikes.len()))
            })
            .map(|(index, span)| (index, span.clone()))
            .collect();
        self.reported = spans
            .iter()
            .map(|span| (span.end, span.strikes.len()))
            .collect();
        let activity = Activity {
            generation: self.generation,
            tick: match message {
                ServerMessage::Update { update } => Some(update.cursor.tick),
                _ => None,
            },
            spans: changed,
        };
        // A finished beat, or a long one, starts a fresh bounded timeline.
        if matches!(pushed, Pushed::Ended(_)) || spans.len() >= TIMELINE_SPANS {
            self.compositor.take();
            self.generation += 1;
            self.reported.clear();
        }
        activity
    }
}

/// Record an applied message on the beat timeline and build what it shows.
fn presentation_event(
    connection: &Connection,
    message: &ServerMessage,
    tx: &Outlet<'_>,
) -> Option<Event> {
    let activity = tx.composer.borrow_mut().record(&connection.state, message);
    let mut event = picture_event(connection, message);
    if let Some(Event::View(view)) = &mut event {
        view.activity = activity;
    }
    event
}

fn gameplay_narration(lines: &[tor_client_common::narration::Line]) -> Vec<String> {
    // The controls themselves show readiness. Reporting every change here
    // would push the action result out of the short field caption.
    lines
        .iter()
        .filter(|line| !matches!(line.topic, tor_client_common::narration::Topic::Pacing))
        .map(|line| line.text.clone())
        .collect()
}

fn picture_event(connection: &Connection, message: &ServerMessage) -> Option<Event> {
    match message {
        ServerMessage::Update { update } if matches!(update.body, UpdateBody::Outcome { .. }) => {
            let UpdateBody::Outcome { facts, .. } = &update.body else {
                unreachable!()
            };
            let mut picture = view(&connection.state, &connection.palette);
            picture.narration = gameplay_narration(connection.state.narration_lines());
            picture.perceived =
                tor_client_common::narration::perceptions(connection.state.narration_lines())
                    .into_iter()
                    .cloned()
                    .collect();
            picture.work = tor_client_3d_model::work_cues(facts, update.cursor.sequence);
            picture
                .events
                .extend(tor_client_3d_model::outcome_happenings(
                    facts,
                    &picture.visible,
                    &picture.actors,
                ));
            for event in &mut picture.events {
                if let Happening::Effect {
                    presentation,
                    object_model,
                    ..
                } = event
                {
                    *object_model = presentation.object.as_ref().and_then(|object| {
                        tor_client_3d_model::effect_object_model(&connection.palette, object)
                    });
                }
            }
            Some(Event::View(Box::new(picture)))
        }
        ServerMessage::Update { .. }
        | ServerMessage::Snapshot { .. }
        | ServerMessage::Palette { .. }
        | ServerMessage::MapPage { .. } => Some(Event::View(Box::new(view(
            &connection.state,
            &connection.palette,
        )))),
        // Dedicated chart rows are not terrain, actor models, picks or paths.
        // Ordinary chart UI remains a separate 3D task, not a map-page fallback.
        ServerMessage::SavedMappings { .. }
        | ServerMessage::ChartPage { .. }
        | ServerMessage::Discoveries { .. } => None,
        _ => server_status(message),
    }
}

// A warning about the background save writer and a blocked journal
// append both use StorageFailure. Only the latter stops the engine and
// asks this player for input while the same admission is still queued.
#[derive(Default)]
struct QueuedNotice(Option<EntryId>);

impl QueuedNotice {
    fn deferred(
        &mut self,
        state: &tor_client_common::ClientState,
        message: &ServerMessage,
    ) -> bool {
        if matches!(message, ServerMessage::Snapshot { .. }) {
            self.0 = None;
        }
        if self.0.is_some() {
            let pending = state
                .intentions()
                .iter()
                .any(|s| s.phase == IntentionPhase::Queued && self.0.as_ref() == Some(&s.entry_id));
            if !pending {
                self.0 = None;
            } else if matches!(message, ServerMessage::Waiting { on: Waiting::You }) {
                return true;
            }
        }
        if state.queued_execution_notice(message).is_none() {
            return false;
        }
        if matches!(
            message,
            ServerMessage::Error {
                code: ErrorCode::StorageFailure,
                ..
            }
        ) {
            self.0 = state
                .intentions()
                .iter()
                .find(|s| s.phase == IntentionPhase::Queued)
                .map(|s| s.entry_id.clone());
            return false;
        }
        true
    }
}

fn server_status(message: &ServerMessage) -> Option<Event> {
    match message {
        ServerMessage::Error {
            request_id: None,
            code: ErrorCode::StorageFailure,
            message,
            ..
        } => Some(Event::StorageWarning(message.clone())),
        ServerMessage::Error { message, .. } => Some(Event::Status(message.clone())),
        _ => None,
    }
}

/// A queued save, a pending quit and a refused turn can share an error code.
/// Only the compositor can correlate this reply with the current input.
fn command_feedback(
    event: Event,
    is_turn: bool,
    result: Option<&tor_client_common::compositor::Settled>,
) -> Event {
    use tor_client_common::compositor::Settled;
    match (event, is_turn, result) {
        (
            Event::Status(text),
            true,
            Some(Settled::Rejected {
                code: ErrorCode::SaveBehind,
                detail: Some(_),
            }),
        ) => Event::SaveRefused(text),
        (other, _, _) => other,
    }
}

async fn run(
    address: SocketAddr,
    token: String,
    actor: ActorId,
    observe: bool,
    travel_pictures: bool,
    rx: async_mpsc::Receiver<Input>,
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    let tx = &Outlet::new(tx);
    // Both graphical clients build this worker. Keep the handshake truthful.
    let client = env!("CARGO_PKG_NAME").trim_start_matches("tor-client-");
    let mut connection = Connection::connect(address, token, actor, client).await?;
    // Presentation timing belongs to the beat timeline, not to message spacing.
    connection.set_pace(Duration::ZERO);
    // Playback is timed from ordered outcomes, so pictures are coalesced: the
    // server adapts a full one per request, and asking after every mob's
    // action made that a large share of each action's cost.
    connection.set_observation_interval(OBSERVATION_INTERVAL);
    if travel_pictures {
        connection.follow_travel_pictures();
    }
    let result = session(&mut connection, observe, rx, tx).await;
    // A broken presentation pipe is normal during window shutdown. Connection
    // failures remain errors, and a failed save always takes precedence.
    connection.close_waiting_for_storage().await?;
    match result {
        Err(error) if !error.is::<WindowClosed>() => Err(error),
        _ => Ok(()),
    }
}

async fn session(
    connection: &mut Connection,
    observe: bool,
    mut rx: async_mpsc::Receiver<Input>,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    let mut initial = InitialPresentation::default();
    if !observe && connection.role() != AccessRole::Spectator {
        transact_with(
            connection,
            Request::AcquireControl,
            tx,
            |event| initial.record(event),
            |_, _, _| {},
        )
        .await?;
    }
    // Shared state has applied every handshake message. Present its settled
    // projection once, then explanations and readiness, before accepting input.
    for event in initial.finish(Box::new(view(&connection.state, &connection.palette))) {
        publish(tx, event)?;
    }
    let mut menu = None;
    let mut advancement = tor_client_3d_model::AdvancementView::default();
    let mut charts = super::charts::Presentation::default();
    loop {
        tokio::select! {
            biased;
            command = rx.recv() => match command {
                None => return Ok(()),
                Some(Input { command: Cmd::Capture(capture), .. }) => {
                    let result = tor_client_common::captures::upload(connection, capture,
                        |connection, message| present(connection, message, tx)).await;
                    publish(tx, Event::Status(match result {
                        Ok(()) => "Screenshot attached privately. Save a checkpoint to retain it on disk.".into(),
                        Err(error) => format!("Screenshot: {error}"),
                    }))?;
                    publish(tx, Event::Ready)?;
                }
                Some(Input { shown, command: Cmd::Projectile(step) }) => {
                    if connection.state.validate_reply_context(&shown).is_err() {
                        publish(tx, Event::Status("State changed; request was not sent. Review the new state.".into()))?;
                    } else if connection.is_synchronized() {
                        projectile::step(connection, &mut menu, step, tx).await?;
                    } else {
                        publish(tx, Event::Status("Resynchronizing; try again.".into()))?;
                    }
                    publish(tx, Event::Ready)?;
                }
                Some(Input { command: Cmd::Chart(input), .. }) => {
                    // Read-only presentation: browsing never takes game time.
                    if input == tor_client_common::charts::ChartInput::Cancel {
                        connection.cancel_charts();
                    } else {
                        match connection.charts.request(input, &connection.state) {
                            Ok(Some(request)) => {
                                if let Err(error) = connection.request(request).await {
                                    publish(tx, Event::Status(error.to_string()))?;
                                }
                            }
                            Ok(None) => {}
                            Err(reason) => publish(tx, Event::Status(reason))?,
                        }
                    }
                    present_charts(connection, &mut charts, tx, true)?;
                    publish(tx, Event::Ready)?;
                }
                Some(Input { command: Cmd::Advancement(text), .. }) => {
                    // Browsing is free and stays allowed while work is under way.
                    let request = tor_client_common::advancement::parse(&text)
                        .and_then(|input| connection.advancement_pages.request(input, &connection.state));
                    match request {
                        Ok(Some(request)) if connection.is_synchronized() => transact(connection, request, tx).await?,
                        Ok(Some(_)) => publish(tx, Event::Status("Resynchronizing; try again.".into()))?,
                        Ok(None) => {}
                        Err(reason) => publish(tx, Event::Status(reason))?,
                    }
                    present_advancement(connection, &mut advancement, tx, true)?;
                    publish(tx, Event::Ready)?;
                }
                Some(command) => {
                    let mut completion = Event::Ready;
                    match request_from(&connection.state, &command.shown, command.command) {
                        Ok(request) if connection.is_synchronized() => match settle_until(&request) {
                            Some(until) => completion = settle(connection, request, until, tx).await?,
                            None => transact(connection, request, tx).await?,
                        },
                        Ok(_) => publish(tx, Event::Status("Resynchronizing; try again.".into()))?,
                        Err(reason) => publish(tx, Event::Status(reason))?,
                    }
                    publish(tx, completion)?;
                }
            },
            message = connection.next() => {
                let message = message?;
                present(connection, &message, tx)?;
                projectile::revalidate(connection, &mut menu, tx)?;
                present_advancement(connection, &mut advancement, tx, false)?;
                present_charts(connection, &mut charts, tx, false)?;
            }
        }
    }
}

/// Publish the advancement display when it changed, or always on request.
fn present_advancement(
    connection: &Connection,
    shown: &mut tor_client_3d_model::AdvancementView,
    tx: &Outlet<'_>,
    always: bool,
) -> Result<(), Error> {
    let view = tor_client_3d_model::AdvancementView::new(
        &connection.advancement_pages,
        &connection.state,
        connection.is_synchronized(),
    );
    if always || view != *shown {
        shown.clone_from(&view);
        publish(tx, Event::Advancement(Box::new(view)))?;
    }
    Ok(())
}

/// Keep the transport common, but let the frontend choose its chart projection.
fn present_charts(
    connection: &Connection,
    shown: &mut super::charts::Presentation,
    tx: &Outlet<'_>,
    always: bool,
) -> Result<(), Error> {
    let reading = super::charts::project(connection);
    if always || reading != *shown {
        shown.clone_from(&reading);
        publish(tx, Event::Charts(reading))?;
    }
    Ok(())
}

/// Gameplay settles a whole turn, not an admission receipt. An action's Ack
/// arrives before it runs, so releasing input then lets the next command go
/// out while this turn's mob moves are still arriving. The shared boundary
/// waits until the action has run and the server has sent the player's next
/// permissions, which follow everything due before that turn.
fn settle_until(request: &Request) -> Option<Until> {
    match request {
        Request::Command {
            command: Command::Travel { .. },
            ..
        } => Some(Until::Journey),
        Request::Command { .. } => Some(Until::Acted),
        _ => None,
    }
}

/// Report a delay after a gap between messages, without resending the request.
const SETTLE_SILENCE: Duration = Duration::from_secs(3);

fn delay_notice(
    boundary: &SettleBoundary,
    state: &tor_client_common::ClientState,
) -> Option<Event> {
    use tor_client_common::compositor::{Settled, Silence};
    match boundary.silence(state) {
        // The shared boundary can report an active journey on silence after
        // admission. Only an actual ending or yield can finish this walk.
        Ok(Settled::Journey(TravelPhase::Active)) => Some(Event::JourneyDelayed),
        Err(Silence::Unanswered) if boundary.until() == Until::Journey => {
            Some(Event::JourneyDelayed)
        }
        Err(reason) => Some(Event::Delayed(reason)),
        Ok(_) => None,
    }
}

async fn settle(
    connection: &mut Connection,
    request: Request,
    until: Until,
    tx: &Outlet<'_>,
) -> Result<Event, Error> {
    let mut journey = (until == Until::Journey)
        .then(|| journey::Journey::new(&connection.state.state().observation));
    let is_turn = matches!(
        &request,
        Request::Command {
            command: Command::Act { .. } | Command::Travel { .. },
            ..
        }
    );
    let id = connection.request(request).await?;
    let mut boundary = SettleBoundary::new(id, until, false);
    let mut notice = QueuedNotice::default();
    loop {
        let message = match timeout(SETTLE_SILENCE, connection.next()).await {
            Ok(message) => message?,
            Err(_) => {
                if let Some(notice) = delay_notice(&boundary, &connection.state) {
                    // Keep waiting for this request. A closed presentation
                    // channel also wakes the worker at this bounded heartbeat.
                    publish(tx, notice)?;
                    continue;
                }
                return Ok(Event::Ready);
            }
        };
        if !connection.is_synchronized() {
            present(connection, &message, tx)?;
            journey = None;
            continue;
        }
        if let Some(trip) = &mut journey {
            trip.observe(&message);
        }
        let deferred = notice.deferred(&connection.state, &message);
        let result = boundary.observe(&connection.state, false, deferred, &message);
        deliver_presentation(connection, &message, tx, |event| {
            publish(tx, command_feedback(event, is_turn, result.as_ref()))
        })?;
        if let Some(result) = result {
            if result == tor_client_common::compositor::Settled::Pending {
                publish(
                    tx,
                    Event::Status(tor_client_common::compositor::ACTION_PENDING.into()),
                )?;
            }
            current_picture(
                connection,
                tx,
                journey.as_mut(),
                &result,
                boundary.receipt(),
            )
            .await?;
            let state = &connection.state;
            if connection.is_synchronized()
                && connection.observation_current()
                && state.observation_current()
                && state.has_control()
                && state.character_ready()
                && state.can_admit_intention()
            {
                if let Some(trip) = journey {
                    return Ok(trip.completion(result, boundary.receipt()));
                }
            }
            return Ok(Event::Ready);
        }
    }
}

/// The longest a visual change waits for its picture while play continues.
/// It stays inside the playback lookahead, so a deferred picture is in place
/// before the moment it shows.
const OBSERVATION_INTERVAL: Duration = Duration::from_millis(100);

// Only a visual change needs a fresh picture. Nonvisual outcomes can advance
// the cursor indefinitely without creating an observation request.
fn picture_delay(state: &tor_client_common::ClientState, arrival: bool) -> Option<Event> {
    if arrival {
        Some(Event::JourneyDelayed)
    } else if !state.observation_current() {
        Some(Event::PictureDelayed)
    } else {
        None
    }
}

/// Before control returns to the player, fetch the picture that coalescing
/// may have deferred, so input is never offered against a stale scene.
async fn current_picture(
    connection: &mut Connection,
    tx: &Outlet<'_>,
    mut journey: Option<&mut journey::Journey>,
    result: &tor_client_common::compositor::Settled,
    receipt: Option<&EntryId>,
) -> Result<(), Error> {
    connection.hurry_observation();
    while connection.is_synchronized() && !connection.observation_current() {
        let message = loop {
            match timeout(SETTLE_SILENCE, connection.next()).await {
                Ok(message) => break message?,
                Err(_) => {
                    // The cursor and input permissions can precede the picture
                    // of a single step, too. Connection keeps charging the same
                    // bounded Observe across these waits. Never resend a command.
                    let arrival = journey
                        .as_deref()
                        .and_then(|trip| trip.arrival_receipt(result, receipt))
                        .is_some();
                    let Some(notice) = picture_delay(&connection.state, arrival) else {
                        return Ok(());
                    };
                    publish(tx, notice)?;
                }
            }
        };
        if let Some(trip) = journey.as_mut() {
            trip.observe(&message);
        }
        present(connection, &message, tx)?;
    }
    Ok(())
}

async fn transact(
    connection: &mut Connection,
    request: Request,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    transact_with(
        connection,
        request,
        tx,
        |event| publish(tx, event),
        |_, _, _| {},
    )
    .await
}

fn pickup_confirmation(
    shown: &ReplyContext,
    current: bool,
    completion: RequestCompletion<'_>,
) -> Option<bool> {
    use tor_client_common::ConfirmedReply;
    match completion {
        RequestCompletion::Reply(ConfirmedReply::Receipt(RequestReceipt::Immediate {
            actor,
            branch,
            entry_id: None,
        })) if current && *actor == shown.actor && *branch == shown.branch => Some(true),
        RequestCompletion::Reply(ConfirmedReply::Rejected { .. }) => Some(false),
        _ => None,
    }
}

/// Send one request and present every message until it completes. `inspect`
/// sees each message with the request's id, after shared state applied it.
async fn transact_with(
    connection: &mut Connection,
    request: Request,
    tx: &Outlet<'_>,
    mut deliver: impl FnMut(Event) -> Result<(), Error>,
    mut inspect: impl FnMut(&Connection, &str, &ServerMessage),
) -> Result<(), Error> {
    let pickup = match &request {
        Request::SetAutoPickup { revision, .. } => {
            Some((*revision, connection.state.reply_context()))
        }
        _ => None,
    };
    let id = connection.request(request).await?;
    let mut pending = PendingRequest::new(id.clone());
    timeout(Duration::from_secs(10), async {
        loop {
            let message = connection.next().await?;
            let completion = pending.observe(connection, &message);
            inspect(connection, &id, &message);
            deliver_presentation(connection, &message, tx, &mut deliver)?;
            let Some(completion) = completion else {
                continue;
            };
            if let Some((revision, shown)) = &pickup {
                let current = connection.state.has_control()
                    && connection.state.validate_reply_context(shown).is_ok();
                deliver(Event::AutoPickup {
                    revision: *revision,
                    applied: pickup_confirmation(shown, current, completion),
                })?;
            } else if matches!(completion, RequestCompletion::Unknown) {
                deliver(Event::Status(
                    "Resynchronized; the last request may have completed.".into(),
                ))?;
            }
            return Ok::<(), Error>(());
        }
    })
    .await
    .map_err(|_| "Response timed out")??;
    Ok(())
}

/// A ready connection whose commands a test receives directly.
#[cfg(test)]
pub(crate) fn test_session() -> (crate::Net, async_mpsc::Receiver<Input>, SyncSender<Event>) {
    let (mut network, commands, events) = Network::channels();
    events.send(Event::Ready).unwrap();
    network.next_event().unwrap();
    (
        crate::Net(std::sync::Arc::new(std::sync::Mutex::new(network))),
        commands,
        events,
    )
}

#[cfg(test)]
pub(crate) fn test_channel() -> (crate::Net, async_mpsc::Receiver<Input>) {
    let (net, commands, events) = test_session();
    // The window's side of the event channel stays open for the test.
    std::mem::forget(events);
    (net, commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unanswered_turn_does_not_let_another_intention_through() {
        use crate::test_support::input;
        use tor_client_common::compositor::Silence;
        let (mut network, mut commands, tx) = Network::channels();
        tx.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        network.try_command(input(Cmd::Wait)).unwrap();
        commands.try_recv().unwrap();
        for problem in [Silence::Unanswered, Silence::FailedWithoutPermissions] {
            tx.send(Event::Delayed(problem)).unwrap();
            assert!(matches!(network.next_event(),Ok(Event::Delayed(kind)) if kind==problem));
            assert!(network.try_command(input(Cmd::Wait)).is_err());
            assert!(commands.try_recv().is_err());
        }
        tx.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        network.try_command(input(Cmd::Wait)).unwrap();
        commands.try_recv().unwrap();
    }

    #[test]
    fn only_a_current_immediate_settings_receipt_confirms_filters() {
        use tor_client_common::ConfirmedReply;
        let shown = crate::test_support::view(1).shown;
        let receipt = |entry_id| {
            ConfirmedReply::Receipt(RequestReceipt::Immediate {
                actor: shown.actor,
                branch: shown.branch.clone(),
                entry_id,
            })
        };
        let ack = receipt(None);
        let paid = receipt(Some(EntryId("move".into())));
        let mut other = shown.clone();
        other.actor.0 += 1;
        assert_eq!(
            pickup_confirmation(&other, true, RequestCompletion::Reply(&ack)),
            None
        );
        other = shown.clone();
        other.branch.0 = "other".into();
        assert_eq!(
            pickup_confirmation(&other, true, RequestCompletion::Reply(&ack)),
            None
        );
        assert_eq!(
            pickup_confirmation(&shown, true, RequestCompletion::Reply(&ack)),
            Some(true)
        );
        assert_eq!(
            pickup_confirmation(&shown, false, RequestCompletion::Reply(&ack)),
            None
        );
        assert_eq!(
            pickup_confirmation(&shown, true, RequestCompletion::Reply(&paid)),
            None
        );
        assert_eq!(
            pickup_confirmation(&shown, true, RequestCompletion::Unknown),
            None
        );
        assert_eq!(
            pickup_confirmation(
                &shown,
                true,
                RequestCompletion::Reply(&ConfirmedReply::Rejected {
                    code: ErrorCode::StaleContext,
                    message: String::new(),
                })
            ),
            Some(false)
        );
    }

    #[test]
    fn only_a_move_that_resolved_as_waiting_reports_no_progress() {
        let content = |action, event| HistoryContent::Action {
            action,
            event: Box::new(event),
        };
        assert!(stayed_after_move(&content(
            Action::Move {
                direction: Direction::East
            },
            tor_protocol::Event::Waited,
        )));
        assert!(!stayed_after_move(&content(
            Action::Wait,
            tor_protocol::Event::Waited
        )));
        assert!(!stayed_after_move(&content(
            Action::Move {
                direction: Direction::East
            },
            tor_protocol::Event::Moved {
                direction: Direction::East
            },
        )));
    }

    fn stepping(revision: u64, index: usize, own: bool) -> Box<View> {
        use tor_client_common::compositor::{ActorSpan, SpanEnd, SpanKind};
        let mut view = crate::test_support::view(revision);
        view.narration = vec![format!("line {revision}")];
        view.perceived = vec![tor_protocol::Perceived::Recognized {
            name: format!("line {revision}"),
        }];
        view.events = vec![Happening::Died(ActorTarget::from_digest(
            [revision as u8; 32],
        ))];
        view.activity.tick = Some(revision * 100);
        view.activity.spans = vec![(
            index,
            ActorSpan {
                actor: ActorTarget::from_digest([index as u8; 32]),
                kind: if own {
                    SpanKind::OwnStep {
                        direction: Direction::East,
                    }
                } else {
                    SpanKind::Step {
                        from: None,
                        to: None,
                    }
                },
                start: 0,
                end: SpanEnd::Open,
                strikes: vec![],
                frame: revision,
            },
        )];
        Box::new(view)
    }

    #[test]
    fn waiting_views_fold_so_simultaneous_mobs_walk_together() {
        let (mut network, _, events) = Network::channels();
        for revision in 1..=3 {
            events
                .send(Event::View(stepping(revision, revision as usize, false)))
                .unwrap();
        }
        events.send(Event::Ready).unwrap();
        // An own step moves the observer frame: it never folds into earlier views.
        events.send(Event::View(stepping(4, 9, true))).unwrap();
        let first = network.frame_events();
        assert_eq!(first.len(), 1);
        let Event::View(view) = &first[0] else {
            panic!("one folded view")
        };
        assert_eq!(view.revision, 3, "the newest picture wins");
        assert_eq!(view.narration, ["line 1", "line 2", "line 3"]);
        assert_eq!(
            view.perceived,
            ["line 1", "line 2", "line 3"]
                .map(|line| tor_protocol::Perceived::Recognized { name: line.into() })
        );
        assert_eq!(view.events.len(), 3, "every happening is kept, in order");
        assert_eq!(
            view.activity
                .spans
                .iter()
                .map(|(index, _)| *index)
                .collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(view.activity.tick, Some(300));
        let second = network.frame_events();
        assert!(matches!(second.as_slice(), [Event::Ready]));
        // The own step's view gathers the rest of its turn before handover.
        std::thread::sleep(STEP_GATHER + Duration::from_millis(10));
        assert!(matches!(
            network.frame_events().as_slice(),
            [Event::View(_)]
        ));
        std::mem::forget(events);
    }

    #[test]
    fn a_later_report_of_one_span_replaces_the_earlier() {
        let older = stepping(1, 5, false);
        let mut newer = stepping(2, 5, false);
        newer.activity.spans[0].1.end = tor_client_common::compositor::SpanEnd::Inferred(90);
        let merged = merge(older, newer);
        assert_eq!(merged.activity.spans.len(), 1);
        assert_eq!(
            merged.activity.spans[0].1.end,
            tor_client_common::compositor::SpanEnd::Inferred(90)
        );
    }

    #[test]
    fn screenshot_reservation_retains_new_views_until_readback_or_cancel() {
        let (mut network, _commands, events) = Network::channels();
        events.send(Event::Ready).unwrap();
        network.frame_events();
        network.reserve_capture().unwrap();
        let later = crate::test_support::view(8);
        let shown = later.shown.clone();
        events.send(Event::View(Box::new(later))).unwrap();
        events
            .send(Event::Status("after newer view".into()))
            .unwrap();
        assert!(network.frame_events().is_empty());
        assert!(
            network.frame_events().is_empty(),
            "readback must not drain or discard incoming views"
        );
        network.release_capture();
        let batch = network.frame_events();
        assert!(matches!(batch.as_slice(), [Event::View(view)] if view.shown == shown));
        assert!(
            matches!(network.frame_events().as_slice(), [Event::Status(text)] if text == "after newer view")
        );
    }

    #[test]
    fn ui_input_keeps_its_presented_context_after_the_view_advances() {
        let (mut network, mut commands, events) = Network::channels();
        events.send(Event::Ready).unwrap();
        network.frame_events();
        let net = crate::Net(std::sync::Arc::new(std::sync::Mutex::new(network)));
        let mut game = crate::Game {
            view: Some(crate::test_support::view(7)),
            ..Default::default()
        };
        let shown = game.view.as_ref().unwrap().shown.clone();
        assert!(game.send(&net, Cmd::Control));
        game.view = Some(crate::test_support::view(8));
        let input = commands.try_recv().unwrap();
        assert_eq!(input.shown, shown);
        assert_ne!(input.shown, game.view.as_ref().unwrap().shown);
    }

    #[test]
    fn movement_within_lead_chains_without_fast_forwarding_the_walk() {
        use tor_client_common::compositor::{ActorSpan, SpanEnd, SpanKind};
        let (net, mut commands) = test_channel();
        let mut game = crate::Game {
            view: Some(crate::test_support::view(7)),
            ..Default::default()
        };
        game.playback.advance(1.0, true);
        let activity = Activity {
            generation: 1,
            tick: Some(100),
            spans: vec![(
                0,
                ActorSpan {
                    actor: ActorTarget::from_digest([1; 32]),
                    kind: SpanKind::OwnStep {
                        direction: Direction::East,
                    },
                    start: 0,
                    end: SpanEnd::Exact(100),
                    frame: 1,
                    strikes: Vec::new(),
                },
            )],
        };
        game.playback.time_view(&activity, Vec::new(), 0.0);
        assert!(!game.playback.drained(), "walk leg is still playing");
        assert!(game.playback.within_lead(), "within bounded lead");

        // Held-key repeat chains smoothly without skipping the active walk.
        assert!(game.send_move(&net, Cmd::Move(Direction::East), false));
        assert_eq!(game.playback.skips, 0);
        assert!(matches!(
            commands.try_recv().unwrap().command,
            Cmd::Move(Direction::East)
        ));

        // Simulate server ready for a second chained click-to-walk within lead.
        let (net2, mut commands2) = test_channel();
        game.busy = false;
        assert!(game.send_move(&net2, Cmd::Travel("cell-key".into()), true));
        assert_eq!(game.playback.skips, 0);
        assert!(matches!(
            commands2.try_recv().unwrap().command,
            Cmd::Travel(_)
        ));
    }

    #[test]
    fn movement_beyond_lead_never_skips_on_held_repeat_but_catches_up_on_explicit_input() {
        use tor_client_common::compositor::{ActorSpan, SpanEnd, SpanKind};
        let (net, mut commands) = test_channel();
        let mut game = crate::Game {
            view: Some(crate::test_support::view(7)),
            ..Default::default()
        };
        game.playback.advance(1.0, true);
        // Queue 600 ticks (~1.95s > PLAN_LEAD_SECONDS) of walking.
        let activity = Activity {
            generation: 1,
            tick: Some(600),
            spans: vec![(
                0,
                ActorSpan {
                    actor: ActorTarget::from_digest([1; 32]),
                    kind: SpanKind::OwnStep {
                        direction: Direction::East,
                    },
                    start: 0,
                    end: SpanEnd::Exact(600),
                    frame: 1,
                    strikes: Vec::new(),
                },
            )],
        };
        game.playback.time_view(&activity, Vec::new(), 0.0);
        assert!(!game.playback.within_lead());

        // Held-key repeat waits instead of skipping.
        assert!(!game.send_move(&net, Cmd::Move(Direction::East), false));
        assert_eq!(game.playback.skips, 0);
        assert!(commands.try_recv().is_err());

        // Explicit click/tap beyond the lead fast-forwards to catch up.
        assert!(!game.send_move(&net, Cmd::Travel("cell-key".into()), true));
        assert_eq!(game.playback.skips, 1);
        assert!(
            game.queued.is_some(),
            "the tap waits for the caught-up scene"
        );
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn a_closed_inventory_cannot_dispatch_its_old_pressed_button() {
        use crate::chrome::ControlState;
        use bevy::prelude::{App, BackgroundColor, Update};
        for open in [true, false] {
            let (mut network, mut commands, events) = Network::channels();
            events.send(Event::Ready).unwrap();
            network.next_event().unwrap();
            let net = crate::Net(std::sync::Arc::new(std::sync::Mutex::new(network)));
            let target = ItemTarget::from_digest([9; 32]);
            let mut view = crate::test_support::view(0);
            view.has_control = true;
            view.can_act = true;
            view.inventory.push(tor_client_3d_model::Carried {
                surface: tor_client_3d_model::ItemSurface::Neutral,
                model: tor_client_3d_model::ItemModel::Placeholder,
                id: target,
                name: "item".into(),
                class: ItemClass::Misc,
                quantity: 1,
                description: String::new(),
                equipped: None,
                can_equip: false,
                drinkable: false,
                portable_light: None,
                edible: false,
                readable: false,
                device: None,
                launch_range: None,
                throw_range: None,
            });
            let game = crate::Game {
                view: Some(view),
                ..Default::default()
            };
            let mut panel = crate::interact::Panel::default();
            panel.open = open;
            let mut app = App::new();
            app.insert_resource(net)
                .insert_resource(game)
                .insert_resource(panel)
                .add_systems(Update, crate::interact::panel_buttons);
            app.world_mut().spawn((
                ControlState::Pressed,
                crate::interact::PanelButton::Drop(target),
                BackgroundColor::default(),
            ));
            app.update();
            assert_eq!(
                commands.try_recv().is_ok(),
                open,
                "hidden inventory dispatched an action"
            );
        }
    }

    #[test]
    fn each_aim_completes_only_with_what_it_is_aimed_at() {
        use crate::Aim;
        use tor_client_3d_model::AbilityTarget;
        let wand = ItemTarget::from_digest([7; 32]);
        let foe = ActorTarget::from_digest([8; 32]);
        let ability = |target| Aim::Ability {
            id: "spell".into(),
            target,
        };
        assert!(matches!(
            Aim::Device(wand).along(Direction::East),
            Some(Cmd::Zap(item, Direction::East)) if item == wand
        ));
        assert!(Aim::Device(wand).at(foe).is_none());
        for kind in [
            AbilityTargetKind::DirectionalRay,
            AbilityTargetKind::SelfStep,
        ] {
            assert!(matches!(
                ability(kind).along(Direction::West),
                Some(Cmd::Ability(id, AbilityTarget::Direction(Direction::West))) if id == "spell"
            ));
            assert!(
                ability(kind).at(foe).is_none(),
                "{kind:?} is not aimed at creatures"
            );
        }
        for kind in [AbilityTargetKind::Actor, AbilityTargetKind::SelfOrAlly] {
            assert!(matches!(
                ability(kind).at(foe),
                Some(Cmd::Ability(id, AbilityTarget::Actor(target))) if id == "spell" && target == foe
            ));
            assert!(
                ability(kind).along(Direction::North).is_none(),
                "{kind:?} does not step: movement keeps moving"
            );
        }
    }

    #[test]
    fn an_aimed_device_takes_the_next_direction_instead_of_a_step() {
        use bevy::prelude::KeyCode;
        for forward in [KeyCode::ArrowUp, KeyCode::Numpad8, KeyCode::KeyK] {
            assert_forward_tap_aims(forward);
        }
    }

    fn assert_forward_tap_aims(forward: bevy::prelude::KeyCode) {
        use bevy::prelude::{App, ButtonInput, KeyCode, Time, Update};
        let (mut network, mut commands, events) = Network::channels();
        events.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        let net = crate::Net(std::sync::Arc::new(std::sync::Mutex::new(network)));
        let wand = ItemTarget::from_digest([7; 32]);
        let mut view = crate::test_support::view(0);
        view.has_control = true;
        view.can_act = true;
        let game = crate::Game {
            view: Some(view),
            aiming: Some(crate::Aim::Device(wand)),
            ..Default::default()
        };
        let mut app = App::new();
        app.insert_resource(net)
            .insert_resource(game)
            .insert_resource(crate::CameraRig::default())
            .init_resource::<crate::interact::Panel>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time>()
            .add_message::<bevy::input::mouse::MouseWheel>()
            .add_systems(Update, crate::camera::input);
        // A tap pressed and released within one slow frame still counts.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(forward);
            keys.release(forward);
        }
        app.update();
        let sent = commands.try_recv().expect("the aim is sent");
        assert!(
            matches!(sent.command, Cmd::Zap(item, Direction::North) if item == wand),
            "forward on an unturned camera aims north"
        );
        assert!(
            app.world().resource::<crate::Game>().aiming.is_none(),
            "one aim per selection"
        );
    }

    #[test]
    fn render_backpressure_is_bounded_and_status_order_is_preserved() {
        let (mut network, _, events) = Network::channels();
        for index in 0..EVENT_CAPACITY {
            assert!(events.try_send(Event::Status(index.to_string())).is_ok());
        }
        assert!(matches!(
            events.try_send(Event::Ready),
            Err(mpsc::TrySendError::Full(_))
        ));
        let mut observed = Vec::new();
        for _ in 0..EVENT_CAPACITY * 4 {
            let batch = network.frame_events();
            assert!(batch.len() <= EVENTS_PER_FRAME);
            for event in batch {
                if let Event::Status(status) = event {
                    observed.push(status);
                } else {
                    panic!("reordered status");
                }
            }
            if observed.len() == EVENT_CAPACITY {
                break;
            }
        }
        assert_eq!(
            observed,
            (0..EVENT_CAPACITY)
                .map(|index| index.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn shutdown_releases_a_worker_blocked_by_a_full_render_queue() {
        let (mut network, _, events) = Network::channels();
        let (filled, observed) = mpsc::channel();
        network.worker = Some(std::thread::spawn(move || {
            for _ in 0..EVENT_CAPACITY {
                events.send(Event::Ready).unwrap();
            }
            filled.send(()).unwrap();
            assert!(
                events.send(Event::Ready).is_err(),
                "closing the window must release blocked publishing"
            );
            Ok(())
        }));
        observed.recv_timeout(Duration::from_secs(5)).unwrap();
        network.shutdown().unwrap();
    }

    #[test]
    fn save_failure_survives_repeated_shutdown_calls() {
        let (mut network, _, _) = Network::channels();
        network.worker = Some(std::thread::spawn(|| Err("save failed".into())));
        assert_eq!(network.shutdown(), Err("save failed".into()));
        assert_eq!(network.shutdown(), Err("save failed".into()));
    }

    #[test]
    fn a_view_is_applied_before_the_next_view_or_its_ready_marker() {
        let sample = crate::test_support::view;
        let (mut network, _, events) = Network::channels();
        events.send(Event::View(Box::new(sample(1)))).unwrap();
        events.send(Event::View(Box::new(sample(2)))).unwrap();
        events.send(Event::Ready).unwrap();
        // Waiting views fold into the newest picture in one frame; the ready
        // marker read behind them is not applied until it is handed over.
        let batch = network.frame_events();
        assert!(matches!(batch.as_slice(), [Event::View(view)] if view.revision == 2));
        assert!(!network.ready);
        assert!(matches!(network.frame_events().as_slice(), [Event::Ready]));
        assert!(network.ready);
    }

    #[test]
    fn an_own_step_waits_for_the_updates_of_its_turn_that_show_the_shift() {
        // Recorded travel: the step's outcome arrives before the same turn's
        // updates that move the visible cells. Handed over alone, it placed
        // every body against the old frame and the next view snapped them.
        let (mut network, _, events) = Network::channels();
        events.send(Event::View(stepping(1, 1, true))).unwrap();
        assert!(
            network.frame_events().is_empty(),
            "the step waits for its turn"
        );
        events
            .send(Event::View(Box::new(crate::test_support::view(2))))
            .unwrap();
        events
            .send(Event::View(Box::new(crate::test_support::view(3))))
            .unwrap();
        assert!(network.frame_events().is_empty(), "still gathering");
        events.send(Event::View(stepping(4, 4, true))).unwrap();
        let batch = network.frame_events();
        assert!(
            matches!(batch.as_slice(), [Event::View(view)] if view.revision == 3 && carries_own_step(view)),
            "one picture with the step and the shifted frame"
        );
        assert!(
            network.frame_events().is_empty(),
            "the next step gathers in turn"
        );
        events.send(Event::Ready).unwrap();
        assert!(
            matches!(network.frame_events().as_slice(), [Event::View(view)] if view.revision == 4)
        );
        assert!(!network.ready, "readiness follows the view it trails");
        assert!(matches!(network.frame_events().as_slice(), [Event::Ready]));
        assert!(network.ready);
    }

    #[test]
    fn travel_gathers_a_slow_first_turn_but_releases_on_the_following_step() {
        let (mut network, _commands, events) = Network::channels();
        events.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        network
            .try_command(crate::test_support::input(Cmd::Travel("cell:1".into())))
            .unwrap();
        events.send(Event::View(stepping(1, 1, true))).unwrap();
        assert!(network.frame_events().is_empty());
        network.stepping.as_mut().unwrap().1 -= STEP_GATHER;
        events.send(Event::View(stepping(2, 2, false))).unwrap();
        assert!(network.frame_events().is_empty());
        events.send(Event::View(stepping(3, 3, true))).unwrap();
        assert!(
            matches!(network.frame_events().as_slice(), [Event::View(view)] if view.revision == 2 && view.activity.spans.len() == 2)
        );
        // A second turn can also arrive in pieces. Count its wait from
        // read-ahead and enforce the same bound even if the stream stalls.
        network.stepping.as_mut().unwrap().1 -= STEP_GATHER;
        assert!(network.frame_events().is_empty());
        events.send(Event::View(stepping(4, 4, false))).unwrap();
        network.stepping.as_mut().unwrap().1 -= TRAVEL_GATHER;
        assert!(
            matches!(network.frame_events().as_slice(), [Event::View(view)] if view.revision == 4 && view.activity.spans.len() == 2)
        );
        events.send(Event::Ready).unwrap();
        assert!(matches!(network.frame_events().as_slice(), [Event::Ready]));
        assert!(!network.travelling);
    }

    #[test]
    fn an_own_step_is_not_held_past_its_bound_on_a_stalled_stream() {
        let (mut network, _, events) = Network::channels();
        events.send(Event::View(stepping(1, 1, true))).unwrap();
        assert!(network.frame_events().is_empty());
        std::thread::sleep(STEP_GATHER + Duration::from_millis(10));
        assert!(
            matches!(network.frame_events().as_slice(), [Event::View(view)] if view.revision == 1)
        );
    }

    #[test]
    fn commands_wait_for_initial_readiness_and_do_not_queue_behind_an_action() {
        let (mut network, mut commands, events) = Network::channels();
        assert!(
            network
                .try_command(crate::test_support::input(Cmd::Wait))
                .is_err(),
            "startup is not ready for input"
        );
        events.send(Event::Ready).unwrap();
        assert!(matches!(network.next_event(), Ok(Event::Ready)));
        assert!(network
            .try_command(crate::test_support::input(Cmd::Wait))
            .is_ok());
        assert!(commands.try_recv().is_ok());
        assert!(
            network
                .try_command(crate::test_support::input(Cmd::Wait))
                .is_err(),
            "a running action must not accumulate stale input"
        );
        events.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        assert!(network
            .try_command(crate::test_support::input(Cmd::Wait))
            .is_ok());
    }

    #[test]
    fn repeated_input_cannot_queue_while_the_worker_is_running_an_action() {
        let (mut network, mut commands, events) = Network::channels();
        events.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        assert!(network
            .try_command(crate::test_support::input(Cmd::Wait))
            .is_ok());
        commands.try_recv().unwrap();
        for _ in 0..100 {
            assert!(
                network
                    .try_command(crate::test_support::input(Cmd::Wait))
                    .is_err(),
                "held input queued another action"
            );
        }
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn a_panicked_worker_cannot_look_like_successful_save_and_quit() {
        let (mut network, _, _) = Network::channels();
        network.worker = Some(std::thread::spawn(|| panic!("injected worker failure")));
        assert!(
            network.shutdown().is_err(),
            "the process must report its worker failure"
        );
    }
}
