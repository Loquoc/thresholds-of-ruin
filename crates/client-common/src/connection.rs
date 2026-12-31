//! Socket ownership, ordered state application and bounded background query work.
//! The connection applies messages before returning them for presentation. Recovery
//! retains the last valid picture for display but disables new gameplay requests.
use crate::{observation_assets, ClientState, Palette};
use futures_util::{SinkExt, StreamExt};
use std::{
    error::Error,
    future::{poll_fn, Future},
    net::SocketAddr,
    task::Poll,
    time::{Duration, Instant},
};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{protocol::WebSocketConfig, Message},
    MaybeTlsStream, WebSocketStream,
};
use tor_protocol::*;

mod queries;
use queries::*;

// This payload is opt-in stderr diagnostics, not the request wire format.
fn timing_record(
    event: &str,
    request_id: &str,
    actor: ActorId,
    revision: u64,
    duration_ms: Option<f64>,
    previous_timing_write_ms: f64,
    request: Option<&Request>,
) -> serde_json::Value {
    let mut record = serde_json::json!({"timing_version":1,"event":event,
        "request_id":request_id,"actor":actor.0,
        "revision":revision,"duration_ms":duration_ms,
        "previous_timing_write_ms":previous_timing_write_ms,
        "unix_ns":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()});
    if let Some(request) = request.filter(|_| event == "client_request") {
        // This names the typed request variant, not whether another command
        // can have gameplay effects. Never infer it from a revision or UUID.
        record["request_kind"] = serde_json::json!(if matches!(
            request,
            Request::Command {
                command: Command::Act { .. },
                ..
            }
        ) {
            "act"
        } else {
            "non_action"
        });
    }
    record
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
/// Transport, protocol or local request-validation failure.
/// An error after sending does not by itself prove the server rejected the request.
pub type ConnectionError = Box<dyn Error + Send + Sync>;

// Keep the socket policy in the production connection path so it can be
// checked directly without timing-sensitive request/response assertions.
async fn connect_socket(address: SocketAddr) -> Result<Socket, ConnectionError> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_RESPONSE_BYTES))
        .max_frame_size(Some(MAX_RESPONSE_BYTES));
    // Interactive messages should not wait for Nagle's small-write batching.
    let (socket, _) = timeout(
        DEADLINE,
        connect_async_with_config(format!("ws://{address}"), Some(config), true),
    )
    .await??;
    Ok(socket)
}

/// A confirmed permanent Rogue quit with its original command identity.
/// A retry must present this same value; a read-only receipt lookup is not
/// proof that the server has finished writing the quit.
#[derive(Debug)]
pub struct RogueQuitAttempt {
    request_id: String,
    actor: ActorId,
    branch: BranchId,
    context: InputContext,
}

impl RogueQuitAttempt {
    fn new(actor: ActorId, branch: BranchId, context: InputContext) -> Self {
        Self {
            request_id: uuid::Uuid::new_v4().to_string(),
            actor,
            branch,
            context,
        }
    }

    /// Correlate the server's durable completion response, not its terminal view.
    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    fn matches_owner(&self, role: AccessRole, actor: ActorId, branch: &BranchId) -> bool {
        role == AccessRole::Player && self.actor == actor && &self.branch == branch
    }

    fn request(&self) -> Request {
        Request::Command {
            context: self.context.clone(),
            branch: self.branch.clone(),
            command: Command::ConfirmRogueQuit {},
        }
    }
}

/// Loopback transport for one attached actor. Disconnects are surfaced; uncertain
/// commands are never retried with a new identity. Reconnect with a fresh snapshot.
pub struct Connection {
    socket: Socket,
    responses: ResponseAssembler,
    pub state: ClientState,
    /// The asset palette as last heard; [`Connection::next`] keeps it current.
    pub palette: Palette,
    pub inspection_pages: crate::inspection_pages::InspectionPages,
    pub advancement_pages: crate::advancement::AdvancementPages,
    pub charts: crate::charts::ChartPages,
    external_advancement_presentation: bool,
    role: AccessRole,
    capabilities: ServerCapabilities,
    timing: bool,
    previous_timing_write_ms: f64,
    pace: Duration,
    /// The shortest wait between automatic picture requests; see
    /// [`Connection::set_observation_interval`].
    observation_interval: Duration,
    host_travel_pictures: bool,
    /// When the last automatic picture request was made.
    observation_requested: Option<Instant>,
    /// A requested snapshot not yet answered. Its reply replaces the picture,
    /// so no picture is asked for meanwhile.
    snapshot_requested: Option<String>,
    /// A received update waiting for its turn on screen.
    held: Option<ServerMessage>,
    last_shown: Option<Instant>,
    skipping: bool,
    recovery: Option<PendingQuery>,
    last_recovery_snapshot: Option<String>,
    /// Applied exactly once, retained until its automatic query is flushed.
    pending_presentation: Option<ServerMessage>,
    palette_request: Option<PendingQuery>,
    observation_demand: ObservationDemand,
    /// Waiting on the server, charged to outstanding query budgets.
    waits: WaitMeter,
    map_request: Option<(PendingQuery, MapQuery)>,
    chart_request: Option<(PendingQuery, tor_protocol::chart_pages::ChartQuery)>,
}

/// Whether a message shows the player a new moment of play. Only these are
/// spaced out; everything else is applied as soon as it arrives.
fn shown(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Update { update } if matches!(
            update.body,
            UpdateBody::Observation { .. } | UpdateBody::ObservationDelta { .. }
        )
    )
}

/// How [`Connection::next`] treats a message after query-reply routing.
enum QueryReply {
    /// The message answers the current query; present it now.
    Deliver,
    /// The message answers no current query; drop it.
    Skip,
    /// The answer is accepted but waits for a palette request first.
    Hold,
    /// The message is not a chart or map query reply.
    Other,
}

