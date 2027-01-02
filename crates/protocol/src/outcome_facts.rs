//! Ordered presentation facts captured from already-disclosed views. These are
//! historical descriptions, not targeting capabilities or input permissions.
use crate::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// Private causal receipt position used while capturing disclosed outcomes.
/// This is neither serialized nor exposed as a client-visible activity counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventProvenance {
    pub batch: u64,
    pub through: usize,
}

/// Every encoded fact/name consumes more than eight bytes. The wire byte limit
/// remains authoritative; this also bounds collection allocation during decode.
pub const MAX_OUTCOME_FACTS: usize = MAX_STATE_BYTES / 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeFacts {
    pub self_target: ActorTarget,
    /// Complete current disclosed progress; independent of narrated Status facts.
    #[serde(deserialize_with = "read_status")]
    pub status: Option<OutcomeStatusFacts>,
    #[serde(deserialize_with = "read_names")]
    pub actor_names: Vec<DisclosedActorName>,
    #[serde(deserialize_with = "read_facts")]
    pub facts: Vec<OutcomeFact>,
}
fn read_asset<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(d)
}
fn read_status<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<OutcomeStatusFacts>, D::Error> {
    Option::deserialize(d)
}
fn read_names<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<DisclosedActorName>, D::Error> {
    crate::bounded::bounded::<D, _, MAX_OUTCOME_FACTS>(d)
}
fn read_facts<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<OutcomeFact>, D::Error> {
    crate::bounded::bounded::<D, _, MAX_OUTCOME_FACTS>(d)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisclosedActorName {
    pub actor: ActorTarget,
    /// Canonical Common name: current nonempty name, then prior disclosed name.
    pub name: String,
    #[serde(deserialize_with = "read_asset")]
    pub asset: Option<String>,
    /// Text's current cosmetic referent, only when disclosed in this boundary.
    /// Absence must not present a historical fallback as current perception.
    #[serde(deserialize_with = "read_appearance")]
    pub current_disclosed_appearance: Option<DisclosedActorAppearance>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisclosedActorAppearance {
    pub name: String,
    #[serde(deserialize_with = "read_asset")]
    pub asset: Option<String>,
}
fn read_appearance<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<DisclosedActorAppearance>, D::Error> {
    Option::deserialize(d)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeNameFallback {
    Item,
    Object,
    Stairs,
    Door,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeName {
    /// The observer's item facts at commit, never authoritative item state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<ItemKnowledge>,
    /// Private transfer label captured at commit, not the actual charge balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_known_charges: Option<u16>,
    pub text: String,
    pub fallback: OutcomeNameFallback,
}
/// Authorized contents at the actor's feet when its move committed. No targeting
/// handles or undisclosed item identities are retained in this historical prose.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeUnderfoot {
    #[serde(deserialize_with = "read_underfoot_items")]
    pub items: Vec<OutcomeUnderfootItem>,
    pub feature: Option<OutcomeUnderfootFeature>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeUnderfootItem {
    pub name: String,
    /// Controller-disclosed facts captured when the move committed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<ItemKnowledge>,
    /// Last-known count for this physical item at the moment of the move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_known_charges: Option<u16>,
    #[serde(with = "crate::integers::unsigned")]
    pub quantity: u64,
}
/// A direction as a lower-case English word, as every client words it.
pub fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::North => "north",
        Direction::East => "east",
        Direction::South => "south",
        Direction::West => "west",
        Direction::NorthEast => "northeast",
        Direction::SouthEast => "southeast",
        Direction::SouthWest => "southwest",
        Direction::NorthWest => "northwest",
        Direction::Up => "up",
        Direction::Down => "down",
    }
}

/// Surface wear that was actually disclosed for this item.
pub fn disclosed_wear(knowledge: ItemKnowledge) -> impl Iterator<Item = &'static str> {
    [
        knowledge
            .condition
            .corrosion
            .filter(|&value| value > 0)
            .map(|_| "rusted"),
        knowledge
            .condition
            .armor_deterioration
            .filter(|&value| value > 0)
            .map(|_| "worn"),
    ]
    .into_iter()
    .flatten()
}

/// Format a label from disclosed facts only; callers supply the visible name.
pub fn disclosed_item_name(
    name: &str,
    knowledge: ItemKnowledge,
    charges: Option<u16>,
) -> Cow<'_, str> {
    let mut label = String::new();
    match knowledge.buc {
        BucStatus::Unknown => {}
        BucStatus::Uncursed => label.push_str("uncursed "),
        BucStatus::Cursed => label.push_str("cursed "),
    }
    for wear in disclosed_wear(knowledge) {
        label.push_str(wear);
        label.push(' ');
    }
    if knowledge.condition.protected == Some(true) {
        label.push_str("rust-protected ");
    }

    use std::fmt::Write as _;
    let enchantment = knowledge.enchantments;
    if let Some(armor) = enchantment.armor {
        let _ = write!(label, "+{armor} ");
    }
    match (enchantment.hit, enchantment.damage) {
        (Some(hit), Some(damage)) if hit == damage => {
            let _ = write!(label, "{hit:+} ");
        }
        (hit, damage) => {
            if let Some(hit) = hit {
                let _ = write!(label, "{hit:+} hit ");
            }
            if let Some(damage) = damage {
                let _ = write!(label, "{damage:+} damage ");
            }
        }
    }
    if let Some(potency) = enchantment.potency {
        let _ = write!(label, "{potency:+} potency ");
    }

    if label.is_empty() && charges.is_none() {
        return Cow::Borrowed(name);
    }
    label.push_str(name);
    if let Some(charges) = charges {
        let _ = write!(label, " [charges: {charges}]");
    }
    Cow::Owned(label)
}

/// Attach a remembered, not necessarily current, device charge count.
pub fn annotate_last_known_charges(mut label: String, charges: Option<u16>) -> String {
    use std::fmt::Write as _;
    if let Some(charges) = charges {
        let _ = write!(label, " [last known charges: {charges}]");
    }
    label
}

impl OutcomeName {
    pub fn physical(
        text: String,
        knowledge: ItemKnowledge,
        last_known_charges: Option<u16>,
    ) -> Self {
        Self {
            text,
            fallback: OutcomeNameFallback::Item,
            knowledge: (knowledge != ItemKnowledge::default()).then_some(knowledge),
            last_known_charges,
        }
    }

    pub fn bare(text: String, fallback: OutcomeNameFallback) -> Self {
        Self {
            text,
            fallback,
            knowledge: None,
            last_known_charges: None,
        }
    }

    pub fn bare_name(&self) -> &str {
        if self.text.trim().is_empty() {
            match self.fallback {
                OutcomeNameFallback::Object => "object",
                OutcomeNameFallback::Stairs => "stairs",
                _ => &self.text,
            }
        } else {
            &self.text
        }
    }

    /// Render item facts only after the recipient's disclosure has been applied.
    pub fn item_label(&self) -> String {
        let name = disclosed_item_name(self.bare_name(), self.knowledge.unwrap_or_default(), None);
        annotate_last_known_charges(name.into_owned(), self.last_known_charges)
    }

    pub fn clear_private_facts(&mut self) {
        self.knowledge = None;
        self.last_known_charges = None;
    }
}

