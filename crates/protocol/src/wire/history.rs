//! History entries, annotations and attachments.
use super::*;

pub const MAX_NOTE_BYTES: usize = 4096;
pub const MAX_HISTORY_PAGE: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    #[default]
    Private,
    Actor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationCategory {
    #[default]
    Note,
    Bookmark,
    Explanation,
}

/// This input type intentionally has no Backend variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientSource {
    #[default]
    User,
    Frontend,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Author {
    User { user: String },
    Frontend { user: String, component: String },
    Backend { component: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Anchor {
    /// An issued visual snapshot, normalized to its exact causal state by the host.
    State { snapshot: SnapshotId },
    /// An accessible action/event pair or an earlier annotation.
    Entry { id: EntryId },
}

/// Save-owned capture format. Bytes are never interpreted as game authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentMediaType {
    Png,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AttachmentMetadata {
    pub media_type: AttachmentMediaType,
    pub byte_len: u32,
    pub sha256: String,
}
pub const MAX_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TEXT_ATTACHMENT_BYTES: usize = 1024 * 1024;
pub const ATTACHMENT_CHUNK_BYTES: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    EscapeStarted {
        hold: HoldTarget,
    },
    AbilityStarted {
        ability: crate::ContentRef,
        target: ActorTarget,
    },
    PreparationPaused,
    ItemStarted {
        action: Action,
    },
    DoorChanged {
        door: DoorTarget,
        open: bool,
    },
    Moved {
        direction: Direction,
    },
    /// The actor deliberately took the scenario's exit, such as climbing out
    /// of the dungeon. Scripts decide what that means. An empty struct, so a
    /// stray field such as the old `item` is refused.
    Escaped {},
    Crumbled {
        item: ItemTarget,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    Taken {
        item: ItemTarget,
        result: ItemTarget,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    Dropped {
        item: ItemTarget,
        result: ItemTarget,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    BatchTransferred {
        effects: crate::ItemTransferEffects,
    },
    Waited,
    /// The actor returned to its home plane.
    PlaneReturned,
}

/// Typed content of an actor-scoped History entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HistoryContent {
    /// A disclosed perception without access to the action that triggered it.
    Narration {},
    /// Backend narration disclosed to the designated recipient for this actor.
    PrivateNarration {
        recipient: String,
    },
    PlaceRenamed {
        key: String,
        name: String,
    },
    Travel {
        destination: String,
    },
    /// Validated development inputs, never arbitrary world-state edits.
    Wizard {
        summary: String,
        rewind: bool,
    },
    Action {
        action: Action,
        event: Box<Event>,
    },
    Annotation {
        anchor: Anchor,
        category: AnnotationCategory,
        text: String,
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            deserialize_with = "crate::attachments::read_metadata_list"
        )]
        attachments: Vec<AttachmentMetadata>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: EntryId,
    pub branch: BranchId,
    pub actor: ActorId,
    #[serde(with = "crate::integers::unsigned")]
    pub tick: u64,
    pub author: Author,
    pub audience: Audience,
    pub content: HistoryContent,
    /// Literal actor-scoped wording captured at the committed action boundary.
    /// A history query must not project it again against current senses.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_history_narration"
    )]
    pub narration: Vec<String>,
}

pub const MAX_HISTORY_NARRATION_LINES: usize = 16;

pub fn valid_history_narration_line(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= crate::user_message::MAX_USER_MESSAGE_SEGMENT_BYTES
        && !text.chars().any(char::is_control)
}

pub(crate) fn read_history_narration<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<String>, D::Error> {
    let lines = crate::bounded::bounded::<D, String, MAX_HISTORY_NARRATION_LINES>(d)?;
    if !lines.iter().all(|line| valid_history_narration_line(line)) {
        return Err(serde::de::Error::custom("invalid history narration"));
    }
    Ok(lines)
}

impl HistoryEntry {
    pub fn visible_to(&self, actor: ActorId, user: &str) -> bool {
        if let HistoryContent::PrivateNarration { recipient } = &self.content {
            return self.actor == actor
                && self.audience == Audience::Private
                && matches!(self.author, Author::Backend { .. })
                && recipient == user;
        }
        self.actor == actor
            && (self.audience == Audience::Actor
                || match &self.author {
                    Author::User { user: owner } | Author::Frontend { user: owner, .. } => {
                        owner == user
                    }
                    Author::Backend { .. } => false,
                })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryPage {
    /// Oldest to newest, with private entries filtered before pagination.
    pub entries: Vec<HistoryEntry>,
    pub older_before: Option<EntryId>,
}
