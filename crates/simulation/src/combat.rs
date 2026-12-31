//! Deterministic combat values. These are authoritative rules, never wire views.
use crate::{ActorId, Game, GameError};
pub(crate) mod contact;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tor_world::Shared;

// Nullable context is explicit for trusted direct rule calls. Requiring the
// field prevents silently decoding progress from a different saved format.
fn deserialize_intention_context<'de, D>(
    deserializer: D,
) -> Result<Option<crate::IntentionId>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<crate::IntentionId>::deserialize(deserializer)
}

pub(crate) use crate::actor_creatures::CombatState;
pub use crate::sequence::PreparationProgress;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preparation {
    #[serde(deserialize_with = "deserialize_intention_context")]
    pub intention: Option<crate::IntentionId>,
    #[serde(deserialize_with = "deserialize_intention_context")]
    pub hold: Option<crate::IntentionId>,
    #[serde(deserialize_with = "deserialize_intention_context")]
    pub origin: Option<crate::IntentionId>,
    pub plan: crate::abilities::Plan,
    pub progress: PreparationProgress,
    pub item_payment: crate::supplies::ItemPayment,
    pub threats: BTreeSet<crate::perception::PerceivedThreat>,
    pub remaining: u64,
    pub started: u64,
    pub active: bool,
}
impl<'de> serde::Deserialize<'de> for Preparation {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "deserialize_intention_context")]
            intention: Option<crate::IntentionId>,
            #[serde(deserialize_with = "deserialize_intention_context")]
            hold: Option<crate::IntentionId>,
            #[serde(deserialize_with = "deserialize_intention_context")]
            origin: Option<crate::IntentionId>,
            plan: crate::abilities::Plan,
            progress: PreparationProgress,
            item_payment: crate::supplies::ItemPayment,
            #[serde(deserialize_with = "crate::perception::read_threats")]
            threats: BTreeSet<crate::perception::PerceivedThreat>,
            remaining: u64,
            started: u64,
            active: bool,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            intention: fields.intention,
            hold: fields.hold,
            origin: fields.origin,
            plan: fields.plan,
            progress: fields.progress,
            item_payment: fields.item_payment,
            threats: fields.threats,
            remaining: fields.remaining,
            started: fields.started,
            active: fields.active,
        })
    }
}

impl Preparation {
    pub fn origin_intention(&self) -> Option<crate::IntentionId> {
        self.origin
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(serialize = "A: Serialize", deserialize = "A: Deserialize<'de>")
)]
pub(crate) struct CombatWorld<A = crate::ai::Ai> {
    pub run: crate::run_policy::RunMode,
    pub selected: Option<ActorId>,
    pub characters: BTreeSet<ActorId>,
    pub hostility: Hostility,
    /// Allies and wariness between factions. Run configuration, fixed
    /// before play like hostility.
    #[serde(default, skip_serializing_if = "relations_empty")]
    pub relations: Shared<FactionRelations>,
    #[serde(deserialize_with = "read_input_boundaries")]
    pub input_boundaries: BTreeMap<ActorId, InputEligibility>,
    /// Shared like the other per-actor tables: every command copies the game
    /// at least twice, and an action changes one actor's entry at most.
    #[serde(deserialize_with = "read_ai_directory")]
    pub ai: crate::chunked_map::ChunkedMap<ActorId, A>,
}

/// Which factions each faction treats as hostile. Run configuration, so it is
/// shared by every copy of a game, and witnesses that snapshot it compare by
/// allocation first.
pub(crate) type Hostility = Shared<BTreeMap<String, BTreeSet<String>>>;

/// Relations between factions besides hostility, each from a faction to the
/// factions it names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionRelations {
    /// Factions a faction cooperates with as it does with its own members:
    /// it answers their alarms, shares sides of a foe with them and grieves
    /// their deaths.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub allies: BTreeMap<String, BTreeSet<String>>,
    /// Factions a faction keeps away from: a creature that sees one of
    /// their members near flees from it, whatever its health.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wary: BTreeMap<String, BTreeSet<String>>,
}
impl FactionRelations {
    pub fn is_empty(&self) -> bool {
        self.allies.is_empty() && self.wary.is_empty()
    }
}
fn relations_empty(relations: &Shared<FactionRelations>) -> bool {
    relations.is_empty()
}

fn read_ai_directory<'de, A: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<crate::chunked_map::ChunkedMap<ActorId, A>, D::Error> {
    crate::checkpoint::read_actor_directory(deserializer).map(Into::into)
}

impl<A> CombatWorld<A> {
    pub(crate) fn with_ai<B>(&self, ai: BTreeMap<ActorId, B>) -> CombatWorld<B> {
        CombatWorld {
            run: self.run.clone(),
            selected: self.selected,
            characters: self.characters.clone(),
            hostility: self.hostility.clone(),
            relations: self.relations.clone(),
            input_boundaries: self.input_boundaries.clone(),
            ai: ai.into(),
        }
    }
}