impl Connection {
    pub async fn connect(
        address: SocketAddr,
        token: String,
        actor: ActorId,
        frontend: &str,
    ) -> Result<Self, ConnectionError> {
        if !address.ip().is_loopback() {
            return Err("Only loopback connections are supported".into());
        }
        let mut socket = connect_socket(address).await?;
        send(
            &mut socket,
            ClientMessage::Hello {
                protocol: PROTOCOL_VERSION,
                token,
                frontend: frontend.into(),
            },
            MAX_REQUEST_BYTES,
        )
        .await?;
        let mut responses = ResponseAssembler::default();
        let (role, capabilities) = match timeout(
            DEADLINE,
            receive(&mut socket, MAX_RESPONSE_BYTES, &mut responses),
        )
        .await??
        {
            ServerMessage::Welcome {
                protocol,
                actors,
                role,
                capabilities,
                ..
            } if protocol == PROTOCOL_VERSION
                && actors.contains(&actor)
                && capabilities.is_valid() =>
            {
                (role, capabilities)
            }
            ServerMessage::Error { code, .. } => {
                return Err(format!("Connection rejected: {code:?}").into())
            }
            _ => return Err("Incompatible welcome or unauthorized actor".into()),
        };
        responses = ResponseAssembler::with_limit(capabilities.max_snapshot_bytes as usize)?;
        send(
            &mut socket,
            ClientMessage::Request {
                request_id: "attach".into(),
                request: Box::new(Request::Attach { actor }),
            },
            capabilities.max_request_bytes as usize,
        )
        .await?;
        let snapshot = match timeout(
            DEADLINE,
            receive(
                &mut socket,
                capabilities.max_response_bytes as usize,
                &mut responses,
            ),
        )
        .await??
        {
            ServerMessage::Snapshot {
                request_id,
                snapshot,
            } if request_id == "attach" && snapshot.actor == actor => *snapshot,
            _ => return Err("Expected attachment snapshot".into()),
        };
        let state =
            ClientState::from_snapshot(snapshot).map_err(|e| format!("Invalid snapshot: {e:?}"))?;
        Ok(Self {
            socket,
            responses,
            state,
            palette: Palette::default(),
            inspection_pages: Default::default(),
            advancement_pages: Default::default(),
            charts: Default::default(),
            external_advancement_presentation: false,
            role,
            capabilities,
            timing: std::env::var_os("TOR_TIMING_DIAGNOSTICS").is_some(),
            previous_timing_write_ms: 0.,
            pace: Duration::ZERO,
            observation_interval: Duration::ZERO,
            host_travel_pictures: false,
            observation_requested: None,
            snapshot_requested: None,
            held: None,
            last_shown: None,
            skipping: false,
            recovery: None,
            last_recovery_snapshot: None,
            pending_presentation: None,
            palette_request: None,
            observation_demand: ObservationDemand::default(),
            waits: WaitMeter::default(),
            map_request: None,
            chart_request: None,
        })
    }

    pub fn role(&self) -> AccessRole {
        self.role
    }

    pub fn capabilities(&self) -> ServerCapabilities {
        self.capabilities
    }

    /// Native ASCII owns its reducer on the presentation thread. Keep only
    /// in-flight validation here, rather than retaining a second four-page UI.
    pub fn use_external_advancement_presentation(&mut self) {
        self.advancement_pages.clear();
        self.external_advancement_presentation = true;
    }

    /// The least time between two updates the player sees. The server runs
    /// play until it needs input, so a journey's steps arrive together; this
    /// spaces them out on screen. Zero shows every update as it arrives.
    pub fn pace(&self) -> Duration {
        self.pace
    }

    pub fn set_pace(&mut self, pace: Duration) {
        self.pace = pace;
    }

    /// Coalesce automatic picture requests: after one is made, the next waits
    /// at least `interval`, however many visual changes arrive meanwhile.
    /// Ordered outcomes are never held for it. Every picture costs the server a
    /// full adaptation, so a client that times playback from outcomes need not
    /// ask after each one. Zero asks as soon as the last picture arrived.
    pub fn set_observation_interval(&mut self, interval: Duration) {
        self.observation_interval = interval;
    }

    /// Use only with a private host that sends an observation for each
    /// committed travel step. An automatic Observe would otherwise race
    /// that picture and replace the input context at arrival. Pauses,
    /// explicit requests, and the settling turn's hurry still ask normally.
    pub fn follow_travel_pictures(&mut self) {
        self.host_travel_pictures = true;
    }

    /// Whether the applied picture reflects every visual change heard so far.
    pub fn observation_current(&self) -> bool {
        !self.observation_demand.dirty && self.observation_demand.pending.is_none()
    }

    /// Ask for any outstanding picture now instead of after the interval, for
    /// a client about to hand control back to the player.
    pub fn hurry_observation(&mut self) {
        self.observation_demand.hurry();
        self.observation_requested = None;
    }

    /// Show what has already arrived without waiting, until the next request.
    /// This only changes the display; the server isn't told.
    pub fn skip(&mut self) {
        self.skipping = true;
    }

    /// Whether an update is waiting for its turn on screen.
    pub fn playing(&self) -> bool {
        self.held.is_some() || self.pending_presentation.is_some()
    }

    /// Whether requests may use the current disclosed state. The last valid
    /// model remains available for display during recovery, never for commands.
    pub fn is_synchronized(&self) -> bool {
        self.recovery.is_none() && !self.responses.is_pending()
    }

    /// Classify a snapshot using this connection's own recovery request identity.
    /// An ordinary authoritative reset may precede a successful command receipt.
    pub fn is_recovery_snapshot(&self, message: &ServerMessage) -> bool {
        matches!(message, ServerMessage::Snapshot { request_id, .. }
            if self.last_recovery_snapshot.as_ref() == Some(request_id))
    }

    fn require_snapshot(&mut self) {
        self.inspection_pages.clear();
        self.advancement_pages.clear();
        self.state.cancel_map_query();
        self.charts.clear();
        self.chart_request = None;
        self.map_request = None;
        self.observation_demand.reset();
        self.observation_requested = None;
        if self.recovery.is_none() {
            self.recovery = Some(PendingQuery::new());
        }
    }

    /// Observe is a coalesced local demand: its ordered picture has no wire
    /// request id. Only that applied picture can complete the demand's identity.
    pub fn completed_observation_request(&self, id: &str, message: &ServerMessage) -> bool {
        shown(message) && self.observation_demand.completed.as_deref() == Some(id)
    }

