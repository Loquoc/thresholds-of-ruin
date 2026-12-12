//! Connection envelopes, requests, stream updates and server replies.
use super::*;

/// Static limits and enabled features of this authenticated server. Available capacity is not
/// advertised: it can change between welcome and the next request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerCapabilities {
    pub max_request_bytes: u32,
    pub max_response_bytes: u32,
    pub max_retained_state_bytes: u32,
    pub max_snapshot_bytes: u32,
    pub max_connections: u32,
    pub max_history_page_entries: u32,
    /// This player account can attach to the owner of a scored Rogue run.
    pub rogue_scoring: bool,
}

impl ServerCapabilities {
    /// Advertise native protocol bounds with the host's response and connection limits.
    pub fn new(max_response_bytes: u32, max_connections: u32) -> Self {
        Self {
            max_request_bytes: crate::MAX_REQUEST_BYTES as u32,
            max_response_bytes,
            max_retained_state_bytes: crate::MAX_STATE_BYTES as u32,
            max_snapshot_bytes: crate::MAX_SNAPSHOT_BYTES as u32,
            max_connections,
            max_history_page_entries: MAX_HISTORY_PAGE as u32,
            rogue_scoring: false,
        }
    }

    /// Reject unsupported or nonsensical limits before attaching an actor.
    pub fn is_valid(self) -> bool {
        self.max_request_bytes > 0
            && self.max_request_bytes <= crate::MAX_REQUEST_BYTES as u32
            && self.max_response_bytes > 0
            && self.max_response_bytes <= crate::MAX_RESPONSE_BYTES as u32
            && self.max_retained_state_bytes > 0
            && self.max_retained_state_bytes <= crate::MAX_STATE_BYTES as u32
            && self.max_snapshot_bytes >= self.max_retained_state_bytes
            && self.max_snapshot_bytes <= crate::MAX_SNAPSHOT_BYTES as u32
            && self.max_connections > 0
            && self.max_history_page_entries > 0
            && self.max_history_page_entries <= MAX_HISTORY_PAGE as u32
    }
}

/// Server-granted session authority; never selected by the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessRole {
    Player,
    Spectator,
    Wizard,
}

impl AccessRole {
    /// Only explicitly enumerated reads are available to spectators. New requests
    /// stay denied until their disclosure and side effects have been reviewed.
    pub fn permits(self, request: &Request) -> bool {
        matches!(self, Self::Player | Self::Wizard)
            || matches!(
                request,
                Request::Attach { .. }
                    | Request::Snapshot
                    | Request::Observe
                    | Request::Palette
                    | Request::Map { .. }
                    | Request::Chart { .. }
                    | Request::SavedMappings { .. }
                    | Request::Discoveries
                    | Request::History { .. }
                    | Request::HistoryBranch { .. }
                    | Request::ReadAttachment { .. }
            )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientMessage {
    Hello {
        protocol: u32,
        token: String,
        frontend: String,
    },
    Request {
        request_id: String,
        request: Box<Request>,
    },
}

/// Owner-selectable categories; default off, scoped to the current control lease.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoPickupPolicy {
    #[serde(deserialize_with = "read_auto_pickup_categories")]
    pub categories: Vec<crate::ItemClass>,
    pub recover_own: bool,
}

pub const MAX_AUTO_PICKUP_CATEGORIES: usize = 14;

fn read_auto_pickup_categories<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::ItemClass>, D::Error> {
    crate::bounded::bounded::<D, crate::ItemClass, MAX_AUTO_PICKUP_CATEGORIES>(d)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    BeginAttachment {
        context: InputContext,
        branch: BranchId,
        anchor: Anchor,
        metadata: AttachmentMetadata,
    },
    AttachmentChunk {
        upload_id: String,
        offset: u32,
        data: String,
    },
    CommitAttachment {
        upload_id: String,
    },
    AbortAttachment {
        upload_id: String,
    },
    ReadAttachment {
        entry: EntryId,
        index: u16,
        offset: u32,
    },
    /// Resume autonomous recovery after fresh controller input; never starts a new action.
    Continue,
    /// Acknowledged only after all earlier accepted records are durable.
    Save,
    HistoryBranch {
        branch: BranchId,
        before: Option<EntryId>,
        limit: u16,
    },
    Attach {
        actor: ActorId,
    },
    AcquireControl,
    ReleaseControl,
    /// Change non-gameplay preferences without a turn or a durable command.
    SetAutoPickup {
        context: InputContext,
        branch: BranchId,
        #[serde(with = "crate::integers::unsigned")]
        revision: u64,
        policy: AutoPickupPolicy,
    },
    Snapshot,
    /// Request a fresh visual snapshot without resetting attachment or input authority.
    Observe,
    /// Read-only appearances owned by the attached actor.
    Map {
        query: crate::MapQuery,
    },
    /// Read-only immutable chart pages owned by the attached view, never actions.
    Chart {
        query: crate::chart_pages::ChartQuery,
    },
    /// List the retained surveys for this exact attached observation.
    SavedMappings {
        query: crate::chart_pages::SavedMappingQuery,
    },
    /// Find an accepted command by its original request ID in this caller's namespace.
    CommandReceipt {
        command_request_id: String,
    },
    /// Read one immutable report section for this player's current terminal run.
    RogueReport {
        stream: StreamContext,
        branch: BranchId,
        query: RogueReportSection,
    },
    /// Read-only appearance mappings learned by the attached actor.
    Discoveries,
    /// The whole current palette, as after attaching.
    Palette,
    Command {
        context: InputContext,
        branch: BranchId,
        command: Command,
    },
    History {
        before: Option<EntryId>,
        limit: u16,
    },
}

/// The disclosed attachment and authority generation used to build a command.
/// A retry still names its original context; receipt lookup precedes freshness.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputContext {
    pub stream: StreamContext,
    #[serde(with = "crate::integers::unsigned")]
    pub readiness_revision: u64,
}