/// Membership retains Require/Human/Preserve history; this value only gates
/// its input-only pin. A configured detached actor has not been inspected yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InputEligibility {
    Permitted,
    Denied,
    Pending,
}
impl<'de> Deserialize<'de> for InputEligibility {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "permitted" => Ok(Self::Permitted),
            "denied" => Ok(Self::Denied),
            "pending" => Ok(Self::Pending),
            _ => Err(serde::de::Error::custom("Unknown input eligibility")),
        }
    }
}
fn read_input_boundaries<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<ActorId, InputEligibility>, D::Error> {
    struct Boundaries;
    impl<'de> serde::de::Visitor<'de> for Boundaries {
        type Value = BTreeMap<ActorId, InputEligibility>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("unique actor input eligibility entries")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut entries = BTreeMap::new();
            while let Some((actor, eligibility)) = map.next_entry()? {
                if entries.insert(actor, eligibility).is_some() {
                    return Err(serde::de::Error::custom("Duplicate input boundary"));
                }
            }
            Ok(entries)
        }
    }
    deserializer.deserialize_map(Boundaries)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunOutcome {
    pub victor: Option<ActorId>,
    pub deceased: Option<ActorId>,
    pub terminal: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceView {
    pub completed: u16,
    pub total: u16,
    pub next_strike_remaining: u64,
    pub cancel_recovery_remaining: u64,
}
/// Read-only actor-active clock projection. Hosts still authorize disclosure;
/// this value cannot alter scheduling or replace a preparation's frozen plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparationTiming {
    pub preparation_remaining: Option<u64>,
    pub preparation_active: bool,
    pub recovery_remaining: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CombatView {
    /// Exact creature information belongs only to the observer's own actor.
    pub own_stats: Option<crate::creatures::OwnStatsFacts>,
    /// The observer's immutable paid record, never a current subject lookup.
    pub public_plan: Option<tor_world::Shared<crate::public_plan::PublicPlanObservation>>,
    pub hp: u64,
    pub max_hp: u64,
    pub preparation_remaining: Option<u64>,
    pub preparation_active: bool,
    pub recovery_remaining: u64,
    pub sequence: Option<SequenceView>,
    pub actors: Vec<(ActorId, bool, bool, Injury)>,
    /// What the action this view follows did, as far as the observer knows.
    pub events: Vec<DisclosedCombatEvent>,
    /// What the scenario's scripts currently ask of this observer.
    pub goal: Option<crate::scripting::Goal>,
    pub victory: bool,
    pub dead: bool,
    pub terminal: bool,
}

/// How hurt a visible actor looks; never its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Injury {
    Healthy,
    Wounded,
    BadlyWounded,
    NearDeath,
}
impl Injury {
    fn from_health(current: u64, maximum: u64) -> Self {
        if current == maximum {
            Self::Healthy
        } else if u128::from(current) * 4 <= u128::from(maximum) {
            Self::NearDeath
        } else if u128::from(current) * 2 <= u128::from(maximum) {
            Self::BadlyWounded
        } else {
            Self::Wounded
        }
    }
}

/// A perceptible cause of a scheduled primary that never ran.
/// This classification never names a target or assigns blame for movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrikeUnavailableReason {
    MeleeOutOfReach,
}

/// Historical upper bound on naming the source of a resolved activity.
/// This is publication metadata, independent of the authoritative Outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceAbilityDisclosure {
    Public,
    InitiatorOnly,
    Concealed,
}
impl<'de> Deserialize<'de> for SourceAbilityDisclosure {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "public" => Ok(Self::Public),
            "initiator_only" => Ok(Self::InitiatorOnly),
            "concealed" => Ok(Self::Concealed),
            _ => Err(serde::de::Error::custom(
                "invalid source ability disclosure",
            )),
        }
    }
}
impl SourceAbilityDisclosure {
    pub(crate) fn permits(self, observer: ActorId, initiator: ActorId) -> bool {
        match self {
            Self::Public => true,
            Self::InitiatorOnly => observer == initiator,
            Self::Concealed => false,
        }
    }
    pub(crate) fn restricted_by(self, ceiling: Self) -> Self {
        match (self, ceiling) {
            (Self::Concealed, _) | (_, Self::Concealed) => Self::Concealed,
            (Self::InitiatorOnly, _) | (_, Self::InitiatorOnly) => Self::InitiatorOnly,
            _ => Self::Public,
        }
    }
}

/// Gameplay delivery, independent of any client's particles or animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectDelivery {
    Ray,
    Projectile,
    Target,
    Area,
}

/// A coarse disclosed material cue, never an item identity or damage amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectCue {
    Neutral,
    Physical,
    Fire,
    Cold,
    Lightning,
    Poison,
    Healing,
    Status,
}

/// Server timing semantics. Cosmetic display duration is client-selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectTiming {
    Instant,
}

/// Presentation form is independent of the authoritative delivery footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectAppearance {
    Bolt,
    Missile,
    Flash,
    Halo,
    Cloud,
    StatusIndicator,
}

/// Internal frozen cosmetic source. Never adapted to the public wire wholesale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectObjectOrigin {
    pub(crate) subject: crate::ItemId,
    pub(crate) ordinary: crate::appearance_catalog::ObjectPresentation,
    #[serde(deserialize_with = "crate::event_history::read_effect_object_observers")]
    pub(crate) observers: std::collections::BTreeMap<ActorId, Option<u64>>,
}

/// The internal origin of a spatial cue. Environmental effects are not abilities
/// and do not permit a caster or an ability reference on the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialEffectSource {
    Ability(crate::content_ids::AbilityId),
    Teleport(TeleportEndpoint),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeleportEndpoint {
    Departure,
    Arrival,
}

impl TeleportEndpoint {
    pub(crate) fn appearance(self) -> EffectAppearance {
        match self {
            Self::Departure => EffectAppearance::Flash,
            Self::Arrival => EffectAppearance::Halo,
        }
    }

    pub(crate) fn style(self) -> &'static str {
        match self {
            Self::Departure => "teleport.departure",
            Self::Arrival => "teleport.arrival",
        }
    }
}

/// Authoritative traversed geometry. Segments never bridge a topology discontinuity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialEffect {
    pub actor: ActorId,
    /// Resolved contact endpoint, if any. Its event-time identity gates path disclosure.
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub target: Option<ActorId>,
    pub source: SpatialEffectSource,
    pub source_disclosure: SourceAbilityDisclosure,
    pub tick: u64,
    pub timing: EffectTiming,
    pub appearance: EffectAppearance,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub object_origin: Option<EffectObjectOrigin>,
    pub delivery: EffectDelivery,
    pub cue: EffectCue,
    #[serde(deserialize_with = "crate::event_history::read_effect_segments")]
    pub segments: Vec<Vec<tor_world::Location>>,
}

/// Presentation of a disclosed strike without changing its mechanical result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeProse {
    DescribedContact,
    BiteAttempt,
    ObservedBite,
    NaturalAttack,
}

