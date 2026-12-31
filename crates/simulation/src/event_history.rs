//! Frozen current-batch disclosure. Reads consume receipts and never infer history
//! from today's senses. Transient witnesses are discarded on checkpoint restore.
pub(crate) use crate::combat::SourceAbilityDisclosure;
use crate::combat::{
    CombatEvent, DisclosedCombatEvent, EffectAppearance, EffectCue, EffectDelivery, EffectTiming,
    SpatialEffect, SpatialEffectSource, TeleportEndpoint,
};
use crate::content_ids::{AbilityId, ConditionId};
use crate::perception::ActorReferenceKind;
use crate::{ActorId, Game, GameError, Observation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tor_world::Shared;

type Reference = Option<ActorReferenceKind>;

fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn teleport_visual(event: &CombatEvent) -> bool {
    matches!(event, CombatEvent::Effect { effect }
        if matches!(&effect.source, SpatialEffectSource::Teleport(_)))
}

fn invalid() -> GameError {
    GameError::Rule(crate::abilities::RuleError::InvalidPlan)
}

fn standalone_condition_cue<'a>(
    rules: &crate::rules::Ruleset,
    effect: &'a crate::abilities::ResolvedEffect,
) -> Option<&'a ConditionId> {
    use crate::abilities::ResolvedEffect;
    match effect {
        ResolvedEffect::ApplyCondition { id, .. } => Some(id),
        // A trap that holds until escaped retains its victim-only spring cue.
        ResolvedEffect::ApplyPersistentCondition { id }
            if crate::traps::bear_condition_valid(rules, id, true) =>
        {
            Some(id)
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum EventKind {
    Effect,
    Resolved,
    Escape,
    Respec,
    Sequence,
    Item,
    Interrupted,
    Died,
}

impl<'de> Deserialize<'de> for EventKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "effect" => Ok(Self::Effect),
            "resolved" => Ok(Self::Resolved),
            "escape" => Ok(Self::Escape),
            "respec" => Ok(Self::Respec),
            "sequence" => Ok(Self::Sequence),
            "item" => Ok(Self::Item),
            "interrupted" => Ok(Self::Interrupted),
            "died" => Ok(Self::Died),
            _ => Err(serde::de::Error::custom("invalid event kind")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectKey {
    tick: u64,
    timing: crate::combat::EffectTiming,
    appearance: crate::combat::EffectAppearance,
    delivery: crate::combat::EffectDelivery,
    cue: crate::combat::EffectCue,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    object_subject: Option<crate::ItemId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    teleport_visual: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct EventKey {
    kind: EventKind,
    actor: ActorId,
    target: ActorId,
    participated: bool,
    source_disclosure: SourceAbilityDisclosure,
    effect: Option<EffectKey>,
}
impl<'de> Deserialize<'de> for EventKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            kind: EventKind,
            actor: ActorId,
            target: ActorId,
            participated: bool,
            source_disclosure: SourceAbilityDisclosure,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            effect: Option<EffectKey>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            kind: f.kind,
            actor: f.actor,
            target: f.target,
            participated: f.participated,
            source_disclosure: f.source_disclosure,
            effect: f.effect,
        })
    }
}
impl EventKey {
    fn capture(event: &CombatEvent) -> Self {
        let source_disclosure = match event {
            CombatEvent::Effect { effect } => effect.source_disclosure,
            CombatEvent::Resolved {
                source_disclosure, ..
            } => *source_disclosure,
            _ => SourceAbilityDisclosure::Public,
        };
        let (kind, actor, target, participated) = match event {
            CombatEvent::Effect { effect } => (
                EventKind::Effect,
                effect.actor,
                effect.target.unwrap_or(effect.actor),
                false,
            ),
            CombatEvent::Resolved { outcome, .. } => (
                EventKind::Resolved,
                outcome.actor,
                outcome.target,
                outcome.target_participated(),
            ),
            CombatEvent::EscapeResolved { actor, .. } => (EventKind::Escape, *actor, *actor, true),
            CombatEvent::RespecCompleted { actor, .. } => (EventKind::Respec, *actor, *actor, true),
            CombatEvent::SequenceEnded { actor, .. } => (EventKind::Sequence, *actor, *actor, true),
            CombatEvent::ItemCurseBlocked { actor, .. }
            | CombatEvent::ItemRefused { actor, .. }
            | CombatEvent::ItemCompleted { actor, .. } => (EventKind::Item, *actor, *actor, true),
            CombatEvent::Interrupted { actor, .. } => {
                (EventKind::Interrupted, *actor, *actor, true)
            }
            CombatEvent::Died { actor, .. } => (EventKind::Died, *actor, *actor, true),
        };
        Self {
            kind,
            actor,
            target,
            participated,
            source_disclosure,
            effect: match event {
                CombatEvent::Effect { effect } => Some(EffectKey {
                    tick: effect.tick,
                    timing: effect.timing,
                    appearance: effect.appearance,
                    delivery: effect.delivery,
                    cue: effect.cue,
                    object_subject: effect.object_origin.as_ref().map(|object| object.subject),
                    teleport_visual: teleport_visual(event),
                }),
                _ => None,
            },
        }
    }
}

/// Publication-time sight captured before any delivery can mutate the world.
#[derive(Clone, Debug)]
struct SpatialWitness {
    source: Reference,
    identified: std::collections::BTreeSet<ActorId>,
    visible: std::collections::BTreeSet<tor_world::Location>,
}

/// Opaque pre-resolution snapshot. Never serialized or accepted from a client.
#[derive(Clone, Debug)]
pub(crate) struct SpatialEffectOrigin {
    origin: EventOrigin,
    projectile_observers: Vec<(ActorId, std::sync::Arc<crate::observation::CachedScene>)>,
}

pub(crate) fn read_effect_object_observers<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<ActorId, Option<u64>>, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = BTreeMap<ActorId, Option<u64>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("bounded unique effect observers")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            let mut result = BTreeMap::new();
            while let Some((id, phase)) = map.next_entry::<ActorId, Option<u64>>()? {
                if result.len() >= crate::limits::EVENT_RECEIPTS
                    || result.insert(id, phase).is_some()
                {
                    return Err(A::Error::custom("duplicate or excessive effect observers"));
                }
            }
            Ok(result)
        }
    }
    d.deserialize_map(Visitor)
}

pub(crate) const MAX_EFFECT_POINTS: usize = 65_537;

fn valid_segments(segments: &[Vec<tor_world::Location>]) -> bool {
    !segments.is_empty()
        && segments.iter().all(|segment| !segment.is_empty())
        && segments
            .iter()
            .try_fold(0usize, |n, segment| n.checked_add(segment.len()))
            .is_some_and(|n| n <= MAX_EFFECT_POINTS)
}