/// Disclosed attachment state when a reply was published. Receipt identity can
/// belong to an earlier branch; it must never substitute for this current context.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReplyContext {
    pub snapshot: SnapshotId,
    pub input: InputContext,
    pub actor: ActorId,
    pub branch: BranchId,
    pub cursor: StreamCursor,
    #[serde(with = "crate::integers::unsigned")]
    pub revision: u64,
}
impl<'de> Deserialize<'de> for ReplyContext {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            snapshot: SnapshotId,
            input: InputContext,
            actor: ActorId,
            branch: BranchId,
            cursor: StreamCursor,
            #[serde(with = "crate::integers::unsigned")]
            revision: u64,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            snapshot: fields.snapshot,
            input: fields.input,
            actor: fields.actor,
            branch: fields.branch,
            cursor: fields.cursor,
            revision: fields.revision,
        })
    }
}

/// Transport failures have no host ordering boundary. Host errors distinguish
/// an attachment not yet established from an existing disclosed attachment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ErrorScope {
    Transport {},
    Unattached {},
    Attached { context: ReplyContext },
}

/// Authoritative input permissions for one attachment. The revision is
/// independent of observation revisions and simulation time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Readiness {
    #[serde(with = "crate::integers::unsigned")]
    pub revision: u64,
    pub admission: bool,
    pub resume: Vec<IntentionId>,
    pub cancel: Vec<IntentionId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub context: StreamContext,
    pub readiness: Readiness,
    pub intentions: Vec<IntentionStatus>,
    pub travel: Option<TravelStatus>,
    pub actor: ActorId,
    pub branch: BranchId,
    pub cursor: StreamCursor,
    /// Immutable disclosed state; shared ownership does not change its wire shape.
    pub state: Arc<StateView>,
    pub has_control: bool,
    pub history: HistoryPage,
}

