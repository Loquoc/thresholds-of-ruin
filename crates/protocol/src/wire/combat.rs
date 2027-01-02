//! Combat state and combat event views.
use super::*;

/// Neutral wording for a strike that never ran, not a rolled miss.
/// The caller supplies only an already-disclosed subject.
pub fn describe_unavailable_strike(
    subject: &str,
    strike: u16,
    reason: Option<StrikeUnavailableReason>,
) -> String {
    let explanation = match reason {
        Some(StrikeUnavailableReason::MeleeOutOfReach) => ": the target was out of reach",
        None => "",
    };
    format!(
        "{subject} couldn't complete strike {}{explanation}.",
        u32::from(strike) + 1
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrikeUnavailableReason {
    MeleeOutOfReach,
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceView {
    pub completed: u16,
    pub total: u16,
    #[serde(with = "crate::integers::unsigned")]
    pub next_strike_remaining: u64,
    #[serde(with = "crate::integers::unsigned")]
    pub cancel_recovery_remaining: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CombatView {
    /// Exact information about the attached actor, never another actor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_stats: Option<crate::OwnStats>,
    #[serde(with = "crate::integers::unsigned")]
    pub hp: u64,
    #[serde(with = "crate::integers::unsigned")]
    pub max_hp: u64,
    #[serde(default, with = "crate::integers::optional_unsigned")]
    pub preparation_remaining: Option<u64>,
    pub preparation_active: bool,
    /// Exact progress for the attached actor's multi-strike preparation only.
    #[serde(deserialize_with = "required_option")]
    pub sequence: Option<SequenceView>,
    /// One historical paid result for this observer; never a live target view.
    #[serde(deserialize_with = "required_option")]
    pub public_plan: Option<crate::PublicPlanObservationView>,
    #[serde(with = "crate::integers::unsigned")]
    pub recovery_remaining: u64,
    pub actors: Vec<CombatActorView>,
    /// What the action this view follows did, as far as the observer knows.
    /// Clients write their own prose from these.
    pub events: Vec<CombatEventView>,
    /// What the scenario's scripts currently ask of this observer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalView>,
    pub victory: bool,
    pub dead: bool,
    pub terminal: bool,
}
impl<'de> Deserialize<'de> for CombatView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(default)]
            own_stats: Option<crate::OwnStats>,
            #[serde(with = "crate::integers::unsigned")]
            hp: u64,
            #[serde(with = "crate::integers::unsigned")]
            max_hp: u64,
            #[serde(default, with = "crate::integers::optional_unsigned")]
            preparation_remaining: Option<u64>,
            preparation_active: bool,
            #[serde(deserialize_with = "required_option")]
            sequence: Option<SequenceView>,
            #[serde(deserialize_with = "required_option")]
            public_plan: Option<crate::PublicPlanObservationView>,
            #[serde(with = "crate::integers::unsigned")]
            recovery_remaining: u64,
            actors: Vec<CombatActorView>,
            events: Vec<CombatEventView>,
            #[serde(default)]
            goal: Option<GoalView>,
            victory: bool,
            dead: bool,
            terminal: bool,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        if f.goal
            .as_ref()
            .is_some_and(|goal| !crate::valid_user_message(&goal.segments))
        {
            return Err(serde::de::Error::custom("invalid goal"));
        }
        Ok(Self {
            own_stats: f.own_stats,
            hp: f.hp,
            max_hp: f.max_hp,
            preparation_remaining: f.preparation_remaining,
            preparation_active: f.preparation_active,
            sequence: f.sequence,
            public_plan: f.public_plan,
            recovery_remaining: f.recovery_remaining,
            actors: f.actors,
            events: f.events,
            goal: f.goal,
            victory: f.victory,
            dead: f.dead,
            terminal: f.terminal,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CombatActorView {
    pub actor: ActorTarget,
    pub hostile: bool,
    /// Server-authoritative same-faction, bidirectionally nonhostile eligibility.
    pub allied: bool,
    pub injury: Injury,
}
impl<'de> Deserialize<'de> for CombatActorView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            actor: ActorTarget,
            hostile: bool,
            allied: bool,
            injury: Injury,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            actor: f.actor,
            hostile: f.hostile,
            allied: f.allied,
            injury: f.injury,
        })
    }
}

/// How hurt a visible actor looks; never its numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Injury {
    Healthy,
    Wounded,
    BadlyWounded,
    NearDeath,
}