impl OutcomeUnderfootItem {
    pub fn from_label(label: &OutcomeName, quantity: u64) -> Self {
        let name = label.bare_name().to_owned();
        Self {
            name,
            quantity,
            knowledge: label.knowledge,
            last_known_charges: label.last_known_charges,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum OutcomeUnderfootFeature {
    Object { name: String },
    StairsDown,
    StairsUp,
}
fn read_underfoot<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<OutcomeUnderfoot>, D::Error> {
    Option::deserialize(d)
}
fn read_underfoot_items<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<OutcomeUnderfootItem>, D::Error> {
    crate::bounded::bounded::<D, _, MAX_OUTCOME_FACTS>(d)
}
impl From<&Observation> for OutcomeUnderfoot {
    fn from(view: &Observation) -> Self {
        fn object_name(value: &ObjectPresentation) -> String {
            if !value.name.trim().is_empty() {
                return value.name.clone();
            }
            match value.kind {
                ObjectPresentationKind::Item { .. } => "object",
                ObjectPresentationKind::Stairs => "stairs",
            }
            .into()
        }
        let items = view
            .ground_items
            .iter()
            .filter(|item| item.position == view.position)
            .map(|item| {
                OutcomeUnderfootItem::from_label(
                    &ground_outcome_name(view, item),
                    item.item.quantity,
                )
            })
            .collect();
        let feature = view
            .visible_cells
            .iter()
            .find(|cell| cell.position == view.position)
            .and_then(|cell| {
                if let Some(value) = &cell.object_presentation {
                    Some(OutcomeUnderfootFeature::Object {
                        name: object_name(value),
                    })
                } else if cell.stairs_down {
                    Some(OutcomeUnderfootFeature::StairsDown)
                } else if cell.stairs_up {
                    Some(OutcomeUnderfootFeature::StairsUp)
                } else {
                    None
                }
            });
        Self { items, feature }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemWorkKind {
    Equip,
    Unequip,
    Drink,
    Eat,
    Read,
    Ignite,
    Extinguish,
    Zap,
}
impl ItemWorkKind {
    pub fn begin_line(self, item: &str) -> String {
        let verb = match self {
            Self::Equip => "equip",
            Self::Unequip => "remove",
            Self::Drink => "drink",
            Self::Eat => "eat",
            Self::Read => "read",
            Self::Ignite => "ignite",
            Self::Extinguish => "extinguish",
            Self::Zap => "zap",
        };
        format!("You begin to {verb} the {item}.")
    }

    pub fn from_action(action: &Action) -> Option<(Self, ItemTarget)> {
        Some(match action {
            Action::Equip { item, .. } => (Self::Equip, *item),
            Action::Unequip { item } => (Self::Unequip, *item),
            Action::Drink { item } => (Self::Drink, *item),
            Action::Eat { item } => (Self::Eat, *item),
            Action::Read { item } => (Self::Read, *item),
            Action::Ignite { item } => (Self::Ignite, *item),
            Action::Extinguish { item } => (Self::Extinguish, *item),
            Action::Zap { item, .. } => (Self::Zap, *item),
            _ => return None,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OutcomeWork {
    Attack,
    Ability {
        name: String,
    },
    Item {
        work: ItemWorkKind,
        name: Option<String>,
    },
    Action,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OutcomeWorkChange {
    Paused,
    Cancelled,
    Failed,
    Replaced { replacement: IntentionId },
}

/// The visible stance of another actor's public ability preparation. It is a
/// category only: never the ability identity, aim, remaining work or strike total.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityPosture {
    Melee,
    Ranged,
    Casting,
    Other,
}

/// What another actor's follow-through follows. It has no end tick: an
/// observer learns that recovery ended only when the actor next acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityFollowThrough {
    Strike,
    Cast,
}

/// A past-tense, category-only description of another visible actor's
/// activity. Positions are offsets in the update's observation frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActivityKind {
    /// A step between disclosed cells; an endpoint outside sight is null.
    Move {
        #[serde(deserialize_with = "read_position")]
        from: Option<Position>,
        #[serde(deserialize_with = "read_position")]
        to: Option<Position>,
    },
    WindUp {
        posture: ActivityPosture,
    },
    FollowThrough {
        after: ActivityFollowThrough,
    },
    /// The item is named as the observer perceives it; this teaches nothing.
    ItemHandling {
        work: ItemWorkKind,
        #[serde(deserialize_with = "read_asset")]
        name: Option<String>,
    },
}
fn read_position<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Position>, D::Error> {
    Option::deserialize(d)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OutcomeFact {
    /// Another visible actor's activity, starting at or before this update.
    /// Own actions keep `own_action` events and status facts instead.
    Activity {
        actor: ActorTarget,
        #[serde(with = "crate::integers::unsigned")]
        started_at: u64,
        activity: ActivityKind,
    },
    OwnWorkChanged {
        intention: IntentionId,
        work: OutcomeWork,
        change: OutcomeWorkChange,
    },
    OwnAction {
        event: Event,
        name: Option<OutcomeName>,
        basic_attack: bool,
        #[serde(deserialize_with = "read_underfoot")]
        underfoot: Option<OutcomeUnderfoot>,
    },
    TrapDiscovered {
        family: Option<TrapFamily>,
    },
    DoorDiscovered,
    Displaced,
    Impacted,
    Noticed {
        actor: ActorTarget,
        name: String,
        #[serde(deserialize_with = "read_asset")]
        asset: Option<String>,
        /// Event-time offset of the lowest, nearest disclosed body cell.
        /// Historical description only, never a targeting capability.
        position: Position,
    },
    LostSight {
        actor: ActorTarget,
        name: String,
        #[serde(deserialize_with = "read_asset")]
        asset: Option<String>,
    },
    DoorChanged {
        name: String,
        open: bool,
        /// Event-time observer-relative offset; not a targeting capability.
        position: Position,
    },
    Pacing {
        ready: bool,
    },
    ItemCompleted {
        work: ItemWorkKind,
        name: Option<String>,
    },
    ItemRefused {
        reason: ItemRefusalReason,
    },
    CurseBlocked {
        name: Option<String>,
    },
    PublicPlan {
        record: PublicPlanObservationView,
    },
    Combat {
        event: CombatEventView,
        basic_attack: bool,
    },
    Status {
        status: OutcomeStatusFacts,
    },
    /// Additional structured text-client feedback; not an ordinary common line.
    Injured {
        actor: ActorTarget,
        injury: Injury,
    },
    /// The observer's scripted goal changed to this text.
    Goal {
        #[serde(deserialize_with = "crate::user_message::read_segments")]
        segments: Vec<UserMessageSegment>,
    },
    /// What the observer perceived of a built-in event.
    Perceived {
        perceived: crate::Perceived,
    },
    /// The player's own action could not complete.
    ActionInterrupted {
        reason: crate::ActionInterruption,
    },
    /// A scenario author's tutorial, hint or narration text. Controls are named
    /// by the client; the message grants no input permission.
    UserMessage {
        style: UserMessageStyle,
        #[serde(deserialize_with = "crate::user_message::read_segments")]
        segments: Vec<UserMessageSegment>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeStatusFacts {
    #[serde(with = "crate::integers::unsigned")]
    pub hp: u64,
    #[serde(with = "crate::integers::unsigned")]
    pub max_hp: u64,
    pub dead: bool,
    pub victory: bool,
    pub terminal: bool,
    pub sequence: Option<SequenceView>,
    #[serde(with = "crate::integers::optional_unsigned")]
    pub preparation_remaining: Option<u64>,
    pub preparation_active: bool,
    #[serde(with = "crate::integers::unsigned")]
    pub recovery_remaining: u64,
}
impl From<&CombatView> for OutcomeStatusFacts {
    fn from(c: &CombatView) -> Self {
        Self {
            hp: c.hp,
            max_hp: c.max_hp,
            dead: c.dead,
            victory: c.victory,
            terminal: c.terminal,
            sequence: c.sequence.clone(),
            preparation_remaining: c.preparation_remaining,
            preparation_active: c.preparation_active,
            recovery_remaining: c.recovery_remaining,
        }
    }
}

/// Non-wire narration inputs. Unlike a picture, these contain no scene geometry,
/// assets, targeting affordances, detailed statistics or chart capabilities.
/// Actor offsets retain only already-disclosed event-time whereabouts.
/// Hosts must populate them from the same authorized event-time disclosure as
/// ordinary observations; reducing presentation work does not grant knowledge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeObservation {
    pub self_target: ActorTarget,
    pub tick: u64,
    pub ready: bool,
    pub visible_cells: Vec<OutcomeCell>,
    pub visible_actors: Vec<OutcomeActorName>,
    pub inventory: Vec<OutcomeItemName>,
    pub ground_items: Vec<OutcomeGroundName>,
    pub underfoot: OutcomeUnderfoot,
    pub motion: Option<OutcomeMotion>,
    pub interactions: Option<OutcomeInteractions>,
    pub combat: Option<OutcomeCombat>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeCell {
    pub key: String,
    pub wall: bool,
    pub door: Option<OutcomeDoor>,
    pub trap: Option<OutcomeTrap>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeDoor {
    pub position: Position,
    pub id: DoorTarget,
    pub open: bool,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeTrap {
    pub id: TrapTarget,
    pub family: Option<TrapFamily>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeActorName {
    pub id: ActorTarget,
    pub name: String,
    pub asset: Option<String>,
    pub position: Position,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeItemName {
    pub id: ItemTarget,
    pub name: OutcomeName,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeGroundName {
    pub id: ItemTarget,
    pub name: OutcomeName,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeMotion {
    pub displaced: bool,
    pub impacted: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeInteractions {
    pub completed: Vec<OutcomeItemCompletion>,
    pub refused: Vec<ItemRefusalView>,
    pub curse_blocked: Vec<ItemTarget>,
}
/// Host-only input for an already-authorized completion. The wire outcome
/// still carries only its existing optional description, never this provenance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeItemCompletion {
    pub action: Action,
    pub name: OutcomeCompletionName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutcomeCompletionName {
    /// A frame-only client fallback, not used for committed host outcomes.
    Observation,
    Committed(Option<OutcomeName>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeAbility {
    pub id: String,
    pub basic_attack: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeCombat {
    pub status: OutcomeStatusFacts,
    pub abilities: Vec<OutcomeAbility>,
    pub public_plan: Option<PublicPlanObservationView>,
    pub actors: Vec<CombatActorView>,
    pub events: Vec<CombatEventView>,
    /// The goal's text; its cell alone changing is no outcome.
    pub goal: Option<Vec<UserMessageSegment>>,
}

impl From<&Observation> for OutcomeObservation {
    fn from(view: &Observation) -> Self {
        Self {
            underfoot: OutcomeUnderfoot::from(view),
            self_target: view.self_target,
            tick: view.tick,
            ready: view.ready,
            visible_cells: view
                .visible_cells
                .iter()
                .map(|cell| OutcomeCell {
                    key: cell.key.clone(),
                    wall: cell.wall,
                    door: cell.door.as_ref().map(|door| OutcomeDoor {
                        position: cell.position,
                        id: door.id,
                        open: door.open,
                        name: door.name.clone(),
                    }),
                    trap: cell.trap.as_ref().map(|trap| OutcomeTrap {
                        id: trap.id,
                        family: trap.family,
                    }),
                })
                .collect(),
            visible_actors: view
                .visible_actors
                .iter()
                .map(|actor| OutcomeActorName {
                    id: actor.id,
                    name: actor.name.clone(),
                    asset: actor.asset.clone(),
                    position: actor.position,
                })
                .collect(),
            inventory: view
                .inventory
                .iter()
                .map(|item| OutcomeItemName {
                    id: item.id,
                    name: inventory_outcome_name(view, item),
                })
                .collect(),
            ground_items: view
                .ground_items
                .iter()
                .map(|item| OutcomeGroundName {
                    id: item.item.id,
                    name: ground_outcome_name(view, item),
                })
                .collect(),
            motion: view.motion.as_ref().map(|motion| OutcomeMotion {
                displaced: motion.displaced,
                impacted: motion.impacted,
            }),
            interactions: view
                .interactions
                .as_ref()
                .map(|interactions| OutcomeInteractions {
                    completed: interactions
                        .completed
                        .iter()
                        .cloned()
                        .map(|action| OutcomeItemCompletion {
                            action,
                            name: OutcomeCompletionName::Observation,
                        })
                        .collect(),
                    refused: interactions.refused.clone(),
                    curse_blocked: interactions.curse_blocked.clone(),
                }),
            combat: view.combat.as_ref().map(|combat| OutcomeCombat {
                status: combat.into(),
                abilities: combat
                    .own_stats
                    .as_ref()
                    .map(|stats| {
                        stats
                            .abilities
                            .iter()
                            .map(|ability| OutcomeAbility {
                                id: ability.id.clone(),
                                basic_attack: ability.basic_attack,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                public_plan: combat.public_plan.clone(),
                actors: combat.actors.clone(),
                events: combat.events.clone(),
                goal: combat.goal.as_ref().map(|goal| goal.segments.clone()),
            }),
        }
    }
}

/// Cosmetic item fallback is shared with the full-view compatibility adapter.
fn observation_charge(view: &Observation, id: ItemTarget) -> Option<u16> {
    let facts = &view.remembered_charge_facts;
    let at = facts.binary_search_by_key(&id, |fact| fact.item).ok()?;
    Some(facts[at].charges)
}

fn ground_observation_charge(view: &Observation, item: &GroundItemView) -> Option<u16> {
    if item.presentation.is_some() || !item.item.identified {
        return None;
    }
    observation_charge(view, item.item.id)
}

fn ground_outcome_name(view: &Observation, item: &GroundItemView) -> OutcomeName {
    match &item.presentation {
        Some(p) if !p.name.trim().is_empty() => {
            OutcomeName::bare(p.name.clone(), OutcomeNameFallback::Item)
        }
        Some(p) => OutcomeName::bare(
            p.name.clone(),
            match p.kind {
                ObjectPresentationKind::Item { .. } => OutcomeNameFallback::Object,
                ObjectPresentationKind::Stairs => OutcomeNameFallback::Stairs,
            },
        ),
        None => OutcomeName::physical(
            item.item.name.clone(),
            item.item.knowledge,
            ground_observation_charge(view, item),
        ),
    }
}

fn inventory_outcome_name(view: &Observation, item: &ItemView) -> OutcomeName {
    OutcomeName::physical(
        item.name.clone(),
        item.knowledge,
        observation_charge(view, item.id),
    )
}

fn accepts_item_operand(event: &Event) -> bool {
    match event {
        Event::Taken { .. } | Event::Dropped { .. } => true,
        Event::ItemStarted { action } => ItemWorkKind::from_action(action).is_some(),
        _ => false,
    }
}

fn item_work_name(mut label: OutcomeName) -> OutcomeName {
    // Preparations use the ordinary noun, matching their completion.
    // Learned item details belong to the committed transfer, not its intent.
    label.clear_private_facts();
    label
}

/// Preserve the exact name source used by own-action narration. No labels or
/// fallback words are rendered here; absence is distinct from an empty name.
pub fn outcome_action_name(event: &Event, view: &Observation) -> Option<OutcomeName> {
    let inventory = |id, include_charge: bool| {
        view.inventory
            .iter()
            .find(|item| item.id == id)
            .map(|item| inventory_outcome_name(view, item))
            .map(|label| {
                if include_charge {
                    label
                } else {
                    item_work_name(label)
                }
            })
    };
    match event {
        Event::ItemStarted { action } => {
            ItemWorkKind::from_action(action).and_then(|(_, item)| inventory(item, false))
        }
        Event::Taken { result, .. } => inventory(*result, true),
        Event::Dropped { result, .. } => view
            .ground_items
            .iter()
            .find(|item| item.item.id == *result)
            .map(|item| ground_outcome_name(view, item)),
        Event::DoorChanged { door, .. } => view
            .visible_cells
            .iter()
            .filter_map(|cell| cell.door.as_ref())
            .find(|value| value.id == *door)
            .map(|value| OutcomeName::bare(value.name.clone(), OutcomeNameFallback::Door)),
        _ => None,
    }
}

fn compact_action_name(event: &Event, view: &OutcomeObservation) -> Option<OutcomeName> {
    let inventory = |id, include_charge: bool| {
        view.inventory
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.name.clone())
            .map(|label| {
                if include_charge {
                    label
                } else {
                    item_work_name(label)
                }
            })
    };
    match event {
        Event::ItemStarted { action } => {
            ItemWorkKind::from_action(action).and_then(|(_, item)| inventory(item, false))
        }
        Event::Taken { result, .. } => inventory(*result, true),
        Event::Dropped { result, .. } => view
            .ground_items
            .iter()
            .find(|item| item.id == *result)
            .map(|item| item.name.clone()),
        Event::DoorChanged { door, .. } => view
            .visible_cells
            .iter()
            .filter_map(|cell| cell.door.as_ref())
            .find(|value| value.id == *door)
            .map(|value| OutcomeName::bare(value.name.clone(), OutcomeNameFallback::Door)),
        _ => None,
    }
}

/// Item wording captured by the accepted action. This host input is not
/// a second wire schema: it selects how the existing outcome is projected.
pub enum CommittedItemPresentation {
    Operand(OutcomeName),
    Landing(OutcomeUnderfootItem),
}

#[derive(Clone, Copy)]
struct ReceiptSelection {
    combat: usize,
    completed: usize,
    refused: usize,
    curse: usize,
    displaced: bool,
    impacted: bool,
}

impl OutcomeFacts {
    /// Capture legacy presentation transitions. Causal hosts must instead use
    /// capture_causal: equal receipts and equal ticks are not event identities.
    pub fn capture(before: &Observation, after: &Observation, event: Option<&Event>) -> Self {
        Self::capture_selected(
            &before.into(),
            &after.into(),
            event,
            None,
            before.combat != after.combat,
            None,
        )
    }

    /// The stamps are host-private event generation/through boundaries and are
    /// never serialized. Sealed same-generation projections must retain an exact
    /// prefix: no receipt caps, later grants or mutable historical identities.
    pub fn capture_causal(
        before: &Observation,
        after: &Observation,
        event: Option<&Event>,
        before_stamp: EventProvenance,
        after_stamp: EventProvenance,
    ) -> Result<Self, InvalidState> {
        Self::capture_compact_causal(
            &before.into(),
            &after.into(),
            event,
            before_stamp,
            after_stamp,
        )
    }

    /// Capture from compact authorized semantic inputs without constructing a picture.
    pub fn capture_compact_causal(
        before: &OutcomeObservation,
        after: &OutcomeObservation,
        event: Option<&Event>,
        before_stamp: EventProvenance,
        after_stamp: EventProvenance,
    ) -> Result<Self, InvalidState> {
        Self::capture_compact_causal_with_item_presentation(
            before,
            after,
            event,
            before_stamp,
            after_stamp,
            None,
        )
    }

    /// A host's transaction-owned item label supersedes projection-derived
    /// names. Legacy capture callers still derive from the committed view.
    pub fn capture_compact_causal_with_item_presentation(
        before: &OutcomeObservation,
        after: &OutcomeObservation,
        event: Option<&Event>,
        before_stamp: EventProvenance,
        after_stamp: EventProvenance,
        committed_item: Option<CommittedItemPresentation>,
    ) -> Result<Self, InvalidState> {
        fn suffix<T: PartialEq>(
            before: &[T],
            after: &[T],
            unchanged: bool,
        ) -> Result<usize, InvalidState> {
            if !after.starts_with(before) || (unchanged && before.len() != after.len()) {
                return Err(InvalidState::InvalidCombat);
            }
            Ok(before.len())
        }
        let new_batch = before_stamp.batch != after_stamp.batch;
        let unchanged = before_stamp == after_stamp;
        if !new_batch && after_stamp.through < before_stamp.through {
            return Err(InvalidState::InvalidCombat);
        }
        let mut selected = ReceiptSelection {
            combat: 0,
            completed: 0,
            refused: 0,
            curse: 0,
            displaced: after.motion.as_ref().is_some_and(|m| m.displaced)
                && (new_batch || before.motion.as_ref().is_none_or(|m| !m.displaced)),
            impacted: after.motion.as_ref().is_some_and(|m| m.impacted)
                && (new_batch || before.motion.as_ref().is_none_or(|m| !m.impacted)),
        };
        if !new_batch {
            selected.combat = suffix(
                before.combat.as_ref().map_or(&[], |c| c.events.as_slice()),
                after.combat.as_ref().map_or(&[], |c| c.events.as_slice()),
                unchanged,
            )?;
            selected.completed = suffix(
                before
                    .interactions
                    .as_ref()
                    .map_or(&[], |i| i.completed.as_slice()),
                after
                    .interactions
                    .as_ref()
                    .map_or(&[], |i| i.completed.as_slice()),
                unchanged,
            )?;
            selected.refused = suffix(
                before
                    .interactions
                    .as_ref()
                    .map_or(&[], |i| i.refused.as_slice()),
                after
                    .interactions
                    .as_ref()
                    .map_or(&[], |i| i.refused.as_slice()),
                unchanged,
            )?;
            selected.curse = suffix(
                before
                    .interactions
                    .as_ref()
                    .map_or(&[], |i| i.curse_blocked.as_slice()),
                after
                    .interactions
                    .as_ref()
                    .map_or(&[], |i| i.curse_blocked.as_slice()),
                unchanged,
            )?;
        }
        // Motion flags have batch lifetime, not an event-log entry of their own.
        // An unchanged batch cannot create another copy of an old pulse.
        if unchanged {
            selected.displaced = false;
            selected.impacted = false;
        }
        Ok(Self::capture_selected(
            before,
            after,
            event,
            Some(selected),
            false,
            committed_item,
        ))
    }

    fn capture_selected(
        before: &OutcomeObservation,
        after: &OutcomeObservation,
        event: Option<&Event>,
        receipts: Option<ReceiptSelection>,
        legacy_combat_changed: bool,
        committed_item: Option<CommittedItemPresentation>,
    ) -> Self {
        let mut facts = Vec::new();
        if let Some(event) = event {
            let (name, underfoot) = if matches!(event, Event::Moved { .. }) {
                let contents = match committed_item {
                    Some(CommittedItemPresentation::Landing(item)) => OutcomeUnderfoot {
                        items: vec![item],
                        feature: after.underfoot.feature.clone(),
                    },
                    _ => after.underfoot.clone(),
                };
                (None, Some(contents))
            } else {
                let name = match committed_item {
                    Some(CommittedItemPresentation::Operand(label)) => Some(label),
                    _ => compact_action_name(event, after),
                };
                (name, None)
            };
            facts.push(OutcomeFact::OwnAction {
                event: event.clone(),
                name,
                underfoot,
                basic_attack: matches!(event, Event::AbilityStarted { ability, .. }
                    if basic_attack(before, after, ability)),
            });
        }
        discovery_facts(before, after, &mut facts);
        motion_facts(before, after, receipts, &mut facts);
        let old = sightings(before);
        let new = sightings(after);
        sighting_facts(&old, &new, &mut facts);
        door_change_facts(before, after, event, &mut facts);
        if before.ready != after.ready && after.combat.as_ref().is_none_or(|c| !c.status.terminal) {
            facts.push(OutcomeFact::Pacing { ready: after.ready });
        }
        interaction_facts(before, after, receipts, &mut facts);
        let referenced = combat_facts(before, after, receipts, legacy_combat_changed, &mut facts);
        goal_facts(before, after, &mut facts);
        let actor_names = disclosed_actor_names(before, after, referenced, &new);
        Self {
            self_target: after.self_target,
            status: after.combat.as_ref().map(|combat| combat.status.clone()),
            actor_names,
            facts,
        }
    }

    /// Append host-derived activity facts, naming each newly referenced actor
    /// from the same event-time sightings the captured facts use.
    pub fn extend_activities(
        &mut self,
        activities: Vec<OutcomeFact>,
        before: &OutcomeObservation,
        after: &OutcomeObservation,
    ) {
        for fact in &activities {
            let OutcomeFact::Activity { actor, .. } = fact else {
                continue;
            };
            if *actor == self.self_target || self.actor_names.iter().any(|row| row.actor == *actor)
            {
                continue;
            }
            let named = |rows: &[OutcomeActorName]| {
                rows.iter()
                    .find(|row| row.id == *actor && !row.name.trim().is_empty())
                    .or_else(|| rows.iter().find(|row| row.id == *actor))
                    .map(|row| (row.name.clone(), row.asset.clone()))
            };
            let current = named(&after.visible_actors);
            if let Some((name, asset)) = current.clone().or_else(|| named(&before.visible_actors)) {
                self.actor_names.push(DisclosedActorName {
                    actor: *actor,
                    name,
                    asset,
                    current_disclosed_appearance: current
                        .map(|(name, asset)| DisclosedActorAppearance { name, asset }),
                });
            }
        }
        self.facts.extend(activities);
    }

    /// Validate before accepting into a client stream. Outer response encoding
    /// still enforces envelope bytes; this independently bounds retained facts.
    pub fn validate_at(&self, tick: u64) -> Result<(), InvalidState> {
        self.validate()?;
        if self.facts.iter().any(|fact| {
            matches!(fact,
            OutcomeFact::PublicPlan { record } if !record.valid_at(tick))
                || matches!(fact, OutcomeFact::Combat { event, .. } if !event.valid_effect(tick))
                || matches!(fact, OutcomeFact::Activity { started_at, .. } if *started_at > tick)
        }) {
            return Err(InvalidState::InvalidCombat);
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), InvalidState> {
        if self.facts.len() > MAX_OUTCOME_FACTS
            || self.actor_names.len() > MAX_OUTCOME_FACTS
            || !matches!(crate::encoded_length(self, MAX_STATE_BYTES), Ok(Some(_)))
        {
            return Err(InvalidState::StateTooLarge);
        }
        if self.status.as_ref().is_some_and(|status| !status.valid()) {
            return Err(InvalidState::InvalidCombat);
        }
        let mut names = BTreeSet::new();
        let referenced: BTreeSet<_> = self
            .facts
            .iter()
            .flat_map(|fact| match fact {
                OutcomeFact::Combat { event, .. } => event_subjects(event),
                OutcomeFact::Injured { actor, .. } | OutcomeFact::Activity { actor, .. } => {
                    vec![*actor]
                }
                _ => Vec::new(),
            })
            .collect();
        if self.actor_names.iter().any(|entry| {
            entry.actor == self.self_target
                || !names.insert(entry.actor)
                || !referenced.contains(&entry.actor)
        }) {
            return Err(InvalidState::InvalidCombat);
        }
        for fact in &self.facts {
            match fact {
                OutcomeFact::Combat {
                    event:
                        CombatEventView::StrikeUnavailable {
                            caster,
                            reason: Some(_),
                            ..
                        },
                    ..
                } if *caster != self.self_target => return Err(InvalidState::InvalidCombat),
                OutcomeFact::Combat {
                    event: effect @ CombatEventView::Effect { .. },
                    ..
                } if !effect.valid_effect(u64::MAX) => return Err(InvalidState::InvalidCombat),
                OutcomeFact::OwnWorkChanged {
                    intention,
                    work,
                    change,
                } if intention.0.is_empty()
                    || intention.0.len() > 64
                    || matches!(change, OutcomeWorkChange::Replaced { replacement }
                            if replacement == intention || replacement.0.is_empty() || replacement.0.len() > 64)
                    || matches!(work, OutcomeWork::Ability { name } | OutcomeWork::Item { name: Some(name), .. }
                            if !crate::creature::valid_label(name, 256)) =>
                {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::OwnAction {
                    event,
                    underfoot: Some(contents),
                    ..
                } if !matches!(event, Event::Moved { .. })
                    || contents.items.len() > MAX_OUTCOME_FACTS
                    || contents.items.iter().any(|item| {
                        item.quantity == 0
                            || item.knowledge.is_some_and(|knowledge| !knowledge.valid())
                    }) =>
                {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::Combat { event, .. }
                    if !event.valid_strike_prose(self.self_target)
                        || !event.valid_strike_ordinal() =>
                {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::Combat {
                    event: CombatEventView::Ability { ability, .. },
                    ..
                } if !ability.valid() => {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::Combat {
                    event: CombatEventView::Condition { condition, .. },
                    ..
                } if !condition.valid() => return Err(InvalidState::InvalidCombat),
                OutcomeFact::OwnAction {
                    event,
                    name: Some(label),
                    ..
                } if label.knowledge.is_some_and(|facts| !facts.valid())
                    || ((label.knowledge.is_some() || label.last_known_charges.is_some())
                        && !accepts_item_operand(event)) =>
                {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::OwnAction {
                    event,
                    basic_attack: true,
                    ..
                } if !matches!(event, Event::AbilityStarted { .. }) => {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::Combat {
                    event,
                    basic_attack: true,
                } if !matches!(event, CombatEventView::Ability { caster:Some(caster),.. } if *caster == self.self_target) =>
                {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::Status { status } if !status.valid() => {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::Activity {
                    actor, activity, ..
                } if *actor == self.self_target
                    || match activity {
                        ActivityKind::Move { from, to } => {
                            (from.is_none() && to.is_none()) || (from.is_some() && from == to)
                        }
                        ActivityKind::ItemHandling {
                            name: Some(name), ..
                        } => !crate::creature::valid_label(name, 256),
                        _ => false,
                    } =>
                {
                    return Err(InvalidState::InvalidCombat);
                }
                OutcomeFact::UserMessage { segments, .. } | OutcomeFact::Goal { segments }
                    if !crate::valid_user_message(segments) =>
                {
                    return Err(InvalidState::InvalidPresentation);
                }
                OutcomeFact::Perceived { perceived } if !perceived.valid() => {
                    return Err(InvalidState::InvalidPresentation);
                }
                OutcomeFact::ActionInterrupted { reason } if !reason.valid() => {
                    return Err(InvalidState::InvalidPresentation);
                }
                _ => {}
            }
        }
        Ok(())
    }
}
/// What a visible actor looks like to the observer: name, position, asset.
type Sightings = BTreeMap<ActorTarget, (String, Position, Option<String>)>;

/// Whether `ability` is a basic attack in either observation's ability list.
fn basic_attack(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    ability: &ContentRef,
) -> bool {
    fn abilities(view: &OutcomeObservation) -> Option<&[OutcomeAbility]> {
        view.combat
            .as_ref()
            .map(|combat| combat.abilities.as_slice())
    }
    abilities(after)
        .into_iter()
        .flatten()
        .chain(abilities(before).into_iter().flatten())
        .find(|candidate| candidate.id == ability.id)
        .is_some_and(|candidate| candidate.basic_attack)
}

/// Traps and doors that were not visible as such before.
fn discovery_facts(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    facts: &mut Vec<OutcomeFact>,
) {
    let traps = |view: &OutcomeObservation| -> BTreeMap<TrapTarget, Option<TrapFamily>> {
        view.visible_cells
            .iter()
            .filter_map(|cell| cell.trap.as_ref())
            .map(|trap| (trap.id, trap.family))
            .collect()
    };
    let old = traps(before);
    for (id, family) in traps(after) {
        if matches!(
            (old.get(&id), family),
            (None, None) | (None | Some(None), Some(_))
        ) {
            facts.push(OutcomeFact::TrapDiscovered { family });
        }
    }
    // Only cells that are doors now need their earlier state: index just those
    // keys, keeping the last earlier cell with each, rather than every cell.
    let wanted: BTreeSet<_> = after
        .visible_cells
        .iter()
        .filter(|cell| cell.door.is_some())
        .map(|cell| &cell.key)
        .collect();
    if wanted.is_empty() {
        return;
    }
    let mut old = BTreeMap::new();
    for cell in &before.visible_cells {
        if wanted.contains(&cell.key) {
            old.insert(&cell.key, cell);
        }
    }
    let mut discovered = BTreeSet::new();
    for cell in &after.visible_cells {
        if let Some(door) = &cell.door {
            if old
                .get(&cell.key)
                .is_some_and(|old| old.wall && old.door.is_none())
                && discovered.insert(door.id)
            {
                facts.push(OutcomeFact::DoorDiscovered);
            }
        }
    }
}

/// The observer was displaced or impacted.
fn motion_facts(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    receipts: Option<ReceiptSelection>,
    facts: &mut Vec<OutcomeFact>,
) {
    if receipts.map_or(
        before.tick != after.tick && after.motion.as_ref().is_some_and(|m| m.displaced),
        |r| r.displaced,
    ) {
        facts.push(OutcomeFact::Displaced);
    }
    if receipts.map_or(
        before.tick != after.tick && after.motion.as_ref().is_some_and(|m| m.impacted),
        |r| r.impacted,
    ) {
        facts.push(OutcomeFact::Impacted);
    }
}

/// Each visible actor other than the observer, at the cell the scene names it by.
fn sightings(view: &OutcomeObservation) -> Sightings {
    let mut actors = Sightings::new();
    // Match the scene's single referent for a multi-cell/portal body:
    // lowest cell, then nearest, preserving disclosure order on ties.
    let rank = |p: Position| {
        (
            p.z,
            u64::from(p.x.unsigned_abs())
                + u64::from(p.y.unsigned_abs())
                + u64::from(p.z.unsigned_abs()),
        )
    };
    for actor in view
        .visible_actors
        .iter()
        .filter(|a| a.id != view.self_target)
    {
        let entry = actors
            .entry(actor.id)
            .or_insert_with(|| (actor.name.clone(), actor.position, actor.asset.clone()));
        if rank(actor.position) < rank(entry.1) {
            *entry = (actor.name.clone(), actor.position, actor.asset.clone());
        }
    }
    actors
}

/// Actors that came into or left view.
fn sighting_facts(old: &Sightings, new: &Sightings, facts: &mut Vec<OutcomeFact>) {
    for (actor, (name, position, asset)) in new {
        if !old.contains_key(actor) {
            facts.push(OutcomeFact::Noticed {
                actor: *actor,
                name: name.clone(),
                asset: asset.clone(),
                position: *position,
            });
        }
    }
    for (actor, (name, _, asset)) in old {
        if !new.contains_key(actor) {
            facts.push(OutcomeFact::LostSight {
                actor: *actor,
                name: name.clone(),
                asset: asset.clone(),
            });
        }
    }
}

/// Doors that opened or closed other than by the observer's own action.
fn door_change_facts(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    event: Option<&Event>,
    facts: &mut Vec<OutcomeFact>,
) {
    let doors = |view: &OutcomeObservation| -> BTreeMap<DoorTarget, (bool, String, Position)> {
        view.visible_cells
            .iter()
            .filter_map(|cell| cell.door.as_ref())
            .map(|door| (door.id, (door.open, door.name.clone(), door.position)))
            .collect()
    };
    let acted = match event {
        Some(Event::DoorChanged { door, .. }) => Some(*door),
        _ => None,
    };
    let old = doors(before);
    for (id, (open, name, position)) in doors(after) {
        if Some(id) != acted && old.get(&id).is_some_and(|(was, _, _)| *was != open) {
            facts.push(OutcomeFact::DoorChanged {
                name,
                open,
                position,
            });
        }
    }
}

/// Newly completed, refused and curse-blocked item work.
fn interaction_facts(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    receipts: Option<ReceiptSelection>,
    facts: &mut Vec<OutcomeFact>,
) {
    if let Some(interactions) = &after.interactions {
        if receipts.is_some()
            || !(before.tick == after.tick
                && before.interactions.as_ref().is_some_and(|old| {
                    old.completed == interactions.completed
                        && old.refused == interactions.refused
                        && old.curse_blocked == interactions.curse_blocked
                }))
        {
            let name = |id| {
                before
                    .inventory
                    .iter()
                    .chain(&after.inventory)
                    .find(|item| item.id == id)
                    .map(|item| item.name.text.clone())
            };
            for completion in interactions
                .completed
                .iter()
                .skip(receipts.map_or(0, |r| r.completed))
            {
                if let Some((work, item)) = ItemWorkKind::from_action(&completion.action) {
                    let name = match &completion.name {
                        OutcomeCompletionName::Observation => name(item),
                        OutcomeCompletionName::Committed(value) => {
                            value.as_ref().map(OutcomeName::item_label)
                        }
                    };
                    facts.push(OutcomeFact::ItemCompleted { work, name });
                }
            }
            for refusal in interactions
                .refused
                .iter()
                .skip(receipts.map_or(0, |r| r.refused))
            {
                facts.push(OutcomeFact::ItemRefused {
                    reason: refusal.reason,
                });
            }
            for item in interactions
                .curse_blocked
                .iter()
                .skip(receipts.map_or(0, |r| r.curse))
            {
                facts.push(OutcomeFact::CurseBlocked { name: name(*item) });
            }
        }
    }
}

/// Combat plan, events, injuries and status; returns the actors they name.
fn combat_facts(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    receipts: Option<ReceiptSelection>,
    legacy_combat_changed: bool,
    facts: &mut Vec<OutcomeFact>,
) -> BTreeSet<ActorTarget> {
    let mut referenced = BTreeSet::new();
    if let Some(combat) = &after.combat {
        if let Some(record) = combat.public_plan.as_ref().filter(|record| {
            before
                .combat
                .as_ref()
                .and_then(|old| old.public_plan.as_ref())
                != Some(*record)
        }) {
            facts.push(OutcomeFact::PublicPlan {
                record: record.clone(),
            });
        }
        if receipts.is_some() || before.tick != after.tick || legacy_combat_changed {
            for event in combat.events.iter().skip(receipts.map_or(0, |r| r.combat)) {
                let basic_attack = matches!(event, CombatEventView::Ability { caster:Some(caster), ability,.. }
                    if *caster == after.self_target && basic_attack(before, after, ability));
                referenced.extend(event_subjects(event));
                facts.push(OutcomeFact::Combat {
                    event: event.clone(),
                    basic_attack,
                });
            }
            if let Some(old) = &before.combat {
                let dying: BTreeSet<_> = combat
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CombatEventView::Died { actor, .. } => Some(*actor),
                        _ => None,
                    })
                    .collect();
                for now in &combat.actors {
                    if old
                        .actors
                        .iter()
                        .find(|was| was.actor == now.actor)
                        .is_some_and(|was| was.injury != now.injury)
                        && now.actor != after.self_target
                        && !dying.contains(&now.actor)
                    {
                        referenced.insert(now.actor);
                        facts.push(OutcomeFact::Injured {
                            actor: now.actor,
                            injury: now.injury,
                        });
                    }
                }
            }
            if before.combat.as_ref().is_none_or(|old| {
                old.status.hp != combat.status.hp
                    || old.status.victory != combat.status.victory
                    || old.status.dead != combat.status.dead
                    || old.status.sequence != combat.status.sequence
                    || (combat.status.sequence.is_some()
                        && old.status.preparation_active != combat.status.preparation_active)
            }) {
                facts.push(OutcomeFact::Status {
                    status: combat.status.clone(),
                });
            }
        }
    }
    referenced
}

fn goal_facts(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    facts: &mut Vec<OutcomeFact>,
) {
    // A new or changed goal is told once; its cell alone changing is not.
    if let Some(goal) = after
        .combat
        .as_ref()
        .and_then(|combat| combat.goal.as_ref())
    {
        let before_goal = before.combat.as_ref().and_then(|old| old.goal.as_ref());
        if before_goal != Some(goal) {
            facts.push(OutcomeFact::Goal {
                segments: goal.clone(),
            });
        }
    }
}

/// Names for referenced actors, preferring a non-empty disclosed name.
fn disclosed_actor_names(
    before: &OutcomeObservation,
    after: &OutcomeObservation,
    referenced: BTreeSet<ActorTarget>,
    new: &Sightings,
) -> Vec<DisclosedActorName> {
    referenced
        .into_iter()
        .filter(|id| *id != after.self_target)
        .filter_map(|id| {
            after
                .visible_actors
                .iter()
                .chain(&before.visible_actors)
                .find(|actor| actor.id == id && !actor.name.trim().is_empty())
                .or_else(|| {
                    after
                        .visible_actors
                        .iter()
                        .chain(&before.visible_actors)
                        .find(|actor| actor.id == id)
                })
                .map(|actor| DisclosedActorName {
                    actor: id,
                    name: actor.name.clone(),
                    asset: actor.asset.clone(),
                    current_disclosed_appearance: new.get(&id).map(|(name, _, asset)| {
                        DisclosedActorAppearance {
                            name: name.clone(),
                            asset: asset.clone(),
                        }
                    }),
                })
        })
        .collect()
}

fn event_subjects(event: &CombatEventView) -> Vec<ActorTarget> {
    match event {
        CombatEventView::Effect { caster, .. } => caster.iter().copied().collect(),
        CombatEventView::UnseenAbility { target, .. } => vec![*target],
        CombatEventView::AnonymousAbility { caster, target, .. }
        | CombatEventView::Ability { caster, target, .. } => {
            caster.iter().chain(target.iter()).copied().collect()
        }
        CombatEventView::StrikeUnavailable { caster, .. }
        | CombatEventView::Died { actor: caster, .. } => vec![*caster],
        _ => Vec::new(),
    }
}
impl OutcomeStatusFacts {
    fn valid(&self) -> bool {
        self.hp <= self.max_hp
            && self.dead == (self.hp == 0)
            && (!self.preparation_active || self.preparation_remaining.is_some())
            && self.sequence.as_ref().is_none_or(|sequence| {
                (2..=crate::MAX_SEQUENCE_STRIKES).contains(&sequence.total)
                    && sequence.completed < sequence.total
                    && self.preparation_remaining == Some(sequence.next_strike_remaining)
                    && self.recovery_remaining == 0
                    && if sequence.completed == 0 {
                        sequence.cancel_recovery_remaining == 0
                    } else {
                        sequence.cancel_recovery_remaining >= sequence.next_strike_remaining
                    }
                    && !self.dead
            })
    }
}

impl OutcomeFacts {
    /// Durable disclosed picture comparison. Batch-local feedback and the global
    /// tick never create a new visual demand merely by repeating or disappearing.
    pub fn picture_changed(before: &Observation, after: &Observation) -> bool {
        fn combat_equal(a: &Option<CombatView>, b: &Option<CombatView>) -> bool {
            match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    let CombatView {
                        own_stats,
                        hp,
                        max_hp,
                        preparation_remaining,
                        preparation_active,
                        sequence,
                        public_plan: _,
                        recovery_remaining,
                        actors,
                        events: _,
                        goal,
                        victory,
                        dead,
                        terminal,
                    } = a;
                    own_stats == &b.own_stats
                        && hp == &b.hp
                        && max_hp == &b.max_hp
                        && preparation_remaining == &b.preparation_remaining
                        && preparation_active == &b.preparation_active
                        && sequence == &b.sequence
                        && recovery_remaining == &b.recovery_remaining
                        && actors == &b.actors
                        && goal == &b.goal
                        && victory == &b.victory
                        && dead == &b.dead
                        && terminal == &b.terminal
                }
                _ => false,
            }
        }
        type InteractionPicture<'a> = (
            &'a Option<IdentificationChoiceView>,
            &'a [EquipmentSlot],
            &'a Option<PreparationView>,
            &'a [ItemInteractionView],
        );
        fn interactions(view: &Option<InteractionView>) -> Option<InteractionPicture<'_>> {
            let view = view.as_ref()?;
            let InteractionView {
                identification,
                completed: _,
                refused: _,
                curse_blocked: _,
                slots,
                preparation,
                inventory,
            } = view;
            // Simulation may construct this wrapper only to carry a batch receipt.
            (identification.is_some()
                || !slots.is_empty()
                || preparation.is_some()
                || !inventory.is_empty())
            .then_some((
                identification,
                slots.as_slice(),
                preparation,
                inventory.as_slice(),
            ))
        }
        fn motion(view: &Option<MotionView>) -> Option<([i64; 3], u32)> {
            let MotionView {
                airborne: _,
                velocity,
                units_per_cell,
                displaced: _,
                impacted: _,
            } = view.as_ref()?;
            (*velocity != [0; 3]).then_some((*velocity, *units_per_cell))
        }
        let Observation {
            level_name: _,
            known_item_uses,
            remembered_charge_facts,
            charts,
            self_appearance,
            interactions: old_interactions,
            combat,
            motion: old_motion,
            places,
            actor,
            self_target,
            linked_holds,
            public_effects,
            tick: _,
            position,
            visible_cells,
            ground_items,
            inventory,
            visible_actors,
            ready,
            plane,
            atmosphere,
            cell_styles,
        } = before;
        known_item_uses != &after.known_item_uses
            || remembered_charge_facts != &after.remembered_charge_facts
            || charts != &after.charts
            || self_appearance != &after.self_appearance
            || interactions(old_interactions) != interactions(&after.interactions)
            || !combat_equal(combat, &after.combat)
            || motion(old_motion) != motion(&after.motion)
            || places != &after.places
            || actor != &after.actor
            || self_target != &after.self_target
            || linked_holds != &after.linked_holds
            || public_effects != &after.public_effects
            || position != &after.position
            || atmosphere != &after.atmosphere
            || cell_styles != &after.cell_styles
            || visible_cells != &after.visible_cells
            || ground_items != &after.ground_items
            || inventory != &after.inventory
            || visible_actors != &after.visible_actors
            || ready != &after.ready
            || plane != &after.plane
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observation() -> Observation {
        Observation {
            plane: None,
            atmosphere: None,
            cell_styles: Vec::new(),
            charts: vec![],
            level_name: None,
            known_item_uses: Vec::new(),
            remembered_charge_facts: Vec::new(),
            self_appearance: None,
            interactions: None,
            combat: Some(CombatView {
                own_stats: None,
                hp: 10,
                max_hp: 10,
                preparation_remaining: None,
                preparation_active: false,
                sequence: None,
                public_plan: None,
                recovery_remaining: 0,
                actors: vec![],
                events: vec![],
                goal: None,
                victory: false,
                dead: false,
                terminal: false,
            }),
            motion: None,
            places: vec![],
            actor: ActorId(1),
            self_target: ActorTarget::from_digest([1; 32]),
            linked_holds: vec![],
            public_effects: vec![],
            tick: 1,
            position: Position { x: 0, y: 0, z: 0 },
            visible_cells: vec![],
            ground_items: vec![],
            inventory: vec![],
            visible_actors: vec![],
            ready: true,
        }
    }

    #[test]
    fn underfoot_is_owned_by_the_committed_move_not_later_pictures() {
        let before = OutcomeObservation::from(&observation());
        let mut after = before.clone();
        after.underfoot.items.push(OutcomeUnderfootItem {
            name: "apparent fruit".into(),
            knowledge: None,
            quantity: 3,
            last_known_charges: None,
        });
        let stamp = EventProvenance {
            batch: 1,
            through: 0,
        };
        let captured = OutcomeFacts::capture_compact_causal(
            &before,
            &after,
            Some(&Event::Moved {
                direction: Direction::East,
            }),
            stamp,
            stamp,
        )
        .unwrap();
        after.underfoot.items[0].name = "later name".into();
        let OutcomeFact::OwnAction {
            underfoot: Some(contents),
            ..
        } = &captured.facts[0]
        else {
            panic!("move contents");
        };
        assert_eq!(contents.items[0].name, "apparent fruit");
        assert_eq!(contents.items[0].quantity, 3);
        assert!(captured.validate().is_ok());
        let encoded = serde_json::to_value(&captured).unwrap();
        assert_eq!(
            encoded["facts"][0]["underfoot"]["items"][0]["quantity"],
            "3"
        );
        assert!(encoded["facts"][0]["underfoot"]["items"][0]
            .get("knowledge")
            .is_none());
        let mut invalid_knowledge = captured.clone();
        let OutcomeFact::OwnAction {
            underfoot: Some(contents),
            ..
        } = &mut invalid_knowledge.facts[0]
        else {
            panic!("move contents");
        };
        contents.items[0].knowledge = Some(ItemKnowledge {
            enchantments: KnownEnchantments {
                potency: Some(1_000_001),
                ..KnownEnchantments::default()
            },
            ..ItemKnowledge::default()
        });
        assert!(invalid_knowledge.validate().is_err());
        assert!(serde_json::from_value::<OutcomeFacts>(
            serde_json::to_value(&invalid_knowledge).unwrap()
        )
        .is_err());
        let mut invalid = captured.clone();
        if let OutcomeFact::OwnAction { event, .. } = &mut invalid.facts[0] {
            *event = Event::Waited;
        }
        assert!(invalid.validate().is_err());
        let waited = OutcomeFacts::capture_compact_causal(
            &before,
            &after,
            Some(&Event::Waited),
            stamp,
            stamp,
        )
        .unwrap();
        assert!(matches!(
            waited.facts[0],
            OutcomeFact::OwnAction {
                underfoot: None,
                ..
            }
        ));
    }

    #[test]
    fn a_door_is_discovered_only_where_its_cell_was_a_plain_wall() {
        let cell = |key: &str, wall: bool, door: Option<u8>| OutcomeCell {
            key: key.into(),
            wall,
            door: door.map(|id| OutcomeDoor {
                position: Position { x: 1, y: 0, z: 0 },
                id: DoorTarget::from_digest([id; 32]),
                open: false,
                name: "door".into(),
            }),
            trap: None,
        };
        let stamp = EventProvenance {
            batch: 1,
            through: 0,
        };
        let discoveries = |before: Vec<OutcomeCell>, after: Vec<OutcomeCell>| {
            let mut old = OutcomeObservation::from(&observation());
            old.visible_cells = before;
            let mut new = old.clone();
            new.visible_cells = after;
            OutcomeFacts::capture_compact_causal(&old, &new, None, stamp, stamp)
                .unwrap()
                .facts
                .iter()
                .filter(|fact| matches!(fact, OutcomeFact::DoorDiscovered))
                .count()
        };
        // Already a door, not seen before, and open floor: none is a discovery.
        assert_eq!(
            discoveries(
                vec![cell("known", true, Some(1)), cell("floor", false, None)],
                vec![
                    cell("known", true, Some(1)),
                    cell("unseen", true, Some(2)),
                    cell("floor", true, Some(3)),
                ],
            ),
            0
        );
        // Two plain walls revealing one door count once; another door counts too.
        assert_eq!(
            discoveries(
                vec![
                    cell("a", true, None),
                    cell("b", true, None),
                    cell("c", true, None),
                ],
                vec![
                    cell("a", false, Some(4)),
                    cell("b", false, Some(4)),
                    cell("c", false, Some(5)),
                ],
            ),
            2
        );
        // The last earlier cell with a key is the one compared.
        let repeated = |first, last| {
            discoveries(
                vec![cell("same", true, first), cell("same", true, last)],
                vec![cell("same", false, Some(6))],
            )
        };
        assert_eq!(repeated(Some(7), None), 1);
        assert_eq!(repeated(None, Some(7)), 0);
    }

    #[test]
    fn compact_capture_preserves_discovery_order_and_receipt_prefix() {
        let mut before = OutcomeObservation::from(&observation());
        before.visible_cells.push(OutcomeCell {
            key: "door-cell".into(),
            wall: true,
            door: None,
            trap: None,
        });
        let mut after = before.clone();
        after.visible_cells[0].wall = false;
        after.visible_cells[0].door = Some(OutcomeDoor {
            position: Position { x: 1, y: 0, z: 0 },
            id: DoorTarget::from_digest([2; 32]),
            open: true,
            name: "door".into(),
        });
        after.visible_cells[0].trap = Some(OutcomeTrap {
            id: TrapTarget::from_digest([3; 32]),
            family: None,
        });
        after.motion = Some(OutcomeMotion {
            displaced: true,
            impacted: false,
        });
        let old = EventProvenance {
            batch: 1,
            through: 0,
        };
        let new = EventProvenance {
            batch: 2,
            through: 0,
        };
        let captured =
            OutcomeFacts::capture_compact_causal(&before, &after, None, old, new).unwrap();
        assert_eq!(
            captured.facts,
            vec![
                OutcomeFact::TrapDiscovered { family: None },
                OutcomeFact::DoorDiscovered,
                OutcomeFact::Displaced,
            ]
        );
        assert!(captured.validate_at(after.tick).is_ok());
        assert!(
            OutcomeFacts::capture_compact_causal(&after, &after, None, new, new)
                .unwrap()
                .facts
                .is_empty()
        );
        after
            .combat
            .as_mut()
            .unwrap()
            .events
            .push(CombatEventView::AnonymousAbility {
                caster: None,
                target: None,
                outcome: AbilityOutcome::Applied,
                prose: None,
            });
        assert_eq!(
            OutcomeFacts::capture_compact_causal(&before, &after, None, new, new),
            Err(InvalidState::InvalidCombat)
        );
    }

    #[test]
    fn noticed_captures_event_time_lowest_nearest_disclosed_cell() {
        let before = OutcomeObservation::from(&observation());
        let mut after = before.clone();
        let actor = ActorTarget::from_digest([2; 32]);
        let cell = |position| OutcomeActorName {
            id: actor,
            name: "figure".into(),
            asset: None,
            position,
        };
        after.visible_actors = vec![
            cell(Position { x: 0, y: 0, z: 1 }),
            cell(Position { x: 5, y: 0, z: 0 }),
            cell(Position { x: 1, y: 0, z: 0 }),
            cell(Position { x: -1, y: 0, z: 0 }),
            OutcomeActorName {
                id: after.self_target,
                name: "self portal copy".into(),
                asset: None,
                position: Position { x: 0, y: 0, z: -1 },
            },
        ];
        let stamp = EventProvenance {
            batch: 1,
            through: 0,
        };
        let facts =
            OutcomeFacts::capture_compact_causal(&before, &after, None, stamp, stamp).unwrap();
        assert_eq!(
            facts.facts,
            vec![OutcomeFact::Noticed {
                actor,
                name: "figure".into(),
                asset: None,
                position: Position { x: 1, y: 0, z: 0 },
            }]
        );
        assert!(facts.validate().is_ok());
        // A later absence cannot erase or relocate the already captured event.
        after.visible_actors.clear();
        assert_eq!(
            facts.facts[0],
            OutcomeFact::Noticed {
                actor,
                name: "figure".into(),
                asset: None,
                position: Position { x: 1, y: 0, z: 0 },
            }
        );
        assert!(
            OutcomeFacts::capture_compact_causal(&before, &after, None, stamp, stamp)
                .unwrap()
                .facts
                .is_empty()
        );
    }

    #[test]
    fn noticed_requires_an_explicit_event_time_position_on_wire() {
        let fact = OutcomeFact::Noticed {
            actor: ActorTarget::from_digest([2; 32]),
            name: "figure".into(),
            asset: None,
            position: Position { x: -2, y: 3, z: 1 },
        };
        let value = serde_json::to_value(&fact).unwrap();
        assert_eq!(
            serde_json::from_value::<OutcomeFact>(value.clone()).unwrap(),
            fact
        );
        let mut missing_asset = value.clone();
        missing_asset.as_object_mut().unwrap().remove("asset");
        assert!(serde_json::from_value::<OutcomeFact>(missing_asset).is_err());
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove("position");
        assert!(serde_json::from_value::<OutcomeFact>(missing).is_err());
        let mut invalid = value.clone();
        invalid["position"]["x"] = serde_json::json!(2147483648_u64);
        assert!(serde_json::from_value::<OutcomeFact>(invalid).is_err());
        let mut forged = value;
        forged["world_region"] = serde_json::json!(17);
        assert!(serde_json::from_value::<OutcomeFact>(forged).is_err());
    }

    #[test]
    fn door_change_requires_an_explicit_event_time_position_on_wire() {
        let fact = OutcomeFact::DoorChanged {
            name: "wooden door".into(),
            open: true,
            position: Position { x: 1, y: -2, z: 3 },
        };
        let value = serde_json::to_value(&fact).unwrap();
        assert_eq!(
            serde_json::from_value::<OutcomeFact>(value.clone()).unwrap(),
            fact
        );
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove("position");
        assert!(serde_json::from_value::<OutcomeFact>(missing).is_err());
        let mut invalid = value.clone();
        invalid["position"]["x"] = serde_json::json!(2147483648_u64);
        assert!(serde_json::from_value::<OutcomeFact>(invalid).is_err());
        let mut forged = value;
        forged["world_region"] = serde_json::json!(17);
        assert!(serde_json::from_value::<OutcomeFact>(forged).is_err());
    }

    #[test]
    fn anonymous_combat_never_acquires_assets_from_unreferenced_visible_figures() {
        let before = OutcomeObservation::from(&observation());
        let mut after = before;
        after.visible_actors.push(OutcomeActorName {
            id: ActorTarget::from_digest([93; 32]),
            name: String::new(),
            asset: Some("creature.dragon.fantastic.jabberwock".into()),
            position: Position { x: 1, y: 0, z: 0 },
        });
        // Already visible, so no newcomer fact; only an anonymous receipt.
        let before = after.clone();
        after
            .combat
            .as_mut()
            .unwrap()
            .events
            .push(CombatEventView::AnonymousAbility {
                caster: None,
                target: None,
                outcome: AbilityOutcome::Applied,
                prose: None,
            });
        let facts = OutcomeFacts::capture_compact_causal(
            &before,
            &after,
            None,
            EventProvenance {
                batch: 1,
                through: 0,
            },
            EventProvenance {
                batch: 1,
                through: 1,
            },
        )
        .unwrap();
        assert!(facts.actor_names.is_empty());
        assert!(!serde_json::to_string(&facts)
            .unwrap()
            .contains("jabberwock"));
    }

    #[test]
    fn compact_basic_attack_lookup_keeps_current_false_before_prior_true() {
        let mut before = OutcomeObservation::from(&observation());
        before
            .combat
            .as_mut()
            .unwrap()
            .abilities
            .push(OutcomeAbility {
                id: "strike".into(),
                basic_attack: true,
            });
        let mut after = before.clone();
        after.combat.as_mut().unwrap().abilities[0].basic_attack = false;
        let event = Event::AbilityStarted {
            ability: ContentRef {
                id: "strike".into(),
                name: "Strike".into(),
            },
            target: after.self_target,
        };
        let stamp = EventProvenance {
            batch: 1,
            through: 0,
        };
        let capture = |after: &OutcomeObservation| {
            OutcomeFacts::capture_compact_causal(&before, after, Some(&event), stamp, stamp)
                .unwrap()
        };
        assert!(matches!(
            capture(&after).facts[0],
            OutcomeFact::OwnAction {
                basic_attack: false,
                ..
            }
        ));
        after.combat.as_mut().unwrap().abilities.clear();
        assert!(matches!(
            capture(&after).facts[0],
            OutcomeFact::OwnAction {
                basic_attack: true,
                ..
            }
        ));
    }

    #[test]
    fn legacy_capture_preserves_full_combat_change_gate() {
        let mut before = observation();
        before
            .combat
            .as_mut()
            .unwrap()
            .events
            .push(CombatEventView::AnonymousAbility {
                caster: None,
                target: None,
                outcome: AbilityOutcome::Applied,
                prose: None,
            });
        let goal = |cell: &str| crate::GoalView {
            segments: vec![crate::UserMessageSegment::Text("Leave.".into())],
            cell: Some(cell.into()),
        };
        before.combat.as_mut().unwrap().goal = Some(goal("old-exit"));
        let mut after = before.clone();
        after.combat.as_mut().unwrap().goal = Some(goal("new-exit"));
        assert_eq!(
            OutcomeObservation::from(&before),
            OutcomeObservation::from(&after)
        );
        assert!(OutcomeFacts::capture(&before, &before, None)
            .facts
            .is_empty());
        assert!(matches!(
            OutcomeFacts::capture(&before, &after, None)
                .facts
                .as_slice(),
            [OutcomeFact::Combat { .. }]
        ));
        let stamp = EventProvenance {
            batch: 1,
            through: 1,
        };
        assert!(
            OutcomeFacts::capture_causal(&before, &after, None, stamp, stamp)
                .unwrap()
                .facts
                .is_empty()
        );
    }

    #[test]
    fn committed_item_label_is_not_reconstructed_from_a_later_picture() {
        let item = ItemTarget::from_digest([5; 32]);
        let before = OutcomeObservation::from(&observation());
        let mut later = before.clone();
        later.inventory.push(OutcomeItemName {
            id: item,
            name: OutcomeName::physical(
                "ring of increase damage".into(),
                ItemKnowledge {
                    buc: BucStatus::Cursed,
                    ..ItemKnowledge::default()
                },
                None,
            ),
        });
        let event = Event::Taken {
            item,
            result: item,
            quantity: 1,
        };
        let stamp = EventProvenance {
            batch: 1,
            through: 0,
        };
        let label = OutcomeName::bare("agate ring".into(), OutcomeNameFallback::Item);
        let facts = OutcomeFacts::capture_compact_causal_with_item_presentation(
            &before,
            &later,
            Some(&event),
            stamp,
            stamp,
            Some(CommittedItemPresentation::Operand(label.clone())),
        )
        .unwrap();
        assert!(facts.validate().is_ok());
        assert!(
            matches!(&facts.facts[0], OutcomeFact::OwnAction { name: Some(name), .. }
                         if name == &label)
        );
    }

    #[test]
    fn committed_landing_label_and_displayed_feature_are_independent() {
        let before = OutcomeObservation::from(&observation());
        let mut later = before.clone();
        later.underfoot.feature = Some(OutcomeUnderfootFeature::StairsDown);
        let label = OutcomeUnderfootItem::from_label(
            &OutcomeName::bare("agate ring".into(), OutcomeNameFallback::Item),
            1,
        );
        let event = Event::Moved {
            direction: Direction::East,
        };
        let stamp = EventProvenance {
            batch: 1,
            through: 0,
        };
        let facts = OutcomeFacts::capture_compact_causal_with_item_presentation(
            &before,
            &later,
            Some(&event),
            stamp,
            stamp,
            Some(CommittedItemPresentation::Landing(label.clone())),
        )
        .unwrap();
        assert!(facts.validate().is_ok());
        assert!(matches!(&facts.facts[0], OutcomeFact::OwnAction {
            underfoot: Some(contents), ..
        } if contents.items == [label] && contents.feature == Some(OutcomeUnderfootFeature::StairsDown)));
    }

    #[test]
    fn committed_item_completion_keeps_its_name_and_receipt_suffix() {
        let item = ItemTarget::from_digest([1; 32]);
        let before = OutcomeObservation::from(&observation());
        let mut after = before.clone();
        after.inventory.push(OutcomeItemName {
            id: item,
            name: OutcomeName::bare("current inventory label".into(), OutcomeNameFallback::Item),
        });
        let completed = |name| OutcomeItemCompletion {
            action: Action::Zap {
                item,
                aim: DeviceAim::SelfTarget {},
            },
            name: OutcomeCompletionName::Committed(name),
        };
        let known = OutcomeName::physical("ash wand".into(), ItemKnowledge::default(), Some(0));
        after.interactions = Some(OutcomeInteractions {
            completed: vec![
                completed(Some(OutcomeName::bare(
                    "old receipt".into(),
                    OutcomeNameFallback::Item,
                ))),
                completed(Some(known)),
                completed(None),
            ],
            refused: vec![],
            curse_blocked: vec![],
        });
        let mut facts = Vec::new();
        let receipts = ReceiptSelection {
            completed: 1,
            combat: 0,
            refused: 0,
            curse: 0,
            displaced: false,
            impacted: false,
        };
        interaction_facts(&before, &after, Some(receipts), &mut facts);
        assert_eq!(
            facts,
            [
                OutcomeFact::ItemCompleted {
                    work: ItemWorkKind::Zap,
                    name: Some("ash wand [last known charges: 0]".into())
                },
                OutcomeFact::ItemCompleted {
                    work: ItemWorkKind::Zap,
                    name: None
                },
            ]
        );
    }

    #[test]
    fn remembered_charge_annotation_requires_a_physical_operand() {
        let before = observation();
        let mut exam = OutcomeFacts::capture(&before, &before, Some(&Event::Waited));
        let OutcomeFact::OwnAction { name, .. } = &mut exam.facts[0] else {
            panic!("expected own action");
        };
        *name = Some(OutcomeName {
            knowledge: None,
            text: "oak wand".into(),
            fallback: OutcomeNameFallback::Item,
            last_known_charges: Some(0),
        });
        assert_eq!(exam.validate(), Err(InvalidState::InvalidCombat));

        let item = ItemTarget::from_digest([1; 32]);
        let OutcomeFact::OwnAction { event, .. } = &mut exam.facts[0] else {
            unreachable!();
        };
        *event = Event::ItemStarted {
            action: Action::Wait,
        };
        assert_eq!(exam.validate(), Err(InvalidState::InvalidCombat));

        let OutcomeFact::OwnAction { event, .. } = &mut exam.facts[0] else {
            unreachable!();
        };
        *event = Event::ItemStarted {
            action: Action::Zap {
                item,
                aim: DeviceAim::SelfTarget {},
            },
        };
        assert!(exam.validate().is_ok());
        let OutcomeFact::OwnAction { event, .. } = &mut exam.facts[0] else {
            unreachable!();
        };
        *event = Event::Taken {
            item,
            result: item,
            quantity: 1,
        };
        assert!(exam.validate().is_ok());
    }

    #[test]
    fn outcome_validation_rejects_unreferenced_names_and_false_basic_identity() {
        let actor = ActorTarget::from_digest([1; 32]);
        let other = ActorTarget::from_digest([2; 32]);
        let mut facts = OutcomeFacts {
            self_target: actor,
            status: None,
            actor_names: vec![],
            facts: vec![],
        };
        assert!(facts.validate().is_ok());
        facts.actor_names.push(DisclosedActorName {
            actor: other,
            name: "figure".into(),
            asset: None,
            current_disclosed_appearance: None,
        });
        assert_eq!(facts.validate(), Err(InvalidState::InvalidCombat));
        facts.actor_names.clear();
        facts.facts.push(OutcomeFact::OwnAction {
            event: Event::Waited,
            name: None,
            underfoot: None,
            basic_attack: true,
        });
        assert_eq!(facts.validate(), Err(InvalidState::InvalidCombat));
        facts.facts = vec![OutcomeFact::Combat {
            event: CombatEventView::AnonymousAbility {
                caster: Some(other),
                target: Some(actor),
                outcome: AbilityOutcome::Applied,
                prose: None,
            },
            basic_attack: true,
        }];
        assert_eq!(facts.validate(), Err(InvalidState::InvalidCombat));
    }
    #[test]
    fn unavailable_strike_has_a_bounded_ordinal_and_no_target() {
        let observer = ActorTarget::from_digest([1; 32]);
        for strike in [crate::MAX_SEQUENCE_STRIKES - 1, crate::MAX_SEQUENCE_STRIKES] {
            let facts = OutcomeFacts {
                self_target: observer,
                status: None,
                actor_names: vec![],
                facts: vec![OutcomeFact::Combat {
                    event: CombatEventView::StrikeUnavailable {
                        caster: observer,
                        strike,
                        reason: None,
                    },
                    basic_attack: false,
                }],
            };
            let decoded: OutcomeFacts =
                serde_json::from_slice(&serde_json::to_vec(&facts).unwrap()).unwrap();
            assert_eq!(decoded, facts);
            assert_eq!(
                decoded.validate().is_ok(),
                strike < crate::MAX_SEQUENCE_STRIKES
            );
        }
        let event = CombatEventView::StrikeUnavailable {
            caster: observer,
            strike: 1,
            reason: None,
        };
        let mut excess = serde_json::to_value(event).unwrap();
        excess["target"] = serde_json::to_value(observer).unwrap();
        assert!(serde_json::from_value::<CombatEventView>(excess).is_err());
    }

    #[test]
    fn unavailable_strike_cause_is_valid_only_for_the_acting_character() {
        let actor = ActorTarget::from_digest([13; 32]);
        let other = ActorTarget::from_digest([14; 32]);
        let mut facts = OutcomeFacts {
            self_target: actor,
            status: None,
            actor_names: vec![],
            facts: vec![OutcomeFact::Combat {
                event: CombatEventView::StrikeUnavailable {
                    caster: actor,
                    strike: 1,
                    reason: Some(crate::StrikeUnavailableReason::MeleeOutOfReach),
                },
                basic_attack: false,
            }],
        };
        let encoded = serde_json::to_vec(&facts).unwrap();
        let decoded: OutcomeFacts = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded, facts);
        assert!(decoded.validate().is_ok());
        let mut state = StateView {
            snapshot: crate::SnapshotId("reason-picture".into()),
            wizard_game: false,
            revision: 0,
            observation: observation(),
        };
        assert!(state.validate().is_ok());
        let OutcomeFact::Combat { event, .. } = &facts.facts[0] else {
            unreachable!("fixture combat fact");
        };
        state
            .observation
            .combat
            .as_mut()
            .unwrap()
            .events
            .push(event.clone());
        assert_eq!(state.validate(), Err(InvalidState::InvalidCombat));
        facts.self_target = other;
        assert_eq!(facts.validate(), Err(InvalidState::InvalidCombat));
    }

    #[test]
    fn visible_natural_strike_prose_requires_the_right_combatant_references() {
        use crate::{ContentRef, StrikeProse};

        let observer = ActorTarget::from_digest([1; 32]);
        let attacker = ActorTarget::from_digest([2; 32]);
        let bystander = ActorTarget::from_digest([3; 32]);
        for outcome in [
            AbilityOutcome::Applied,
            AbilityOutcome::Unaffected,
            AbilityOutcome::Miss,
        ] {
            let miss = outcome == AbilityOutcome::Miss;
            for (caster, target, natural, attempt, bite, private) in [
                (Some(attacker), Some(observer), true, miss, false, !miss),
                (None, Some(observer), false, false, false, !miss),
                (Some(observer), Some(observer), false, false, false, false),
                (Some(observer), Some(bystander), false, false, false, false),
                (Some(attacker), Some(bystander), true, miss, !miss, false),
                (Some(attacker), Some(attacker), false, false, false, false),
                (Some(attacker), None, false, false, false, false),
                (None, Some(bystander), false, false, false, false),
            ] {
                for (prose, permitted) in [
                    (StrikeProse::NaturalAttack, natural),
                    (StrikeProse::BiteAttempt, attempt),
                    (StrikeProse::ObservedBite, bite),
                    (StrikeProse::DescribedContact, private),
                ] {
                    let facts = OutcomeFacts {
                        self_target: observer,
                        status: None,
                        actor_names: vec![],
                        facts: vec![OutcomeFact::Combat {
                            event: CombatEventView::Ability {
                                caster,
                                target,
                                outcome,
                                strike: Some(2),
                                ability: ContentRef {
                                    id: "alien.rust".into(),
                                    name: "Rule Label".into(),
                                },
                                prose: Some(prose),
                            },
                            basic_attack: false,
                        }],
                    };
                    let wire = serde_json::to_vec(&facts).unwrap();
                    let decoded: OutcomeFacts = serde_json::from_slice(&wire).unwrap();
                    assert_eq!(decoded, facts);
                    assert_eq!(
                        decoded.validate().is_ok(),
                        permitted,
                        "{prose:?} {outcome:?} {caster:?} {target:?}"
                    );
                }
            }
        }
        let unseen = CombatEventView::UnseenAbility {
            caster: Some(attacker),
            target: observer,
            outcome: AbilityOutcome::Miss,
            prose: Some(StrikeProse::NaturalAttack),
        };
        assert!(!unseen.valid_strike_prose(observer));
        for prose in [
            StrikeProse::NaturalAttack,
            StrikeProse::BiteAttempt,
            StrikeProse::ObservedBite,
        ] {
            let anonymous = CombatEventView::AnonymousAbility {
                caster: Some(attacker),
                target: Some(observer),
                outcome: AbilityOutcome::Unaffected,
                prose: Some(prose),
            };
            assert!(!anonymous.valid_strike_prose(observer));
            assert!(serde_json::from_value::<CombatEventView>(
                serde_json::to_value(anonymous).unwrap()
            )
            .is_err());
        }
    }
}
