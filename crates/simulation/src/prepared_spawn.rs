//! Immutable, catalog-normalized construction inputs shared by ordinary setup
//! and authoritative population. These are recipes, never live entity state.
use crate::creatures::{
    record::BuildRecord, BuildError, CreatureBuild, HdChoices, PlannedAdvancement,
    RestorationPolicy,
};
use crate::{ActorId, AnatomySpec, BodySpec, CreatureIdentity, Game, GameError, ItemId};
use serde::{Deserialize, Serialize};
use tor_world::Location;

/// Bounds the search for a living roll of a creature that can hardly have one.
const MAX_HEALTH_REROLLS: usize = 64;

/// Birth-only construction policy. This never changes a live actor on revisit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DepthGrowth {
    Fixed {},
    RacialAfter { depth: u32 },
}

/// An ordinary purchase row applied only when birth adds this exact racial HD.
/// This recipe is never consulted by live-sheet queries or earned growth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OrdinalAdvancement {
    pub ordinal: crate::HdCount,
    #[serde(serialize_with = "serialize_choices")]
    pub choices: HdChoices,
}
fn serialize_choices<S: serde::Serializer>(
    choices: &HdChoices,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    crate::creatures::record::ChoiceRecord::capture(choices).serialize(serializer)
}
impl<'de> Deserialize<'de> for OrdinalAdvancement {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            ordinal: crate::HdCount,
            #[serde(deserialize_with = "crate::bounded::named_map")]
            choices: crate::creatures::record::ChoiceRecord,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        if fields.ordinal.get() == 0 || fields.ordinal.get() > crate::limits::HIT_DICE as u64 {
            return Err(serde::de::Error::custom(
                "birth advancement ordinal is out of bounds",
            ));
        }
        Ok(Self {
            ordinal: fields.ordinal,
            choices: fields.choices.restore(),
        })
    }
}

fn validate_ordinals(base: u64, schedule: &[OrdinalAdvancement]) -> Result<(), BuildError> {
    if schedule.len() > crate::limits::HIT_DICE {
        return Err(BuildError::TooManyHitDice);
    }
    let mut previous = base;
    for entry in schedule {
        if entry.ordinal.get() <= previous || entry.ordinal.get() > crate::limits::HIT_DICE as u64 {
            return Err(BuildError::InvalidOwnership);
        }
        if entry.choices.purchases.len() > crate::limits::POINTS_PER_HIT_DIE {
            return Err(BuildError::NoAdvancementPoint);
        }
        previous = entry.ordinal.get();
    }
    Ok(())
}

/// Operational limits, not gameplay level caps. Hosts disclose no private counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopulationCapacity {
    HitDice { requested: u64, maximum: u64 },
    Arithmetic,
    Allocation,
    DerivedSheet,
}