pub(crate) fn read_effect_segments<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<Vec<tor_world::Location>>, D::Error> {
    #[derive(Deserialize)]
    struct NamedLocation(
        #[serde(deserialize_with = "crate::bounded::location")] tor_world::Location,
    );
    struct Segments;
    impl<'de> serde::de::Visitor<'de> for Segments {
        type Value = Vec<Vec<tor_world::Location>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("bounded nonempty effect segments")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            let mut count = 0usize;
            while let Some(segment) =
                seq.next_element::<crate::bounded::Bounded<NamedLocation, MAX_EFFECT_POINTS>>()?
            {
                count += segment.0.len();
                if segment.0.is_empty() || count > MAX_EFFECT_POINTS {
                    return Err(serde::de::Error::custom("invalid effect geometry"));
                }
                result.push(segment.0.into_iter().map(|at| at.0).collect());
            }
            if result.is_empty() {
                return Err(serde::de::Error::custom("empty effect geometry"));
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Segments)
}

fn read_optional_effect_segments<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Vec<Vec<tor_world::Location>>>, D::Error> {
    #[derive(Deserialize)]
    struct Segments(
        #[serde(deserialize_with = "read_effect_segments")] Vec<Vec<tor_world::Location>>,
    );
    Ok(Option::<Segments>::deserialize(d)?.map(|s| s.0))
}

fn clip_segments(
    segments: &[Vec<tor_world::Location>],
    visible: impl Fn(&tor_world::Location) -> bool,
) -> Vec<Vec<tor_world::Location>> {
    let mut output = Vec::new();
    for segment in segments {
        let mut part = Vec::new();
        for at in segment {
            if visible(at) {
                part.push(*at);
            } else if !part.is_empty() {
                output.push(std::mem::take(&mut part));
            }
        }
        if !part.is_empty() {
            output.push(part);
        }
    }
    output
}

fn segments_are_subpaths(
    segments: &[Vec<tor_world::Location>],
    raw: &[Vec<tor_world::Location>],
) -> bool {
    // Monotonic substring matching preserves both encounter order and raw
    // segment boundaries, in linear time even for long repeated bounce paths.
    let (mut outer, mut inner) = (0usize, 0usize);
    for wanted in segments {
        if wanted.is_empty() {
            return false;
        }
        let mut prefix = vec![0usize; wanted.len()];
        for i in 1..wanted.len() {
            let mut j = prefix[i - 1];
            while j > 0 && wanted[i] != wanted[j] {
                j = prefix[j - 1];
            }
            if wanted[i] == wanted[j] {
                j += 1;
            }
            prefix[i] = j;
        }
        let mut matched = 0usize;
        let mut found = false;
        while outer < raw.len() {
            if inner == raw[outer].len() {
                outer += 1;
                inner = 0;
                matched = 0;
                continue;
            }
            let at = raw[outer][inner];
            inner += 1;
            while matched > 0 && at != wanted[matched] {
                matched = prefix[matched - 1];
            }
            if at == wanted[matched] {
                matched += 1;
            }
            if matched == wanted.len() {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

fn project_segments(
    segments: &[Vec<tor_world::Location>],
    cells: &BTreeMap<tor_world::Location, (tor_world::Position, u8)>,
) -> Vec<Vec<tor_world::Position>> {
    let mut output = Vec::new();
    for segment in segments {
        let mut part = Vec::new();
        let mut previous: Option<(tor_world::Position, u8)> = None;
        for at in segment {
            let Some(&(position, rotation)) = cells.get(at) else {
                if !part.is_empty() {
                    output.push(std::mem::take(&mut part));
                }
                previous = None;
                continue;
            };
            if previous.is_some_and(|(last, frame)| {
                frame != rotation
                    || i64::from(last.x).abs_diff(i64::from(position.x)) > 1
                    || i64::from(last.y).abs_diff(i64::from(position.y)) > 1
                    || i64::from(last.z).abs_diff(i64::from(position.z)) > 1
            }) && !part.is_empty()
            {
                output.push(std::mem::take(&mut part));
            }
            part.push(position);
            previous = Some((position, rotation));
        }
        if !part.is_empty() {
            output.push(part);
        }
    }
    output
}

impl Game {
    /// Capture only active observers. Frozen actors do not gain senses or activate regions.
    pub(crate) fn capture_spatial_effect_origin(
        &self,
        actor: ActorId,
    ) -> Result<SpatialEffectOrigin, GameError> {
        self.capture_delivery_origin(actor, false)
    }

    pub(crate) fn capture_projectile_effect_origin(
        &self,
        actor: ActorId,
    ) -> Result<SpatialEffectOrigin, GameError> {
        self.capture_delivery_origin(actor, true)
    }

    fn capture_delivery_origin(
        &self,
        actor: ActorId,
        capture_projectile: bool,
    ) -> Result<SpatialEffectOrigin, GameError> {
        if !self.actors.contains_key(&actor) {
            return Err(GameError::UnknownActor);
        }
        let mut witnesses = BTreeMap::new();
        let mut projectile_observers = Vec::new();
        for (observer, state) in self.actors.iter() {
            if !state.alive() || self.actor_frozen(*observer) {
                continue;
            }
            let snapshot = self.scene_snapshot_shared(*observer)?;
            if capture_projectile
                && *observer != actor
                && self.can_investigate_projectile(*observer)
            {
                projectile_observers.push((*observer, snapshot.clone()));
            }
            let view = self.observe_actor_references_in_snapshot(*observer, &snapshot)?;
            let source = if *observer == actor {
                Some(ActorReferenceKind::Creature)
            } else {
                view.visible_actors
                    .binary_search_by_key(&actor, |a| a.id)
                    .ok()
                    .and_then(|index| view.visible_actors[index].disclosure.reference())
            };
            let source = self.event_reference_in_scene(*observer, actor, source, |at| {
                snapshot.projection_cells().contains(&at)
            });
            let visible = snapshot
                .shared_cells()
                .iter()
                .filter(|cell| cell.physical)
                .map(|cell| cell.location)
                .collect();
            let mut identified: std::collections::BTreeSet<_> = view
                .visible_actors
                .iter()
                .filter(|a| a.disclosure.reference() == Some(ActorReferenceKind::Creature))
                .map(|a| a.id)
                .collect();
            identified.insert(*observer);
            witnesses.insert(
                *observer,
                SpatialWitness {
                    source,
                    identified,
                    visible,
                },
            );
        }
        let mut origin = self.capture_event_origin(actor, actor);
        origin.spatial = Some(std::sync::Arc::new(witnesses));
        Ok(SpatialEffectOrigin {
            origin,
            projectile_observers,
        })
    }

    pub(crate) fn investigate_visible_flight(
        &mut self,
        origin: &SpatialEffectOrigin,
        segments: &[Vec<tor_world::Location>],
    ) -> Result<(), GameError> {
        // Restrict inference to one consecutive local pair; a solitary glimpse,
        // the launch location, and two cells separated by an unseen gap do not
        // establish an incoming direction.
        for (observer, scene) in &origin.projectile_observers {
            let visible = scene.nearby_projectile_sight();
            let destination = segments
                .iter()
                .enumerate()
                .flat_map(|(index, segment)| segment.windows(2).skip(usize::from(index == 0)))
                .find(|pair| pair[0] != pair[1] && pair.iter().all(|loc| visible.contains(loc)))
                .map(|pair| pair[0]);
            if let Some(location) = destination {
                self.investigate_projectile(*observer, location)?;
            }
        }
        Ok(())
    }

    /// Capture only public physical appearance, before the unit can be consumed.
    pub(crate) fn capture_effect_object(
        &self,
        released: &crate::supplies::ExtractedItemUnit,
        origin: &SpatialEffectOrigin,
    ) -> Result<crate::combat::EffectObjectOrigin, GameError> {
        use crate::appearance_catalog::{ObjectPresentation, ObjectPresentationKind};
        let item = &released.item;
        // A generic corpse avoids revealing species from an otherwise anonymous object.
        let corpse = item.corpse.is_some();
        let ordinary = ObjectPresentation {
            name: std::sync::Arc::from(if corpse {
                "corpse"
            } else {
                &item.spec.appearance
            }),
            asset: (!corpse)
                .then(|| item.spec.asset.as_deref().map(std::sync::Arc::from))
                .flatten(),
            kind: ObjectPresentationKind::Item {
                class: item.spec.class,
            },
        };
        let mut observers = BTreeMap::new();
        for observer in origin.origin.spatial.as_ref().ok_or_else(invalid)?.keys() {
            let phase = self.projected_hallucination(*observer)?.map(|clock| {
                // The retained slot is the final catalog selector phase.
                // Do not reinterpret legacy events as elapsed game ticks.
                self.hallucination_key(
                    *observer,
                    released.knowledge_source.0,
                    crate::appearance_state::AppearanceChannel::Item,
                    &clock,
                )
                .phase
            });
            observers.insert(*observer, phase);
        }
        Ok(crate::combat::EffectObjectOrigin {
            subject: released.knowledge_source,
            ordinary,
            observers,
        })
    }

    fn effect_object_origin_valid(&self, effect: &crate::combat::SpatialEffect) -> bool {
        let Some(object) = &effect.object_origin else {
            return true;
        };
        effect.appearance == crate::combat::EffectAppearance::Missile
            && effect.delivery == crate::combat::EffectDelivery::Projectile
            && self.item_issued(object.subject)
            && object.ordinary.valid()
            && matches!(
                object.ordinary.kind,
                crate::appearance_catalog::ObjectPresentationKind::Item { .. }
            )
            && !object.observers.is_empty()
            && object.observers.len() <= crate::limits::EVENT_RECEIPTS
            && object.observers.iter().all(|(observer, phase)| {
                self.actor_issued(*observer) && phase.is_none_or(|phase| phase <= effect.tick)
            })
    }

    fn effect_object_presentation(
        &self,
        observer: ActorId,
        object: &crate::combat::EffectObjectOrigin,
    ) -> Option<crate::appearance_catalog::ObjectPresentation> {
        Some(match object.observers.get(&observer)? {
            Some(phase) => self.cosmetic_object(
                observer,
                object.subject.0,
                crate::appearance_state::AppearanceChannel::Item,
                *phase,
            ),
            None => object.ordinary.clone(),
        })
    }

    /// Capture the view of a single endpoint without granting any observer
    /// knowledge of the actor, its other endpoint, or its route. The actor's
    /// internal self-reference serves only the participant receipt contract.
    pub(crate) fn capture_teleport_point(
        &self,
        actor: ActorId,
        at: tor_world::Location,
    ) -> Option<SpatialEffectOrigin> {
        if !self.can_publish_teleport_visual() {
            return None;
        }
        let mut witnesses = BTreeMap::new();
        for (observer, state) in self.actors.iter() {
            if !state.alive() || self.actor_frozen(*observer) || !state.perception().sight {
                continue;
            }
            if self
                .scene_snapshot_shared(*observer)
                .ok()
                .is_some_and(|snapshot| snapshot.has_illuminated_eye_sight(at))
            {
                if witnesses.len() == crate::limits::TELEPORT_VISUAL_RECEIPTS {
                    // Presentation is optional; resource pressure must not
                    // change whether the physical teleport succeeds.
                    return None;
                }
                witnesses.insert(
                    *observer,
                    SpatialWitness {
                        source: (*observer == actor).then_some(ActorReferenceKind::Creature),
                        identified: Default::default(),
                        visible: [at].into(),
                    },
                );
            }
        }
        if witnesses.is_empty() {
            return None;
        }
        let mut origin = self.capture_event_origin(actor, actor);
        origin.spatial = Some(std::sync::Arc::new(witnesses));
        Some(SpatialEffectOrigin {
            origin,
            projectile_observers: Vec::new(),
        })
    }

    pub(crate) fn publish_teleport_point(
        &mut self,
        actor: ActorId,
        at: tor_world::Location,
        endpoint: TeleportEndpoint,
        origin: Option<SpatialEffectOrigin>,
    ) -> Result<(), GameError> {
        if let Some(origin) = origin.filter(|_| self.can_publish_teleport_visual()) {
            self.publish_spatial_effect(
                SpatialEffect {
                    actor,
                    target: None,
                    source: SpatialEffectSource::Teleport(endpoint),
                    source_disclosure: SourceAbilityDisclosure::Concealed,
                    tick: self.tick,
                    timing: EffectTiming::Instant,
                    appearance: endpoint.appearance(),
                    object_origin: None,
                    delivery: EffectDelivery::Area,
                    cue: EffectCue::Neutral,
                    segments: vec![vec![at]],
                },
                origin,
            )?;
        }
        Ok(())
    }

    fn effect_source_valid(&self, effect: &SpatialEffect) -> bool {
        match &effect.source {
            SpatialEffectSource::Ability(id) => self.content.rules.ability(id).is_some(),
            SpatialEffectSource::Teleport(endpoint) => {
                effect.target.is_none()
                    && effect.object_origin.is_none()
                    && effect.source_disclosure == SourceAbilityDisclosure::Concealed
                    && effect.timing == EffectTiming::Instant
                    && effect.appearance == endpoint.appearance()
                    && effect.delivery == EffectDelivery::Area
                    && effect.cue == EffectCue::Neutral
                    && matches!(effect.segments.as_slice(), [segment] if segment.len() == 1)
            }
        }
    }

    /// Attach the actual resolved path to immutable pre-resolution disclosure.
    pub(crate) fn publish_spatial_effect(
        &mut self,
        effect: crate::combat::SpatialEffect,
        origin: SpatialEffectOrigin,
    ) -> Result<(), GameError> {
        if effect.actor != origin.origin.actor
            || effect.tick > self.tick
            || !self.effect_object_origin_valid(&effect)
            || !valid_segments(&effect.segments)
            || !self.effect_source_valid(&effect)
        {
            return Err(invalid());
        }
        self.push_event(CombatEvent::Effect { effect }, Some(origin.origin))
    }
}

/// One final candidate's pre-receipt witness, reused for its existing observer
/// pass. It contains no observation and grants no authority after a mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventObservationWitness {
    generation: u64,
    through: usize,
    actors: u64,
    world: tor_world::PerceptionSnapshot,
}

/// Opaque provenance of a particular ordinary projection. Public Observation
/// fields are not evidence: only this internally constructed token can extend
/// a candidate's historical receipts. Tokens never enter saves or equality.
#[derive(Clone, Debug, Default)]
pub struct EventObservation {
    observer: Option<ActorId>,
    witness: Option<EventObservationWitness>,
    entries: Vec<EventReceipt>,
}
impl EventObservation {
    /// No receipt: recording this proof adds no historical authority.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
impl PartialEq for EventObservation {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for EventObservation {}

/// Opaque event-time authority captured for one committed observer boundary.
/// This transient product is not serialized and grants no authority after mutation.
#[derive(Clone, Debug)]
pub struct CommitEventFacts {
    observer: ActorId,
    tick: u64,
    scene: std::sync::Arc<Vec<tor_world::SightCell>>,
    proof: EventObservation,
}
impl CommitEventFacts {
    pub fn observer(&self) -> ActorId {
        self.observer
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn scene(&self) -> &std::sync::Arc<Vec<tor_world::SightCell>> {
        &self.scene
    }
    pub fn proof(&self) -> &EventObservation {
        &self.proof
    }
}

/// At most the two actual participants' reference ceilings, captured before the
/// first mutation. Contact plans only narrow the source's target reference.
#[derive(Clone, Debug)]
pub(crate) struct EventOrigin {
    event: Option<EventKey>,
    actor: ActorId,
    target: ActorId,
    source_target: Reference,
    target_source: Reference,
    ability_disclosure: SourceAbilityDisclosure,
    witness: EventObservationWitness,
    frozen: [bool; 2],
    spatial: Option<std::sync::Arc<BTreeMap<ActorId, SpatialWitness>>>,
}
impl EventOrigin {
    pub(crate) fn ability_disclosure(&self) -> SourceAbilityDisclosure {
        self.ability_disclosure
    }
    pub(crate) fn with_ability_disclosure(mut self, ceiling: SourceAbilityDisclosure) -> Self {
        self.ability_disclosure = self.ability_disclosure.restricted_by(ceiling);
        self
    }
    pub(crate) fn identified_target(&self) -> bool {
        self.source_target == Some(ActorReferenceKind::Creature)
    }
    pub(crate) fn cap_contact_target(&mut self) {
        self.source_target = self.source_target.map(|_| ActorReferenceKind::Contact);
    }
    pub(crate) fn cap_contact_source(&mut self) {
        self.target_source = self.target_source.map(|_| ActorReferenceKind::Contact);
    }
    fn reference(&self, observer: ActorId, subject: ActorId) -> Reference {
        if observer == subject {
            Some(ActorReferenceKind::Creature)
        } else if observer == self.actor && subject == self.target {
            self.source_target
        } else if observer == self.target && subject == self.actor {
            self.target_source
        } else {
            None
        }
    }
    fn binds(&self, key: EventKey) -> bool {
        if self.event != Some(key) {
            return false;
        }
        match key.kind {
            EventKind::Resolved => self.actor == key.actor && self.target == key.target,
            EventKind::Died => key.actor == self.actor || key.actor == self.target,
            _ => key.actor == self.actor || key.actor == self.target,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct EventOrigins {
    entries: Vec<Option<EventOrigin>>,
    /// Engine extension exists only inside the unpublished host candidate.
    open: bool,
    extension_start: usize,
}
impl PartialEq for EventOrigins {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for EventOrigins {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct EventReceipt {
    index: usize,
    #[serde(deserialize_with = "crate::bounded::named_map")]
    key: EventKey,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    source: Reference,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    target: Reference,
    participant: bool,
    /// Frozen exact identity grant; None never acquires later knowledge.
    #[serde(deserialize_with = "crate::bounded::required_option")]
    disclosed_ability: Option<AbilityId>,
    #[serde(deserialize_with = "read_optional_effect_segments")]
    spatial: Option<Vec<Vec<tor_world::Location>>>,
}

impl EventReceipt {
    fn teleport_visual(&self) -> bool {
        self.key.effect.is_some_and(|effect| effect.teleport_visual)
    }
}
impl<'de> Deserialize<'de> for EventReceipt {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            index: usize,
            #[serde(deserialize_with = "crate::bounded::named_map")]
            key: EventKey,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            source: Reference,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            target: Reference,
            participant: bool,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            disclosed_ability: Option<AbilityId>,
            #[serde(deserialize_with = "read_optional_effect_segments")]
            spatial: Option<Vec<Vec<tor_world::Location>>>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            index: f.index,
            key: f.key,
            source: f.source,
            target: f.target,
            participant: f.participant,
            disclosed_ability: f.disclosed_ability,
            spatial: f.spatial,
        })
    }
}

/// Visible flight is independent of source identity. Hidden contact endpoints
/// remain suppressed: stopping geometry may otherwise locate an unseen target.
fn spatial_receipt(
    index: usize,
    event: &CombatEvent,
    origin: Option<&EventOrigin>,
    owner: ActorId,
) -> Option<EventReceipt> {
    let CombatEvent::Effect { effect } = event else {
        return None;
    };
    let witness = origin?.spatial.as_ref()?.get(&owner)?;
    if effect
        .target
        .is_some_and(|target| !witness.identified.contains(&target))
        || (effect.delivery == crate::combat::EffectDelivery::Target && effect.target.is_none())
    {
        return None;
    }
    let spatial = clip_segments(&effect.segments, |at| witness.visible.contains(at));
    if spatial.is_empty() {
        return None;
    }
    let key = EventKey::capture(event);
    Some(EventReceipt {
        index,
        key,
        source: witness.source,
        target: if key.target == effect.actor {
            witness.source
        } else {
            witness
                .identified
                .contains(&key.target)
                .then_some(ActorReferenceKind::Creature)
        },
        participant: owner == effect.actor,
        disclosed_ability: permitted_ability(event, owner, witness.source).cloned(),
        spatial: Some(spatial),
    })
}

/// The raw event is the saved source ceiling; a receipt cannot enlarge it.
/// This uses no current item/ability knowledge and requires no scene recomputation.
fn permitted_ability(
    event: &CombatEvent,
    observer: ActorId,
    source: Reference,
) -> Option<&AbilityId> {
    match event {
        CombatEvent::Effect { effect }
            if source == Some(ActorReferenceKind::Creature)
                && effect.source_disclosure.permits(observer, effect.actor) =>
        {
            match &effect.source {
                SpatialEffectSource::Ability(id) => Some(id),
                SpatialEffectSource::Teleport(_) => None,
            }
        }
        CombatEvent::Resolved {
            outcome,
            source_disclosure,
            ..
        } if source == Some(ActorReferenceKind::Creature)
            && source_disclosure.permits(observer, outcome.actor) =>
        {
            outcome.ability.as_ref()
        }
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct ObserverReceipts {
    generation: u64,
    through: usize,
    entries: Vec<EventReceipt>,
}
impl<'de> Deserialize<'de> for ObserverReceipts {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            generation: u64,
            through: usize,
            entries: crate::bounded::Bounded<EventReceipt, { crate::limits::TOTAL_EVENT_RECEIPTS }>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            generation: f.generation,
            through: f.through,
            entries: f.entries.0,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EventReceipts {
    generation: u64,
    sealed: usize,
    bindings: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    teleport_events: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    teleport_bindings: usize,
    observers: Shared<BTreeMap<ActorId, Shared<ObserverReceipts>>>,
}
impl<'de> Deserialize<'de> for EventReceipts {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            generation: u64,
            sealed: usize,
            bindings: usize,
            #[serde(default)]
            teleport_events: usize,
            #[serde(default)]
            teleport_bindings: usize,
            #[serde(deserialize_with = "read_observers")]
            observers: BTreeMap<ActorId, Shared<ObserverReceipts>>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            generation: f.generation,
            sealed: f.sealed,
            bindings: f.bindings,
            teleport_events: f.teleport_events,
            teleport_bindings: f.teleport_bindings,
            observers: Shared::new(f.observers),
        })
    }
}
fn read_observers<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<ActorId, Shared<ObserverReceipts>>, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = BTreeMap<ActorId, Shared<ObserverReceipts>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("bounded unique event observers")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            let mut result = BTreeMap::new();
            let mut count = 0usize;
            while let Some((id, value)) = map.next_entry::<ActorId, Shared<ObserverReceipts>>()? {
                count = count
                    .checked_add(value.entries.len().max(1))
                    .ok_or_else(|| A::Error::custom("event receipts exceed limit"))?;
                if count > crate::limits::TOTAL_EVENT_RECEIPTS || result.insert(id, value).is_some()
                {
                    return Err(A::Error::custom("duplicate or excessive event receipts"));
                }
            }
            Ok(result)
        }
    }
    d.deserialize_map(Visitor)
}

impl Game {
    /// Backend-only causal event-log identity, independent of visual snapshots.
    /// Generation distinguishes equal-length event batches at the same tick.
    pub fn event_history_boundary(&self) -> (u64, usize) {
        (self.event_receipts.generation, self.event_log.len())
    }

    pub fn event_observation_witness(&self) -> EventObservationWitness {
        EventObservationWitness {
            generation: self.event_receipts.generation,
            through: self.event_log.len(),
            actors: self.actors.visibility_epoch(),
            world: self.world.perception_snapshot(),
        }
    }

    /// A disclosed limb can place a body without identifying the source of a
    /// historical event. Identity additionally needs the authoritative reference
    /// cell in the same ordinary scene; anonymous contact remains body-based.
    fn event_reference_in_scene(
        &self,
        observer: ActorId,
        subject: ActorId,
        classified: Reference,
        contains: impl FnOnce(tor_world::Location) -> bool,
    ) -> Reference {
        if observer == subject {
            return Some(ActorReferenceKind::Creature);
        }
        match classified {
            Some(ActorReferenceKind::Contact) => Some(ActorReferenceKind::Contact),
            Some(ActorReferenceKind::Creature) => self
                .actors
                .get(&subject)
                .filter(|state| contains(state.location))
                .map(|_| ActorReferenceKind::Creature),
            None => None,
        }
    }

    pub(crate) fn capture_event_origin(&self, actor: ActorId, target: ActorId) -> EventOrigin {
        let reference = |observer, subject| {
            if observer == subject {
                Some(ActorReferenceKind::Creature)
            } else if self.actor_frozen(observer) {
                // Crediting a frozen causal owner cannot acquire new senses or
                // activate its floor. Its personal outcome still has a receipt.
                None
            } else {
                if self.actor_frozen(subject) {
                    let owner = self.actors.get(&observer)?;
                    let other = self.actors.get(&subject)?;
                    // An active recipient may see a frozen source across a
                    // physical link. Only an isolated observer region plus an
                    // absent subject body proves Hidden without a scene.
                    if self.world.linked_regions(owner.location.region).is_empty()
                        && self
                            .body_cells(other.location, other.orientation, &other.body)
                            .is_none_or(|body| {
                                body.iter()
                                    .all(|(at, _)| at.region != owner.location.region)
                            })
                    {
                        return None;
                    }
                }
                let snapshot = self.scene_snapshot_shared(observer).ok()?;
                let scene = snapshot.disclosed_cells();
                let classified = self
                    .actor_disclosure_in_scene(observer, subject, scene, snapshot.eye_cells())
                    .ok()?
                    .reference();
                self.event_reference_in_scene(observer, subject, classified, |at| {
                    scene.iter().any(|cell| cell.location == at)
                })
            }
        };
        let mut source_target = reference(actor, target);
        if self
            .preparation(actor)
            .and_then(|p| p.plan.as_ability())
            .is_some_and(|p| {
                p.actor == actor
                    && p.target == target
                    && matches!(
                        p.invocation.aim,
                        crate::abilities::AbilityAim::ContactTarget { .. }
                    )
            })
        {
            // A frozen anonymous invocation cannot become an identity license.
            source_target = source_target.map(|_| ActorReferenceKind::Contact);
        }
        EventOrigin {
            event: None,
            actor,
            target,
            source_target,
            target_source: reference(target, actor),
            ability_disclosure: SourceAbilityDisclosure::Public,
            witness: self.event_observation_witness(),
            frozen: [self.actor_frozen(actor), self.actor_frozen(target)],
            spatial: None,
        }
    }

    /// Reuse only an unpublished origin with identical sensory inputs. Health
    /// settlement alone does not invalidate these inputs, but a rider that
    /// changes placement, life, guise or senses must capture its own new origin.
    /// Appending a preceding event is allowed; every clone still binds to its
    /// exact event key independently when published.
    pub(crate) fn reuse_event_origin(
        &self,
        actor: ActorId,
        target: ActorId,
        previous: Option<&EventOrigin>,
    ) -> EventOrigin {
        previous
            .filter(|origin| {
                origin.event.is_none()
                    && origin.actor == actor
                    && origin.target == target
                    && origin.witness.generation == self.event_receipts.generation
                    && origin.witness.actors == self.actors.visibility_epoch()
                    && origin.witness.world == self.world.perception_snapshot()
                    && origin.frozen == [self.actor_frozen(actor), self.actor_frozen(target)]
            })
            .cloned()
            .unwrap_or_else(|| self.capture_event_origin(actor, target))
    }

    pub(crate) fn begin_event_batch(&mut self) -> Result<(), GameError> {
        let generation = self
            .event_receipts
            .generation
            .checked_add(1)
            .ok_or_else(invalid)?;
        self.event_log.clear();
        self.event_receipts = EventReceipts {
            generation,
            ..Default::default()
        };
        self.event_origins = EventOrigins {
            entries: Vec::new(),
            open: self.host_region_continuation,
            extension_start: 0,
        };
        Ok(())
    }

    fn can_publish_teleport_visual(&self) -> bool {
        self.event_receipts.teleport_events < crate::limits::TELEPORT_VISUAL_EVENTS
            && self.event_receipts.teleport_bindings < crate::limits::TELEPORT_VISUAL_RECEIPTS
    }

    pub(crate) fn push_event(
        &mut self,
        mut event: CombatEvent,
        mut origin: Option<EventOrigin>,
    ) -> Result<(), GameError> {
        let optional = teleport_visual(&event);
        if optional && !self.can_publish_teleport_visual() {
            return Ok(());
        }
        if !optional
            && self
                .event_log
                .len()
                .saturating_sub(self.event_receipts.teleport_events)
                >= crate::limits::EVENTS_PER_BATCH
        {
            return Err(invalid());
        }
        self.note_event_hooks(&event);
        if let CombatEvent::Resolved {
            outcome,
            source_disclosure,
            ..
        } = &mut event
        {
            if let Some(origin) = &origin {
                *source_disclosure = source_disclosure.restricted_by(origin.ability_disclosure);
            }
            // Suffix transfers may intentionally discard transient origins. Keep
            // the already frozen raw ceiling rather than upgrading it to Public.
            if outcome.ability.is_none() && *source_disclosure != SourceAbilityDisclosure::Public {
                return Err(invalid());
            }
        }
        let key = EventKey::capture(&event);
        if let Some(origin) = origin.as_mut() {
            if origin.event.is_some_and(|bound| bound != key) {
                return Err(invalid());
            }
            origin.event = Some(key);
        }
        if self.event_origins.entries.len() < self.event_log.len() {
            self.event_origins
                .entries
                .resize(self.event_log.len(), None);
        }
        if self.event_receipts.generation == 0 {
            self.event_receipts.generation = 1;
        }
        self.event_log.push(event);
        self.event_receipts.teleport_events += usize::from(optional);
        self.event_origins.entries.push(origin);
        Ok(())
    }

    pub(crate) fn take_event_suffix(
        &mut self,
        start: usize,
    ) -> Result<(Vec<CombatEvent>, Vec<Option<EventOrigin>>), GameError> {
        if start < self.event_receipts.sealed || start > self.event_log.len() {
            return Err(invalid());
        }
        let removed_visuals = self.event_log[start..]
            .iter()
            .filter(|event| teleport_visual(event))
            .count();
        self.event_receipts.teleport_events = self
            .event_receipts
            .teleport_events
            .checked_sub(removed_visuals)
            .ok_or_else(invalid)?;
        self.event_origins
            .entries
            .resize(self.event_log.len(), None);
        Ok((
            self.event_log.split_off(start),
            self.event_origins.entries.split_off(start),
        ))
    }

    pub(crate) fn append_event_suffix(
        &mut self,
        events: Vec<CombatEvent>,
        origins: Vec<Option<EventOrigin>>,
    ) -> Result<(), GameError> {
        if events.len() != origins.len() {
            return Err(invalid());
        }
        for (event, origin) in events.into_iter().zip(origins) {
            self.push_event(event, origin)?;
        }
        Ok(())
    }

    fn add_event_receipts(
        &mut self,
        observer: ActorId,
        mut entries: Vec<EventReceipt>,
        through: usize,
    ) -> Result<(), GameError> {
        if entries.is_empty() {
            return Ok(());
        }
        if through > self.event_log.len() {
            return Err(invalid());
        }
        let old = self.receipt_row(observer);
        if old.is_some_and(|row| row.generation != self.event_receipts.generation) {
            return Err(invalid());
        }
        let floor = if self.event_origins.open {
            self.event_origins.extension_start
        } else {
            old.map_or(0, |row| row.through)
        };
        if entries.iter().any(|entry| {
            entry.index < floor
                || old.is_some_and(|row| {
                    row.entries
                        .binary_search_by_key(&entry.index, |old| {
                            crate::diagnostics::event_receipt_binding_inspections(1);
                            old.index
                        })
                        .is_ok()
                })
        }) {
            return Err(invalid());
        }
        let mut required = 0;
        let mut optional = self.event_receipts.teleport_bindings;
        // Keep the proof order, and never spend the required budget on a cue.
        entries.retain(|entry| {
            if !entry.teleport_visual() {
                required += 1;
                return true;
            }
            if optional >= crate::limits::TELEPORT_VISUAL_RECEIPTS {
                return false;
            }
            optional += 1;
            true
        });
        if entries.is_empty() {
            return Ok(());
        }
        let total = self
            .event_receipts
            .bindings
            .checked_add(required)
            .filter(|total| *total <= crate::limits::EVENT_RECEIPTS)
            .ok_or_else(invalid)?;
        if self.event_receipts.observers.is_shared() {
            crate::diagnostics::event_receipt_cow_bindings(self.event_receipts.observers.len());
        }
        let generation = self.event_receipts.generation;
        let row = self
            .event_receipts
            .observers
            .entry(observer)
            .or_insert_with(|| {
                Shared::new(ObserverReceipts {
                    generation,
                    through: 0,
                    entries: Vec::new(),
                })
            });
        if row.is_shared() {
            crate::diagnostics::event_receipt_cow_bindings(row.entries.len());
        }
        if row
            .entries
            .last()
            .zip(entries.first())
            .is_none_or(|(old, new)| old.index < new.index)
        {
            row.entries.extend(entries);
        } else {
            // Only a host's once-only missing-observer extension can interleave
            // bindings with a participant prefix. Ordinary suffixes just append.
            crate::diagnostics::event_receipt_binding_inspections(
                row.entries.len() + entries.len(),
            );
            let old = std::mem::take(&mut row.entries);
            let mut merged = Vec::with_capacity(old.len() + entries.len());
            let mut old = old.into_iter().peekable();
            let mut new = entries.into_iter().peekable();
            while let (Some(a), Some(b)) = (old.peek(), new.peek()) {
                merged.push(if a.index < b.index {
                    old.next().unwrap()
                } else {
                    new.next().unwrap()
                });
            }
            merged.extend(old);
            merged.extend(new);
            row.entries = merged;
        }
        row.through = through;
        self.event_receipts.bindings = total;
        self.event_receipts.teleport_bindings = optional;
        Ok(())
    }

    pub(crate) fn bind_event_participation(&mut self, index: usize) -> Result<(), GameError> {
        if self.event_is_sealed(index) {
            return Err(invalid());
        }
        let key = self
            .event_log
            .get(index)
            .map(EventKey::capture)
            .ok_or_else(invalid)?;
        if let Some(origin) = self
            .event_origins
            .entries
            .get_mut(index)
            .and_then(Option::as_mut)
        {
            let previous = origin.event.ok_or_else(invalid)?;
            if previous.kind != key.kind
                || previous.actor != key.actor
                || previous.target != key.target
                || previous.source_disclosure != key.source_disclosure
            {
                return Err(invalid());
            }
            origin.event = Some(key);
        }
        Ok(())
    }

    pub(crate) fn event_observations_open(&self) -> bool {
        self.event_origins.open
    }

    pub(crate) fn event_is_sealed(&self, index: usize) -> bool {
        index < self.event_receipts.sealed
    }

    /// Complete owner/actual-participant feedback after all rider participation
    /// and event reordering are final. Public simulation transactions call this.
    pub(crate) fn seal_participant_events(&mut self) -> Result<(), GameError> {
        let start = self.event_receipts.sealed;
        if start > self.event_log.len() || self.event_log.len() > crate::limits::TOTAL_EVENT_BATCH {
            return Err(invalid());
        }
        let mut additions: BTreeMap<ActorId, Vec<EventReceipt>> = BTreeMap::new();
        for (index, event) in self.event_log.iter().enumerate().skip(start) {
            crate::diagnostics::event_receipt_binding_inspections(1);
            let key = EventKey::capture(event);
            let origin = self
                .event_origins
                .entries
                .get(index)
                .and_then(Option::as_ref)
                .filter(|o| o.binds(key));
            if key.kind == EventKind::Effect {
                // Only the causal source receives an immediate participant receipt.
                // Other witnesses acquire history through the normal commit proof.
                if let Some(receipt) = spatial_receipt(index, event, origin, key.actor) {
                    additions.entry(key.actor).or_default().push(receipt);
                }
                continue;
            }
            let mut owners = vec![key.actor];
            if key.kind == EventKind::Resolved && key.participated && key.target != key.actor {
                owners.push(key.target);
            }
            // A causal participant may retain its original anonymous death reference.
            if key.kind == EventKind::Died {
                if let Some(origin) = origin {
                    owners.extend([origin.actor, origin.target]);
                }
            }
            owners.sort();
            owners.dedup();
            for owner in owners {
                let source = if owner == key.actor {
                    Some(ActorReferenceKind::Creature)
                } else {
                    origin.and_then(|o| o.reference(owner, key.actor))
                };
                let target = if owner == key.target {
                    Some(ActorReferenceKind::Creature)
                } else {
                    origin.and_then(|o| o.reference(owner, key.target))
                };
                if key.kind == EventKind::Died && source.is_none() {
                    continue;
                }
                additions.entry(owner).or_default().push(EventReceipt {
                    index,
                    key,
                    source,
                    target,
                    participant: owner == key.actor || (owner == key.target && key.participated),
                    disclosed_ability: permitted_ability(event, owner, source).cloned(),
                    spatial: None,
                });
            }
        }
        for (owner, entries) in additions {
            self.add_event_receipts(owner, entries, self.event_log.len())?;
        }
        self.event_receipts.sealed = self.event_log.len();
        if !self.host_region_continuation && !self.event_origins.open {
            self.event_origins.entries.clear();
        }
        Ok(())
    }

    /// Compute the ordinary view once and bind its event-time proof internally.
    /// This is still a pure read; only record_event_observation persists anything.
    pub fn observe_event_scene(
        &self,
        observer: ActorId,
    ) -> Result<(Observation, Vec<tor_world::SightCell>, EventObservation), GameError> {
        let (observation, scene, proof) = self.observe_event_shared_scene(observer)?;
        crate::diagnostics::scene_cells_copied(scene.len());
        Ok((observation, (*scene).clone(), proof))
    }

    /// Fresh ordinary disclosure and event-time proof, sharing only immutable geometry.
    pub fn observe_event_shared_scene(
        &self,
        observer: ActorId,
    ) -> Result<
        (
            Observation,
            std::sync::Arc<Vec<tor_world::SightCell>>,
            EventObservation,
        ),
        GameError,
    > {
        let (observation, snapshot) = self.observe_cached_scene(observer)?;
        let proof = self.capture_event_proof_in_scene(observer, &snapshot, |subject| {
            observation
                .visible_actors
                .binary_search_by_key(&subject, |actor| actor.id)
                .ok()
                .and_then(|index| observation.visible_actors[index].disclosure.reference())
        })?;
        Ok((observation, snapshot.shared_cells(), proof))
    }

    /// Canonical event-time identity rule shared by full and reference-only reads.
    /// The classifier supplies ordinary projected authority, never caller fields.
    fn capture_event_proof_in_scene(
        &self,
        observer: ActorId,
        snapshot: &crate::observation::CachedScene,
        classified: impl Fn(ActorId) -> Reference,
    ) -> Result<EventObservation, GameError> {
        let mut proof = EventObservation::default();
        if self.event_origins.open {
            let witness = self.event_observation_witness();
            let locations = snapshot.projection_cells();
            let reference = |subject| {
                let classified = classified(subject);
                self.event_reference_in_scene(observer, subject, classified, |at| {
                    locations.contains(&at)
                })
            };
            for (index, event) in self
                .event_log
                .iter()
                .enumerate()
                .skip(self.event_origins.extension_start)
            {
                crate::diagnostics::event_receipt_binding_inspections(1);
                let key = EventKey::capture(event);
                if !matches!(
                    key.kind,
                    EventKind::Resolved | EventKind::Died | EventKind::Effect
                ) {
                    continue;
                }
                let Some(origin) = self
                    .event_origins
                    .entries
                    .get(index)
                    .and_then(Option::as_ref)
                    .filter(|origin| origin.binds(key))
                else {
                    continue;
                };
                if key.kind == EventKind::Effect {
                    // Eligibility is frozen before resolution; publication still
                    // requires this ordinary candidate's explicit proof commit.
                    if origin.witness.generation == witness.generation {
                        if let Some(receipt) = spatial_receipt(index, event, Some(origin), observer)
                        {
                            proof.entries.push(receipt);
                            if proof.entries.len() > crate::limits::EVENT_RECEIPTS {
                                return Err(invalid());
                            }
                        }
                    }
                    continue;
                }
                if origin.witness.actors != witness.actors
                    || origin.witness.world != witness.world
                    || origin.witness.generation != witness.generation
                {
                    continue;
                }
                let source = reference(key.actor);
                let target = reference(key.target);
                if key.kind == EventKind::Resolved
                    && (source != Some(ActorReferenceKind::Creature)
                        || target != Some(ActorReferenceKind::Creature))
                {
                    continue;
                }
                if key.kind == EventKind::Died && source.is_none() {
                    continue;
                }
                proof.entries.push(EventReceipt {
                    index,
                    key,
                    source,
                    target,
                    participant: observer == key.actor
                        || (observer == key.target && key.participated),
                    disclosed_ability: permitted_ability(event, observer, source).cloned(),
                    spatial: None,
                });
                if proof.entries.len() > crate::limits::EVENT_RECEIPTS {
                    return Err(invalid());
                }
            }
            proof.observer = Some(observer);
            proof.witness = Some(witness);
        }
        Ok(proof)
    }

    /// Map-only projection must preserve the full event projection's capacity
    /// failure without acquiring or retaining new historical authority. A suffix
    /// this small cannot overflow: canonical capture adds at most one receipt
    /// per event. Larger suffixes require exact disclosure qualification.
    pub(crate) fn validate_event_observation_capacity(
        &self,
        observer: ActorId,
    ) -> Result<(), GameError> {
        if !self.event_origins.open
            || self
                .event_log
                .len()
                .saturating_sub(self.event_origins.extension_start)
                <= crate::limits::EVENT_RECEIPTS
        {
            return Ok(());
        }
        self.capture_commit_event_facts(observer).map(|_| ())
    }

    /// Ordinary immutable scene from a sealed boundary. Unexpected open event
    /// extension retains canonical event-proof validation before returning geometry.
    pub fn capture_observation_scene_shared(
        &self,
        observer: ActorId,
    ) -> Result<std::sync::Arc<Vec<tor_world::SightCell>>, GameError> {
        if self.event_origins.open {
            return self
                .capture_commit_event_facts(observer)
                .map(|facts| facts.scene);
        }
        self.scene_snapshot_shared(observer)
            .map(|scene| scene.shared_cells())
    }

    /// Actors that receipts for the open event suffix can reference, and the
    /// owners of its spatial effect witnesses. `None` when the suffix is too
    /// long to localize: projection capacity validation then inspects every
    /// observer's facts.
    pub(crate) fn event_extension_subjects(
        &self,
    ) -> Option<(BTreeSet<ActorId>, BTreeSet<ActorId>)> {
        let mut subjects = BTreeSet::new();
        let mut owners = BTreeSet::new();
        if !self.event_origins.open {
            return Some((subjects, owners));
        }
        let start = self.event_origins.extension_start;
        if self.event_log.len().saturating_sub(start) > crate::limits::EVENT_RECEIPTS {
            return None;
        }
        for (index, event) in self.event_log.iter().enumerate().skip(start) {
            let key = EventKey::capture(event);
            subjects.extend([key.actor, key.target]);
            if let Some(origin) = self
                .event_origins
                .entries
                .get(index)
                .and_then(Option::as_ref)
            {
                subjects.extend([origin.actor, origin.target]);
                if let Some(spatial) = &origin.spatial {
                    owners.extend(spatial.keys().copied());
                }
            }
        }
        Some((subjects, owners))
    }

    /// Bind participant receipts for events appended after the action's seal.
    /// Recording any observer's commit facts does this first; a caller that
    /// records no observer calls it so binding never depends on which
    /// observers were recorded.
    pub fn seal_appended_participant_events(&mut self) -> Result<(), GameError> {
        if self.event_origins.open && self.event_receipts.sealed != self.event_log.len() {
            self.seal_participant_events()?;
        }
        Ok(())
    }

    /// Pure capture; only record_commit_event_facts can extend historical receipts.
    pub fn capture_commit_event_facts(
        &self,
        observer: ActorId,
    ) -> Result<CommitEventFacts, GameError> {
        let snapshot = self.scene_snapshot_shared(observer)?;
        let projection = snapshot.classified_actors(self, observer)?;
        let proof = self.capture_event_proof_in_scene(observer, &snapshot, |subject| {
            self.projected_actor_reference(
                observer,
                subject,
                snapshot.projection_cells(),
                &projection,
            )
        })?;
        Ok(CommitEventFacts {
            observer,
            tick: self.tick,
            scene: snapshot.shared_cells(),
            proof,
        })
    }

    /// Persist only internally captured authority at its original candidate boundary.
    pub fn record_commit_event_facts(
        &mut self,
        witness: &EventObservationWitness,
        facts: &CommitEventFacts,
    ) -> Result<(), GameError> {
        self.record_event_proof(witness, &facts.proof, facts.observer, facts.tick)
    }

    pub fn event_observation_pending(&self, proof: &EventObservation) -> bool {
        if !self.event_origins.open {
            return false;
        }
        let Some(observer) = proof.observer else {
            return false;
        };
        let row = self.receipt_row(observer);
        proof.entries.iter().any(|entry| {
            if entry.teleport_visual()
                && self.event_receipts.teleport_bindings >= crate::limits::TELEPORT_VISUAL_RECEIPTS
            {
                return false;
            }
            !row.is_some_and(|row| {
                row.entries
                    .binary_search_by_key(&entry.index, |old| {
                        crate::diagnostics::event_receipt_binding_inspections(1);
                        old.index
                    })
                    .is_ok()
            })
        })
    }

    /// Extend only an unpublished candidate with an internally bound ordinary
    /// projection. No caller-populated actor field licenses a reference.
    pub fn record_event_observation(
        &mut self,
        witness: &EventObservationWitness,
        proof: &EventObservation,
        observation: &mut Observation,
    ) -> Result<(), GameError> {
        if !self.event_origins.open {
            return Ok(());
        }
        let observer = observation.actor;
        self.record_event_proof(witness, proof, observer, observation.tick)?;
        if let Some(combat) = observation.combat.as_mut() {
            combat.events = self.disclosed_event_history(observer);
        }
        Ok(())
    }

    fn record_event_proof(
        &mut self,
        witness: &EventObservationWitness,
        proof: &EventObservation,
        observer: ActorId,
        tick: u64,
    ) -> Result<(), GameError> {
        if !self.event_origins.open {
            return Ok(());
        }
        if *witness != self.event_observation_witness()
            || proof.witness.as_ref() != Some(witness)
            || proof.observer != Some(observer)
            || tick != self.tick
            || !self.has_actor(observer)
        {
            return Err(invalid());
        }
        // A host continuation can append events after the action's participant
        // seal. Bind their causal receipts before filling gaps from this
        // observer's view, just as for an ordinary completed action.
        if self.event_receipts.sealed != self.event_log.len() {
            self.seal_participant_events()?;
        }
        let row = self.receipt_row(observer);
        let additions = proof
            .entries
            .iter()
            .filter(|entry| {
                !row.is_some_and(|row| {
                    row.entries
                        .binary_search_by_key(&entry.index, |old| {
                            crate::diagnostics::event_receipt_binding_inspections(1);
                            old.index
                        })
                        .is_ok()
                })
            })
            .cloned()
            .collect();
        self.add_event_receipts(observer, additions, self.event_log.len())?;
        Ok(())
    }

    /// End host-only extension before persistence/publication. Missing observers
    /// remain missing permanently; later reads cannot reconstruct an old event.
    pub fn seal_event_observations(&mut self) -> Result<(), GameError> {
        self.seal_participant_events()?;
        self.event_origins = EventOrigins::default();
        Ok(())
    }

    /// `observer`'s receipts, recorded as a read of them.
    fn receipt_row(&self, observer: ActorId) -> Option<&Shared<ObserverReceipts>> {
        crate::read_set::receipts(observer);
        self.event_receipts.observers.get(&observer)
    }

    /// The observers whose receipts differ between `base` and `self`: those
    /// a transition from `base` gave receipts or removed. A new generation
    /// changes every observer's.
    pub fn receipts_written_since(&self, base: &Game) -> BTreeSet<ActorId> {
        let (now, then) = (&self.event_receipts, &base.event_receipts);
        if now.observers.shares_storage(&then.observers) {
            return BTreeSet::new();
        }
        let changed = |row: Option<&Shared<ObserverReceipts>>,
                       other: Option<&Shared<ObserverReceipts>>| {
            now.generation != then.generation
                || match (row, other) {
                    (Some(row), Some(other)) => !row.shares_storage(other) && row != other,
                    (None, None) => false,
                    _ => true,
                }
        };
        (now.observers.keys())
            .chain(then.observers.keys())
            .filter(|observer| changed(now.observers.get(observer), then.observers.get(observer)))
            .copied()
            .collect()
    }

    pub(crate) fn owns_event_receipt(&self, observer: ActorId, index: usize) -> bool {
        let Some(row) = self
            .receipt_row(observer)
            .filter(|row| row.generation == self.event_receipts.generation && index < row.through)
        else {
            return false;
        };
        let Ok(position) = row.entries.binary_search_by_key(&index, |entry| {
            crate::diagnostics::event_receipt_binding_inspections(1);
            entry.index
        }) else {
            return false;
        };
        let receipt = &row.entries[position];
        receipt.participant
            && receipt.key.actor == observer
            && self.event_log.get(index).map(EventKey::capture) == Some(receipt.key)
    }

    /// Exact causal reference for the actual recipient of one sealed resolved
    /// event. A projected batch search cannot distinguish anonymous primaries
    /// or separate publications that legitimately reuse the same strike ordinal.
    pub(crate) fn event_target_source_reference(
        &self,
        observer: ActorId,
        index: usize,
    ) -> Reference {
        if index >= self.event_receipts.sealed {
            return None;
        }
        let row = self.receipt_row(observer).filter(|row| {
            row.generation == self.event_receipts.generation
                && index < row.through
                && row.through <= self.event_log.len()
        })?;
        let position = row
            .entries
            .binary_search_by_key(&index, |entry| {
                crate::diagnostics::event_receipt_binding_inspections(1);
                entry.index
            })
            .ok()?;
        let receipt = &row.entries[position];
        (receipt.participant
            && receipt.key.kind == EventKind::Resolved
            && receipt.key.target == observer
            && receipt.key.participated
            && self.event_log.get(index).map(EventKey::capture) == Some(receipt.key))
        .then_some(receipt.source)
        .flatten()
    }

    pub(crate) fn disclosed_event_history(&self, observer: ActorId) -> Vec<DisclosedCombatEvent> {
        let Some(row) = self.receipt_row(observer).filter(|row| {
            row.generation == self.event_receipts.generation && row.through <= self.event_log.len()
        }) else {
            return Vec::new();
        };
        let mut disclosed = Vec::new();
        for (event, receipt) in row.entries.iter().filter_map(|receipt| {
            crate::diagnostics::event_receipt_binding_inspections(1);
            if receipt.index >= row.through {
                return None;
            }
            let event = self.event_log.get(receipt.index)?;
            if receipt.key != EventKey::capture(event)
                || receipt.disclosed_ability.as_ref()
                    != permitted_ability(event, observer, receipt.source)
            {
                return None;
            }
            Some((event, receipt))
        }) {
            let primary = (|| match event {
                CombatEvent::Effect { effect } => {
                    let frozen = receipt.spatial.as_ref()?;
                    let (caster, visual, style, point) = match &effect.source {
                        SpatialEffectSource::Ability(id) => {
                            let definition = self.content.rules.ability(id)?;
                            // A default flash is not a perceptible effect of plain contact.
                            // Keep the frozen event and its receipt for deterministic replay.
                            if effect.delivery == EffectDelivery::Target
                                && effect.appearance == EffectAppearance::Flash
                                && effect.cue == EffectCue::Neutral
                                && effect.object_origin.is_none()
                                && definition.is_unstyled_hostile_natural_melee()
                            {
                                return None;
                            }
                            (
                                receipt.source,
                                definition.effect_visual,
                                definition.effect_style.clone(),
                                None,
                            )
                        }
                        SpatialEffectSource::Teleport(endpoint) => {
                            let [segment] = frozen.as_slice() else {
                                return None;
                            };
                            let [point] = segment.as_slice() else {
                                return None;
                            };
                            (
                                None,
                                crate::rules::EffectVisual::Radiance,
                                Some(endpoint.style().into()),
                                Some(*point),
                            )
                        }
                    };
                    let snapshot = self.scene_snapshot_shared(observer).ok()?;
                    if point.is_some_and(|point| !snapshot.has_illuminated_eye_sight(point)) {
                        return None;
                    }
                    let mut cells = BTreeMap::new();
                    for cell in snapshot.shared_cells().iter().filter(|cell| {
                        cell.physical && point.is_none_or(|point| cell.location == point)
                    }) {
                        cells
                            .entry(cell.location)
                            .or_insert((cell.offset, cell.rotation));
                    }
                    let segments = project_segments(frozen, &cells);
                    if segments.is_empty() {
                        return None;
                    }
                    let ability = receipt.disclosed_ability.as_ref().and_then(|id| {
                        self.content
                            .rules
                            .ability(id)
                            .map(|definition| (id.clone(), definition.name.clone()))
                    });
                    Some(DisclosedCombatEvent::Effect {
                        caster: caster.map(|_| effect.actor),
                        caster_reference: caster,
                        cue: if ability.is_some() {
                            effect.cue
                        } else {
                            crate::combat::EffectCue::Neutral
                        },
                        ability,
                        tick: effect.tick,
                        timing: effect.timing,
                        appearance: effect.appearance,
                        visual,
                        style,
                        object: effect
                            .object_origin
                            .as_ref()
                            .and_then(|object| self.effect_object_presentation(observer, object)),
                        delivery: effect.delivery,
                        segments,
                    })
                }
                CombatEvent::Resolved { outcome, .. }
                    if outcome.ability.is_none()
                        && outcome.actor == observer
                        && outcome.target == observer
                        && outcome.result == crate::abilities::OutcomeStatus::Applied =>
                {
                    let id =
                        standalone_condition_cue(&self.content.rules, outcome.effects.first()?)?;
                    let definition = self.content.rules.condition(id)?;
                    Some(DisclosedCombatEvent::Condition {
                        id: id.clone(),
                        name: definition.name.clone(),
                        bear_trap: self.held_by_bear_trap(observer, id),
                    })
                }
                CombatEvent::Resolved {
                    outcome,
                    strike,
                    source_disclosure,
                    contact_cue,
                    unavailable_reason,
                } => {
                    outcome.ability.as_ref()?;
                    let contact_prose = (*contact_cue == Some(crate::combat::ContactCue::Bite)
                        && outcome.target == observer)
                        .then_some(crate::combat::StrikeProse::DescribedContact);
                    if !receipt.participant
                        && (receipt.source != Some(ActorReferenceKind::Creature)
                            || receipt.target != Some(ActorReferenceKind::Creature))
                    {
                        return None;
                    }
                    // A private device's hidden/contact interception is not
                    // evidence that its initiator saw a target or an effect.
                    if *source_disclosure != SourceAbilityDisclosure::Public
                        && outcome.actor == observer
                        && receipt.target != Some(ActorReferenceKind::Creature)
                    {
                        return None;
                    }
                    if let (
                        Some(strike),
                        crate::abilities::PayloadParticipation::Unselected {
                            reason: crate::abilities::UnselectedReason::UnavailableTarget,
                        },
                    ) = (*strike, outcome.participation.payload)
                    {
                        // A failed follow-up is not evidence of an attempted
                        // attack, of a target's movement, or of a contact.
                        return (outcome.actor == observer
                            || (receipt.source == Some(ActorReferenceKind::Creature)
                                && receipt.target == Some(ActorReferenceKind::Creature)))
                        .then_some(DisclosedCombatEvent::StrikeUnavailable {
                            caster: outcome.actor,
                            strike,
                            reason: if outcome.actor == observer
                                && receipt.target == Some(ActorReferenceKind::Creature)
                            {
                                *unavailable_reason
                            } else {
                                None
                            },
                        });
                    }
                    if *source_disclosure != SourceAbilityDisclosure::Public
                        && receipt.disclosed_ability.is_none()
                    {
                        return Some(DisclosedCombatEvent::AnonymousAbility {
                            caster: receipt.source.map(|_| outcome.actor),
                            caster_reference: receipt.source,
                            target: receipt.target.map(|_| outcome.target),
                            target_reference: receipt.target,
                            outcome: outcome.result,
                            prose: contact_prose,
                        });
                    }
                    if outcome.actor != observer
                        && receipt.source != Some(ActorReferenceKind::Creature)
                    {
                        return (outcome.target == observer && outcome.target_participated())
                            .then_some(DisclosedCombatEvent::UnseenAbility {
                                caster: receipt.source.map(|_| outcome.actor),
                                target: observer,
                                outcome: outcome.result,
                                prose: contact_prose,
                            });
                    }
                    let Some(ability) = receipt.disclosed_ability.as_ref() else {
                        return Some(DisclosedCombatEvent::AnonymousAbility {
                            caster: receipt.source.map(|_| outcome.actor),
                            caster_reference: receipt.source,
                            target: receipt.target.map(|_| outcome.target),
                            target_reference: receipt.target,
                            outcome: outcome.result,
                            prose: contact_prose,
                        });
                    };
                    let definition = self.content.rules.ability(ability)?;
                    Some(DisclosedCombatEvent::Ability {
                        caster: receipt.source.map(|_| outcome.actor),
                        caster_reference: receipt.source,
                        target: receipt.target.map(|_| outcome.target),
                        target_reference: receipt.target,
                        id: ability.clone(),
                        name: definition.name.clone(),
                        outcome: outcome.result,
                        strike: *strike,
                        prose: contact_prose.or_else(|| {
                            use crate::combat::StrikeProse;
                            // The target can feel contact. A nonparticipant sees
                            // a public primary only with both event-time references.
                            let witnessed = outcome.target != observer
                                && outcome.actor != outcome.target
                                && receipt.source == Some(ActorReferenceKind::Creature)
                                && receipt.target == Some(ActorReferenceKind::Creature);
                            if (outcome.target != observer && !witnessed)
                                || outcome.actor == observer
                                || *source_disclosure != SourceAbilityDisclosure::Public
                            {
                                return None;
                            }
                            if outcome.result == crate::abilities::OutcomeStatus::Miss
                                && crate::abilities::is_natural_bite(definition)
                            {
                                Some(StrikeProse::BiteAttempt)
                            } else if witnessed
                                && *contact_cue == Some(crate::combat::ContactCue::Bite)
                                && outcome.result != crate::abilities::OutcomeStatus::Miss
                            {
                                Some(StrikeProse::ObservedBite)
                            } else if !definition.basic_attack
                                && definition.is_hostile_natural_melee()
                            {
                                // A visual treatment does not replace the primary wording.
                                // The primary does not tell us whether its rider
                                // changed anything (e.g. already-exhausted armor).
                                Some(StrikeProse::NaturalAttack)
                            } else {
                                None
                            }
                        }),
                    })
                }
                CombatEvent::EscapeResolved {
                    actor,
                    hold,
                    success,
                    ..
                } if *actor == observer => Some(DisclosedCombatEvent::EscapeResolved {
                    hold: *hold,
                    success: *success,
                }),
                CombatEvent::Interrupted { actor, .. } if *actor == observer => {
                    Some(DisclosedCombatEvent::Interrupted { actor: *actor })
                }
                CombatEvent::Died { actor, cause } => {
                    receipt.source.map(|reference| DisclosedCombatEvent::Died {
                        actor: *actor,
                        reference,
                        cause: *cause,
                    })
                }
                _ => None,
            })();
            disclosed.extend(primary);
            if receipt.participant {
                disclosed.extend(self.own_rattled_cue(event, observer));
            }
        }
        disclosed
    }

    /// Only the recipient can feel this condition. The resolved payload has
    /// already dropped unchanged applications (e.g. a longer existing timer).
    fn own_rattled_cue(
        &self,
        event: &CombatEvent,
        observer: ActorId,
    ) -> Option<DisclosedCombatEvent> {
        let CombatEvent::Resolved { outcome, .. } = event else {
            return None;
        };
        if outcome.target != observer
            || !outcome
                .ability
                .as_ref()
                .is_some_and(|id| id.as_str() == "rattling_blow")
        {
            return None;
        }
        let id = outcome.effects.iter().find_map(|effect| match effect {
            crate::abilities::ResolvedEffect::ApplyCondition { id, .. }
                if id.as_str() == "rattled" =>
            {
                Some(id)
            }
            _ => None,
        })?;
        Some(DisclosedCombatEvent::Condition {
            id: id.clone(),
            name: self.content.rules.condition(id)?.name.clone(),
            bear_trap: false,
        })
    }

    pub(crate) fn event_receipts_valid(&self) -> bool {
        let teleport_events = self
            .event_log
            .iter()
            .filter(|event| teleport_visual(event))
            .count();
        if (!self.event_log.is_empty() && self.event_receipts.generation == 0)
            || self.event_receipts.sealed != self.event_log.len()
            || self.event_log.len() - teleport_events > crate::limits::EVENTS_PER_BATCH
            || teleport_events > crate::limits::TELEPORT_VISUAL_EVENTS
            || teleport_events != self.event_receipts.teleport_events
        {
            return false;
        }
        if self.event_log.iter().any(|event| matches!(event,
            CombatEvent::Resolved { outcome, source_disclosure, .. }
            if outcome.ability.is_none() && *source_disclosure != SourceAbilityDisclosure::Public
        )) {
            return false;
        }
        if self.event_log.iter().any(|event| {
            matches!(event, CombatEvent::Effect { effect }
            if !self.actor_issued(effect.actor) || effect.tick > self.tick
            || effect.target.is_some_and(|target| !self.actor_issued(target))
            || (effect.delivery == crate::combat::EffectDelivery::Target && effect.target.is_none())
            || !self.effect_object_origin_valid(effect)
            || !self.effect_source_valid(effect) || !valid_segments(&effect.segments))
        }) {
            return false;
        }
        let provenance = self.event_log.iter().try_fold(0usize, |total, event| {
            let count = match event {
                CombatEvent::Effect { effect } => effect
                    .object_origin
                    .as_ref()
                    .map_or(0, |object| object.observers.len()),
                _ => 0,
            };
            total
                .checked_add(count)
                .filter(|count| *count <= crate::limits::EVENT_RECEIPTS)
        });
        if provenance.is_none() {
            return false;
        }
        let mut total = 0usize;
        let mut optional = 0usize;
        for (owner, row) in self.event_receipts.observers.iter() {
            if !self.actor_issued(*owner)
                || (!self.has_actor(*owner) && !self.detached_actor(*owner))
                || row.generation != self.event_receipts.generation
                || row.through > self.event_receipts.sealed
                || row.entries.is_empty()
            {
                return false;
            }
            total = match total.checked_add(row.entries.len()) {
                Some(n) if n <= crate::limits::TOTAL_EVENT_RECEIPTS => n,
                _ => return false,
            };
            let mut previous = None;
            for receipt in &row.entries {
                crate::diagnostics::event_receipt_binding_inspections(1);
                let key = receipt.key;
                if receipt.index >= row.through
                    || previous.is_some_and(|index| index >= receipt.index)
                    || self.event_log.get(receipt.index).map(EventKey::capture) != Some(key)
                    || !self.actor_issued(key.actor)
                    || !self.actor_issued(key.target)
                {
                    return false;
                }
                previous = Some(receipt.index);
                optional += usize::from(receipt.teleport_visual());
                let event = &self.event_log[receipt.index];
                if receipt.disclosed_ability.as_ref()
                    != permitted_ability(event, *owner, receipt.source)
                {
                    return false;
                }
                match (event, &receipt.spatial) {
                    (CombatEvent::Effect { effect }, Some(segments))
                        if (effect.target.is_none()
                            || receipt.target == Some(ActorReferenceKind::Creature))
                            && valid_segments(segments)
                            && segments_are_subpaths(segments, &effect.segments) => {}
                    (CombatEvent::Effect { .. }, _) => return false,
                    (_, None) => {}
                    (_, Some(_)) => return false,
                }
                if receipt.participant
                    != (*owner == key.actor || (*owner == key.target && key.participated))
                {
                    return false;
                }
                if (*owner == key.actor && receipt.source != Some(ActorReferenceKind::Creature))
                    || (*owner == key.target
                        && receipt.target != Some(ActorReferenceKind::Creature))
                {
                    return false;
                }
                if !receipt.participant
                    && match key.kind {
                        EventKind::Resolved => {
                            receipt.source != Some(ActorReferenceKind::Creature)
                                || receipt.target != Some(ActorReferenceKind::Creature)
                        }
                        EventKind::Effect => receipt.spatial.as_ref().is_none_or(Vec::is_empty),
                        EventKind::Died => receipt.source.is_none(),
                        _ => true,
                    }
                {
                    return false;
                }
                if key.actor == key.target && receipt.source != receipt.target {
                    return false;
                }
            }
        }
        let required = total - optional;
        required <= crate::limits::EVENT_RECEIPTS
            && optional <= crate::limits::TELEPORT_VISUAL_RECEIPTS
            && required == self.event_receipts.bindings
            && optional == self.event_receipts.teleport_bindings
    }
}

#[cfg(test)]
mod tests;
