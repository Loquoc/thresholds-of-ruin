//! The disclosed observation: the observer, places, actors and state.
use super::*;

/// Offset in the backend-resolved observer frame, never a world coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// A server-selected body variant. Absence means none was disclosed; it is
/// distinct from a creature with an explicit Neither variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceGender {
    Male,
    Female,
    Neither,
}

/// Disclosed cosmetic identity, shared by the creature and its remains.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatureAppearance {
    pub seed: crate::AppearanceSeed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gender: Option<AppearanceGender>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// What it visibly wears and holds; always empty for remains.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_worn"
    )]
    pub worn: Vec<WornView>,
}

/// At most one entry per equipment socket the rules allow a body.
pub const MAX_WORN: usize = 64;

/// One visibly worn or held item, disclosing no more than the item would lying
/// on the ground. Weapons and armour only: rings and other small things are
/// never sent. An empty list means nothing is disclosed, not that the body is
/// bare. Entries arrive in canonical slot order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WornView {
    /// The rules' slot, such as "body_armor" or "weapon".
    pub slot: String,
    /// Which of the body's sockets of that slot, in anatomy order.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub occurrence: u8,
    pub class: ItemClass,
    /// The item's unidentified look.
    pub appearance: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// A weapon that shoots, such as a bow, as its shape shows. Thrown
    /// weapons are not marked, since they serve in hand too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ranged: bool,
}
pub(crate) fn is_zero(value: &u8) -> bool {
    *value == 0
}
pub(crate) fn read_worn<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<WornView>, D::Error> {
    crate::bounded::bounded::<D, WornView, MAX_WORN>(d)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorView {
    /// True while powered flight holds the body clear of supporting terrain.
    #[serde(default, skip_serializing_if = "is_false")]
    pub airborne: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance_seed: Option<crate::AppearanceSeed>,
    /// Assigned variant for a genuine revealed body, not for apparent figures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gender: Option<AppearanceGender>,
    /// Empty when nothing names it. The observer's own body is the actor
    /// whose id is `Observation::self_target`; clients say who that is.
    #[serde(default)]
    pub name: String,
    /// Authored appearance; empty when none is authored.
    #[serde(default)]
    pub description: String,
    pub id: ActorTarget,
    pub position: Position,
    /// The asset a client draws it with, from its palette. Absent when the
    /// scenario names none; clients then fall back to their own look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// What it visibly wears and holds, the same on every cell of its body.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_worn"
    )]
    pub worn: Vec<WornView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceView {
    pub key: String,
    /// The name the character knows the place by.
    pub name: String,
    /// Where that name came from: clients may leave invented ones unsaid.
    pub origin: PlaceNameOrigin,
}

/// Where a remembered place's name came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceNameOrigin {
    /// A mnemonic the game made up when the place was first seen.
    Invented,
    /// The scenario's name for the place, learned on seeing it.
    Authored,
    /// The player's own name for it.
    Player,
}

/// Own-body sensations only; never includes hidden field geometry or other bodies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionView {
    /// True while powered flight holds the body clear of supporting terrain.
    #[serde(default, skip_serializing_if = "is_false")]
    pub airborne: bool,
    #[serde(with = "crate::integers::signed_triple")]
    pub velocity: [i64; 3],
    pub units_per_cell: u32,
    pub displaced: bool,
    pub impacted: bool,
}

/// Type and expertise facts for a recognized carried item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownItemUse {
    pub item: ItemTarget,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_item_classes"
    )]
    pub identifies: Vec<ItemClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub throw_range: Option<ProjectileRangeView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_range: Option<ProjectileRangeView>,
}

/// An identified physical floor or carried item's last disclosed count, not a live reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RememberedChargeFact {
    pub item: ItemTarget,
    pub charges: u16,
}

pub const MAX_REMEMBERED_CHARGE_FACTS: usize = 4096;