/// One disclosed event for every data-defined ability, including the basic attack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisclosedCombatEvent {
    /// Frozen event-time disclosure, remapped only through currently visible cells.
    Effect {
        caster: Option<ActorId>,
        caster_reference: Option<crate::perception::ActorReferenceKind>,
        ability: Option<(crate::content_ids::AbilityId, String)>,
        tick: u64,
        timing: EffectTiming,
        appearance: EffectAppearance,
        object: Option<crate::appearance_catalog::ObjectPresentation>,
        visual: crate::rules::EffectVisual,
        style: Option<String>,
        delivery: EffectDelivery,
        cue: EffectCue,
        segments: Vec<Vec<tor_world::Position>>,
    },
    /// Observable activity with no license to name its source ability.
    AnonymousAbility {
        caster: Option<ActorId>,
        caster_reference: Option<crate::perception::ActorReferenceKind>,
        target: Option<ActorId>,
        target_reference: Option<crate::perception::ActorReferenceKind>,
        outcome: crate::abilities::OutcomeStatus,
        prose: Option<StrikeProse>,
    },
    /// Personally experienced activity whose source identity/technique is hidden.
    UnseenAbility {
        caster: Option<ActorId>,
        target: ActorId,
        outcome: crate::abilities::OutcomeStatus,
        prose: Option<StrikeProse>,
    },
    EscapeResolved {
        hold: crate::linked_hold::HoldId,
        success: bool,
    },
    Ability {
        caster: Option<ActorId>,
        caster_reference: Option<crate::perception::ActorReferenceKind>,
        target: Option<ActorId>,
        target_reference: Option<crate::perception::ActorReferenceKind>,
        id: crate::content_ids::AbilityId,
        name: String,
        outcome: crate::abilities::OutcomeStatus,
        strike: Option<u16>,
        prose: Option<StrikeProse>,
    },
    /// A primary never attempted because its target was unavailable.
    /// It has no target reaction or new target-identity disclosure.
    StrikeUnavailable {
        caster: ActorId,
        strike: u16,
        reason: Option<StrikeUnavailableReason>,
    },
    /// A personally experienced standalone condition, without hidden provenance.
    Condition {
        id: crate::content_ids::ConditionId,
        name: String,
        /// A bear trap sprang and holds the observer with it.
        bear_trap: bool,
    },
    Interrupted {
        actor: ActorId,
    },
    Died {
        actor: ActorId,
        reference: crate::perception::ActorReferenceKind,
        cause: DeathCause,
    },
}
/// Why an actor died: an exhausted food reserve, or Health lost any other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathCause {
    Injury,
    Starvation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SequenceEnd {
    Completed,
    Abandoned,
}
/// Sensation described to the actual target by a separate committed message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactCue {
    Bite,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum CombatEvent {
    Effect {
        effect: SpatialEffect,
    },
    #[serde(deserialize_with = "crate::escape::read_completion")]
    EscapeResolved {
        actor: ActorId,
        hold: crate::linked_hold::HoldId,
        success: bool,
        intention: Option<crate::IntentionId>,
    },
    #[serde(deserialize_with = "deserialize_respec_completion")]
    RespecCompleted {
        actor: ActorId,
        basis: crate::player_advancement::AdvancementBasis,
        replacement: crate::player_respec::ReplacementOperation,
        #[serde(deserialize_with = "deserialize_intention_context")]
        intention: Option<crate::IntentionId>,
    },
    #[serde(deserialize_with = "deserialize_resolved")]
    Resolved {
        outcome: crate::abilities::Outcome,
        #[serde(deserialize_with = "crate::bounded::required_option")]
        strike: Option<u16>,
        source_disclosure: SourceAbilityDisclosure,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        contact_cue: Option<ContactCue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unavailable_reason: Option<StrikeUnavailableReason>,
    },
    SequenceEnded {
        actor: ActorId,
        #[serde(deserialize_with = "deserialize_intention_context")]
        intention: Option<crate::IntentionId>,
        reason: SequenceEnd,
    },
    #[serde(deserialize_with = "deserialize_curse_blocked")]
    ItemCurseBlocked {
        actor: ActorId,
        item: crate::ItemId,
        intention: Option<crate::IntentionId>,
    },
    #[serde(deserialize_with = "deserialize_item_refused")]
    ItemRefused {
        actor: ActorId,
        work: crate::Work,
        intention: Option<crate::IntentionId>,
        reason: crate::ItemRefusal,
    },
    ItemCompleted {
        actor: ActorId,
        work: crate::Work,
        intention: Option<crate::IntentionId>,
    },
    Interrupted {
        #[serde(deserialize_with = "deserialize_intention_context")]
        intention: Option<crate::IntentionId>,
        actor: ActorId,
    },
    Died {
        actor: ActorId,
        cause: DeathCause,
    },
}

// Serde supplies the named variant's fields in declaration order.
type ResolvedStrikeFields = (
    crate::abilities::Outcome,
    Option<u16>,
    SourceAbilityDisclosure,
    Option<ContactCue>,
    Option<StrikeUnavailableReason>,
);

fn deserialize_resolved<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<ResolvedStrikeFields, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        outcome: crate::abilities::Outcome,
        #[serde(deserialize_with = "crate::bounded::required_option")]
        strike: Option<u16>,
        source_disclosure: SourceAbilityDisclosure,
        #[serde(default)]
        contact_cue: Option<ContactCue>,
        #[serde(default)]
        unavailable_reason: Option<StrikeUnavailableReason>,
    }
    let f: Fields = crate::bounded::named_map(d)?;
    if f.outcome.ability.is_none() && f.source_disclosure != SourceAbilityDisclosure::Public {
        return Err(serde::de::Error::custom(
            "source disclosure requires an ability",
        ));
    }
    if f.contact_cue.is_some()
        && (f.strike.is_none()
            || f.outcome.ability.is_none()
            || f.outcome.actor == f.outcome.target
            || f.outcome.result == crate::abilities::OutcomeStatus::Miss)
    {
        return Err(serde::de::Error::custom(
            "contact cue requires a hostile primary",
        ));
    }
    if f.unavailable_reason.is_some()
        && (f.strike.is_none()
            || f.outcome.actor == f.outcome.target
            || f.outcome.ability.is_none()
            || f.source_disclosure != SourceAbilityDisclosure::Public
            || f.outcome.participation
                != crate::abilities::AttemptedParticipation::blocked(
                    None,
                    crate::abilities::UnselectedReason::UnavailableTarget,
                ))
    {
        return Err(serde::de::Error::custom(
            "unavailability reason requires an unattempted primary",
        ));
    }
    Ok((
        f.outcome,
        f.strike,
        f.source_disclosure,
        f.contact_cue,
        f.unavailable_reason,
    ))
}

