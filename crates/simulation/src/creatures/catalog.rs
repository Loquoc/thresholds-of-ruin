//! Validated scenario-owned definitions, shared by every actor in a game.
use super::BuildError;
use crate::attributes::{Attribute, Attributes, ByAttribute};
use crate::content_ids::{
    ClassId, ConditionId, SpeciesId, SubtypeId, TalentId, TemplateId, TypeId,
};
use crate::rules::{Modifier, Ruleset};
use crate::{ActorId, AnatomySpec, ItemId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceId {
    Species(SpeciesId),
    Type(TypeId),
    Subtype(SubtypeId),
    Class(ClassId),
    Template(TemplateId),
    Talent(TalentId),
    Equipment(ItemId),
    Condition(ConditionId, ActorId),
    QualifiedCondition {
        condition: ConditionId,
        source: ActorId,
        qualification: crate::conditions::TokenQualification,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Species {
    pub gender_choices: Option<super::GenderChoices>,
    pub behavior: crate::behavior::BehaviorPolicy,
    pub displacement: Option<super::DisplacementProfile>,
    pub id: SpeciesId,
    pub kind: TypeId,
    pub subtypes: BTreeSet<SubtypeId>,
    pub default_attributes: Attributes,
    pub anatomy: AnatomySpec,
    pub melee: crate::attacks::NaturalAttack,
    pub modifiers: Vec<Modifier>,
}
impl Species {
    fn validate(&self, rules: &Ruleset) -> Result<(), BuildError> {
        if self.melee.strikes().iter().any(|strike| {
            [&strike.on_success, &strike.on_failure]
                .into_iter()
                .chain(strike.riders.iter().map(|rider| &rider.effects))
                .flatten()
                .any(|effect| {
                    effect.spatial()
                        || matches!(
                            effect,
                            crate::rules::Effect::BalefulPolymorph { .. }
                                | crate::rules::Effect::RoomLight
                                | crate::rules::Effect::DrainLife
                                | crate::rules::Effect::DetectMonsters { .. }
                                | crate::rules::Effect::DetectFood
                                | crate::rules::Effect::MapTopology
                                | crate::rules::Effect::DetectMagic
                        )
                })
        }) {
            return Err(BuildError::InvalidDefinition);
        }
        if !self.behavior.valid()
            || !self.anatomy.valid(rules)
            || rules.creature_type(&self.kind).is_none()
            || self.subtypes.iter().any(|id| rules.subtype(id).is_none())
            || Attribute::ALL.into_iter().any(|attribute| {
                self.default_attributes.get(attribute) > rules.constants().attribute_cap
            })
        {
            return Err(BuildError::InvalidDefinition);
        }
        rules
            .validate_strikes(self.melee.strikes())
            .map_err(|_| BuildError::InvalidDefinition)?;
        rules
            .validate_modifiers(&self.modifiers)
            .map_err(|_| BuildError::InvalidDefinition)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub id: TemplateId,
    pub priority: i16,
    pub kind: Option<TypeId>,
    pub add_subtypes: BTreeSet<SubtypeId>,
    pub remove_subtypes: BTreeSet<SubtypeId>,
    pub adjustments: ByAttribute<i16>,
    pub overrides: ByAttribute<Option<u16>>,
    pub modifiers: Vec<Modifier>,
}
impl Template {
    pub fn new(id: TemplateId, priority: i16) -> Self {
        Self {
            id,
            priority,
            kind: None,
            add_subtypes: BTreeSet::new(),
            remove_subtypes: BTreeSet::new(),
            adjustments: ByAttribute::default(),
            overrides: ByAttribute::default(),
            modifiers: vec![],
        }
    }
    fn validate(&self, rules: &Ruleset) -> Result<(), BuildError> {
        if self
            .kind
            .as_ref()
            .is_some_and(|id| rules.creature_type(id).is_none())
            || !self.add_subtypes.is_disjoint(&self.remove_subtypes)
            || self
                .add_subtypes
                .iter()
                .chain(&self.remove_subtypes)
                .any(|id| rules.subtype(id).is_none())
            || self.adjustments.iter().any(|(_, v)| {
                !(-crate::limits::STAT_MAGNITUDE..=crate::limits::STAT_MAGNITUDE)
                    .contains(&i64::from(*v))
            })
            || self
                .overrides
                .iter()
                .any(|(_, v)| v.is_some_and(|v| v > rules.constants().derived_attribute_cap))
        {
            return Err(BuildError::InvalidDefinition);
        }
        rules
            .validate_modifiers(&self.modifiers)
            .map_err(|_| BuildError::InvalidDefinition)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScenarioCatalog {
    pub species: BTreeMap<SpeciesId, Species>,
    pub templates: BTreeMap<TemplateId, Template>,
}
impl ScenarioCatalog {
    pub fn validate(&self, rules: &Ruleset) -> Result<(), BuildError> {
        if self.species.len() > crate::limits::CATALOG_ENTRIES
            || self.templates.len() > crate::limits::CATALOG_ENTRIES
        {
            return Err(BuildError::InvalidDefinition);
        }
        for (id, species) in &self.species {
            if id != &species.id {
                return Err(BuildError::InvalidDefinition);
            }
            species.validate(rules)?;
        }
        for (id, template) in &self.templates {
            if id != &template.id {
                return Err(BuildError::InvalidDefinition);
            }
            template.validate(rules)?;
        }
        Ok(())
    }
}

type LiveryRoster = BTreeMap<String, Vec<(String, String)>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    liveries: Arc<LiveryRoster>,
    /// The scenario's named AI profiles, for scripts to switch creatures to.
    ai_profiles: Arc<BTreeMap<String, crate::ai::AiProfileOverride>>,
    presentation: Arc<crate::appearance_catalog::PresentationCatalog>,
    detection_appearances: Arc<BTreeMap<SpeciesId, crate::appearance_catalog::CreatureAppearance>>,
    pub(crate) rules: Arc<Ruleset>,
    pub(crate) catalog: Arc<ScenarioCatalog>,
    /// Immutable ordinary projectile definitions, reconstructed from the saved
    /// scenario catalog. Traps reference keys, never invent item identities.
    trap_ammunition: Arc<BTreeMap<String, crate::ItemSpec>>,
    body_packages: Arc<BTreeMap<crate::content_ids::BodyFormId, Arc<super::BodyPackage>>>,
    polymorph_forms: Arc<BTreeSet<crate::content_ids::BodyFormId>>,
}
impl Content {
    pub fn body_package(
        &self,
        id: &crate::content_ids::BodyFormId,
    ) -> Option<&Arc<super::BodyPackage>> {
        self.body_packages.get(id)
    }
    pub fn body_packages(
        &self,
    ) -> impl Iterator<Item = (&crate::content_ids::BodyFormId, &Arc<super::BodyPackage>)> {
        self.body_packages.iter()
    }
    pub fn polymorph_body_package(
        &self,
        id: &crate::content_ids::BodyFormId,
    ) -> Option<&Arc<super::BodyPackage>> {
        self.polymorph_forms
            .contains(id)
            .then(|| self.body_packages.get(id))
            .flatten()
    }
    fn supported_polymorph_package(&self, id: &crate::content_ids::BodyFormId) -> bool {
        let Some(package) = self.body_packages.get(id) else {
            return false;
        };
        let Some(species) = self.catalog.species.get(&package.species) else {
            return false;
        };
        if self.rules.document().constants.polymorph_exact_roster {
            return true;
        }
        // These are canonical rule type/subtype identities, not species names.
        // Incorporeal mechanics remain deferred, but its authored identity is
        // already a factual exclusion. Phasing alone does not imply this type.
        !matches!(species.kind.as_str(), "undead" | "construct")
            && !species
                .subtypes
                .iter()
                .any(|id| id.as_str() == "incorporeal")
    }

    pub fn with_body_packages(
        content: &Arc<Self>,
        packages: BTreeMap<crate::content_ids::BodyFormId, Arc<super::BodyPackage>>,
    ) -> Result<Arc<Self>, BuildError> {
        if packages.len() > crate::limits::CATALOG_ENTRIES {
            return Err(BuildError::InvalidDefinition);
        }
        for (id, package) in &packages {
            if id != &package.id {
                return Err(BuildError::InvalidDefinition);
            }
            package.validate(content)?;
        }
        let mut candidate = (**content).clone();
        candidate.body_packages = Arc::new(packages);
        if candidate
            .polymorph_forms
            .iter()
            .any(|id| !candidate.supported_polymorph_package(id))
        {
            return Err(BuildError::InvalidDefinition);
        }
        Ok(Arc::new(candidate))
    }
    /// Explicit authored support declaration: only ordinary living, corporeal,
    /// nonunique, nonboss packages belong here. Canonical nonliving types and
    /// incorporeal subtype are rejected. Uniqueness/boss status has no runtime
    /// metadata yet, so those restrictions remain an author attestation; spawn
    /// tables and movement capabilities never infer eligibility.
    pub fn with_polymorph_forms(
        content: &Arc<Self>,
        forms: BTreeSet<crate::content_ids::BodyFormId>,
    ) -> Result<Arc<Self>, BuildError> {
        if forms.len() > crate::limits::CATALOG_ENTRIES
            || forms
                .iter()
                .any(|id| !content.supported_polymorph_package(id))
        {
            return Err(BuildError::InvalidDefinition);
        }
        let mut candidate = (**content).clone();
        candidate.polymorph_forms = Arc::new(forms);
        let valid_effects = |effects: &[crate::rules::Effect]| {
            effects.iter().all(|effect| match effect {
                crate::rules::Effect::BalefulPolymorph { forms } => forms
                    .iter()
                    .all(|form| candidate.polymorph_body_package(form).is_some()),
                _ => true,
            })
        };
        for ability in &candidate.rules.document().abilities {
            let valid = match &ability.strikes {
                crate::rules::StrikeSource::Authored { strikes } => strikes.iter().all(|strike| {
                    valid_effects(&strike.on_success)
                        && valid_effects(&strike.on_failure)
                        && strike
                            .riders
                            .iter()
                            .all(|rider| valid_effects(&rider.effects))
                }),
                crate::rules::StrikeSource::NaturalMelee { additional_riders } => additional_riders
                    .iter()
                    .all(|rider| valid_effects(&rider.effects)),
                crate::rules::StrikeSource::SelectedMelee
                | crate::rules::StrikeSource::Projectile { .. } => true,
            };
            if !valid {
                return Err(BuildError::InvalidDefinition);
            }
        }
        for species in candidate.catalog.species.values() {
            if species.melee.strikes().iter().any(|strike| {
                !valid_effects(&strike.on_success)
                    || !valid_effects(&strike.on_failure)
                    || strike
                        .riders
                        .iter()
                        .any(|rider| !valid_effects(&rider.effects))
            }) {
                return Err(BuildError::InvalidDefinition);
            }
        }
        Ok(Arc::new(candidate))
    }

    /// Explicit species-owned labels only; no personal identity or ID prettifying.
    pub fn detection_appearance(
        &self,
        species: &SpeciesId,
    ) -> Option<&crate::appearance_catalog::CreatureAppearance> {
        self.detection_appearances.get(species)
    }
    /// Independent from Hallucination's roster: adding a species label cannot
    /// change already selected cosmetic identities or palette ordering.
    pub fn with_detection_appearances(
        content: &Arc<Self>,
        appearances: BTreeMap<SpeciesId, crate::appearance_catalog::CreatureAppearance>,
    ) -> Result<Arc<Self>, BuildError> {
        if appearances.len() > content.catalog.species.len()
            || appearances.iter().any(|(species, value)| {
                !content.catalog.species.contains_key(species) || !value.valid()
            })
        {
            return Err(BuildError::InvalidDefinition);
        }
        Ok(Arc::new(Self {
            detection_appearances: Arc::new(appearances),
            ..(**content).clone()
        }))
    }
    /// Immutable, compiled pairs of public guard and shield artwork. Explicit
    /// assignments have one pair. Generated factions share an ordered pool
    /// of distinct marks, with capacity checked by the scenario compiler.
    pub fn with_liveries(content: &Arc<Self>, mut assignments: LiveryRoster) -> Arc<Self> {
        // The same seed rotation applies to all generated factions. Stagger
        // their starting positions once, in canonical faction order, so
        // streamed region order and unrelated explicit choices cannot matter.
        for (offset, pool) in assignments.values_mut().filter(|v| v.len() > 1).enumerate() {
            let start = offset % pool.len();
            pool.rotate_left(start);
        }
        Arc::new(Self {
            liveries: Arc::new(assignments),
            ..(**content).clone()
        })
    }

    /// The scenario's named AI profiles. They come from the package, as the
    /// rest of the content does, so saves don't repeat them.
    pub fn with_ai_profiles(
        content: &Arc<Self>,
        profiles: BTreeMap<String, crate::ai::AiProfileOverride>,
    ) -> Arc<Self> {
        Arc::new(Self {
            ai_profiles: Arc::new(profiles),
            ..(**content).clone()
        })
    }

    pub fn ai_profile(&self, name: &str) -> Option<&crate::ai::AiProfileOverride> {
        self.ai_profiles.get(name)
    }

    /// The persisted seed and scenario reconstruct the same assignment on
    /// reload. Never publish the lookup key or consume a gameplay draw.
    pub fn faction_livery(&self, seed: u64, faction: &str) -> Option<(&str, &str)> {
        let pool = self.liveries.get(faction)?;
        let index = match pool.len() {
            0 => return None,
            1 => 0,
            n => {
                let draw = crate::dice::random_word_at(seed ^ u64::from_le_bytes(*b"livery01"), 0);
                (draw % n as u64) as usize
            }
        };
        let (guard, shield) = &pool[index];
        Some((guard, shield))
    }

    /// Apply a compiled public finish to an eligible authored shape. Forecasts
    /// call the same projection as issuance, without looking up any live owner.
    pub fn liveried_asset(base: &str, (guard, shield): (&str, &str)) -> Option<String> {
        const TAG: &str = ".liv1-";
        if base.contains(TAG) {
            return None;
        }
        let mut path = base.split('.');
        let source = match (path.next()?, path.next()?) {
            ("creature", "humanoid" | "giant" | "undead" | "fey") => guard,
            ("creature", "monstrous-humanoid")
                if matches!(path.next(), Some("equine" | "gorgon")) =>
            {
                guard
            }
            ("creature", "outsider")
                if matches!(path.next(), Some("celestial" | "demon" | "devil" | "fire")) =>
            {
                guard
            }
            ("creature", "aberration") if path.next() == Some("arachnid") => guard,
            ("creature", "rogue")
                if matches!(
                    path.next(),
                    Some(
                        "centaur"
                            | "medusa"
                            | "troll"
                            | "orc"
                            | "hobgoblin"
                            | "leprechaun"
                            | "nymph"
                            | "phantom"
                            | "zombie"
                            | "wraith"
                            | "vampire"
                    )
                ) =>
            {
                guard
            }
            (
                "item",
                "armor" | "weapon" | "wand" | "tool" | "ring" | "amulet" | "spellbook" | "pouch",
            ) => shield,
            _ => return None,
        };
        let (_, finish) = source.split_once(TAG)?;
        (base.len() + TAG.len() + finish.len() <= 80).then(|| format!("{base}{TAG}{finish}"))
    }

    pub(crate) fn dress_actor(&self, seed: u64, faction: &str, asset: &mut Option<String>) {
        let Some(base) = asset.as_deref().filter(|key| key.starts_with("creature.")) else {
            return;
        };
        if let Some(finished) = self
            .faction_livery(seed, faction)
            .and_then(|pair| Self::liveried_asset(base, pair))
        {
            *asset = Some(finished);
        }
    }

    pub fn presentation_catalog(&self) -> &Arc<crate::appearance_catalog::PresentationCatalog> {
        &self.presentation
    }
    pub fn with_presentation_catalog(
        content: &Arc<Self>,
        presentation: Arc<crate::appearance_catalog::PresentationCatalog>,
    ) -> Arc<Self> {
        Arc::new(Self {
            presentation,
            ..(**content).clone()
        })
    }
    pub fn trap_ammunition(&self, key: &str) -> Option<&crate::ItemSpec> {
        self.trap_ammunition.get(key)
    }
    pub fn with_trap_ammunition(
        content: &Arc<Self>,
        ammunition: BTreeMap<String, crate::ItemSpec>,
    ) -> Result<Arc<Self>, BuildError> {
        if ammunition.len() > crate::limits::CATALOG_ENTRIES
            || ammunition.iter().any(|(key, spec)| {
                key.is_empty()
                    || key.len() > 80
                    || key.chars().any(char::is_control)
                    || !spec.valid()
                    || spec.projectile.is_none()
                    || !spec.stackable
                    || spec.concealed
                    || spec.magical
                    || spec.validate_rules(&content.rules).is_err()
            })
        {
            return Err(BuildError::InvalidDefinition);
        }
        Ok(Arc::new(Self {
            trap_ammunition: Arc::new(ammunition),
            ..(**content).clone()
        }))
    }
    pub fn rules(&self) -> &Arc<Ruleset> {
        &self.rules
    }
    pub fn catalog(&self) -> &ScenarioCatalog {
        &self.catalog
    }
    pub fn new(rules: Arc<Ruleset>, mut catalog: ScenarioCatalog) -> Result<Arc<Self>, BuildError> {
        catalog.validate(&rules)?;
        for assessment in &rules.document().growth.threat.overrides {
            use crate::rules::ThreatSource;
            let known = match &assessment.source {
                ThreatSource::Species { id } => catalog.species.contains_key(id),
                ThreatSource::Type { id } => rules.creature_type(id).is_some(),
                ThreatSource::Subtype { id } => rules.subtype(id).is_some(),
                ThreatSource::Class { id } => rules.class(id).is_some(),
                ThreatSource::Template { id } => catalog.templates.contains_key(id),
                ThreatSource::Talent { id } => rules.talent(id).is_some(),
                ThreatSource::Expertise { id } => rules.expertise(id).is_some(),
            };
            if !known {
                return Err(BuildError::InvalidDefinition);
            }
        }
        let mut pool = crate::content_ids::Interner::default();
        catalog.species = std::mem::take(&mut catalog.species)
            .into_values()
            .map(|mut species| {
                species.id.intern(&mut pool);
                (species.id.clone(), species)
            })
            .collect();
        catalog.templates = std::mem::take(&mut catalog.templates)
            .into_values()
            .map(|mut template| {
                template.id.intern(&mut pool);
                (template.id.clone(), template)
            })
            .collect();
        Ok(Arc::new(Self {
            rules,
            catalog: Arc::new(catalog),
            liveries: Arc::new(BTreeMap::new()),
            ai_profiles: Arc::new(BTreeMap::new()),
            presentation: crate::appearance_catalog::PresentationCatalog::new(vec![], vec![])?,
            trap_ammunition: Arc::new(BTreeMap::new()),
            body_packages: Arc::new(BTreeMap::new()),
            polymorph_forms: Arc::new(BTreeSet::new()),
            detection_appearances: Arc::new(BTreeMap::new()),
        }))
    }
}

#[cfg(test)]
#[path = "catalog_detection_tests.rs"]
mod detection_tests;

#[cfg(test)]
#[path = "catalog_body_tests.rs"]
mod body_tests;