/// A goal the scenario's scripts set for the observer: text whose controls
/// the client names, and optionally the cell it concerns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalView {
    #[serde(deserialize_with = "crate::user_message::read_segments")]
    pub segments: Vec<crate::UserMessageSegment>,
    /// The key of the goal's cell. The cell itself is disclosed only when
    /// it is seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<String>,
}

/// Optional presentation for a disclosed strike, independent of its effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrikeProse {
    /// The actual target receives the contact description separately.
    DescribedContact,
    /// The visible blow was a bite attempt, not felt contact.
    BiteAttempt,
    /// A nonparticipant saw the contact between both disclosed creatures.
    ObservedBite,
    /// Plain, visible natural melee: describe the attack, not the rule label.
    NaturalAttack,
}

impl StrikeProse {
    /// Render the primary itself instead of deferring to a private contact cue.
    pub fn is_primary_description(self) -> bool {
        match self {
            Self::DescribedContact => false,
            Self::BiteAttempt | Self::ObservedBite | Self::NaturalAttack => true,
        }
    }
}

/// A combat event as the observer knows it. An absent participant is one
/// it couldn't see; the observer itself is `Observation::self_target`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CombatEventView {
    /// Authoritative visible geometry, in the accompanying observation's frame.
    /// Separate segments must never be joined across an undisclosed gap.
    Effect {
        #[serde(deserialize_with = "required_option")]
        caster: Option<ActorTarget>,
        #[serde(deserialize_with = "required_option")]
        ability: Option<crate::ContentRef>,
        #[serde(with = "crate::integers::unsigned")]
        tick: u64,
        timing: EffectTiming,
        presentation: crate::EffectPresentation,
        #[serde(
            deserialize_with = "crate::bounded::bounded::<_, EffectAnchor, MAX_EFFECT_POINTS>"
        )]
        anchors: Vec<EffectAnchor>,
        delivery: EffectDelivery,
        cue: EffectCue,
        #[serde(deserialize_with = "read_effect_positions")]
        segments: Vec<Vec<Position>>,
    },
    /// A personal sensation. The source may be a local anonymous contact;
    /// no ability identity, species, strike ordinal or private plan is disclosed.
    UnseenAbility {
        caster: Option<ActorTarget>,
        target: ActorTarget,
        outcome: AbilityOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prose: Option<StrikeProse>,
    },
    /// Observable activity with no licensed ability or item identity.
    #[serde(deserialize_with = "read_anonymous_ability")]
    AnonymousAbility {
        caster: Option<ActorTarget>,
        target: Option<ActorTarget>,
        outcome: AbilityOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prose: Option<StrikeProse>,
    },
    /// The observer's own Escape result, with no hidden holder details.
    EscapeResolved { hold: HoldTarget, success: bool },
    Ability {
        caster: Option<ActorTarget>,
        target: Option<ActorTarget>,
        ability: crate::ContentRef,
        outcome: AbilityOutcome,
        /// Actual zero-based primary ordinal; never an opponent's future total.
        #[serde(deserialize_with = "required_option")]
        strike: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prose: Option<StrikeProse>,
    },
    /// A scheduled primary did not attempt contact. A cause is only supplied to
    /// the acting character's authorized attachment; there is no target ID.
    StrikeUnavailable {
        caster: ActorTarget,
        strike: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<StrikeUnavailableReason>,
    },
    /// The observer's own standalone status; no hidden causer is disclosed.
    Condition {
        condition: crate::ContentRef,
        /// A bear trap sprang and holds the observer with this condition.
        bear_trap: bool,
    },
    /// The observer's own attack preparation was interrupted.
    Interrupted { actor: ActorTarget },
    /// A disclosed actor died; the cause is a category, never a causer.
    Died {
        actor: ActorTarget,
        cause: DeathCause,
    },
}

pub const MAX_EFFECT_POINTS: usize = 65_537;