fn deserialize_curse_blocked<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<(ActorId, crate::ItemId, Option<crate::IntentionId>), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        actor: ActorId,
        item: crate::ItemId,
        #[serde(deserialize_with = "deserialize_intention_context")]
        intention: Option<crate::IntentionId>,
    }
    let f: Fields = crate::bounded::named_map(d)?;
    if f.item.0 == 0 || f.item.0 == u64::MAX {
        return Err(serde::de::Error::custom("invalid blocked equipment"));
    }
    Ok((f.actor, f.item, f.intention))
}

fn deserialize_item_refused<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<
    (
        ActorId,
        crate::Work,
        Option<crate::IntentionId>,
        crate::ItemRefusal,
    ),
    D::Error,
> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        actor: ActorId,
        work: crate::Work,
        #[serde(deserialize_with = "deserialize_intention_context")]
        intention: Option<crate::IntentionId>,
        reason: crate::ItemRefusal,
    }
    let f: Fields = crate::bounded::named_map(d)?;
    if f.actor.0 == 0
        || !matches!(&f.work, crate::Work::Zap { item, .. } if item.0 != 0 && item.0 != u64::MAX)
    {
        return Err(serde::de::Error::custom("invalid refused device work"));
    }
    Ok((f.actor, f.work, f.intention, f.reason))
}

// A derived externally tagged struct variant accepts positional JSON bytes.
// Keep the public event shape and all historical variants intact, while the new
// private completion payload requires named fields at the actual byte boundary.
fn deserialize_respec_completion<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<
    (
        ActorId,
        crate::player_advancement::AdvancementBasis,
        crate::player_respec::ReplacementOperation,
        Option<crate::IntentionId>,
    ),
    D::Error,
> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        actor: ActorId,
        basis: crate::player_advancement::AdvancementBasis,
        replacement: crate::player_respec::ReplacementOperation,
        #[serde(deserialize_with = "deserialize_intention_context")]
        intention: Option<crate::IntentionId>,
    }
    let fields: Fields = crate::bounded::named_map(deserializer)?;
    Ok((
        fields.actor,
        fields.basis,
        fields.replacement,
        fields.intention,
    ))
}

impl CombatWorld {
    pub fn new() -> Self {
        Self {
            run: crate::run_policy::RunMode::default(),
            selected: None,
            characters: BTreeSet::new(),
            hostility: Hostility::default(),
            relations: Shared::default(),
            input_boundaries: BTreeMap::new(),
            ai: Default::default(),
        }
    }
}

/// Result of the ordinary melee availability authority. An endpoint miss
/// includes the scene's disclosure restriction; it does not identify motion,
/// an intervening body, or a cause the observer is entitled to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttackReach {
    Reachable,
    NoDisclosedEndpoint,
    Unavailable,
}

impl Game {
    pub(crate) fn combat_valid(&self) -> bool {
        self.combat_valid_with_detached_tokens(false)
    }

    /// Arrival validation precedes streaming pins, which may load the other
    /// token partner on the next attempt. Completed boundaries are strict.
    pub(crate) fn combat_valid_with_detached_tokens(&self, allow_detached: bool) -> bool {
        // Characters may be detached, or not built yet, like anyone else;
        // reference points and pins, not these checks, decide what's loaded.
        // An input pin keeps eligible actors active after a transition. An
        // authored voluntary denial suppresses that input-only pin until thaw.
        let known = |id: &ActorId| self.actors.contains_key(id) || self.detached_actor(*id);
        self.combat
            .input_boundaries
            .iter()
            .all(|(id, eligibility)| {
                known(id)
                    && (!self.actors.contains_key(id)
                        || *eligibility == self.actor_input_eligibility(*id))
            })
            && self
                .combat
                .selected
                .is_none_or(|id| known(&id) && self.combat.characters.contains(&id))
            && self.combat.characters.iter().all(known)
            && self.run_policy_valid()
            && self.actors.iter().all(|(id, actor)| {
                self.work_state_valid(*id)
                    && self.token_reservations_valid(*id, allow_detached)
                    && actor.combat.as_ref().is_none_or(|c| c.valid())
                    && self.behavior_valid(*id, actor)
                    && self.awareness_valid(*id, actor)
                    && self.control_valid(*id, actor)
            })
            && self.combat.ai.iter().all(|(id, ai)| {
                self.health(*id).is_some()
                    && ai.profile.valid()
                    && ai.visits.keys().all(|at| self.world.knows(*at))
                    && ai
                        .exploration_destination
                        .is_none_or(|at| self.world.knows(at))
            })
    }
    pub(crate) fn combat_view(
        &self,
        id: ActorId,
        perceived: &crate::perception::PerceptionProjection,
    ) -> Option<CombatView> {
        let a = self.actors.get(&id)?;
        let creature = self.creature(id)?;
        let timing = self.preparation_timing(id)?;
        let actors = perceived
            .iter()
            .filter(|(other, perceived)| {
                **other != id
                    && self.actors[other].alive()
                    && perceived.disclosure == crate::perception::ActorDisclosure::Creature
            })
            .filter_map(|(other, perceived)| {
                self.combat_actor_view(id, *other, perceived.disclosure)
            })
            .collect();
        let events = self.disclosed_event_history(id);
        let mut own_stats = creature.own_stats_facts();
        own_stats.mark_bear_traps(|condition| self.held_by_bear_trap(id, condition));
        Some(CombatView {
            own_stats: Some(own_stats),
            public_plan: a.public_plan.clone(),
            hp: creature.health().current(),
            max_hp: creature.health().maximum(),
            preparation_remaining: timing.preparation_remaining,
            preparation_active: timing.preparation_active,
            recovery_remaining: timing.recovery_remaining,
            sequence: a
                .pending
                .as_ref()
                .and_then(|p| p.sequence_view(self.actor_clock(id))),
            actors,
            events,
            goal: self
                .script
                .as_ref()
                .and_then(|script| script.goal(id))
                .cloned(),
            victory: self.run_outcome().victor.is_some(),
            dead: creature.health().dead(),
            terminal: self.run_outcome().terminal,
        })
    }
    pub(crate) fn combat_actor_view(
        &self,
        observer: ActorId,
        other: ActorId,
        disclosure: crate::perception::ActorDisclosure,
    ) -> Option<(ActorId, bool, bool, Injury)> {
        let actor = self.actors.get(&other)?;
        if observer == other || !actor.alive() {
            return None;
        }
        let combat = actor.combat.as_ref()?;
        Some((
            other,
            self.perceived_hostile(observer, other, disclosure),
            self.allied(observer, other),
            Injury::from_health(combat.hp(), combat.creature().health().maximum()),
        ))
    }
    pub fn configure_run(
        &mut self,
        selected: ActorId,
        characters: BTreeSet<ActorId>,
        hostility: BTreeMap<String, BTreeSet<String>>,
    ) -> Result<(), GameError> {
        let run = crate::run_policy::RunMode::Adventure(crate::run_policy::AdventureRun {
            outcome: RunOutcome::default(),
            scoring: None,
        });
        self.configure_run_policy(selected, characters, hostility, run)
    }

