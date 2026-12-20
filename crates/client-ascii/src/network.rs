use std::{
    future::Future,
    net::SocketAddr,
    sync::{
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};
use tokio::{sync::mpsc as async_mpsc, time::timeout};
use tor_client_common::{server_before_local, Connection, FirstReady, Palette, RogueQuitAttempt};
use tor_protocol::*;

type Error = Box<dyn std::error::Error + Send + Sync>;
pub enum Event {
    PickupApplied(AutoPickupPolicy),
    Palette(Palette),
    Session {
        role: AccessRole,
        rogue_scoring: bool,
    },
    Snapshot(Box<Snapshot>),
    Update(Box<StreamUpdate>),
    MapMemory(Box<tor_client_common::MapMemoryUpdate>),
    ChartPresentation(tor_client_common::charts::ChartPresentation),
    SavedMapCatalog {
        query: chart_pages::SavedMappingQuery,
        attempt: u64,
        result: Result<Arc<chart_pages::SavedMappingCatalog>, String>,
    },
    ChartCancelled {
        query: chart_pages::ChartQuery,
        attempt: Option<u64>,
    },
    Status(String),
    Admission(tor_protocol::RequestReceipt),
    InputYield,
    /// The server refused a request, in the player's words.
    Refused(String),
    Ready,
    History(HistoryPage),
    Discoveries(Vec<ItemDiscoveryView>),
    CreatureInspection(Box<CreatureInspectionView>),
    CreatureCatalog(Box<CreatureCatalogPage>),
    WizardReport(Box<WizardReport>),
    ProjectileChoicesSent(String),
    ProjectileChoices {
        context: ReplyContext,
        request_id: String,
        page: Box<ProjectileChoicePage>,
    },
    WeaponPreviewSent(String),
    AbilityWeaponPreview {
        context: ReplyContext,
        request_id: String,
        preview: Box<AbilityWeaponPreview>,
    },
    StrikeQuerySent(String),
    OverviewPrepared(u64),
    AdvancementQuerySent(String),
    AdvancementPage {
        context: ReplyContext,
        request_id: String,
        page: Box<AdvancementPage>,
    },
    CreatureStrikePage {
        context: ReplyContext,
        request_id: String,
        page: Box<CreatureStrikePage>,
    },
    CombatDiagnostics(Box<CombatDiagnosticsView>),
    RogueQuit(RogueQuitReply),
    RoguePage {
        stream: StreamContext,
        branch: BranchId,
        query: RogueReportSection,
        result: Result<RogueReportPayload, String>,
    },
    CloseConfirmed,
    CloseFailed(String),
    Fatal(String),
}

/// Permanent quit is distinct from closing the window and saving.
#[derive(Debug, PartialEq, Eq)]
pub enum RogueQuitReply {
    Confirmed,
    Retry(String),
    Rejected(String),
}

/// What the window asks of the network worker.
pub enum Command {
    Capture(tor_client_common::captures::CapturedAttachment),
    CancelCharts,
    SaveAndClose,
    CloseWithoutSave,
    OpenOverview(Box<tor_client_common::advancement::OpenOverview>),
    Request {
        context: StreamContext,
        request: Box<Request>,
        chart_attempt: Option<u64>,
    },
    /// Show what has arrived without waiting.
    Skip,
    /// Space shown updates this far apart.
    Pace(Duration),
}

pub struct Network {
    pub commands: async_mpsc::Sender<Command>,
    pub events: Receiver<Event>,
    worker: JoinHandle<Result<(), String>>,
}

/// Initial live-client preferences, applied only after control is acquired.
pub struct Startup {
    pub observe: bool,
    pub pace: Duration,
    pub auto_pickup: AutoPickupPolicy,
}

impl Network {
    pub fn start(address: SocketAddr, token: String, actor: ActorId, startup: Startup) -> Self {
        let (commands, rx) = async_mpsc::channel(4);
        let (tx, events) = mpsc::sync_channel(64);
        let worker = std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| -> Error { e.into() })
                .and_then(|runtime| runtime.block_on(run(address, token, actor, startup, rx, &tx)));
            if let Err(error) = &result {
                let _=tx.try_send(Event::Fatal(format!("Connection ended: {error}. Relaunch to reconnect; inspect history before retrying.")));
            }
            result.map_err(|error| error.to_string())
        });
        Self {
            commands,
            events,
            worker,
        }
    }

    pub fn shutdown(self) -> Result<(), Error> {
        drop(self.commands);
        // Drain presentation while the worker performs save-and-quit.
        for _ in self.events {}
        self.worker
            .join()
            .map_err(|_| "Network worker failed")?
            .map_err(Into::into)
    }
}