    /// Write the queries the stream depends on before reading: resynchronization
    /// and palette requests are awaited; visual and page queries are prepared
    /// here and written alongside reads in `receive_with_background_queries`.
    async fn progress_background_queries(&mut self) -> Result<(), ConnectionError> {
        self.settle_waits();
        let limit = self.capabilities.max_request_bytes as usize;
        if let Some(query) = &mut self.recovery {
            let _waiting = self.waits.start();
            query
                .send_within(
                    &mut self.socket,
                    || Request::Snapshot,
                    limit,
                    "Stream resynchronization timed out",
                )
                .await?;
        }
        self.finish_prior_writes().await?;
        self.prepare_observation_request()?;
        self.prepare_chart_request()?;
        self.prepare_map_request()?;
        Ok(())
    }

    fn observation_due(&self) -> Option<Instant> {
        let expects_picture = self.host_travel_pictures
            && self.state.has_control()
            && self
                .state
                .travel()
                .is_some_and(|travel| travel.phase == TravelPhase::Active);
        (self.observation_demand.automatic(expects_picture)
            && self.recovery.is_none()
            && self.snapshot_requested.is_none())
        .then(|| {
            let paced = self
                .last_shown
                .filter(|_| !self.skipping)
                .map(|last| last + self.pace)
                .unwrap_or_else(Instant::now);
            self.observation_requested.map_or(paced, |requested| {
                paced.max(requested + self.observation_interval)
            })
        })
    }

    fn prepare_observation_request(&mut self) -> Result<(), ConnectionError> {
        if self
            .observation_due()
            .is_some_and(|due| due <= Instant::now())
        {
            self.observation_demand.ensure_pending();
            self.observation_requested = Some(Instant::now());
        }
        if self
            .observation_demand
            .pending
            .as_ref()
            .is_some_and(PendingQuery::expired)
        {
            return Err(QueryExpired("Visual observation request timed out").into());
        }
        Ok(())
    }

    /// Input can cancel an idle read or interrupt a palette write. Charge
    /// that wait to the original queries before resuming the write or
    /// starting any new demand. A coalesced Observe keeps its deadline.
    async fn finish_prior_writes(&mut self) -> Result<(), ConnectionError> {
        self.settle_waits();
        if let Some(query) = &mut self.palette_request {
            let waiting = self.waits.start();
            query
                .send_within(
                    &mut self.socket,
                    || Request::Palette,
                    self.capabilities.max_request_bytes as usize,
                    "Asset palette request timed out",
                )
                .await?;
            self.palette_request = None;
            drop(waiting);
            self.settle_waits();
        }
        Ok(())
    }

    /// Cancel only local read-only presentation work; no server action is sent.
    pub fn cancel_charts(&mut self) {
        let _ = self
            .charts
            .request(crate::charts::ChartInput::Cancel, &self.state);
        self.chart_request = None;
    }

    /// Optional page transfers fail quietly once their reply budget is spent.
    fn expire_page_queries(&mut self) {
        if let Some((pending, _)) = self.chart_request.take_if(|(pending, _)| pending.expired()) {
            self.charts.reject(&pending.request_id);
        }
        if let Some((pending, _)) = self.map_request.take_if(|(pending, _)| pending.expired()) {
            self.state.reject_map_query(&pending.request_id);
        }
    }

    /// Every outstanding query, for charging time spent waiting on the server.
    fn outstanding_queries(&mut self) -> impl Iterator<Item = &mut PendingQuery> {
        self.recovery
            .iter_mut()
            .chain(self.palette_request.iter_mut())
            .chain(self.observation_demand.pending.iter_mut())
            .chain(self.chart_request.iter_mut().map(|(pending, _)| pending))
            .chain(self.map_request.iter_mut().map(|(pending, _)| pending))
    }

    /// Charge recorded waiting to every outstanding query.
    fn settle_waits(&mut self) {
        let waited = self.waits.take();
        for query in self.outstanding_queries() {
            query.charge(waited);
        }
    }

    fn start_chart_request(
        &mut self,
        query: tor_protocol::chart_pages::ChartQuery,
    ) -> Result<(), ConnectionError> {
        let pending = PendingQuery::with_prefix("chart-");
        self.charts.bind(&query, &pending.request_id, &self.state)?;
        let message = ClientMessage::Request {
            request_id: pending.request_id.clone(),
            request: Box::new(Request::Chart {
                query: query.clone(),
            }),
        };
        if let Err(error) =
            encode_bounded_json(&message, self.capabilities.max_request_bytes as usize)
        {
            self.charts.reject(&pending.request_id);
            return Err(error.into());
        }
        self.chart_request = Some((pending, query));
        Ok(())
    }
    fn prepare_chart_request(&mut self) -> Result<(), ConnectionError> {
        if !self.is_synchronized() {
            return Ok(());
        }
        self.charts.observe(&self.state);
        if self
            .chart_request
            .as_ref()
            .is_some_and(|(pending, query)| !self.charts.pending(&pending.request_id, query))
        {
            self.chart_request = None;
        }
        self.expire_page_queries();
        if self.chart_request.is_none() {
            if let Some(query) = self.charts.next_query() {
                self.start_chart_request(query)?;
            }
        }
        Ok(())
    }
    async fn progress_chart_request(&mut self) -> Result<(), ConnectionError> {
        let _waiting = self.waits.start();
        if let Some((pending, query)) = &mut self.chart_request {
            pending
                .send_within(
                    &mut self.socket,
                    || Request::Chart {
                        query: query.clone(),
                    },
                    self.capabilities.max_request_bytes as usize,
                    "Chart request timed out",
                )
                .await?;
        }
        Ok(())
    }

    /// A map transfer is bound to one picture, so it starts only while no
    /// travel or picture request is about to replace that picture. Starting one
    /// mid-journey would be canceled by the next step and sent again.
    fn map_transfer_may_start(&self) -> bool {
        self.observation_current()
            && !self
                .state
                .travel()
                .is_some_and(|travel| travel.phase == TravelPhase::Active)
    }