impl DepthGrowth {
    pub fn valid(self) -> bool {
        match self {
            Self::Fixed {} => true,
            Self::RacialAfter { depth } => depth > 0,
        }
    }
    fn additional(self, depth: u32) -> u64 {
        match self {
            Self::Fixed {} => 0,
            Self::RacialAfter { depth: after } => {
                if depth > after {
                    u64::from(depth) - u64::from(after)
                } else {
                    0
                }
            }
        }
    }
    /// A shortened authored recipe must not lose or overwrite its future ordinals.
    pub fn validate_build(self, build: Option<&CreatureBuild>) -> Result<(), BuildError> {
        if !self.valid() {
            return Err(BuildError::InvalidDefinition);
        }
        if let Self::RacialAfter { .. } = self {
            let build = build.ok_or(BuildError::InvalidDefinition)?;
            // Owned birth recipes cannot be shortened or silently rewritten;
            // their authored receipts are stable-owner keyed, not positional.
            build.body_birth_package()?;
            if let RestorationPolicy::Authored(plan) = build.restoration_policy() {
                if plan.len() != build.ledger().entries().len() {
                    return Err(BuildError::InvalidOwnership);
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedActor {
    pub build: Option<BuildRecord>,
    pub nutrition: crate::nutrition::NutritionRequirement,
    pub identity: Option<CreatureIdentity>,
    pub anatomy: Option<AnatomySpec>,
    pub body: Option<BodySpec>,
    pub ai: Option<crate::ai::AiProfile>,
    pub known_identities: Vec<crate::ItemIdentity>,
    pub velocity: Option<[i64; 3]>,
    pub asset: Option<String>,
}

impl<'de> Deserialize<'de> for PreparedActor {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "crate::bounded::required_option")]
            build: Option<BuildRecord>,
            nutrition: crate::nutrition::NutritionRequirement,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            identity: Option<CreatureIdentity>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            anatomy: Option<AnatomySpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            body: Option<BodySpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            ai: Option<crate::ai::AiProfile>,
            known_identities: crate::bounded::Bounded<crate::ItemIdentity, 4096>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            velocity: Option<[i64; 3]>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            asset: Option<String>,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            build: fields.build,
            nutrition: fields.nutrition,
            identity: fields.identity,
            anatomy: fields.anatomy,
            body: fields.body,
            ai: fields.ai,
            known_identities: fields.known_identities.0,
            velocity: fields.velocity,
            asset: fields.asset,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreparedSpawnError {
    Capacity(PopulationCapacity),
    Anatomy(GameError),
    Knowledge(GameError),
    Build(BuildError),
    Creature(GameError),
    Nutrition(GameError),
    Ai(GameError),
    Body(GameError),
    Velocity(GameError),
    Asset(GameError),
}

impl From<PreparedSpawnError> for GameError {
    fn from(error: PreparedSpawnError) -> Self {
        match error {
            PreparedSpawnError::Capacity(error) => Self::PopulationCapacity(error),
            PreparedSpawnError::Build(error) => Self::Build(error),
            PreparedSpawnError::Anatomy(error)
            | PreparedSpawnError::Knowledge(error)
            | PreparedSpawnError::Creature(error)
            | PreparedSpawnError::Nutrition(error)
            | PreparedSpawnError::Ai(error)
            | PreparedSpawnError::Body(error)
            | PreparedSpawnError::Velocity(error)
            | PreparedSpawnError::Asset(error) => error,
        }
    }
}

impl PreparedSpawnError {
    /// Keep operational failure distinct from an authored sheet obstruction.
    fn into_build_error(self) -> BuildError {
        match self {
            Self::Build(error) => error,
            Self::Capacity(PopulationCapacity::HitDice { .. }) => BuildError::TooManyHitDice,
            Self::Capacity(PopulationCapacity::Arithmetic) => BuildError::Arithmetic,
            Self::Capacity(PopulationCapacity::Allocation) => BuildError::Allocation,
            Self::Capacity(PopulationCapacity::DerivedSheet) => BuildError::DerivedLimit,
            Self::Anatomy(_)
            | Self::Knowledge(_)
            | Self::Creature(_)
            | Self::Nutrition(_)
            | Self::Ai(_)
            | Self::Body(_)
            | Self::Velocity(_)
            | Self::Asset(_) => BuildError::InvalidDefinition,
        }
    }
}

impl CreatureBuild {
    /// Reseed an immutable prototype using ordinary exact-HD reconstruction.
    pub fn instantiate_seeded(&self, seed: u64) -> Result<Self, BuildError> {
        self.instantiate_seeded_racial(seed, 0)
            .map_err(PreparedSpawnError::into_build_error)
    }

    /// Materialize the complete actual ledger without rebuilding each growing
    /// prefix. Prototype restoration, build validation and actor installation
    /// retain their separate derivation/compilation boundaries for each birth.
    /// Empty added choices retain their ordinary unspent grants; a count-only
    /// suffix never substitutes for the authoritative per-HD records.
    pub fn instantiate_seeded_racial(
        &self,
        seed: u64,
        additional: u64,
    ) -> Result<Self, PreparedSpawnError> {
        self.instantiate_seeded_racial_with_advancement(seed, additional, &[])
    }

    /// Apply bounded authored choices only to newly materialized exact-HD rows.
    /// Normal reconstruction validates pool budgets, prerequisites and rank caps.
    pub fn instantiate_seeded_racial_with_advancement(
        &self,
        seed: u64,
        additional: u64,
        schedule: &[OrdinalAdvancement],
    ) -> Result<Self, PreparedSpawnError> {
        use crate::progression::{HdLedger, HdSource};
        if let Some(package) = self
            .body_birth_package()
            .map_err(PreparedSpawnError::Build)?
        {
            let base = self.ledger().total_hd().get();
            validate_ordinals(base, schedule).map_err(PreparedSpawnError::Build)?;
            // A birth schedule is an unowned declaration. Stable owner/serial
            // IDs are assigned only when its personal rows are materialized.
            if schedule.iter().any(|entry| {
                entry.choices.purchase_highwater != 0
                    || entry
                        .choices
                        .purchases
                        .iter()
                        .any(|purchase| purchase.id.is_some())
            }) {
                return Err(PreparedSpawnError::Build(BuildError::InvalidOwnership));
            }
            let requested = self
                .ledger()
                .total_hd()
                .get()
                .checked_add(additional)
                .ok_or(PreparedSpawnError::Capacity(PopulationCapacity::Arithmetic))?;
            if requested > crate::limits::HIT_DICE as u64 {
                return Err(PreparedSpawnError::Capacity(PopulationCapacity::HitDice {
                    requested,
                    maximum: crate::limits::HIT_DICE as u64,
                }));
            }
            let materialize = |count: usize,
                               applied: &[OrdinalAdvancement]|
             -> Result<Self, PreparedSpawnError> {
                let mut sources: Vec<_> = self
                    .ledger()
                    .entries()
                    .iter()
                    .map(|row| row.source())
                    .collect();
                sources.resize(count, HdSource::Racial);
                let mut advancement = self.advancement().clone();
                for choices in &mut advancement.choices {
                    choices.purchase_highwater = 0;
                    for purchase in &mut choices.purchases {
                        purchase.id = None;
                    }
                }
                advancement.choices.resize(count, HdChoices::default());
                for entry in applied
                    .iter()
                    .take_while(|entry| entry.ordinal.get() <= count as u64)
                {
                    advancement.choices[entry.ordinal.get() as usize - 1] = entry.choices.clone();
                }
                let personal_body_grants = self.body_birth_personal_grants();
                for (&ordinal, grant) in &personal_body_grants {
                    let native = advancement
                        .choices
                        .get_mut(usize::from(ordinal))
                        .ok_or(PreparedSpawnError::Build(BuildError::InvalidOwnership))?;
                    if native.attribute.is_some() {
                        return Err(PreparedSpawnError::Build(BuildError::InvalidOwnership));
                    }
                    native.attribute = grant.attribute;
                    native.purchases.extend(grant.purchases.clone());
                }
                if self.body_birth_uses_authored_restoration() {
                    advancement.restoration = crate::creatures::RestorationPolicy::Authored(
                        sources
                            .iter()
                            .cloned()
                            .zip(advancement.choices.iter().cloned())
                            .map(|(source, choices)| crate::creatures::PlannedAdvancement {
                                source,
                                choices,
                            })
                            // An authored growth schedule follows the birth rows.
                            .chain(self.body_birth_growth_schedule())
                            .collect(),
                    );
                }
                let ledger = HdLedger::seeded(sources, seed)
                    .map_err(|error| PreparedSpawnError::Build(BuildError::from(error)))?;
                let mut born = Self::from_recorded_body_package_personal_grants(
                    self.content().clone(),
                    package.clone(),
                    self.initial_attributes(),
                    ledger,
                    self.binding(),
                    advancement,
                    seed,
                    personal_body_grants,
                )
                .map_err(PreparedSpawnError::Build)?;
                born.set_future_growth(self.future_growth().clone())
                    .map_err(PreparedSpawnError::Build)?;
                Ok(born)
            };
            // Evaluate each new purchase at its actual total-HD acquisition
            // ordinal, with earlier authored choices already present. Package
            // rows remain immutable; all scheduled owners are appended personal HD.
            for (index, entry) in schedule
                .iter()
                .enumerate()
                .take_while(|(_, entry)| entry.ordinal.get() <= requested)
            {
                let mut eligible = materialize(entry.ordinal.get() as usize, &schedule[..index])?;
                let owner = crate::HdIndex::from_ordinal(entry.ordinal)
                    .ok_or(PreparedSpawnError::Build(BuildError::InvalidOwnership))?;
                if let Some(attribute) = entry.choices.attribute {
                    eligible
                        .increase_attribute(owner, attribute)
                        .map_err(PreparedSpawnError::Build)?;
                }
                for purchase in &entry.choices.purchases {
                    eligible
                        .purchase(owner, purchase.pool.clone(), purchase.selection.clone())
                        .map_err(PreparedSpawnError::Build)?;
                }
            }
            return materialize(requested as usize, schedule);
        }
        let base = u64::try_from(self.ledger().entries().len())
            .map_err(|_| PreparedSpawnError::Capacity(PopulationCapacity::Allocation))?;
        validate_ordinals(base, schedule).map_err(PreparedSpawnError::Build)?;
        let maximum = crate::limits::HIT_DICE as u64;
        let requested = base
            .checked_add(additional)
            .ok_or(PreparedSpawnError::Capacity(PopulationCapacity::Arithmetic))?;
        if requested > maximum {
            return Err(PreparedSpawnError::Capacity(PopulationCapacity::HitDice {
                requested,
                maximum,
            }));
        }
        // Saved ownership may legitimately contain dormant talents, but a new
        // scheduled purchase must be eligible at its actual acquisition ordinal.
        // Only scheduled rows incur this bounded preparation/birth validation;
        // empty growth retains the single bulk reconstruction below.
        if schedule
            .first()
            .is_some_and(|entry| entry.ordinal.get() <= requested)
        {
            let mut eligible = self.clone();
            for entry in schedule
                .iter()
                .take_while(|entry| entry.ordinal.get() <= requested)
            {
                let previous = eligible.ledger().total_hd().get();
                eligible =
                    eligible.instantiate_seeded_racial(seed, entry.ordinal.get() - previous)?;
                let owner = crate::HdIndex::from_ordinal(entry.ordinal)
                    .ok_or(PreparedSpawnError::Build(BuildError::InvalidOwnership))?;
                if let Some(attribute) = entry.choices.attribute {
                    eligible
                        .increase_attribute(owner, attribute)
                        .map_err(PreparedSpawnError::Build)?;
                }
                for purchase in &entry.choices.purchases {
                    eligible
                        .purchase(owner, purchase.pool.clone(), purchase.selection.clone())
                        .map_err(PreparedSpawnError::Build)?;
                }
            }
        }
        if additional > 0 {
            DepthGrowth::RacialAfter { depth: 1 }
                .validate_build(Some(self))
                .map_err(PreparedSpawnError::Build)?;
        }
        let count = usize::try_from(requested)
            .map_err(|_| PreparedSpawnError::Capacity(PopulationCapacity::Allocation))?;
        let mut sources = Vec::new();
        sources
            .try_reserve_exact(count)
            .map_err(|_| PreparedSpawnError::Capacity(PopulationCapacity::Allocation))?;
        sources.extend(self.ledger().entries().iter().map(|row| row.source()));
        sources.resize(count, HdSource::Racial);
        let ledger = HdLedger::seeded(sources, seed)
            .map_err(|error| PreparedSpawnError::Build(BuildError::from(error)))?;
        let mut advancement = self.advancement().clone();
        let extra = count
            .checked_sub(advancement.choices.len())
            .ok_or(PreparedSpawnError::Build(BuildError::InvalidOwnership))?;
        advancement
            .choices
            .try_reserve_exact(extra)
            .map_err(|_| PreparedSpawnError::Capacity(PopulationCapacity::Allocation))?;
        advancement.choices.resize(count, HdChoices::default());
        if additional > 0 {
            if let RestorationPolicy::Authored(plan) = &mut advancement.restoration {
                plan.try_reserve_exact(extra)
                    .map_err(|_| PreparedSpawnError::Capacity(PopulationCapacity::Allocation))?;
                plan.resize(
                    count,
                    PlannedAdvancement {
                        source: HdSource::Racial,
                        choices: HdChoices::default(),
                    },
                );
            }
        }
        for entry in schedule
            .iter()
            .take_while(|entry| entry.ordinal.get() <= requested)
        {
            let index = usize::try_from(entry.ordinal.get() - 1)
                .map_err(|_| PreparedSpawnError::Capacity(PopulationCapacity::Allocation))?;
            advancement.choices[index] = entry.choices.clone();
            if let RestorationPolicy::Authored(plan) = &mut advancement.restoration {
                plan[index].choices = entry.choices.clone();
            }
        }
        let mut result = Self::from_recorded(
            self.content().clone(),
            self.species_id().clone(),
            self.initial_attributes(),
            ledger,
            self.binding(),
            advancement,
            self.template_ids().to_vec(),
        )
        .map_err(|error| match error {
            BuildError::DerivedLimit => {
                PreparedSpawnError::Capacity(PopulationCapacity::DerivedSheet)
            }
            BuildError::Arithmetic => PreparedSpawnError::Capacity(PopulationCapacity::Arithmetic),
            BuildError::Allocation => PreparedSpawnError::Capacity(PopulationCapacity::Allocation),
            error => PreparedSpawnError::Build(error),
        })?;
        result
            .set_future_growth(self.future_growth().clone())
            .map_err(PreparedSpawnError::Build)?;
        Ok(result)
    }
}

impl PreparedActor {
    pub fn validate_depth_growth(
        &self,
        content: std::sync::Arc<crate::creatures::Content>,
        growth: DepthGrowth,
    ) -> Result<(), BuildError> {
        let build = self
            .build
            .as_ref()
            .map(|record| record.restore(content))
            .transpose()?;
        growth.validate_build(build.as_ref())
    }

    pub fn validate_birth_advancement(
        &self,
        content: std::sync::Arc<crate::creatures::Content>,
        growth: DepthGrowth,
        schedule: &[OrdinalAdvancement],
    ) -> Result<(), BuildError> {
        if schedule.is_empty() {
            return self.validate_depth_growth(content, growth);
        }
        if matches!(growth, DepthGrowth::Fixed {}) {
            return Err(BuildError::InvalidDefinition);
        }
        let build = self
            .build
            .as_ref()
            .ok_or(BuildError::InvalidDefinition)?
            .restore(content)?;
        growth.validate_build(Some(&build))?;
        let base = build.ledger().entries().len() as u64;
        validate_ordinals(base, schedule)?;
        let last = schedule
            .last()
            .ok_or(BuildError::InvalidDefinition)?
            .ordinal
            .get();
        build
            .instantiate_seeded_racial_with_advancement(0, last - base, schedule)
            .map(|_| ())
            .map_err(PreparedSpawnError::into_build_error)
    }

    /// Complete checked construction before any actor identity is allocated.
    pub(crate) fn instantiate_build(
        &self,
        content: std::sync::Arc<crate::creatures::Content>,
        seed: u64,
        growth: DepthGrowth,
        depth: u32,
        schedule: &[OrdinalAdvancement],
    ) -> Result<Option<CreatureBuild>, PreparedSpawnError> {
        let prototype = self
            .build
            .as_ref()
            .map(|record| record.restore(content))
            .transpose()
            .map_err(PreparedSpawnError::Build)?;
        growth
            .validate_build(prototype.as_ref())
            .map_err(PreparedSpawnError::Build)?;
        prototype
            .map(|build| {
                build.instantiate_seeded_racial_with_advancement(
                    seed,
                    growth.additional(depth),
                    schedule,
                )
            })
            .transpose()
    }

    /// Roll a creature that is alive at birth. Penalties can outweigh a low set
    /// of Hit Dice. Such a roll is replaced by the next one from its own stream,
    /// so it never refuses the turn or arrival that caused the birth. A first
    /// roll with any Health is kept.
    pub(crate) fn instantiate_living_build(
        &self,
        content: std::sync::Arc<crate::creatures::Content>,
        seed: u64,
        growth: DepthGrowth,
        depth: u32,
        schedule: &[OrdinalAdvancement],
    ) -> Result<Option<CreatureBuild>, PreparedSpawnError> {
        let mut rerolls = seed;
        let mut build = self.instantiate_build(content.clone(), seed, growth, depth, schedule)?;
        for _ in 0..MAX_HEALTH_REROLLS {
            let Some(rolled) = &build else { break };
            if rolled
                .derive()
                .map_err(PreparedSpawnError::Build)?
                .maximum_health
                > 0
            {
                break;
            }
            let seed = crate::dice::random_word(&mut rerolls);
            build = self.instantiate_build(content.clone(), seed, growth, depth, schedule)?;
        }
        // A definition that never rolls any Health is refused at installation.
        Ok(build)
    }

    pub(crate) fn valid(&self, game: &Game) -> bool {
        self.build.is_some() == self.identity.is_some()
            && (self.nutrition == crate::nutrition::NutritionRequirement::Exempt
                || (self.build.is_some()
                    && crate::nutrition::Nutrition::initial(
                        self.nutrition,
                        game.content.rules().document().nutrition,
                    )
                    .is_some()))
            && !(self.build.is_some() && self.anatomy.is_some())
            && self.identity.as_ref().is_none_or(CreatureIdentity::valid)
            && self
                .build
                .as_ref()
                .is_none_or(|build| build.restore(game.content.clone()).is_ok())
            && self
                .anatomy
                .as_ref()
                .is_none_or(|a| a.valid(game.content.rules()))
            && self.body.as_ref().is_none_or(BodySpec::valid)
            && self
                .ai
                .as_ref()
                .is_none_or(|ai| self.build.is_some() && ai.valid())
            && self.known_identities.len() <= 4096
            && self
                .known_identities
                .iter()
                .all(|s| !s.is_unknown() && s.as_str().split('.').count() >= 3)
            && self.velocity.is_none_or(|v| {
                v.iter()
                    .all(|n| n.unsigned_abs() <= crate::physics::TERMINAL as u64)
            })
            && self
                .asset
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
    }
}

impl Game {
    /// Install into a transaction candidate through the same ordinary constructors
    /// as authored actors. The caller owns publication/rollback of the candidate.
    pub fn configure_prepared_actor(
        &mut self,
        id: ActorId,
        definition: &PreparedActor,
        seed: u64,
    ) -> Result<(), PreparedSpawnError> {
        let build = definition.instantiate_living_build(
            self.content.clone(),
            seed,
            DepthGrowth::Fixed {},
            1,
            &[],
        )?;
        self.configure_prepared_actor_build(id, definition, build)
    }

    /// Roll a population birth. Verifying a recorded failure keeps the rule it
    /// was recorded under, which refused a birth without any Health.
    pub(crate) fn population_birth_build(
        &self,
        definition: &PreparedActor,
        seed: u64,
        growth: DepthGrowth,
        depth: u32,
        schedule: &[OrdinalAdvancement],
    ) -> Result<Option<CreatureBuild>, PreparedSpawnError> {
        let content = self.content.clone();
        if self.replaying_intention_failure {
            definition.instantiate_build(content, seed, growth, depth, schedule)
        } else {
            definition.instantiate_living_build(content, seed, growth, depth, schedule)
        }
    }

    pub(crate) fn configure_prepared_actor_build(
        &mut self,
        id: ActorId,
        definition: &PreparedActor,
        build: Option<CreatureBuild>,
    ) -> Result<(), PreparedSpawnError> {
        if let Some(anatomy) = &definition.anatomy {
            self.configure_anatomy(id, anatomy.clone())
                .map_err(PreparedSpawnError::Anatomy)?;
        }
        for identity in &definition.known_identities {
            self.learn_identity(id, identity)
                .map_err(PreparedSpawnError::Knowledge)?;
        }
        if let Some(body) = &definition.body {
            self.set_body_in_transaction(id, body.clone())
                .map_err(PreparedSpawnError::Body)?;
        }
        if let Some(build) = build {
            let identity = definition
                .identity
                .clone()
                .ok_or(PreparedSpawnError::Build(BuildError::InvalidDefinition))?;
            self.configure_creature_in_transaction(id, identity, build)
                .map_err(PreparedSpawnError::Creature)?;
            self.configure_nutrition_in_transaction(id, definition.nutrition)
                .map_err(PreparedSpawnError::Nutrition)?;
        }
        if let Some(ai) = &definition.ai {
            self.configure_ai(id, ai.clone())
                .map_err(PreparedSpawnError::Ai)?;
        }
        if let Some(velocity) = definition.velocity {
            self.set_actor_velocity(id, velocity)
                .map_err(PreparedSpawnError::Velocity)?;
        }
        if let Some(asset) = &definition.asset {
            self.set_actor_asset(id, Some(asset.clone()))
                .map_err(PreparedSpawnError::Asset)?;
        }
        Ok(())
    }

    /// The enclosing entry owns rollback. No public actor-only intermediate
    /// escapes this helper and no Game clone is needed for each birth.
    pub(crate) fn spawn_prepared_actor_in_candidate(
        &mut self,
        definition: &PreparedActor,
        at: Location,
        turn_ticks: std::num::NonZeroU64,
        build: Option<CreatureBuild>,
        carried: Option<(u64, &crate::ItemRecipe)>,
    ) -> Result<(ActorId, Option<ItemId>), GameError> {
        let actor = self.spawn_actor_in_region(at, turn_ticks)?;
        self.configure_prepared_actor_build(actor, definition, build)?;
        let item = carried
            .map(|(quantity, spec)| self.spawn_item_stack(at, Some(actor), quantity, spec.clone()))
            .transpose()?;
        Ok((actor, item))
    }

    /// Trusted host placement of a standalone catalog build. The caller provides
    /// the ordinary actor-seed derivation; there is no population AI or stock.
    pub fn spawn_standalone_creature(
        &mut self,
        definition: &PreparedActor,
        at: Location,
        turn_ticks: std::num::NonZeroU64,
        health_seed: impl FnOnce(u64, u64) -> u64,
    ) -> Result<ActorId, GameError> {
        if definition.build.is_none() || definition.ai.is_some() {
            return Err(GameError::InvalidLocation);
        }
        // Seeded by the identity the creature will receive, as validated.
        let seed = health_seed(self.seed, self.birth_identity(at)?.0);
        let build = definition
            .instantiate_living_build(self.content.clone(), seed, DepthGrowth::Fixed {}, 1, &[])
            .map_err(GameError::from)?;
        let mut candidate = self.clone();
        candidate.begin_effect_publication()?;
        let (actor, _) =
            candidate.spawn_prepared_actor_in_candidate(definition, at, turn_ticks, build, None)?;
        candidate.finish_effect_publication()?;
        *self = candidate;
        Ok(actor)
    }

    pub fn validate_standalone_creature_birth(
        &self,
        definition: &PreparedActor,
        actor: ActorId,
        health_seed: impl FnOnce(u64, u64) -> u64,
    ) -> Result<(), GameError> {
        if !self.actor_issued(actor) || definition.build.is_none() || definition.ai.is_some() {
            return Err(GameError::InvalidLocation);
        }
        definition
            .instantiate_build(
                self.content.clone(),
                health_seed(self.seed, actor.0),
                DepthGrowth::Fixed {},
                1,
                &[],
            )
            .map_err(GameError::from)?;
        Ok(())
    }

    /// Create an unequipped stack at the loaded owner through ordinary item
    /// construction without changing the owner's existing item knowledge.
    pub fn spawn_carried_item_stack(
        &mut self,
        owner: ActorId,
        quantity: u64,
        spec: impl Into<crate::ItemRecipe>,
    ) -> Result<ItemId, GameError> {
        let at = self
            .actors
            .get(&owner)
            .filter(|actor| actor.alive())
            .ok_or(GameError::UnknownActor)?
            .location;
        self.spawn_item_stack(at, Some(owner), quantity, spec)
    }

    /// Allocate from the ordinary item namespace, retaining its checked ownership,
    /// quantity, definition and lifecycle validation. No secondary allocator.
    pub fn spawn_item_stack(
        &mut self,
        at: Location,
        owner: Option<ActorId>,
        quantity: u64,
        spec: impl Into<crate::ItemRecipe>,
    ) -> Result<ItemId, GameError> {
        let id = self.item_ids.next(at.region)?;
        self.place_item_stack(id, at, owner, quantity, spec)
    }

    /// Like [`Game::spawn_item_stack`], but for scenario setup such as a
    /// selected character's starting kit: the identity comes from the setup
    /// namespace, right after the authored reservations, wherever the stack
    /// is placed.
    pub fn spawn_setup_item_stack(
        &mut self,
        at: Location,
        owner: Option<ActorId>,
        quantity: u64,
        spec: impl Into<crate::ItemRecipe>,
    ) -> Result<ItemId, GameError> {
        let id = self.item_ids.next(crate::identity::SETUP)?;
        self.place_item_stack(id, at, owner, quantity, spec)
    }
}

#[cfg(test)]
mod capacity_tests {
    use super::*;
    #[test]
    fn seeded_build_adapter_preserves_capacity_origin() {
        for (capacity, expected) in [
            (
                PopulationCapacity::HitDice {
                    requested: 257,
                    maximum: 256,
                },
                BuildError::TooManyHitDice,
            ),
            (PopulationCapacity::Arithmetic, BuildError::Arithmetic),
            (PopulationCapacity::Allocation, BuildError::Allocation),
            (PopulationCapacity::DerivedSheet, BuildError::DerivedLimit),
        ] {
            assert_eq!(
                PreparedSpawnError::Capacity(capacity).into_build_error(),
                expected
            );
            assert_eq!(
                GameError::from(PreparedSpawnError::Capacity(capacity)),
                GameError::PopulationCapacity(capacity)
            );
        }
        assert_eq!(
            PreparedSpawnError::Build(BuildError::InvalidInteraction).into_build_error(),
            BuildError::InvalidInteraction
        );
    }
    #[test]
    fn scheduled_owned_personal_row_regrows_for_personal_price_with_exact_authored_receipt() {
        use crate::attributes::Skill;
        use crate::creatures::{
            AdvancementPurchase, BodyPackage, BuildAdvancement, CreatureState, PurchaseSelection,
        };
        use crate::progression::{HdLedger, HdSource};
        let seed = crate::test_creatures::build(crate::test_creatures::species());
        let native = vec![
            PlannedAdvancement {
                source: HdSource::Racial,
                choices: HdChoices::default(),
            };
            10
        ];
        let package = std::sync::Arc::new(BodyPackage {
            id: crate::content_ids::BodyFormId::new("scheduled_body").unwrap(),
            species: seed.species_id().clone(),
            body: BodySpec::default(),
            advancement: native.clone(),
        });
        let mut base = CreatureBuild::from_recorded_body_package(
            seed.content().clone(),
            package,
            seed.initial_attributes(),
            HdLedger::seeded(vec![HdSource::Racial; 10], 42).unwrap(),
            seed.binding(),
            BuildAdvancement {
                starting_skills: [Skill::Deception, Skill::Persuasion],
                choices: vec![HdChoices::default(); 10],
                restoration: RestorationPolicy::Authored(native),
            },
            42,
        )
        .unwrap();
        base.set_future_growth(crate::earned_growth::FutureGrowth::Authored {})
            .unwrap();
        let scheduled = OrdinalAdvancement {
            ordinal: crate::HdCount(15),
            choices: HdChoices {
                purchase_highwater: 0,
                attribute: None,
                purchases: vec![AdvancementPurchase {
                    id: None,
                    pool: crate::content_ids::PointPoolId::new("advancement").unwrap(),
                    selection: PurchaseSelection::SkillRank(Skill::Lore),
                }],
            },
        };
        let grown = base
            .instantiate_seeded_racial_with_advancement(73, 5, &[scheduled])
            .unwrap();
        assert_eq!(grown.personal_hd_count(), crate::HdCount(5));
        assert_eq!(grown.ledger().total_hd(), crate::HdCount(15));
        assert_eq!(grown.unspent_points(), 4);
        let original = grown.ledger().entries()[14].clone();
        let receipt = grown.choices()[14].clone();
        assert_eq!(receipt.purchase_highwater, 1);
        assert_eq!(receipt.purchases[0].id.as_ref().unwrap().serial.get(), 1);
        let mut state = CreatureState::new(grown.clone()).unwrap();
        assert_eq!(state.drain_latest_hit_die().unwrap().applied, 1);
        state.award_xp(499).unwrap();
        assert_eq!(state.build().personal_hd_count(), crate::HdCount(4));
        assert_eq!(state.earned_progress().spent_xp(), 0);
        state.award_xp(1).unwrap();
        assert_eq!(state.earned_progress().spent_xp(), 500);
        assert_eq!(state.earned_progress().held_xp(), 0);
        assert_eq!(state.build().ledger().entries()[14], original);
        assert_eq!(state.build().choices()[14], receipt);
        assert_eq!(state.build(), &grown);
        assert_eq!(state.build().unspent_points(), 4);
    }

    #[test]
    fn owned_fresh_and_scheduled_attributes_cannot_mint_hidden_overcap_gains() {
        use crate::attributes::{Attribute, Attributes};
        use crate::creatures::{BodyPackage, BuildAdvancement};
        use crate::progression::{HdLedger, HdSource};
        let seed = crate::test_creatures::build(crate::test_creatures::species());
        let package = std::sync::Arc::new(BodyPackage {
            id: crate::content_ids::BodyFormId::new("attribute_birth_body").unwrap(),
            species: seed.species_id().clone(),
            body: BodySpec::default(),
            advancement: vec![PlannedAdvancement {
                source: HdSource::Racial,
                choices: HdChoices::default(),
            }],
        });
        for attribute in [Attribute::Strength, Attribute::Speed] {
            let birth = |initial: u16, with_gain: bool| {
                let mut values = seed.initial_attributes().values();
                match attribute {
                    Attribute::Strength => values.strength = initial,
                    Attribute::Speed => values.speed = initial,
                    _ => unreachable!(),
                }
                let count = if with_gain { 5 } else { 1 };
                let mut choices = vec![HdChoices::default(); count];
                if with_gain {
                    choices[4].attribute = Some(attribute);
                }
                let restoration = RestorationPolicy::Authored(
                    choices
                        .iter()
                        .cloned()
                        .map(|choices| PlannedAdvancement {
                            source: HdSource::Racial,
                            choices,
                        })
                        .collect(),
                );
                CreatureBuild::from_recorded_body_package(
                    seed.content().clone(),
                    package.clone(),
                    Attributes::new(values).unwrap(),
                    HdLedger::seeded(vec![HdSource::Racial; count], 42).unwrap(),
                    seed.binding(),
                    BuildAdvancement {
                        starting_skills: *seed.starting_skills(),
                        choices,
                        restoration,
                    },
                    42,
                )
            };
            let lawful = birth(4, true).unwrap();
            assert_eq!(lawful.choices()[4].attribute, Some(attribute));
            assert_eq!(lawful.personal_hd_count(), crate::HdCount(4));
            // Birth reseeding remains the exact original-body domain: no
            // swaps/inactive snapshots, acquired magic, drained rows or later
            // earned HD. It is fresh admission, not transformed-record restore.
            let reseeded = lawful.instantiate_seeded(73).unwrap();
            assert_eq!(reseeded.choices(), lawful.choices());
            assert_eq!(reseeded.personal_health_root_seed(), Some(73));
            assert_eq!(
                birth(5, true),
                Err(BuildError::AttributeCap),
                "fresh raw authored gain must not be clipped into admission"
            );
            let schedule = [OrdinalAdvancement {
                ordinal: crate::HdCount(5),
                choices: HdChoices {
                    attribute: Some(attribute),
                    ..HdChoices::default()
                },
            }];
            let base = birth(5, false).unwrap();
            let before = base.clone();
            assert_eq!(
                base.instantiate_seeded_racial_with_advancement(73, 4, &schedule),
                Err(PreparedSpawnError::Build(BuildError::AttributeCap))
            );
            assert_eq!(base, before);
            let legal_base = birth(4, false).unwrap();
            let grown = legal_base
                .instantiate_seeded_racial_with_advancement(73, 4, &schedule)
                .unwrap();
            assert_eq!(grown.choices()[4].attribute, Some(attribute));
            let empty = base.instantiate_seeded_racial(73, 4).unwrap();
            assert!(empty.choices().iter().all(|row| row.attribute.is_none()));
        }
    }

    #[test]
    fn racial_birth_arithmetic_refusal_keeps_the_prototype_exact() {
        let base = crate::test_creatures::build(crate::test_creatures::species());
        let before = base.clone();
        assert_eq!(
            base.instantiate_seeded_racial(42, u64::MAX),
            Err(PreparedSpawnError::Capacity(PopulationCapacity::Arithmetic))
        );
        assert_eq!(base, before);
    }
}