    pub fn configure_arena_run(
        &mut self,
        selected: ActorId,
        participants: BTreeSet<ActorId>,
        hostility: BTreeMap<String, BTreeSet<String>>,
    ) -> Result<(), GameError> {
        self.configure_arena_run_with_limits(
            selected,
            participants,
            hostility,
            crate::arena::ArenaLimits::default(),
        )
    }
    pub fn configure_arena_run_with_limits(
        &mut self,
        selected: ActorId,
        participants: BTreeSet<ActorId>,
        hostility: BTreeMap<String, BTreeSet<String>>,
        limits: crate::arena::ArenaLimits,
    ) -> Result<(), GameError> {
        if self.combat.selected.is_some() {
            return Err(GameError::Run(
                crate::run_policy::RunError::AlreadyConfigured,
            ));
        }
        if participants
            .iter()
            .any(|id| self.creature(*id).is_none() || !self.alive(*id))
        {
            return Err(GameError::Run(
                crate::run_policy::RunError::InvalidParticipants,
            ));
        }
        let run = crate::arena::ArenaRun::new(limits, self.tick)
            .ok_or(GameError::Run(crate::run_policy::RunError::InvalidLimits))?;
        self.configure_run_policy(
            selected,
            participants,
            hostility,
            crate::run_policy::RunMode::Arena(run),
        )
    }
    fn configure_run_policy(
        &mut self,
        selected: ActorId,
        characters: BTreeSet<ActorId>,
        hostility: BTreeMap<String, BTreeSet<String>>,
        run: crate::run_policy::RunMode,
    ) -> Result<(), GameError> {
        if (self.combat.run.arena().is_some() && self.combat.selected.is_some())
            || self.rogue_accounting().is_some()
        {
            return Err(GameError::Run(
                crate::run_policy::RunError::AlreadyConfigured,
            ));
        }
        let known = |id: &ActorId| self.actors.contains_key(id) || self.detached_actor(*id);
        if !known(&selected) || !characters.contains(&selected) || !characters.iter().all(known) {
            return Err(GameError::UnknownActor);
        }
        let mut candidate = self.clone();
        candidate.begin_effect_publication()?;
        candidate.combat.run = run;
        candidate.combat.selected = Some(selected);
        candidate.combat.input_boundaries.clear();
        candidate
            .combat
            .input_boundaries
            .insert(selected, candidate.actor_input_eligibility(selected));
        candidate.combat.characters = characters;
        candidate.combat.hostility = Shared::new(hostility);
        candidate.lifecycle.awareness_contexts = Default::default();
        candidate.reconcile_recovery_contexts()?;
        candidate.check_run_policy()?;
        candidate.finish_effect_publication()?;
        *self = candidate;
        Ok(())
    }

    /// A narrow relation for supportive targeting; nonhostility alone is not
    /// alliance. Members of one nonempty faction are allies, and so is a
    /// faction's declared ally.
    pub fn allied(&self, actor: ActorId, target: ActorId) -> bool {
        let faction = |id| {
            self.actors
                .get(&id)
                .and_then(|actor| actor.combat.as_ref())
                .map(|combat| combat.identity.faction.as_str())
        };
        matches!((faction(actor), faction(target)), (Some(a), Some(b))
            if !a.is_empty()
                && (a == b
                    || self
                        .combat
                        .relations
                        .allies
                        .get(a)
                        .is_some_and(|allies| allies.contains(b))))
            && !self.hostile(actor, target)
            && !self.faction_hostile(target, actor)
    }

    /// Whether `actor`'s faction is wary of `other`'s.
    pub(crate) fn faction_wary(&self, actor: ActorId, other: ActorId) -> bool {
        if self.combat.relations.wary.is_empty() {
            return false;
        }
        let faction = |id| {
            self.actors
                .get(&id)
                .and_then(|actor| actor.combat.as_ref())
                .map(|combat| combat.identity.faction.as_str())
        };
        matches!((faction(actor), faction(other)), (Some(a), Some(b))
            if self.combat.relations.wary.get(a).is_some_and(|wary| wary.contains(b)))
    }

    /// Declare allies and wariness between factions. Part of the run's
    /// configuration, so only before play begins.
    pub fn configure_faction_relations(
        &mut self,
        relations: FactionRelations,
    ) -> Result<(), GameError> {
        self.combat.relations = Shared::new(relations);
        Ok(())
    }

    pub fn hostile(&self, actor: ActorId, target: ActorId) -> bool {
        actor != target
            && (self.faction_hostile(actor, target)
                || self
                    .actors
                    .get(&actor)
                    .and_then(|owner| owner.engagement_at(self.actor_clock(actor)))
                    .is_some_and(|engagement| {
                        engagement.target == target
                            && engagement.reference
                                == crate::perception::ActorReferenceKind::Creature
                    }))
    }

    pub(crate) fn faction_hostile(&self, actor: ActorId, target: ActorId) -> bool {
        let faction = |id| {
            self.actors
                .get(&id)
                .and_then(|a| a.combat.as_ref())
                .map(|c| &c.identity.faction)
        };
        match (faction(actor), faction(target)) {
            (Some(a), Some(b)) => self
                .combat
                .hostility
                .get(a)
                .is_some_and(|enemies| enemies.contains(b)),
            _ => false,
        }
    }