impl Snapshot {
    pub fn reply_context(&self) -> ReplyContext {
        ReplyContext {
            snapshot: self.state.snapshot.clone(),
            input: InputContext {
                stream: self.context.clone(),
                readiness_revision: self.readiness.revision,
            },
            actor: self.actor,
            branch: self.branch.clone(),
            cursor: self.cursor,
            revision: self.state.revision,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UpdateBody {
    /// Ordered event-time facts, independent of visual snapshot publication.
    Outcome {
        visual_changed: bool,
        facts: crate::OutcomeFacts,
        event: Option<Box<HistoryEntry>>,
    },
    Readiness {
        readiness: Readiness,
    },
    Intention {
        status: IntentionStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failure: Option<IntentionFailure>,
    },
    Travel {
        status: TravelStatus,
        entry: Option<Box<HistoryEntry>>,
        /// Live-only explanation for the attachment whose journey just stopped.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        obstruction: Option<TravelObstruction>,
    },
    Observation {
        /// One immutable observation may be retained by multiple readers.
        state: Arc<StateView>,
        event: Option<Box<HistoryEntry>>,
    },
    /// The next observation as changes to the previous one on this stream.
    ObservationDelta {
        base: crate::ObservationBase,
        state: Box<crate::StateDelta>,
        event: Option<Box<HistoryEntry>>,
    },
    Annotation {
        entry: Box<HistoryEntry>,
    },
    Control {
        has_control: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamUpdate {
    pub context: StreamContext,
    pub actor: ActorId,
    pub branch: BranchId,
    pub cursor: StreamCursor,
    pub body: UpdateBody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Unauthorized,
    VersionMismatch,
    InvalidRequest,
    /// Capacity is exhausted; the affected admission or execution has not committed.
    ResourceLimit,
    NotAttached,
    AlreadyAttached,
    ControlTaken,
    NotController,
    StaleRevision,
    StaleContext,
    WrongBranch,
    RequestConflict,
    InvalidAnchor,
    InvalidAnnotation,
    InvalidAction,
    StorageFailure,
    InvalidArchive,
    /// The actor is still on a journey; only the server ends one.
    ActorBusy,
    /// Saving is behind schedule: the requested save stays queued and becomes
    /// durable when the writer catches up, but it is not durable yet.
    SaveBehind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    AttachmentUpload {
        context: ReplyContext,
        request_id: String,
        upload_id: String,
        next_offset: u32,
    },
    AttachmentData {
        context: ReplyContext,
        request_id: String,
        entry: EntryId,
        index: u16,
        metadata: AttachmentMetadata,
        offset: u32,
        data: String,
    },
    #[serde(deserialize_with = "crate::projectile_choices::read_reply")]
    ProjectileChoices {
        context: ReplyContext,
        request_id: String,
        page: Box<crate::ProjectileChoicePage>,
    },
    #[serde(deserialize_with = "crate::weapon_preview::read_reply")]
    AbilityWeaponPreview {
        context: ReplyContext,
        request_id: String,
        preview: Box<crate::AbilityWeaponPreview>,
    },
    #[serde(deserialize_with = "crate::map_pages::read_page_reply")]
    MapPage {
        context: ReplyContext,
        request_id: String,
        page: Box<crate::MapPage>,
    },
    #[serde(deserialize_with = "crate::chart_pages::read_page_reply")]
    ChartPage {
        context: ReplyContext,
        request_id: String,
        page: Box<crate::chart_pages::ChartPage>,
    },
    #[serde(deserialize_with = "crate::chart_pages::saved_mappings::read_reply")]
    SavedMappings {
        context: ReplyContext,
        request_id: String,
        catalog: Box<crate::chart_pages::SavedMappingCatalog>,
    },
    RogueReport {
        context: ReplyContext,
        request_id: String,
        payload: Box<RogueReportPayload>,
    },
    /// No receipt is disclosed for an unknown or out-of-scope command.
    CommandReceipt {
        context: ReplyContext,
        request_id: String,
        receipt: Option<RequestReceipt>,
    },
    Discoveries {
        context: ReplyContext,
        request_id: String,
        #[serde(deserialize_with = "read_item_discoveries")]
        rows: Vec<ItemDiscoveryView>,
    },
    #[serde(deserialize_with = "crate::creature_catalog::read_reply")]
    CreatureCatalog {
        context: ReplyContext,
        request_id: String,
        page: Box<crate::CreatureCatalogPage>,
    },
    #[serde(deserialize_with = "crate::wizard_report::read_reply")]
    WizardReport {
        context: ReplyContext,
        request_id: String,
        report: Box<crate::WizardReport>,
    },
    #[serde(deserialize_with = "crate::advancement::read_page_reply")]
    AdvancementPage {
        context: ReplyContext,
        request_id: String,
        page: Box<crate::AdvancementPage>,
    },
    Welcome {
        protocol: u32,
        capabilities: ServerCapabilities,
        user: String,
        actors: Vec<ActorId>,
        role: AccessRole,
    },
    Snapshot {
        request_id: String,
        snapshot: Box<Snapshot>,
    },
    /// One ordered part of a bounded logical snapshot. No part grants authority.
    SnapshotPart {
        part: Box<crate::SnapshotPart>,
    },
    Update {
        update: Box<StreamUpdate>,
    },
    Ack {
        context: ReplyContext,
        request_id: String,
        receipt: RequestReceipt,
    },
    CombatDiagnostics {
        context: ReplyContext,
        request_id: String,
        report: Box<crate::CombatDiagnosticsView>,
    },
    CreatureStrikePage {
        context: ReplyContext,
        request_id: String,
        page: Box<crate::CreatureStrikePage>,
    },
    CreatureInspection {
        context: ReplyContext,
        request_id: String,
        report: Box<crate::CreatureInspectionView>,
    },
    History {
        context: ReplyContext,
        request_id: String,
        page: HistoryPage,
    },
    Error {
        scope: ErrorScope,
        request_id: Option<String>,
        code: ErrorCode,
        message: String,
    },
    /// The assets a client may need soon, revisioned independently of
    /// observations. `request_id` answers a palette request.
    Palette {
        context: ReplyContext,
        request_id: Option<String>,
        palette: PaletteUpdate,
    },
    /// Play has stopped and needs input; says whose. Sent each time a run
    /// stops, after the updates it sent, and again after a snapshot.
    Waiting {
        on: Waiting,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDiscoveryView {
    pub appearance: String,
    pub name: String,
}

pub const MAX_ITEM_DISCOVERIES: usize = 4096;

pub(crate) fn read_item_discoveries<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<ItemDiscoveryView>, D::Error> {
    crate::bounded::bounded::<D, ItemDiscoveryView, MAX_ITEM_DISCOVERIES>(d)
}

impl ServerMessage {
    pub fn reply_context(&self) -> Option<&ReplyContext> {
        match self {
            Self::AttachmentUpload { context, .. }
            | Self::AttachmentData { context, .. }
            | Self::ProjectileChoices { context, .. }
            | Self::AbilityWeaponPreview { context, .. }
            | Self::MapPage { context, .. }
            | Self::ChartPage { context, .. }
            | Self::SavedMappings { context, .. }
            | Self::RogueReport { context, .. }
            | Self::CommandReceipt { context, .. }
            | Self::Discoveries { context, .. }
            | Self::CreatureCatalog { context, .. }
            | Self::WizardReport { context, .. }
            | Self::AdvancementPage { context, .. }
            | Self::Ack { context, .. }
            | Self::History { context, .. }
            | Self::CreatureInspection { context, .. }
            | Self::CreatureStrikePage { context, .. }
            | Self::CombatDiagnostics { context, .. }
            | Self::Palette { context, .. }
            | Self::Error {
                scope: ErrorScope::Attached { context },
                ..
            } => Some(context),
            _ => None,
        }
    }
}

/// What stopped play is waiting for, as seen by one client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waiting {
    /// This client's actor is next, and this client controls it: its move.
    You,
    /// An actor another client controls is next.
    Others,
    /// A character no client controls is next, until someone takes control.
    Unclaimed,
    /// AI play is paused until a controller acts or sends `continue`.
    Paused,
    /// Nothing can act: no actor is next, or none a client controls is alive.
    Stopped,
}

/// Asset identifiers the attached actor may soon see, forecast from the
/// themes of the regions near it, never from what's in them. Attaching
/// (and a palette request) sends the whole palette; later changes are
/// deltas against the previous revision. Nothing is acknowledged, and it's
/// recomputed after a restart rather than saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteUpdate {
    #[serde(with = "crate::integers::unsigned")]
    pub revision: u64,
    pub body: PaletteBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaletteBody {
    Full {
        assets: std::collections::BTreeSet<String>,
    },
    /// Changes from revision `base`.
    Delta {
        #[serde(with = "crate::integers::unsigned")]
        base: u64,
        added: std::collections::BTreeSet<String>,
        removed: std::collections::BTreeSet<String>,
    },
}

/// Session travel state contains no planned route or undisclosed geometry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TravelStatus {
    pub id: EntryId,
    pub destination: String,
    #[serde(with = "crate::integers::unsigned")]
    pub completed_steps: u64,
    pub phase: TravelPhase,
}
/// An authoritative cause safe to disclose to the traveller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TravelObstruction {
    ClosedDoor,
}

impl TravelObstruction {
    pub fn description(self) -> &'static str {
        match self {
            Self::ClosedDoor => "a closed door blocks the way",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TravelPhase {
    Active,
    Arrived,
    Blocked,
    Hazard,
    DecisionRequired,
    ControlLost,
    WorldChanged,
    Failed,
}

#[cfg(test)]
mod auto_pickup_tests {
    use super::*;

    #[test]
    fn auto_pickup_policy_decodes_with_a_bounded_category_list() {
        let rows = serde_json::json!([
            "misc",
            "weapon",
            "armor",
            "potion",
            "food",
            "corpse",
            "tool",
            "amulet",
            "ring",
            "scroll",
            "spellbook",
            "wand",
            "coin",
            "gem"
        ]);
        let mut value = serde_json::json!({"categories": rows, "recover_own": true});
        let accepted: AutoPickupPolicy = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(accepted.categories.len(), MAX_AUTO_PICKUP_CATEGORIES);
        assert!(accepted.recover_own);
        assert_eq!(serde_json::to_value(accepted).unwrap(), value);

        value["categories"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("food"));
        assert!(serde_json::from_value::<AutoPickupPolicy>(value).is_err());
        assert!(
            serde_json::from_value::<AutoPickupPolicy>(serde_json::json!({
                "categories": ["not_a_category"], "recover_own": false
            }))
            .is_err()
        );
    }
}