pub(crate) fn read_remembered_charge_facts<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<RememberedChargeFact>, D::Error> {
    crate::bounded::bounded::<_, RememberedChargeFact, MAX_REMEMBERED_CHARGE_FACTS>(d)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    /// Scenario-authored name of the observer's current level, never a region ID.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_level_name"
    )]
    pub level_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_item_uses: Vec<KnownItemUse>,
    /// Owner-only facts keyed once per physical item, even if it has several rows.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_remembered_charge_facts"
    )]
    pub remembered_charge_facts: Vec<RememberedChargeFact>,
    /// Read-only chart catalog; never sight, ordinary map memory or action offers.
    #[serde(deserialize_with = "crate::chart_pages::read_summaries")]
    pub charts: Vec<crate::chart_pages::ChartSummary>,
    /// Own appearance is disclosed even when the body is outside the eye scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_appearance: Option<CreatureAppearance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interactions: Option<InteractionView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<CombatView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionView>,
    pub places: Vec<PlaceView>,
    pub actor: ActorId,
    /// Own-body entity reference; attachment actor IDs are routing identities.
    pub self_target: ActorTarget,
    #[serde(deserialize_with = "read_linked_holds")]
    pub linked_holds: Vec<LinkedHold>,
    /// Complete currently observed sustained effects. Omission ends observation,
    /// not necessarily the world effect. Empty is an authoritative empty list.
    #[serde(
        deserialize_with = "crate::bounded::bounded::<_, PublicEffectView, MAX_PUBLIC_EFFECTS>"
    )]
    pub public_effects: Vec<PublicEffectView>,
    #[serde(with = "crate::integers::unsigned")]
    pub tick: u64,
    pub position: Position,
    pub visible_cells: Vec<CellView>,
    pub ground_items: Vec<GroundItemView>,
    pub inventory: Vec<ItemView>,
    pub visible_actors: Vec<ActorView>,
    pub ready: bool,
    /// The observer's plane and its echoes of other planes; absent in games
    /// without planes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<crate::PlaneView>,
    /// Disclosed atmospheric defaults and procedural decoration rules for the
    /// observer's current area; absent in unstyled areas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<crate::AtmosphereView>,
    /// Bounded table of distinct area styles referenced by `CellView::style`
    /// across currently visible cells (supports multi-zone views across doorways
    /// and breaches without leaking unseen regions).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cell_styles: Vec<crate::AtmosphereView>,
}

impl Observation {
    /// Resolve the effective atmosphere for one visible cell. When `cell_styles`
    /// is populated, `cell.style == None` explicitly means an unstyled region
    /// and returns `None` instead of borrowing the observer's current room style.
    pub fn cell_atmosphere(&self, cell: &CellView) -> Option<&crate::AtmosphereView> {
        if let Some(idx) = cell.style {
            self.cell_styles.get(idx as usize)
        } else if self.cell_styles.is_empty() {
            self.atmosphere.as_ref()
        } else {
            None
        }
    }

    /// Resolve the effective atmosphere for one visible face of a cell.
    /// A sparse `FaceOverrideView::style` takes precedence over `cell.style`
    /// so shared dividing walls carry each room's biome on its own side.
    pub fn face_atmosphere(&self, cell: &CellView, face: u8) -> Option<&crate::AtmosphereView> {
        if let Some(idx) = cell
            .face_overrides
            .iter()
            .find(|ov| ov.face == face)
            .and_then(|ov| ov.style)
        {
            return self.cell_styles.get(idx as usize);
        }
        self.cell_atmosphere(cell)
    }
}

/// The display and authoring limits are shared so a valid package cannot put an
/// invalid label in a snapshot or delta.
pub fn valid_level_name(value: &str) -> bool {
    !value.is_empty()
        && value == value.trim()
        && value.len() <= 80
        && !value.chars().any(char::is_control)
}

pub(crate) fn read_level_name<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<String>, D::Error> {
    let name = Option::<String>::deserialize(d)?;
    if name
        .as_deref()
        .is_some_and(|value| !valid_level_name(value))
    {
        return Err(serde::de::Error::custom("invalid level name"));
    }
    Ok(name)
}

pub const MAX_LINKED_HOLDS: usize = 128;

/// A personal escape offer, separate from timed standalone conditions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedHold {
    pub target: HoldTarget,
    /// Present only when ordinary sight already discloses this holder.
    pub holder: Option<ActorTarget>,
}
impl<'de> Deserialize<'de> for LinkedHold {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            target: HoldTarget,
            #[serde(deserialize_with = "required_option")]
            holder: Option<ActorTarget>,
        }
        let Fields { target, holder } = crate::bounded::named_map(d)?;
        Ok(Self { target, holder })
    }
}
pub(crate) fn read_linked_holds<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<LinkedHold>, D::Error> {
    crate::bounded::bounded::<D, LinkedHold, MAX_LINKED_HOLDS>(d)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateView {
    pub snapshot: SnapshotId,
    pub wizard_game: bool,
    #[serde(with = "crate::integers::unsigned")]
    pub revision: u64,
    pub observation: Observation,
}