    pub fn health(&self, actor: ActorId) -> Option<(u64, u64)> {
        let state = self.actors.get(&actor)?.combat.as_ref()?;
        Some((state.hp(), state.creature().health().maximum()))
    }

    /// Internal single-effect application inside the caller's transaction.
    pub(crate) fn apply_damage(
        &mut self,
        actor: ActorId,
        damage: &crate::damage::DamageSpec,
    ) -> Result<u32, GameError> {
        self.apply_damage_with_cause(actor, damage, None)
    }

    /// Future forced-motion episodes pass their bounded original owner here.
    /// Ordinary gravity remains unattributed; a later voluntary move must clear
    /// its causal episode before reaching this shared damage boundary.
    pub(crate) fn apply_damage_with_cause(
        &mut self,
        actor: ActorId,
        damage: &crate::damage::DamageSpec,
        cause: Option<&crate::earned_growth::FatalCause>,
    ) -> Result<u32, GameError> {
        self.settle_actor_time(actor)?;
        let Some(creature) = self.creature(actor) else {
            // Noncombat bodies participate in physics but have no injury pool.
            return self
                .actors
                .get(&actor)
                .map(|_| 0)
                .ok_or(GameError::UnknownActor);
        };
        let before = creature.health().current();
        let snapshot = crate::abilities::Snapshot::capture(&creature);
        let effects = [crate::abilities::PlannedEffect::Damage {
            damage: damage.clone(),
        }];
        let plan = crate::abilities::ResolutionPlan::Effects {
            actor: cause.map_or(actor, |cause| cause.owner),
            target: actor,
            effects: &effects,
        };
        let owner = crate::DrawOwner::Actor(actor);
        let mut rng = self.draws.stream(owner);
        let outcome = crate::abilities::resolve(plan, &snapshot, &mut rng, &mut ())?;
        self.draws.store(owner, rng);
        self.apply_resolved_outcome_with_origin(
            outcome,
            crate::lifecycle::ResolutionPublication::Standalone,
            &mut crate::lifecycle::DamageActivityGuard::default(),
            cause.map(|cause| cause.origin.clone()),
        )?;
        u32::try_from(
            before.saturating_sub(
                self.creature(actor)
                    .ok_or(GameError::UnknownActor)?
                    .health()
                    .current(),
            ),
        )
        .map_err(|_| GameError::Build(crate::creatures::BuildError::Arithmetic))
    }

    pub fn alive(&self, id: ActorId) -> bool {
        self.actors.get(&id).is_some_and(|a| a.alive())
    }

    pub fn combat_events(&self) -> &[CombatEvent] {
        &self.event_log
    }

    pub fn preparation(&self, actor: ActorId) -> Option<&Preparation> {
        self.actors.get(&actor)?.pending.as_ref()
    }

    /// Every loaded actor's preparation, in identity order.
    pub fn preparations(&self) -> impl Iterator<Item = (ActorId, &Preparation)> + '_ {
        self.actors
            .iter()
            .filter_map(|(id, actor)| Some((*id, actor.pending.as_ref()?)))
    }

    pub fn preparation_timing(&self, actor: ActorId) -> Option<PreparationTiming> {
        let state = self.actors.get(&actor)?;
        let clock = self.actor_clock(actor);
        Some(PreparationTiming {
            preparation_remaining: state
                .pending
                .as_ref()
                .map(|pending| pending.remaining_at(clock)),
            preparation_active: state.pending.as_ref().is_some_and(|pending| pending.active),
            recovery_remaining: if state.pending.is_none() {
                state.ready_at.saturating_sub(clock)
            } else {
                0
            },
        })
    }

    pub fn pause_preparation(&mut self, actor: ActorId) -> Option<crate::Work> {
        let mut outcome = self.actor_outcome(actor).ok()?;
        let work = outcome.pause(self.actor_clock(actor))?;
        let prepared = self.prepare_actor_outcome(outcome).ok()?;
        self.publish_actor_effect(prepared, false).ok()?;
        Some(work)
    }

    pub fn attack_available(&self, actor: ActorId, target: ActorId) -> bool {
        self.attack_reach(actor, target) == AttackReach::Reachable
    }

    pub(crate) fn attack_reach(&self, actor: ActorId, target: ActorId) -> AttackReach {
        // These gates stay live even when geometry is retained. In particular,
        // a non-combat actor is "alive" for other systems but cannot make contact.
        if actor == target
            || [actor, target].into_iter().any(|id| {
                self.actors
                    .get(&id)
                    .and_then(|state| state.combat.as_ref())
                    .is_none_or(|combat| combat.hp() == 0)
            })
        {
            return AttackReach::Unavailable;
        }
        if self.across_planes(actor, target) {
            // Contact across planes runs from the counterpart placement, which
            // depends on the target; local awareness there discloses touch.
            return if self.attack_available_in_scene(actor, target, &[]) {
                AttackReach::Reachable
            } else {
                AttackReach::Unavailable
            };
        }
        let Ok(snapshot) = self.scene_snapshot_shared(actor) else {
            return AttackReach::Unavailable;
        };
        let target = &self.actors[&target];
        let Some(body) = self.body_cells(target.location, target.orientation, &target.body) else {
            return AttackReach::Unavailable;
        };
        let endpoints = snapshot.contact_locations(self, actor);
        if body.iter().any(|(at, _)| endpoints.contains(at)) {
            if self.ward_bars_melee_at(actor, body.iter().map(|(at, _)| *at)) {
                return AttackReach::Unavailable;
            }
            AttackReach::Reachable
        } else {
            AttackReach::NoDisclosedEndpoint
        }
    }
    pub(crate) fn attack_available_in_scene(
        &self,
        actor: ActorId,
        target: ActorId,
        scene: &[tor_world::SightCell],
    ) -> bool {
        self.melee_reachable_in_scene(actor, target, scene) && !self.ward_bars_melee(actor, target)
    }

    pub(crate) fn melee_neighbor(
        &self,
        from: tor_world::Location,
        delta: [i64; 3],
    ) -> Option<tor_world::Location> {
        self.melee_neighbor_frame(from, delta)
            .map(|(location, _)| location)
    }

    pub(crate) fn next_attack_tick(&self) -> Option<u64> {
        crate::read_set::schedule(|| {
            self.actors
                .iter()
                .filter(|(id, _)| !self.actor_frozen(**id))
                .filter_map(|(_, a)| a.pending.as_ref())
                .filter(|p| p.active)
                .map(|p| p.started + p.remaining)
                .min()
        })
    }
}