    fn prepare_map_request(&mut self) -> Result<(), ConnectionError> {
        if !self.is_synchronized() {
            return Ok(());
        }
        if self.map_request.as_ref().is_some_and(|(pending, query)| {
            !self.state.map_query_pending(&pending.request_id, query)
        }) {
            self.map_request = None;
        }
        self.expire_page_queries();
        if self.map_request.is_none() && self.map_transfer_may_start() {
            if let Some(query) = self.state.next_map_query() {
                let pending = PendingQuery::with_prefix("map-");
                self.state.bind_map_query(&query, &pending.request_id)?;
                // Negotiated request limits can admit attachment/live traffic
                // without admitting this larger optional background query.
                let message = ClientMessage::Request {
                    request_id: pending.request_id.clone(),
                    request: Box::new(Request::Map {
                        query: query.clone(),
                    }),
                };
                match encode_bounded_json(&message, self.capabilities.max_request_bytes as usize) {
                    Ok(_) => self.map_request = Some((pending, query)),
                    Err(EncodeError::TooLarge { .. }) => {
                        self.state.reject_map_query(&pending.request_id);
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(())
    }

    /// Background writes share polling with live reads. The stored query phase
    /// owns any queued frame across cancellation; a blocked flush must never
    /// prevent an already-arrived observation from reaching the reducer.
    async fn receive_with_background_queries(
        &mut self,
    ) -> Result<(ServerMessage, usize), ConnectionError> {
        let request_limit = self.capabilities.max_request_bytes as usize;
        let response_limit = self.capabilities.max_response_bytes as usize;
        poll_fn(|cx| {
            // Writes are polled first, never awaited: a blocked flush stays
            // Pending and the read below still delivers arrived live data. Had
            // reads gone first, a burst of ready outcomes would never let a
            // queued request out, and its budget would run down.
            if let Some(pending) = &mut self.observation_demand.pending {
                if let Poll::Ready(Err(error)) = poll_write(
                    pending,
                    &mut self.socket,
                    || Request::Observe,
                    request_limit,
                    cx,
                ) {
                    return Poll::Ready(Err(error));
                }
            }
            // One optional page transfer at a time; a chart the player asked
            // for goes before automatic map hydration.
            let page = if let Some((pending, query)) = &mut self.chart_request {
                poll_write(
                    pending,
                    &mut self.socket,
                    || Request::Chart {
                        query: query.clone(),
                    },
                    request_limit,
                    cx,
                )
            } else if let Some((pending, query)) = &mut self.map_request {
                poll_write(
                    pending,
                    &mut self.socket,
                    || Request::Map {
                        query: query.clone(),
                    },
                    request_limit,
                    cx,
                )
            } else {
                Poll::Pending
            };
            if let Poll::Ready(Err(error)) = page {
                return Poll::Ready(Err(error));
            }
            let mut received = std::pin::pin!(receive_sized(
                &mut self.socket,
                response_limit,
                &mut self.responses,
            ));
            // Both readiness interests remain registered, while the caller
            // bounds the wait by the earliest query budget.
            received.as_mut().poll(cx)
        })
        .await
    }

    /// Submit a request and return its correlation identity, not its outcome.
    ///
    /// Ordinary requests are sent on the socket. `Observe` instead coalesces a
    /// local picture demand; keep polling [`Self::next`] to complete it. Chart
    /// requests use the managed chart transfer. Accepted submissions end display
    /// skipping, so subsequent presented updates are paced again.
    ///
    /// Use [`crate::PendingRequest`] after applying each returned message to
    /// distinguish a confirmed reply from recovery with an unknown outcome.
    /// A successful send does not imply admission, execution or disk durability.
    ///
    /// # Errors
    ///
    /// Rejects direct map hydration requests and unsynchronized state, and reports
    /// background-query, validation and transport failures. Do not automatically
    /// retry an error that may have occurred after the server received the request.
    pub async fn request(&mut self, request: Request) -> Result<String, ConnectionError> {
        self.request_tracked(request, |_| {}).await
    }

    /// Prepare the command the player explicitly confirmed at this input boundary.
    /// This creates no server request. Keep the returned attempt before sending.
    pub fn prepare_rogue_quit(
        &self,
        context: &InputContext,
        branch: &BranchId,
    ) -> Result<RogueQuitAttempt, ConnectionError> {
        if self.role != AccessRole::Player
            || !self.state.has_control()
            || !self.is_synchronized()
            || self.state.branch() != branch
            || self.state.input_context() != *context
        {
            return Err("The run changed before quit could be confirmed".into());
        }
        Ok(RogueQuitAttempt::new(
            self.state.actor(),
            branch.clone(),
            context.clone(),
        ))
    }

    /// Send or explicitly retry only this quit. An already accepted quit can
    /// be retried after a reset without control or a new authority stamp.
    /// An error here does not establish whether the original attempt arrived.
    pub async fn send_rogue_quit(
        &mut self,
        attempt: &RogueQuitAttempt,
    ) -> Result<(), ConnectionError> {
        if !self.is_synchronized()
            || !attempt.matches_owner(self.role, self.state.actor(), self.state.branch())
        {
            return Err("The original Rogue run is not attached".into());
        }
        self.finish_prior_writes().await?;
        self.skipping = false;
        self.send_request_envelope(attempt.request_id(), attempt.request())
            .await
    }

    /// Like `request`, but disclose the correlation ID before a socket write can
    /// become ambiguous. An issued ID does not establish server admission.
    pub async fn request_tracked(
        &mut self,
        request: Request,
        issued: impl FnOnce(&str),
    ) -> Result<String, ConnectionError> {
        if matches!(request, Request::Map { .. }) {
            return Err("Map hydration is managed automatically".into());
        }
        if !self.is_synchronized() {
            return Err("Resynchronizing; request was not sent".into());
        }
        self.finish_prior_writes().await?;
        self.skipping = false;
        if matches!(request, Request::Observe) {
            self.observation_demand.dirty = true;
            if self.observation_demand.pending.is_none() {
                self.observation_demand.ensure_pending();
            }
            self.prepare_observation_request()?;
            let id = &self
                .observation_demand
                .pending
                .as_ref()
                .expect("prepared visual demand")
                .request_id;
            issued(id);
            return Ok(id.clone());
        }
        if let Request::Chart { query } = &request {
            self.start_chart_request(query.clone())?;
            let id = self
                .chart_request
                .as_ref()
                .expect("prepared chart request")
                .0
                .request_id
                .clone();
            issued(&id);
            self.progress_chart_request().await?;
            return Ok(id);
        }
        let request_id = uuid::Uuid::new_v4().to_string();
        if let Request::Command {
            command:
                Command::Advancement {
                    expected_revision,
                    query,
                },
            ..
        } = &request
        {
            if self.state.has_control() && self.role != AccessRole::Spectator {
                self.advancement_pages.track(
                    &self.state.reply_context(),
                    &request_id,
                    *expected_revision,
                    query,
                )?;
            }
        }
        if matches!(
            &request,
            Request::Command {
                command: Command::InspectStrikeSource { .. },
                ..
            }
        ) {
            self.inspection_pages.bind_request(&request_id);
        }
        if matches!(request, Request::Snapshot) {
            self.snapshot_requested = Some(request_id.clone());
        }
        issued(&request_id);
        self.send_request_envelope(&request_id, request).await?;
        Ok(request_id)
    }

    async fn send_request_envelope(
        &mut self,
        request_id: &str,
        request: Request,
    ) -> Result<(), ConnectionError> {
        let started = self.timing.then(std::time::Instant::now);
        if self.timing {
            self.timing_event("client_request", request_id, None, Some(&request));
        }
        send(
            &mut self.socket,
            ClientMessage::Request {
                request_id: request_id.to_owned(),
                request: Box::new(request),
            },
            self.capabilities.max_request_bytes as usize,
        )
        .await?;
        if let Some(started) = started {
            self.timing_event(
                "client_request_sent",
                request_id,
                Some(started.elapsed().as_secs_f64() * 1000.),
                None,
            );
        }
        Ok(())
    }

    /// The next message: a held update first, otherwise one from the server.
    /// `None` means a background query's budget ran out and was handled.
    /// Time spent here is charged to every outstanding query.
    async fn receive_next(&mut self) -> Result<Option<(ServerMessage, usize)>, ConnectionError> {
        if let Some(message) = self.held.take() {
            return Ok(Some((message, 0)));
        }
        self.settle_waits();
        let waiting = self.waits.start();
        if let Some(recovery) = &self.recovery {
            // Recovery owns the stream: nothing else is written until it ends.
            let received = timeout(
                recovery.remaining,
                receive_sized(
                    &mut self.socket,
                    self.capabilities.max_response_bytes as usize,
                    &mut self.responses,
                ),
            )
            .await;
            drop(waiting);
            self.settle_waits();
            let received =
                received.map_err(|_| QueryExpired("Stream resynchronization timed out"))?;
            return received.map(Some);
        }
        self.expire_page_queries();
        let now = Instant::now();
        let wake = self
            .outstanding_queries()
            .map(|query| query.remaining)
            .min()
            .into_iter()
            .chain(
                self.observation_due()
                    .map(|due| due.saturating_duration_since(now)),
            )
            .min();
        let received = match wake {
            Some(wake) => timeout(wake, self.receive_with_background_queries())
                .await
                .ok(),
            None => Some(self.receive_with_background_queries().await),
        };
        drop(waiting);
        self.settle_waits();
        match received {
            Some(result) => result.map(Some),
            None => {
                self.expire_page_queries();
                Ok(None)
            }
        }
    }

    /// Hold a shown update until the pace since the previous one has passed.
    /// While waiting it stays in `held`, so a cancelled `next` keeps it.
    async fn pace_shown(&mut self, message: ServerMessage) -> ServerMessage {
        if !(self.is_synchronized() && shown(&message)) {
            return message;
        }
        let due = self
            .last_shown
            .map(|shown| shown + self.pace)
            .filter(|due| !self.skipping && *due > Instant::now());
        let message = match due {
            Some(due) => {
                self.held = Some(message);
                tokio::time::sleep_until(due.into()).await;
                self.held.take().expect("held update")
            }
            None => message,
        };
        self.last_shown = Some(Instant::now());
        message
    }

    /// Privileged replies reach only wizard clients, and only valid ones.
    fn check_wizard_reply(&self, message: &ServerMessage) -> Result<(), ConnectionError> {
        // (privileged reply name, invalid payload name, validation)
        let (reply, payload, valid) = match message {
            ServerMessage::CreatureCatalog { page, .. } => (
                "creature catalog",
                "creature catalog",
                page.validate().map_err(|e| e.to_string()),
            ),
            ServerMessage::WizardReport { report, .. } => (
                "wizard report",
                "wizard report",
                report.validate().map_err(|e| e.to_string()),
            ),
            ServerMessage::CreatureInspection { report, .. } => (
                "inspection",
                "creature inspection",
                report.validate().map_err(|e| e.to_string()),
            ),
            ServerMessage::CreatureStrikePage { page, .. } => (
                "strike detail",
                "strike detail",
                page.validate().map_err(|e| e.to_string()),
            ),
            ServerMessage::CombatDiagnostics { report, .. } => (
                "combat diagnostics",
                "combat diagnostics",
                report.validate().map_err(|e| e.to_string()),
            ),
            _ => return Ok(()),
        };
        if self.role != AccessRole::Wizard {
            return Err(format!("Privileged {reply} sent to a non-wizard client").into());
        }
        valid.map_err(|error| format!("Invalid {payload}: {error}").into())
    }

    /// Route a chart or map page, or an error answering one of those
    /// queries. Late or superseded answers are skipped, never turned into
    /// a live-stream repair request.
    fn route_query_reply(
        &mut self,
        message: &ServerMessage,
        response_bytes: usize,
    ) -> Result<QueryReply, ConnectionError> {
        if let ServerMessage::ChartPage {
            context,
            request_id,
            page,
        } = message
        {
            if !self.is_synchronized()
                || page.base != self.state.observation_base()
                || page.branch != *self.state.branch()
                || page.context != *self.state.context()
                || !self.chart_request.as_ref().is_some_and(|(pending, query)| {
                    pending.request_id == *request_id && self.charts.pending(request_id, query)
                })
            {
                return Ok(QueryReply::Skip);
            }
            self.charts
                .accept(context, request_id, page, response_bytes, &self.state)?;
            self.chart_request = None;
            return Ok(QueryReply::Deliver);
        }
        if let ServerMessage::MapPage {
            context,
            request_id,
            page,
        } = message
        {
            // A newer observation cancels the old assembly. Late pages are
            // discarded, never turned into a live-stream repair request.
            if !self.is_synchronized()
                || page.base != self.state.observation_base()
                || page.branch != *self.state.branch()
                || context.input.stream != *self.state.context()
                || !self.map_request.as_ref().is_some_and(|(pending, query)| {
                    pending.request_id == *request_id
                        && self.state.map_query_pending(request_id, query)
                })
            {
                return Ok(QueryReply::Skip);
            }
            self.state
                .accept_map_page(context, request_id, page, response_bytes)?;
            self.map_request = None;
            let ask = self.palette.notice(crate::palette::map_assets(&page.cells));
            if ask {
                self.palette_request = Some(PendingQuery::new());
                return Ok(QueryReply::Hold);
            }
            return Ok(QueryReply::Deliver);
        }
        if let ServerMessage::Error {
            request_id: Some(id),
            ..
        } = message
        {
            if self.chart_request.as_ref().is_some_and(|(pending, query)| {
                pending.request_id == *id && self.charts.pending(id, query)
            }) {
                let context = message
                    .reply_context()
                    .ok_or("Chart error has no attachment context")?;
                self.state
                    .validate_reply_context(context)
                    .map_err(|_| "Invalid chart error context")?;
                self.charts.reject(id);
                self.chart_request = None;
                return Ok(QueryReply::Deliver);
            }
            if id.starts_with("chart-") {
                return Ok(QueryReply::Skip);
            }
            if self.map_request.as_ref().is_some_and(|(pending, query)| {
                pending.request_id == *id && self.state.map_query_pending(id, query)
            }) {
                let context = message
                    .reply_context()
                    .ok_or("Map error has no attachment context")?;
                self.state
                    .validate_reply_context(context)
                    .map_err(|e| format!("Invalid map error context: {e:?}"))?;
                self.state.reject_map_query(id);
                self.map_request = None;
                return Ok(QueryReply::Deliver);
            }
            if id.starts_with("map-") {
                return Ok(QueryReply::Skip);
            }
        }
        Ok(QueryReply::Other)
    }

    /// Apply ordered updates and palettes before presentation. A palette that
    /// misses a revision, or an observation naming an asset the palette
    /// lacks, sends a `palette` request; its answer is an ordinary palette
    /// message. An update the player sees waits until [`Connection::pace`]
    /// after the previous one. Waiting is safe to cancel when terminal input
    /// becomes available: a held update is kept for the next call.
    pub async fn next(&mut self) -> Result<ServerMessage, ConnectionError> {
        loop {
            self.progress_background_queries().await?;
            if let Some(message) = self.pending_presentation.take() {
                return Ok(message);
            }
            let Some((message, response_bytes)) = self.receive_next().await? else {
                continue;
            };
            let message = self.pace_shown(message).await;
            self.check_authority(&message)?;
            self.answer_snapshot_request(&message);
            match self.route_query_reply(&message, response_bytes)? {
                QueryReply::Deliver => return Ok(message),
                QueryReply::Skip => continue,
                QueryReply::Hold => {
                    self.pending_presentation = Some(message);
                    continue;
                }
                QueryReply::Other => {}
            }
            if !self.admit_reply_context(&message)? || !self.apply_stream(&message)? {
                continue;
            }
            self.refresh_pages(&message)?;
            if self.notice_missing_assets(&message) {
                self.pending_presentation = Some(message);
                self.palette_request = Some(PendingQuery::new());
                continue;
            }
            return Ok(message);
        }
    }

    /// A reply to the requested snapshot, or its refusal, lets pictures be
    /// asked for again; a replacing snapshot also settles the picture demand.
    fn answer_snapshot_request(&mut self, message: &ServerMessage) {
        let (ServerMessage::Snapshot { request_id, .. }
        | ServerMessage::Error {
            request_id: Some(request_id),
            ..
        }) = message
        else {
            return;
        };
        if self.snapshot_requested.as_ref() == Some(request_id) {
            self.snapshot_requested = None;
        }
    }

    /// Reject messages this client may not receive, and surface host errors.
    fn check_authority(&mut self, message: &ServerMessage) -> Result<(), ConnectionError> {
        let actor = self.state.state().observation.actor;
        match message {
            ServerMessage::Ack {
                receipt,
                request_id,
                ..
            } => {
                if self.timing {
                    self.timing_event("client_ack", request_id, None, None);
                }
                if receipt.actor() != actor {
                    return Err("Receipt belongs to another actor".into());
                }
            }
            ServerMessage::CommandReceipt { receipt, .. } => {
                if self.role == AccessRole::Spectator {
                    return Err("Private command receipt sent to a spectator".into());
                }
                if receipt
                    .as_ref()
                    .is_some_and(|receipt| receipt.actor() != actor)
                {
                    return Err("Command receipt belongs to another actor".into());
                }
            }
            ServerMessage::Error {
                scope: ErrorScope::Transport {},
                code,
                message,
                ..
            } => {
                return Err(format!("Transport error: {code:?}: {message}").into());
            }
            ServerMessage::Error {
                scope: ErrorScope::Unattached {},
                ..
            } => {
                return Err("Host error has no current attachment".into());
            }
            ServerMessage::Error {
                scope: ErrorScope::Attached { context },
                request_id: None,
                code,
                message,
            } => self.state.record_server_notice(context, *code, message),
            _ => {}
        }
        if matches!(message, ServerMessage::RogueReport { .. }) && self.role != AccessRole::Player {
            return Err("Private Rogue report sent to a non-player".into());
        }
        self.check_wizard_reply(message)?;
        // Revocation wins even when the delayed private reply carries the
        // previously valid cursor. Do not turn it into a snapshot-repair
        // request before checking the current controller boundary.
        let controls = self.state.has_control() && self.role != AccessRole::Spectator;
        if matches!(message, ServerMessage::AdvancementPage { .. }) && !controls {
            self.advancement_pages.clear();
            return Err("Private advancement page sent without current control".into());
        }
        if matches!(message, ServerMessage::ProjectileChoices { .. }) && !controls {
            return Err("Private projectile choices sent without current control".into());
        }
        Ok(())
    }

    /// Check a reply's attachment. False skips a query reply that cannot be
    /// trusted while the stream is resynchronizing.
    fn admit_reply_context(&mut self, message: &ServerMessage) -> Result<bool, ConnectionError> {
        let Some(context) = message.reply_context() else {
            return Ok(true);
        };
        // Even during repair, another attachment/actor cannot confirm
        // this request. Missing ordered state within this attachment
        // requires repair; a reply never installs that state itself.
        if context.input.stream.stream != self.state.context().stream {
            return Err("Reply belongs to another attachment".into());
        }
        if context.actor != self.state.state().observation.actor {
            return Err("Reply belongs to another actor".into());
        }
        if self.is_synchronized() && self.state.validate_reply_context(context).is_err() {
            self.require_snapshot();
        }
        // A receipt survives independently of the stream. Query contents
        // cannot be presented or applied while uncertain.
        let query_contents = matches!(
            message,
            ServerMessage::History { .. }
                | ServerMessage::CommandReceipt { .. }
                | ServerMessage::RogueReport { .. }
                | ServerMessage::Discoveries { .. }
                | ServerMessage::AttachmentData { .. }
                | ServerMessage::Palette { .. }
                | ServerMessage::CreatureCatalog { .. }
                | ServerMessage::WizardReport { .. }
                | ServerMessage::CreatureInspection { .. }
                | ServerMessage::CreatureStrikePage { .. }
                | ServerMessage::AdvancementPage { .. }
                | ServerMessage::AbilityWeaponPreview { .. }
                | ServerMessage::ProjectileChoices { .. }
                | ServerMessage::CombatDiagnostics { .. }
        );
        Ok(self.is_synchronized() || !query_contents)
    }

    /// Apply ordered stream state: updates, snapshots and recovery outcomes.
    /// False skips a message that could not be applied.
    fn apply_stream(&mut self, message: &ServerMessage) -> Result<bool, ConnectionError> {
        match message {
            ServerMessage::Update { update } => {
                if !self.is_synchronized() {
                    return Ok(false);
                }
                if self.state.apply(*update.clone()).is_err() {
                    self.require_snapshot();
                    return Ok(false);
                }
                match &update.body {
                    UpdateBody::Outcome { visual_changed, .. } => {
                        self.observation_demand.outcome(*visual_changed);
                    }
                    UpdateBody::Observation { .. } | UpdateBody::ObservationDelta { .. } => {
                        // Stream order certifies that this picture follows
                        // all outcomes consumed before it, even at one tick.
                        self.observation_demand.published();
                    }
                    _ => {}
                }
            }
            ServerMessage::Snapshot {
                request_id,
                snapshot,
            } => {
                let recovering = self.recovery.is_some();
                if self
                    .recovery
                    .as_ref()
                    .is_some_and(|recovery| request_id != &recovery.request_id)
                {
                    return Ok(false);
                }
                match self.state.replace_snapshot(*snapshot.clone()) {
                    Ok(()) => {
                        if recovering {
                            self.last_recovery_snapshot = Some(request_id.clone());
                        }
                        self.recovery = None;
                        self.observation_demand.reset();
                        self.observation_requested = None;
                        self.last_shown = None;
                    }
                    Err(error) if recovering => {
                        return Err(format!("Invalid resynchronization snapshot: {error:?}").into());
                    }
                    Err(_) => {
                        self.require_snapshot();
                        return Ok(false);
                    }
                }
            }
            ServerMessage::Error {
                request_id: Some(request_id),
                message,
                ..
            } if self
                .recovery
                .as_ref()
                .is_some_and(|recovery| &recovery.request_id == request_id) =>
            {
                return Err(format!("Stream resynchronization rejected: {message}").into());
            }
            _ => {}
        }
        Ok(true)
    }

    /// Keep chart, advancement and inspection pages consistent with the stream.
    fn refresh_pages(&mut self, message: &ServerMessage) -> Result<(), ConnectionError> {
        self.charts.observe(&self.state);
        match message {
            ServerMessage::AdvancementPage {
                context,
                request_id,
                page,
            } => {
                if self.external_advancement_presentation {
                    self.advancement_pages.validate_reply(
                        context,
                        request_id,
                        page,
                        self.capabilities.max_response_bytes as usize,
                    )?;
                    self.advancement_pages.clear();
                } else {
                    self.advancement_pages.accept(
                        context,
                        request_id,
                        page,
                        self.capabilities.max_response_bytes as usize,
                    )?;
                }
            }
            ServerMessage::Snapshot { .. } => self.advancement_pages.clear(),
            ServerMessage::Update { .. } => self
                .advancement_pages
                .observe(&self.state.reply_context(), self.state.has_control()),
            ServerMessage::Error {
                request_id: Some(id),
                ..
            } => self.advancement_pages.reject(id),
            _ => {}
        }
        match message {
            ServerMessage::CreatureInspection {
                report, context, ..
            } => {
                self.inspection_pages
                    .set_report(report, context)
                    .map_err(|error| format!("Invalid private inspection: {error}"))?;
            }
            ServerMessage::CreatureStrikePage {
                page,
                context,
                request_id,
            } => {
                // Transport exposes typed replies; only the navigator may install one.
                // Headless raw queries do not open a retained presentation navigator.
                let _ = self.inspection_pages.accept(context, request_id, page);
            }
            ServerMessage::Update { .. }
            | ServerMessage::Snapshot { .. }
            | ServerMessage::Error { .. } => self.inspection_pages.clear(),
            _ => {}
        }
        Ok(())
    }

    /// Note assets the palette lacks. True when a palette request must be
    /// answered before this message is presented. Only messages that change the
    /// picture, the palette or an outcome's effects can reveal a missing asset.
    fn notice_missing_assets(&mut self, message: &ServerMessage) -> bool {
        let picture = &self.state.state().observation;
        match message {
            ServerMessage::Update { update } => match &update.body {
                UpdateBody::Outcome { facts, .. } => self
                    .palette
                    .notice(crate::palette::outcome_effect_assets(&facts.facts)),
                UpdateBody::Observation { .. } | UpdateBody::ObservationDelta { .. } => {
                    self.palette.notice(observation_assets(picture))
                }
                _ => false,
            },
            ServerMessage::Snapshot { .. } => self.palette.notice(observation_assets(picture)),
            // A full palette may still lack what's already in view.
            ServerMessage::Palette { palette, .. } => {
                let gap = self.palette.apply(palette);
                let missing = self.palette.notice(observation_assets(picture));
                gap || missing
            }
            _ => false,
        }
    }

    // Opt-in host diagnostics own their numeric scalar schema independently of wire encoding.
    fn timing_event(
        &mut self,
        event: &str,
        request_id: &str,
        duration_ms: Option<f64>,
        request: Option<&Request>,
    ) {
        let started = std::time::Instant::now();
        eprintln!(
            "{}",
            timing_record(
                event,
                request_id,
                self.state.state().observation.actor,
                self.state.state().revision,
                duration_ms,
                self.previous_timing_write_ms,
                request
            )
        );
        self.previous_timing_write_ms = started.elapsed().as_secs_f64() * 1000.;
    }

    /// Like [`Self::close`], but let a busy writer catch up within the same
    /// 30-second reply budget. A new Save asks only about durability.
    pub async fn close_waiting_for_storage(&mut self) -> Result<(), ConnectionError> {
        self.close_inner(true).await
    }

    /// Save-and-quit is a durable barrier. An abrupt disconnect is not.
    pub async fn close(&mut self) -> Result<(), ConnectionError> {
        self.close_inner(false).await
    }

    async fn close_inner(&mut self, wait_for_storage: bool) -> Result<(), ConnectionError> {
        if self.role != AccessRole::Spectator {
            let mut id = self.request(Request::Save).await?;
            timeout(Duration::from_secs(30), async {
                loop {
                    match self.next().await? {
                        ServerMessage::Ack { request_id, .. } if request_id == id => {
                            return Ok::<(), ConnectionError>(())
                        }
                        ServerMessage::Error {
                            request_id: Some(request_id),
                            code: ErrorCode::SaveBehind,
                            ..
                        } if request_id == id && wait_for_storage => {
                            // The reply is final but its write stays queued.
                            // A later barrier covers at least that same prefix.
                            // Never replay gameplay or retry on silence.
                            tokio::time::sleep(Duration::from_millis(250)).await;
                            id = self.request(Request::Save).await?;
                        }
                        ServerMessage::Error {
                            request_id: Some(request_id),
                            message,
                            ..
                        } if request_id == id => return Err(message.into()),
                        _ => {}
                    }
                }
            })
            .await
            .map_err(|_| "Save timed out; recent play may not be durable")??;
        }
        self.disconnect().await
    }

    /// Close only the connection. A caller that needs durability must first
    /// observe the matching Save acknowledgement or use `close`.
    pub async fn disconnect(&mut self) -> Result<(), ConnectionError> {
        timeout(DEADLINE, self.socket.close(None)).await??;
        Ok(())
    }
}

async fn send(
    socket: &mut Socket,
    message: ClientMessage,
    limit: usize,
) -> Result<(), ConnectionError> {
    timeout(
        DEADLINE,
        socket.send(Message::Text(encode_bounded_json(&message, limit)?.into())),
    )
    .await??;
    Ok(())
}

async fn receive(
    socket: &mut Socket,
    limit: usize,
    responses: &mut ResponseAssembler,
) -> Result<ServerMessage, ConnectionError> {
    Ok(receive_sized(socket, limit, responses).await?.0)
}

async fn receive_sized(
    socket: &mut Socket,
    limit: usize,
    responses: &mut ResponseAssembler,
) -> Result<(ServerMessage, usize), ConnectionError> {
    loop {
        match socket.next().await.ok_or("Server disconnected")?? {
            Message::Text(text) => {
                if text.len() > limit {
                    return Err(DecodeError::TooLarge { limit }.into());
                }
                // The decoder applies each page family's smaller ceiling.
                let decoded = decode_response(&text)?;
                if let Some(message) = responses.push(decoded)? {
                    return Ok((message, text.len()));
                }
            }
            Message::Close(_) => return Err("Server disconnected".into()),
            Message::Ping(_) | Message::Pong(_) => {}
            _ => return Err("Unexpected non-text server frame".into()),
        }
    }
}

#[cfg(test)]
#[path = "connection_tests.rs"]
mod tests;

#[cfg(test)]
mod socket_policy_tests {
    use super::*;

    #[test]
    fn pushed_travel_pictures_coalesce_only_automatic_demand() {
        let mut demand = ObservationDemand::default();
        demand.outcome(true);
        assert!(demand.automatic(false));
        assert!(!demand.automatic(true), "the host is sending this step");
        demand.published();
        assert!(!demand.dirty && demand.completed.is_none());

        demand.outcome(true);
        demand.hurry();
        assert!(demand.automatic(true), "an interrupted walk can still ask");
        demand.ensure_pending();
        assert!(!demand.automatic(true));
        demand.published();
        demand.outcome(true);
        assert!(!demand.automatic(true), "hurry affects one demand only");
        assert!(demand.automatic(false), "a pause ends deferral");
        demand.reset();
        demand.hurry();
        demand.outcome(true);
        assert!(!demand.automatic(true), "no demand was pending at reset");
    }

    #[tokio::test]
    async fn visual_demands_coalesce_until_the_ordered_picture_and_then_rearm() {
        let mut demand = ObservationDemand::default();
        assert!(!demand.dirty);
        demand.outcome(true);
        let first = demand.ensure_pending().request_id.clone();
        demand.ensure_pending().phase = QueryPhase::AwaitReply;
        demand.outcome(true);
        assert_eq!(demand.ensure_pending().request_id, first);
        assert!(demand.pending.as_ref().unwrap().phase == QueryPhase::AwaitReply);
        demand.published();
        assert!(!demand.dirty);
        assert!(demand.pending.is_none());
        assert_eq!(demand.completed.as_deref(), Some(first.as_str()));
        // A later visual change, including a zero-time commit, requires a new demand.
        demand.outcome(true);
        assert!(demand.dirty);
        let second = demand.ensure_pending().request_id.clone();
        assert_ne!(second, first);
        demand.published();
        assert_eq!(demand.completed.as_deref(), Some(second.as_str()));
        demand.reset();
        assert!(demand.completed.is_none());
        assert!(demand.pending.is_none());
        assert!(!demand.dirty);
    }

    #[tokio::test]
    async fn causal_only_outcomes_neither_request_nor_clear_a_pending_picture() {
        let mut demand = ObservationDemand::default();
        demand.outcome(false);
        assert!(!demand.dirty);
        assert!(demand.pending.is_none());
        demand.outcome(true);
        let identity = demand.ensure_pending().request_id.clone();
        demand.outcome(false);
        assert!(demand.dirty);
        assert_eq!(demand.pending.as_ref().unwrap().request_id, identity);
    }

    #[tokio::test]
    async fn client_connection_disables_nagle() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let accept = async {
            let (stream, _) = listener.accept().await.unwrap();
            tokio_tungstenite::accept_async(stream).await.unwrap()
        };
        let (socket, _peer) = tokio::join!(connect_socket(address), accept);
        let socket = socket.unwrap();
        let MaybeTlsStream::Plain(stream) = socket.get_ref() else {
            panic!("loopback ws connection must be plain TCP");
        };
        assert!(stream.nodelay().unwrap());
    }
}