pub(crate) fn read_effect_positions<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<Vec<Position>>, D::Error> {
    #[derive(Deserialize)]
    struct Points(
        #[serde(deserialize_with = "crate::bounded::bounded::<_, Position, MAX_EFFECT_POINTS>")]
        Vec<Position>,
    );
    struct Segments;
    impl<'de> serde::de::Visitor<'de> for Segments {
        type Value = Vec<Vec<Position>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("bounded visible effect segments")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            let mut count = 0usize;
            while let Some(Points(segment)) = seq.next_element::<Points>()? {
                count = count
                    .checked_add(segment.len())
                    .ok_or_else(|| serde::de::Error::custom("effect limit"))?;
                if segment.is_empty() || count > MAX_EFFECT_POINTS {
                    return Err(serde::de::Error::custom("invalid effect geometry"));
                }
                result.push(segment);
            }
            if result.is_empty() {
                return Err(serde::de::Error::custom("empty effect geometry"));
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Segments)
}

impl CombatEventView {
    pub fn strike_prose(&self) -> Option<StrikeProse> {
        match self {
            Self::Ability { prose, .. }
            | Self::UnseenAbility { prose, .. }
            | Self::AnonymousAbility { prose, .. } => *prose,
            _ => None,
        }
    }

    pub(crate) fn valid_strike_ordinal(&self) -> bool {
        match self {
            Self::Ability { strike, .. } => {
                strike.is_none_or(|ordinal| ordinal < crate::MAX_SEQUENCE_STRIKES)
            }
            Self::StrikeUnavailable { strike, .. } => *strike < crate::MAX_SEQUENCE_STRIKES,
            _ => true,
        }
    }

    pub(crate) fn valid_strike_prose(&self, observer: ActorTarget) -> bool {
        match self {
            Self::Ability {
                caster,
                target,
                outcome,
                prose: Some(prose),
                ..
            } => {
                let incoming = *target == Some(observer) && *caster != Some(observer);
                let witnessed = matches!((*caster, *target), (Some(source), Some(target))
                    if source != observer && target != observer && source != target);
                match prose {
                    StrikeProse::BiteAttempt => {
                        ((incoming && caster.is_some()) || witnessed)
                            && *outcome == AbilityOutcome::Miss
                    }
                    StrikeProse::DescribedContact => incoming && *outcome != AbilityOutcome::Miss,
                    StrikeProse::ObservedBite => witnessed && *outcome != AbilityOutcome::Miss,
                    StrikeProse::NaturalAttack => (incoming && caster.is_some()) || witnessed,
                }
            }
            Self::UnseenAbility {
                target,
                outcome,
                prose: Some(prose),
                ..
            } => {
                *target == observer
                    && *outcome != AbilityOutcome::Miss
                    && *prose == StrikeProse::DescribedContact
            }
            Self::AnonymousAbility {
                target,
                outcome,
                prose: Some(prose),
                ..
            } => {
                *target == Some(observer)
                    && *outcome != AbilityOutcome::Miss
                    && *prose == StrikeProse::DescribedContact
            }
            _ => true,
        }
    }

    pub fn effect_presentation(&self) -> Option<&crate::EffectPresentation> {
        match self {
            Self::Effect { presentation, .. } => Some(presentation),
            _ => None,
        }
    }
    pub(crate) fn valid_effect(&self, now: u64) -> bool {
        match self {
            Self::Effect {
                caster,
                ability,
                tick,
                cue,
                segments,
                anchors,
                delivery,
                ..
            } => {
                valid_effect_geometry(*delivery, segments, anchors)
                    && self
                        .effect_presentation()
                        .is_none_or(|p| p.validate().is_ok())
                    && *tick <= now
                    && ability.as_ref().is_none_or(|a| a.valid())
                    && (ability.is_none() || caster.is_some())
                    && (ability.is_some() || *cue == EffectCue::Neutral)
            }
            _ => true,
        }
    }
}

/// Why a disclosed actor died: its food reserve ran out, or it lost its Health
/// any other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathCause {
    Injury,
    Starvation,
}

// Serde supplies the named variant's fields in declaration order.
type AnonymousAbilityFields = (
    Option<ActorTarget>,
    Option<ActorTarget>,
    AbilityOutcome,
    Option<StrikeProse>,
);

fn read_anonymous_ability<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<AnonymousAbilityFields, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        #[serde(deserialize_with = "required_option")]
        caster: Option<ActorTarget>,
        #[serde(deserialize_with = "required_option")]
        target: Option<ActorTarget>,
        outcome: String,
        #[serde(default)]
        prose: Option<StrikeProse>,
    }
    let fields: Fields = crate::bounded::named_map(deserializer)?;
    let outcome = match fields.outcome.as_str() {
        "applied" => AbilityOutcome::Applied,
        "unaffected" => AbilityOutcome::Unaffected,
        "miss" => AbilityOutcome::Miss,
        _ => {
            return Err(serde::de::Error::custom(
                "invalid anonymous ability outcome",
            ))
        }
    };
    if fields
        .prose
        .is_some_and(StrikeProse::is_primary_description)
    {
        return Err(serde::de::Error::custom(
            "anonymous ability cannot name the attack",
        ));
    }
    Ok((fields.caster, fields.target, outcome, fields.prose))
}