// Backpressure stays on this dedicated worker, never the native event loop.
// The server retains its bounded slow-client disconnect/snapshot-on-relaunch
// contract. Do not drop intermediate observations or grow this queue.
fn publish(tx: &SyncSender<Event>, event: Event) -> Result<(), Error> {
    tx.send(event)
        .map_err(|_| "Window stopped consuming network updates".into())
}

/// Apply an already-delivered server boundary before considering a queued
/// native command. Preserve its original input context and any query revision.
async fn next_worker_input(
    server: impl Future<Output = Result<ServerMessage, Error>>,
    command: impl Future<Output = Option<Command>>,
) -> FirstReady<Result<ServerMessage, Error>, Option<Command>> {
    server_before_local(server, command).await
}

async fn run(
    address: SocketAddr,
    token: String,
    actor: ActorId,
    startup: Startup,
    mut rx: async_mpsc::Receiver<Command>,
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    let mut connection = Connection::connect(address, token, actor, "ascii").await?;
    connection.use_external_advancement_presentation();
    connection.set_pace(startup.pace);
    let mut pickup = startup.auto_pickup;
    publish(
        tx,
        Event::Session {
            role: connection.role(),
            rogue_scoring: connection.capabilities().rogue_scoring,
        },
    )?;
    let mut shown_palette = (None, false);
    publish_palette_change(&mut shown_palette, &connection.palette, tx)?;
    publish(
        tx,
        Event::Snapshot(Box::new(connection.state.reset_snapshot().map_err(
            |error| format!("Initial session is not a reset: {error:?}"),
        )?)),
    )?;
    if connection.role() == AccessRole::Spectator {
        publish(
            tx,
            Event::Status("Spectator access is read-only. F2: history; S: close.".into()),
        )?;
    } else if !startup.observe {
        transact(
            &mut connection,
            &mut shown_palette,
            Request::AcquireControl,
            tx,
        )
        .await?;
        configure_auto_pickup(&mut connection, &mut shown_palette, &pickup, tx).await?;
    } else {
        publish(
            tx,
            Event::Status("Observing. Press F3 to request control.".into()),
        )?;
    }
    publish(tx, Event::Ready)?;
    let mut rogue_quit = None;
    loop {
        match next_worker_input(next(&mut connection, &mut shown_palette, tx), rx.recv()).await {
            FirstReady::Server(message) => {
                let message = message?;
                let reset = matches!(message, ServerMessage::Snapshot { .. });
                present(message, tx)?;
                if reset {
                    publish(tx, Event::Ready)?;
                }
            }
            FirstReady::Local(command) => match command {
                None => {
                    connection.close().await?;
                    return Ok(());
                }
                Some(Command::CloseWithoutSave) => {
                    publish(tx, Event::CloseConfirmed)?;
                    let _ = connection.disconnect().await;
                    return Ok(());
                }
                Some(Command::SaveAndClose) => {
                    if connection.role() != AccessRole::Spectator {
                        match timeout(
                            Duration::from_secs(30),
                            save_for_close(&mut connection, &mut shown_palette, tx),
                        )
                        .await
                        {
                            Ok(Ok(())) => {}
                            Ok(Err(error)) => {
                                publish(tx, Event::CloseFailed(error.to_string()))?;
                                continue;
                            }
                            Err(_) => {
                                publish(
                                    tx,
                                    Event::CloseFailed(
                                        "The server did not confirm the save in time.".into(),
                                    ),
                                )?;
                                continue;
                            }
                        }
                    }
                    publish(tx, Event::CloseConfirmed)?;
                    // This is only transport cleanup. The save is already durable.
                    let _ = connection.disconnect().await;
                    return Ok(());
                }
                Some(Command::Capture(capture)) => {
                    let mut charts_loading = connection.charts.loading();
                    let result = tor_client_common::captures::upload(&mut connection, capture, |connection, message| {
                        if matches!(message, ServerMessage::MapPage { page, .. } if page.next.is_none()) {
                            if let Some(update) = connection.state.map_memory_update() {
                                publish(tx, Event::MapMemory(Box::new(update)))?;
                            }
                        }
                        publish_chart_result(charts_loading, &connection.charts, message, tx)?;
                        charts_loading = connection.charts.loading();
                        publish_palette_change(&mut shown_palette, &connection.palette, tx)?;
                        present(message.clone(), tx)
                    }).await;
                    match result {
                        Ok(()) => publish(tx, Event::Status("Screenshot accepted into game history; normal save flushing still applies.".into()))?,
                        Err(error) => publish(tx, Event::Refused(format!("Screenshot upload: {error}")))?,
                    }
                    publish(tx, Event::Ready)?;
                }
                Some(Command::OpenOverview(plan)) => {
                    if !connection.is_synchronized() {
                        publish(
                            tx,
                            Event::Refused("Resynchronizing; overview was not sent.".into()),
                        )?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if let Err(error) = plan.validate_attachment(&connection.state) {
                        publish(tx, Event::Refused(error))?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if !transact_with_result(
                        &mut connection,
                        &mut shown_palette,
                        plan.observation_request(),
                        tx,
                    )
                    .await?
                    .observed
                    {
                        publish(
                            tx,
                            Event::Refused(
                                "Observation was not confirmed. Open advancement again.".into(),
                            ),
                        )?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    let request = plan.finish(&connection.state).and_then(|()| {
                        connection.advancement_pages.request(
                            tor_client_common::advancement::AdvancementInput::Overview,
                            &connection.state,
                        )
                    });
                    match request {
                        Ok(Some(request)) => {
                            publish(
                                tx,
                                Event::OverviewPrepared(connection.state.state().revision),
                            )?;
                            transact(&mut connection, &mut shown_palette, request, tx).await?;
                        }
                        Ok(None) => {}
                        Err(error) => publish(tx, Event::Refused(error))?,
                    }
                    publish(tx, Event::Ready)?;
                }
                Some(Command::Request {
                    context,
                    request,
                    chart_attempt,
                }) => {
                    if let Request::RogueReport {
                        stream,
                        branch,
                        query,
                    } = request.as_ref()
                    {
                        let (stream, branch) = (stream.clone(), branch.clone());
                        let query = *query;
                        let result = read_rogue_page(
                            &mut connection,
                            &mut shown_palette,
                            &stream,
                            &branch,
                            query,
                            tx,
                        )
                        .await;
                        publish(
                            tx,
                            Event::RoguePage {
                                stream,
                                branch,
                                query,
                                result,
                            },
                        )?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if let Request::Command {
                        context: input,
                        branch,
                        command: tor_protocol::Command::ConfirmRogueQuit {},
                    } = request.as_ref()
                    {
                        let reply = confirm_rogue_quit(
                            &mut connection,
                            &mut shown_palette,
                            &mut rogue_quit,
                            input,
                            branch,
                            tx,
                        )
                        .await;
                        publish(tx, Event::RogueQuit(reply))?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if !connection.is_synchronized() {
                        publish(
                            tx,
                            Event::Status("Resynchronizing; request was not sent.".into()),
                        )?;
                        continue;
                    }
                    let stale_input = matches!(request.as_ref(), Request::Command { context, .. }
                        if context != &connection.state.input_context());
                    if &context != connection.state.context() || stale_input {
                        publish(
                            tx,
                            Event::Refused(
                                "State changed; request was not sent. Review the new state.".into(),
                            ),
                        )?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if matches!(request.as_ref(), Request::Chart { query } if query.base != connection.state.observation_base()
                        || query.context != *connection.state.context() || query.branch != *connection.state.branch())
                    {
                        publish(
                            tx,
                            Event::Refused("Chart view changed; select the chart again.".into()),
                        )?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    // Observation revisions can advance without a new input
                    // generation while the native UI is still presenting old
                    // state. Refuse that queued query before local page tracking
                    // mistakes its stale revision for a fatal transport failure.
                    let stale_advancement = matches!(request.as_ref(), Request::Command {
                        command: tor_protocol::Command::Advancement { expected_revision, .. }, ..
                    } if *expected_revision != connection.state.state().revision);
                    if stale_advancement {
                        publish(tx, Event::Refused("Advancement changed; request was not sent. Request overview and explicitly preview again.".into()))?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if let (Some(attempt), Request::SavedMappings { query }) =
                        (chart_attempt, request.as_ref())
                    {
                        connection.cancel_charts();
                        let result =
                            read_saved_maps(&mut connection, &mut shown_palette, query, tx).await;
                        publish(
                            tx,
                            Event::SavedMapCatalog {
                                query: query.clone(),
                                attempt,
                                result,
                            },
                        )?;
                        publish(tx, Event::Ready)?;
                        continue;
                    }
                    if let Some(attempt) = chart_attempt {
                        connection.cancel_charts();
                        connection.charts.set_local_attempt(attempt);
                    }
                    let acquiring = matches!(request.as_ref(), Request::AcquireControl)
                        && !connection.state.has_control();
                    let reply =
                        transact_with_result(&mut connection, &mut shown_palette, *request, tx)
                            .await?;
                    if let Some(policy) = reply.pickup {
                        pickup = policy;
                    }
                    if acquiring {
                        configure_auto_pickup(&mut connection, &mut shown_palette, &pickup, tx)
                            .await?;
                    }
                    publish(tx, Event::Ready)?;
                }
                Some(Command::CancelCharts) => connection.cancel_charts(),
                Some(Command::Skip) => connection.skip(),
                Some(Command::Pace(pace)) => connection.set_pace(pace),
            },
        }
    }
}

/// Fetch one bounded catalog for an exact observation. Like a report this
/// is a single read; timeout, stale view and refusal are not gameplay failures.
async fn read_saved_maps(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    query: &chart_pages::SavedMappingQuery,
    tx: &SyncSender<Event>,
) -> Result<Arc<chart_pages::SavedMappingCatalog>, String> {
    use tor_client_common::charts::ChartPages;
    if ChartPages::saved_mapping_query(&connection.state) != *query {
        return Err("View changed; reload the saved maps.".into());
    }
    let result = timeout(Duration::from_secs(10), async {
        let id = connection
            .request(Request::SavedMappings {
                query: query.clone(),
            })
            .await?;
        loop {
            match next(connection, shown_palette, tx).await? {
                ServerMessage::SavedMappings {
                    context,
                    request_id,
                    catalog,
                } if request_id == id => {
                    connection
                        .state
                        .validate_reply_context(&context)
                        .map_err(|error| {
                            format!("Saved map reply does not match this attachment: {error:?}")
                        })?;
                    catalog.validate_for(query)?;
                    let catalog = Arc::new(*catalog);
                    connection
                        .charts
                        .install_saved_mappings(catalog.clone(), &connection.state)?;
                    return Ok::<_, Error>(catalog);
                }
                ServerMessage::Error {
                    request_id: Some(request_id),
                    message,
                    ..
                } if request_id == id => {
                    return Err(message.into());
                }
                other => present(other, tx)?,
            }
            if ChartPages::saved_mapping_query(&connection.state) != *query {
                return Err("View changed; reload the saved maps.".into());
            }
        }
    })
    .await;
    match result {
        Ok(Ok(catalog)) => Ok(catalog),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err("Saved maps timed out.".into()),
    }
}

async fn read_rogue_page(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    stream: &StreamContext,
    branch: &BranchId,
    query: RogueReportSection,
    tx: &SyncSender<Event>,
) -> Result<RogueReportPayload, String> {
    if connection.role() != AccessRole::Player
        || !connection.capabilities().rogue_scoring
        || connection.state.context() != stream
        || connection.state.branch() != branch
    {
        return Err("The Rogue report is not available on this attachment.".into());
    }
    let result = timeout(Duration::from_secs(10), async {
        let id = connection
            .request(Request::RogueReport {
                stream: stream.clone(),
                branch: branch.clone(),
                query,
            })
            .await?;
        loop {
            match next(connection, shown_palette, tx).await? {
                ServerMessage::RogueReport {
                    context,
                    request_id,
                    payload,
                } if request_id == id
                    && &context.input.stream == stream
                    && &context.branch == branch =>
                {
                    return Ok::<_, Error>(*payload);
                }
                ServerMessage::Error {
                    request_id: Some(request_id),
                    message,
                    ..
                } if request_id == id => {
                    return Err(message.into());
                }
                other => present(other, tx)?,
            }
            if connection.state.context() != stream || connection.state.branch() != branch {
                return Err("The report's attachment changed.".into());
            }
        }
    })
    .await;
    match result {
        Ok(Ok(payload)) => Ok(payload),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err("The Rogue score report timed out.".into()),
    }
}

/// Existing reply context is validated by Connection::next. Require the
/// original quit ID and a committed immediate receipt, not just any matching
/// request result, a report page, or an updated terminal picture.
fn rogue_quit_reply(
    message: &ServerMessage,
    id: &str,
    actor: ActorId,
    branch: &BranchId,
) -> Option<RogueQuitReply> {
    match message {
        ServerMessage::Ack {
            request_id,
            receipt:
                RequestReceipt::Immediate {
                    actor: owner,
                    branch: original_branch,
                    entry_id: Some(_),
                },
            ..
        } if request_id == id && *owner == actor && original_branch == branch => {
            Some(RogueQuitReply::Confirmed)
        }
        ServerMessage::Error {
            request_id: Some(request_id),
            code,
            message,
            ..
        } if request_id == id => Some(
            if matches!(code, ErrorCode::StorageFailure | ErrorCode::SaveBehind) {
                RogueQuitReply::Retry(message.clone())
            } else {
                RogueQuitReply::Rejected(message.clone())
            },
        ),
        _ => None,
    }
}

async fn confirm_rogue_quit(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    pending: &mut Option<RogueQuitAttempt>,
    input: &InputContext,
    branch: &BranchId,
    tx: &SyncSender<Event>,
) -> RogueQuitReply {
    if connection.state.branch() != branch {
        // A queued input for a different run may not act on this one.
        return RogueQuitReply::Rejected("The run changed before quit could be confirmed.".into());
    }
    if pending.is_none() {
        if !connection.state.can_admit_intention() {
            return RogueQuitReply::Rejected(
                "Wait until the game is ready to end this run.".into(),
            );
        }
        match connection.prepare_rogue_quit(input, branch) {
            Ok(attempt) => *pending = Some(attempt),
            Err(error) => return RogueQuitReply::Rejected(error.to_string()),
        }
    }
    let attempt = pending.as_ref().expect("prepared quit");
    let actor = connection.state.actor();
    let result = timeout(Duration::from_secs(30), async {
        connection.send_rogue_quit(attempt).await?;
        loop {
            let message = next(connection, shown_palette, tx).await?;
            let reply = rogue_quit_reply(&message, attempt.request_id(), actor, branch);
            let recovered = connection.is_recovery_snapshot(&message);
            if reply.is_none() {
                present(message, tx)?;
            }
            if let Some(reply) = reply {
                return Ok::<_, Error>(reply);
            }
            if recovered {
                return Ok(RogueQuitReply::Retry(
                    "The server did not confirm the quit during recovery.".into(),
                ));
            }
        }
    })
    .await;
    let reply = match result {
        Ok(Ok(reply)) => reply,
        Ok(Err(error)) => RogueQuitReply::Retry(error.to_string()),
        Err(_) => RogueQuitReply::Retry("The server did not confirm the quit in time.".into()),
    };
    if !matches!(reply, RogueQuitReply::Retry(_)) {
        *pending = None;
    }
    reply
}

/// Wait only for this durable Save reply, presenting other changes in order.
async fn save_for_close(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    let id = connection.request(Request::Save).await?;
    loop {
        match next(connection, shown_palette, tx).await? {
            ServerMessage::Ack { request_id, .. } if request_id == id => return Ok(()),
            ServerMessage::Error {
                request_id: Some(request_id),
                message,
                ..
            } if request_id == id => {
                return Err(message.into());
            }
            message => present(message, tx)?,
        }
    }
}

/// Transport owns recovery; the UI gets a copy only when the palette revision
/// or currentness changes. In particular a missed delta redraws the fallback
/// immediately, and a full recovery redraws without an observation update.
async fn next(
    connection: &mut Connection,
    shown: &mut (Option<u64>, bool),
    tx: &SyncSender<Event>,
) -> Result<ServerMessage, Error> {
    next_with_chart_timeout(connection, shown, tx, Duration::from_secs(10)).await
}

async fn next_with_chart_timeout(
    connection: &mut Connection,
    shown: &mut (Option<u64>, bool),
    tx: &SyncSender<Event>,
    chart_timeout: Duration,
) -> Result<ServerMessage, Error> {
    loop {
        // Re-entry also preserves palette invalidations when a command cancels
        // the previous receive future during recovery I/O.
        publish_palette_change(shown, &connection.palette, tx)?;
        let cancellation = connection.charts.active_query().cloned();
        let was_loading = cancellation.is_some();
        let attempt = connection.charts.local_attempt();
        let message = if let Some(query) = cancellation {
            match timeout(chart_timeout, connection.next()).await {
                Ok(result) => result?,
                Err(_) => {
                    // This is local presentation failure, not a fabricated
                    // server reply or a change to the advertised sample status.
                    connection.cancel_charts();
                    publish(tx, Event::ChartCancelled { query, attempt })?;
                    continue;
                }
            }
        } else {
            connection.next().await?
        };
        if matches!(&message, ServerMessage::MapPage {page,..} if page.next.is_none()) {
            if let Some(update) = connection.state.map_memory_update() {
                publish(tx, Event::MapMemory(Box::new(update)))?;
            }
        }
        publish_chart_result(was_loading, &connection.charts, &message, tx)?;
        publish_palette_change(shown, &connection.palette, tx)?;
        if matches!(&message, ServerMessage::Waiting { on }
            if tor_client_common::compositor::is_input_yield(*on))
            && connection.is_synchronized()
        {
            publish(tx, Event::InputYield)?;
        }
        return Ok(message);
    }
}

fn publish_chart_result(
    was_loading: bool,
    charts: &tor_client_common::charts::ChartPages,
    message: &ServerMessage,
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    if !charts.loading()
        && (was_loading
            || matches!(message, ServerMessage::ChartPage { page, .. } if page.next.is_none())
            || matches!(message, ServerMessage::Error { request_id: Some(id), .. } if id.starts_with("chart-")))
    {
        if let Some(update) = charts.presentation() {
            publish(tx, Event::ChartPresentation(update))?;
        }
    }
    Ok(())
}

fn publish_palette_change(
    shown: &mut (Option<u64>, bool),
    palette: &Palette,
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    let current = (palette.revision(), palette.stale());
    if *shown != current {
        publish(tx, Event::Palette(palette.clone()))?;
        *shown = current;
    }
    Ok(())
}

async fn configure_auto_pickup(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    policy: &AutoPickupPolicy,
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    if !connection.state.has_control() || (policy.categories.is_empty() && !policy.recover_own) {
        return Ok(());
    }
    // Each new lease starts disabled. Restore the latest confirmed choice.
    let request = Request::SetAutoPickup {
        context: connection.state.input_context(),
        branch: connection.state.branch().clone(),
        revision: 1,
        policy: policy.clone(),
    };
    transact(connection, shown_palette, request, tx).await
}

async fn transact(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    request: Request,
    tx: &SyncSender<Event>,
) -> Result<(), Error> {
    transact_with_result(connection, shown_palette, request, tx)
        .await
        .map(|_| ())
}

#[derive(Default)]
struct TransactionResult {
    observed: bool,
    pickup: Option<AutoPickupPolicy>,
}

async fn transact_with_result(
    connection: &mut Connection,
    shown_palette: &mut (Option<u64>, bool),
    request: Request,
    tx: &SyncSender<Event>,
) -> Result<TransactionResult, Error> {
    let gameplay = tor_client_ascii::new_play_command(&request).is_some();
    let mut pickup = match &request {
        Request::SetAutoPickup { policy, .. } => Some(policy.clone()),
        _ => None,
    };
    let auto_pickup_settings = pickup.is_some();
    let advancement_query = matches!(
        &request,
        Request::Command {
            command: tor_protocol::Command::Advancement { .. },
            ..
        }
    );
    let strike_query = matches!(
        &request,
        Request::Command {
            command: tor_protocol::Command::InspectStrikeSource { .. },
            ..
        }
    );
    let projectile_choices = matches!(
        &request,
        Request::Command {
            command: tor_protocol::Command::ProjectileChoices { .. },
            ..
        }
    );
    let weapon_preview = matches!(
        &request,
        Request::Command {
            command: tor_protocol::Command::PreviewAbilityWeapon { .. },
            ..
        }
    );
    let id = connection.request(request).await?;
    if projectile_choices {
        publish(tx, Event::ProjectileChoicesSent(id.clone()))?;
    }
    if weapon_preview {
        publish(tx, Event::WeaponPreviewSent(id.clone()))?;
    }
    if advancement_query {
        publish(tx, Event::AdvancementQuerySent(id.clone()))?;
    }
    if strike_query {
        publish(tx, Event::StrikeQuerySent(id.clone()))?;
    }
    let mut refresh_preview = weapon_preview || projectile_choices;
    let mut pending = tor_client_common::PendingRequest::new(id.clone());
    let mut reply = TransactionResult::default();
    timeout(Duration::from_secs(10), async {
        loop {
            let message = next(connection, shown_palette, tx).await?;
            reply.observed |= connection.completed_observation_request(&id, &message);
            let completion = pending.observe(connection, &message);
            let complete = completion.is_some();
            if let Some(tor_client_common::RequestCompletion::Reply(
                tor_client_common::ConfirmedReply::Receipt(receipt),
            )) = completion.as_ref()
            {
                if gameplay || matches!(receipt, tor_protocol::RequestReceipt::Admitted { .. }) {
                    publish(tx, Event::Admission((*receipt).clone()))?;
                }
            }
            let unknown = matches!(completion, Some(tor_client_common::RequestCompletion::Unknown));
            let stale_preview = refresh_preview && complete && matches!(&message, ServerMessage::Error {
                code: ErrorCode::StaleRevision | ErrorCode::StaleContext | ErrorCode::WrongBranch, ..
            });
            let settings_reply = auto_pickup_settings && match &message {
                ServerMessage::Ack { request_id, .. }
                | ServerMessage::Error { request_id: Some(request_id), .. } => request_id == &id,
                _ => false,
            };
            if !settings_reply {
                present(message, tx)?;
            }
            if let (Some(policy), Some(result)) = (&pickup, completion) {
                if present_auto_pickup_result(result, policy, tx)? {
                    reply.pickup = pickup.take();
                }
            }
            if stale_preview {
                refresh_preview = false;
                let id = connection.request(Request::Snapshot).await?;
                pending = tor_client_common::PendingRequest::new(id);
                publish(tx, Event::Status("Observation changed; refreshing before you choose the exact action again.".into()))?;
                continue;
            }
            if unknown && !auto_pickup_settings {
                publish(tx, Event::Status("State resynchronized; the previous request may have completed. Inspect history before retrying.".into()))?;
            }
            if complete { return Ok::<(), Error>(()); }
        }
    })
    .await
    .map_err(|_| "Response timed out; the last request may have committed")??;
    Ok(reply)
}

fn present_auto_pickup_result(
    result: tor_client_common::RequestCompletion<'_>,
    policy: &AutoPickupPolicy,
    tx: &SyncSender<Event>,
) -> Result<bool, Error> {
    use tor_client_common::{ConfirmedReply, RequestCompletion};
    let event = match result {
        RequestCompletion::Reply(ConfirmedReply::Receipt(
            tor_protocol::RequestReceipt::Immediate { entry_id: None, .. },
        )) => {
            publish(tx, Event::PickupApplied(policy.clone()))?;
            return Ok(true);
        }
        RequestCompletion::Reply(ConfirmedReply::Rejected { code, message }) => {
            let reason = match code {
                ErrorCode::StaleRevision | ErrorCode::StaleContext | ErrorCode::WrongBranch => {
                    "The game changed. Try again.".into()
                }
                _ => tor_client_ascii::plain_error(*code, message),
            };
            Event::Refused(format!("Auto-pickup settings were not applied. {reason}"))
        }
        _ => Event::Refused("Could not confirm that auto-pickup settings were applied.".into()),
    };
    publish(tx, event)?;
    Ok(false)
}

fn present(message: ServerMessage, tx: &SyncSender<Event>) -> Result<(), Error> {
    match message {
        ServerMessage::ProjectileChoices {
            context,
            request_id,
            page,
        } => publish(
            tx,
            Event::ProjectileChoices {
                context,
                request_id,
                page,
            },
        ),
        ServerMessage::AbilityWeaponPreview {
            context,
            request_id,
            preview,
        } => publish(
            tx,
            Event::AbilityWeaponPreview {
                context,
                request_id,
                preview,
            },
        ),
        ServerMessage::AdvancementPage {
            context,
            request_id,
            page,
        } => publish(
            tx,
            Event::AdvancementPage {
                context,
                request_id,
                page,
            },
        ),
        ServerMessage::Update { update } => publish(tx, Event::Update(update)),
        ServerMessage::Snapshot { snapshot, .. } => publish(tx, Event::Snapshot(snapshot)),
        ServerMessage::Ack {
            receipt: tor_protocol::RequestReceipt::Admitted { .. },
            ..
        } => Ok(()),
        ServerMessage::Ack {
            receipt: tor_protocol::RequestReceipt::Immediate { .. },
            ..
        } => publish(tx, Event::Status("Done.".into())),
        ServerMessage::Error { code, message, .. } => publish(
            tx,
            Event::Refused(tor_client_ascii::plain_error(code, &message)),
        ),
        ServerMessage::History { page, .. } => {
            publish(tx, Event::History(page))?;
            publish(tx, Event::Status("History loaded.".into()))
        }
        ServerMessage::Discoveries { rows, .. } => publish(tx, Event::Discoveries(rows)),
        ServerMessage::CreatureCatalog { page, .. } => publish(tx, Event::CreatureCatalog(page)),
        ServerMessage::WizardReport { report, .. } => publish(tx, Event::WizardReport(report)),
        ServerMessage::CombatDiagnostics { report, .. } => {
            publish(tx, Event::CombatDiagnostics(report))
        }
        ServerMessage::CreatureStrikePage {
            context,
            request_id,
            page,
        } => publish(
            tx,
            Event::CreatureStrikePage {
                context,
                request_id,
                page,
            },
        ),
        ServerMessage::CreatureInspection { report, .. } => {
            publish(tx, Event::CreatureInspection(report))
        }
        ServerMessage::Welcome { .. } => Err("Unexpected repeated welcome".into()),
        ServerMessage::SnapshotPart { .. } => Err("Unexpected unassembled snapshot part".into()),
        // `next` already forwarded the current palette, including stale changes.
        ServerMessage::Palette { .. }
        | ServerMessage::MapPage { .. }
        | ServerMessage::RogueReport { .. }
        | ServerMessage::CommandReceipt { .. }
        | ServerMessage::SavedMappings { .. }
        | ServerMessage::ChartPage { .. } => Ok(()),
        // Input permissions arrive through ordered readiness updates.
        ServerMessage::Waiting { .. }
        | ServerMessage::AttachmentUpload { .. }
        | ServerMessage::AttachmentData { .. } => Ok(()),
    }
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