impl crate::Actor {
    pub(crate) fn alive(&self) -> bool {
        self.combat.as_ref().is_none_or(|c| c.hp() > 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageType {
    Energy,
    Impact,
    Keen,
    Spirit,
    Vital,
    Psychic,
}

/// Collision injury saturates at the same bound as Health and DamageSpec.
pub fn impact_damage(incoming_velocity: i64) -> u32 {
    incoming_velocity
        .unsigned_abs()
        .saturating_sub(2048)
        .div_ceil(512)
        .min(crate::limits::NUMERIC as u64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, ActorId, Game};

    #[test]
    fn arena_setup_requires_loaded_creature_backed_participants() {
        let mut game = fixture();
        let before = game.clone();
        assert_eq!(
            game.configure_arena_run(ActorId(1), BTreeSet::from([ActorId(1)]), BTreeMap::new()),
            Err(GameError::Run(
                crate::run_policy::RunError::InvalidParticipants
            ))
        );
        assert_eq!(game, before);
    }

    #[test]
    fn injury_and_death_reject_invalid_creature_state_with_rule_errors() {
        let mut game = fixture();
        let before = game.clone();
        assert_eq!(
            crate::test_creatures::injure(&mut game, ActorId(1), 1),
            Err(GameError::Rule(
                crate::abilities::RuleError::InvalidDefinition
            ))
        );
        assert_eq!(game, before);
        configure_subject(&mut game, ActorId(1), 0, 60);
        crate::test_creatures::injure(&mut game, ActorId(1), 0).unwrap();
        assert!(game.alive(ActorId(1)));
        assert!(!game
            .combat_events()
            .iter()
            .any(|event| matches!(event, CombatEvent::Died { .. })));
    }

    #[test]
    fn damage_preserves_shared_snapshots_and_unrelated_creatures() {
        // Writing actor 1 copies the chunk directory (one handle per 32
        // identities) and actor 1's chunk (identities 1 to 31), not the table.
        for (count, entries_copied) in [(16, 1 + 16), (256, 9 + 31), (4096, 129 + 31)] {
            let mut world = tor_world::World::new(vec![], vec![]).unwrap();
            world
                .add_region(tor_world::Region {
                    id: tor_world::RegionId(1),
                    name: "combat".into(),
                    bounds: tor_world::Extent::new(count + 2, 3, 1).unwrap(),
                })
                .unwrap();
            let mut game = Game::new(world, 42, test_content());
            for x in 0..count {
                let actor = game
                    .spawn_actor(
                        tor_world::Location {
                            region: tor_world::RegionId(1),
                            position: tor_world::Position { x, y: 1, z: 0 },
                        },
                        std::num::NonZeroU64::new(100).unwrap(),
                    )
                    .unwrap();
                configure_subject(&mut game, actor, 0, 60);
            }
            let old = game.clone();
            let before = crate::diagnostics::work_counts();
            assert_eq!(
                game.apply_damage(
                    ActorId(1),
                    &crate::damage::DamageSpec::new(
                        vec![crate::damage::DamageComponent::fixed(
                            DamageType::Impact,
                            None,
                            1
                        )],
                        None
                    )
                    .unwrap()
                ),
                Ok(1)
            );
            let copied = crate::diagnostics::work_counts();
            assert_eq!(copied.actor_table_copies - before.actor_table_copies, 1);
            assert_eq!(
                copied.actor_table_entries_copied - before.actor_table_entries_copied,
                entries_copied,
                "{count} actors"
            );
            game.apply_damage(
                ActorId(2),
                &crate::damage::DamageSpec::new(
                    vec![crate::damage::DamageComponent::fixed(
                        DamageType::Impact,
                        None,
                        1,
                    )],
                    None,
                )
                .unwrap(),
            )
            .unwrap();
            assert_eq!(
                crate::diagnostics::work_counts().actor_table_entries_copied,
                copied.actor_table_entries_copied,
                "a second injury in the same transaction must not clone the actor table again"
            );
            assert_eq!(
                crate::diagnostics::work_counts().actor_table_copies - copied.actor_table_copies,
                1,
                "the second distinct shared actor payload is copied, not every actor"
            );
            assert_eq!(old.health(ActorId(2)), Some((30, 30)));
            assert_eq!(game.health(ActorId(2)), Some((29, 30)));
            assert_eq!(old.health(ActorId(1)), Some((30, 30)));
            assert_eq!(game.health(ActorId(1)), Some((29, 30)));
            assert_eq!(
                old.health(ActorId(count as u64)),
                game.health(ActorId(count as u64))
            );
        }
    }

    fn fixture() -> Game {
        let mut game = Game::two_room_in_stone(42, test_content());
        game.spawn_actor(
            tor_world::Location {
                region: tor_world::RegionId(1),
                position: tor_world::Position { x: 1, y: 1, z: 0 },
            },
            std::num::NonZeroU64::new(100).unwrap(),
        )
        .unwrap();
        game
    }

    fn subject(bonus: i32, wind_up: u64) -> crate::creatures::Species {
        let mut species = crate::test_creatures::species();
        species.id =
            crate::content_ids::SpeciesId::new(format!("combat_{bonus}_{wind_up}")).unwrap();
        species.melee = crate::attacks::NaturalAttack::from_melee(crate::test_creatures::melee(
            bonus,
            wind_up,
            DamageType::Impact,
            4,
        ))
        .unwrap();
        species
    }
    fn configure_subject(game: &mut Game, actor: ActorId, bonus: i32, wind_up: u64) {
        let build = crate::creatures::CreatureBuild::new(
            game.content().clone(),
            subject(bonus, wind_up).id,
            crate::progression::HdLedger::seeded(vec![crate::progression::HdSource::Racial], 42)
                .unwrap(),
            crate::attributes::ManaBinding::Intellect,
            [
                tor_simulation::attributes::Skill::Deception,
                tor_simulation::attributes::Skill::Persuasion,
            ],
        )
        .unwrap();
        game.configure_creature(
            actor,
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.subject".parse().unwrap(),
                name: "subject".into(),
                faction: "neutral".into(),
            },
            build,
        )
        .unwrap();
    }
    fn test_content() -> std::sync::Arc<crate::creatures::Content> {
        let mut catalog = crate::creatures::ScenarioCatalog::default();
        for species in [subject(0, 60), subject(100, 60), subject(100, 30)] {
            catalog.species.insert(species.id.clone(), species);
        }
        crate::creatures::Content::new(crate::test_creatures::ruleset(), catalog).unwrap()
    }

    fn opponents() -> Game {
        opponents_with_windups([60, 60])
    }

    fn opponents_with_windups(wind_ups: [u64; 2]) -> Game {
        let mut game = fixture();
        game.spawn_actor(
            tor_world::Location {
                region: tor_world::RegionId(1),
                position: tor_world::Position { x: 2, y: 1, z: 0 },
            },
            std::num::NonZeroU64::new(100).unwrap(),
        )
        .unwrap();
        for (id, wind_up) in [ActorId(1), ActorId(2)].into_iter().zip(wind_ups) {
            configure_subject(&mut game, id, 100, wind_up);
        }
        game
    }

    #[test]
    fn attacks_resolve_after_windup_and_charge_recovery() {
        let mut game = opponents();
        game.act(
            ActorId(1),
            Action::UseAbility {
                id: crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                invocation: crate::abilities::AbilityInvocation::actor_target(ActorId(2)),
                supplies: Default::default(),
            },
        )
        .unwrap();
        assert_eq!(game.tick(), 0);
        assert_eq!(game.health(ActorId(2)), Some((30, 30)));
        game.act(ActorId(2), Action::Wait).unwrap();
        assert_eq!(game.tick(), 100);
        assert_eq!(game.health(ActorId(2)), Some((26, 30)));
        assert!(game.preparation(ActorId(1)).is_none());
    }

    #[test]
    fn earlier_hit_interrupts_without_erasing_spent_preparation() {
        let mut game = opponents_with_windups([60, 30]);
        game.act(
            ActorId(1),
            Action::UseAbility {
                id: crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                invocation: crate::abilities::AbilityInvocation::actor_target(ActorId(2)),
                supplies: Default::default(),
            },
        )
        .unwrap();
        game.act(
            ActorId(2),
            Action::UseAbility {
                id: crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                invocation: crate::abilities::AbilityInvocation::actor_target(ActorId(1)),
                supplies: Default::default(),
            },
        )
        .unwrap();
        assert_eq!(game.tick(), 30);
        let progress = game.preparation(ActorId(1)).unwrap();
        assert!(!progress.active);
        assert_eq!(progress.remaining, 30);
        assert_eq!(game.health(ActorId(1)), Some((26, 30)));
        game.act(
            ActorId(1),
            Action::UseAbility {
                id: crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                invocation: crate::abilities::AbilityInvocation::actor_target(ActorId(2)),
                supplies: Default::default(),
            },
        )
        .unwrap();
        assert_eq!(game.health(ActorId(2)), Some((26, 30)));
        assert_eq!(game.tick(), 70);
    }

    #[test]
    fn death_drops_once_and_removes_living_occupancy() {
        let mut game = opponents();
        let damage = crate::damage::DamageSpec::new(
            vec![crate::damage::DamageComponent::fixed(
                DamageType::Vital,
                None,
                100,
            )],
            None,
        )
        .unwrap();
        assert_eq!(game.apply_damage(ActorId(2), &damage), Ok(30));
        let count = game.items.len();
        assert_eq!(game.apply_damage(ActorId(2), &damage), Ok(0));
        assert_eq!(game.items.len(), count);
        assert!(!game.alive(ActorId(2)));
        assert!(!game.occupied(game.actors[&ActorId(2)].location));
    }

    #[test]
    fn authored_combat_survives_checkpoints_without_changing_rng() {
        let mut game = fixture();
        configure_subject(&mut game, ActorId(1), 0, 60);
        let source = game
            .inspect_creature(ActorId(1))
            .expect("owned combat source");
        assert_eq!(source.creature.build().ledger().total_hd().get(), 1);
        let mut shared = crate::checkpoint::SharedState::default();
        let restored = Game::restore_checkpoint(
            game.checkpoint(&mut shared),
            &shared,
            game.content().clone(),
        )
        .unwrap();
        assert_eq!(game, restored);
        assert_eq!(game.health(ActorId(1)), Some((30, 30)));
    }

    #[test]
    fn damage_persists_without_wait_healing() {
        let mut game = fixture();
        configure_subject(&mut game, ActorId(1), 0, 60);
        game.apply_damage(
            ActorId(1),
            &crate::damage::DamageSpec::new(
                vec![crate::damage::DamageComponent::fixed(
                    DamageType::Impact,
                    None,
                    4,
                )],
                None,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(game.health(ActorId(1)), Some((26, 30)));
        game.act(ActorId(1), Action::Wait).unwrap();
        assert_eq!(game.health(ActorId(1)), Some((26, 30)));
    }

    #[test]
    fn impacts_have_a_safe_threshold_and_ignore_sign() {
        assert_eq!(impact_damage(2048), 0);
        assert_eq!(impact_damage(2049), 1);
        assert_eq!(impact_damage(-2560), 1);
        assert_eq!(impact_damage(8192), 12);
    }
}

#[cfg(test)]
mod wide_scalar_ratio_tests {
    use super::Injury;
    #[test]
    fn wide_scalar_public_injury_bands_are_exact_near_u64_maximum() {
        let maximum = u64::MAX;
        assert_eq!(Injury::from_health(maximum, maximum), Injury::Healthy);
        assert_eq!(Injury::from_health(maximum - 1, maximum), Injury::Wounded);
        assert_eq!(
            Injury::from_health(maximum / 2, maximum),
            Injury::BadlyWounded
        );
        assert_eq!(
            Injury::from_health(maximum / 2 + 1, maximum),
            Injury::Wounded
        );
        assert_eq!(Injury::from_health(maximum / 4, maximum), Injury::NearDeath);
        assert_eq!(
            Injury::from_health(maximum / 4 + 1, maximum),
            Injury::BadlyWounded
        );
    }
}
