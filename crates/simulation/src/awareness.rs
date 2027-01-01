//! Committed sensory events own awareness contests. Queries only read receipts.
//! Location alerts are snapshots, never actor references or identification.
use crate::affected_observers::Reach;
use crate::mutation::MutationStamp;
use crate::{ActorId, Game, GameError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use tor_world::Location;

const MAX_CONTACTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AwarenessSubject {
    subject: ActorId,
    disclosure: crate::perception::ActorDisclosure,
    previous: Option<Contact>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct Contact {
    subject: ActorId,
    observer_at: Location,
    source_at: Location,
    detected: bool,
    // A receipt describes reach when the contact was observed, not reach
    // to its old location through the bodies occupying the current frame.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    lair_adjacent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocationAlert {
    pub location: Location,
    pub expires: u64,
}

impl<'de> Deserialize<'de> for Contact {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            subject: ActorId,
            #[serde(deserialize_with = "crate::public_plan::read_location")]
            observer_at: Location,
            #[serde(deserialize_with = "crate::public_plan::read_location")]
            source_at: Location,
            detected: bool,
            #[serde(default)]
            lair_adjacent: bool,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        if f.subject.0 == 0 || f.subject.0 == u64::MAX {
            return Err(serde::de::Error::custom("invalid awareness subject"));
        }
        Ok(Self {
            subject: f.subject,
            observer_at: f.observer_at,
            source_at: f.source_at,
            detected: f.detected,
            lair_adjacent: f.lair_adjacent,
        })
    }
}
impl<'de> Deserialize<'de> for LocationAlert {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "crate::public_plan::read_location")]
            location: Location,
            expires: u64,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            location: f.location,
            expires: f.expires,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Awareness {
    contacts: Vec<Contact>,
    pub alert: Option<LocationAlert>,
    period: u64,
    elapsed: u64,
    pending: Option<u32>,
}
impl Default for Awareness {
    fn default() -> Self {
        Self {
            contacts: vec![],
            alert: None,
            period: 500,
            elapsed: 0,
            pending: None,
        }
    }
}
impl<'de> Deserialize<'de> for Awareness {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            contacts: crate::bounded::Bounded<Contact, MAX_CONTACTS>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            alert: Option<LocationAlert>,
            period: u64,
            elapsed: u64,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            pending: Option<u32>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        if !(1..=crate::limits::NUMERIC as u64).contains(&f.period)
            || f.elapsed >= f.period
            || f.pending
                .is_some_and(|n| n == 0 || u64::from(n) > crate::limits::NUMERIC as u64)
            || !f.contacts.0.windows(2).all(|w| w[0].subject < w[1].subject)
            || f.contacts
                .0
                .iter()
                .any(|c| c.subject.0 == 0 || c.subject.0 == u64::MAX)
        {
            return Err(serde::de::Error::custom("invalid awareness state"));
        }
        Ok(Self {
            contacts: f.contacts.0,
            alert: f.alert,
            period: f.period,
            elapsed: f.elapsed,
            pending: f.pending,
        })
    }
}
impl Awareness {
    pub(crate) fn reconcile_alert(
        &mut self,
        memory: Option<u64>,
        clock: u64,
        previous_location: Location,
        location: Location,
    ) -> Result<(), GameError> {
        let Some(alert) = &mut self.alert else {
            return Ok(());
        };
        let Some(memory) = memory.filter(|n| *n > 0) else {
            self.alert = None;
            return Ok(());
        };
        // A location-only investigation is complete once this committed
        // transition visits its point. Do not keep pulling an explorer back
        // after it leaves. Both endpoints matter for a newly received cue at
        // the actor's current point. Preparing a rejected outcome stays pure.
        if alert.expires <= clock
            || alert.location == previous_location
            || alert.location == location
        {
            self.alert = None;
            return Ok(());
        }
        let horizon = clock
            .checked_add(memory)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        alert.expires = alert.expires.min(horizon);
        Ok(())
    }

    pub(crate) fn detected(&self, subject: ActorId) -> bool {
        self.contacts
            .binary_search_by_key(&subject, |c| c.subject)
            .ok()
            .is_some_and(|i| self.contacts[i].detected)
    }
    pub(crate) fn alert_at(&self, clock: u64) -> Option<Location> {
        self.alert.filter(|a| clock < a.expires).map(|a| a.location)
    }
    pub(crate) fn take_pending(&mut self) -> Option<u32> {
        self.pending.take()
    }
    pub(crate) fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(crate) fn next_in(&self, actor: &crate::Actor) -> Option<u64> {
        (actor.alive() && actor.perception().aggravation.is_some())
            .then_some(self.period - self.elapsed)
    }
    pub(crate) fn rephase(&mut self, policy: Option<crate::perception::AggravationPolicy>) {
        if let Some(policy) = policy {
            self.elapsed = (u128::from(self.elapsed) * u128::from(policy.interval)
                / u128::from(self.period)) as u64;
            self.period = policy.interval;
        }
    }
    pub(crate) fn advance(&mut self, elapsed: u64, denominator: u32) -> Result<(), GameError> {
        if elapsed > self.period - self.elapsed || self.pending.is_some() {
            return Err(GameError::Schedule(crate::ScheduleError::TimeExhausted));
        }
        self.elapsed += elapsed;
        if self.elapsed == self.period {
            self.elapsed = 0;
            self.pending = Some(denominator);
        }
        Ok(())
    }
    pub(crate) fn shift(&mut self, delta: u64) -> Result<(), GameError> {
        if let Some(alert) = &mut self.alert {
            alert.expires = alert
                .expires
                .checked_add(delta)
                .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        }
        Ok(())
    }
    pub(crate) fn valid_for(&self, actor: &crate::Actor) -> bool {
        !self.pending()
            && actor
                .perception()
                .aggravation
                .is_none_or(|p| p.interval == self.period)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct PersonalContactWitness {
    observer: ActorId,
    contact: Option<(ActorId, crate::perception::ActorReferenceKind)>,
}
#[derive(Clone, Debug)]
struct AwarenessWitness {
    tick: u64,
    world: tor_world::PerceptionSnapshot,
    hostility: crate::combat::Hostility,
    /// Eligible observers, ascending, each with its personal engagement and
    /// the record stamp its footprint was noted at, if it has one.
    eligible: Vec<(PersonalContactWitness, Option<MutationStamp>)>,
    /// AI actors passed over as frozen, ascending: thawing publishes nothing.
    frozen: Vec<ActorId>,
    /// The AI directory then, so a later pass finds the actors whose AI
    /// changed without a publication of their record.
    ai: crate::chunked_map::ChunkedMap<ActorId, crate::ai::Ai>,
    /// The publication these contacts were reconciled in, so the next
    /// reconciliation can skip observers nothing has reached since.
    base: crate::affected_observers::ChangeBase,
}

impl AwarenessWitness {
    fn entry(&self, observer: ActorId) -> Option<&(PersonalContactWitness, Option<MutationStamp>)> {
        self.eligible
            .binary_search_by_key(&observer, |(personal, _)| personal.observer)
            .ok()
            .map(|index| &self.eligible[index])
    }
}
/// Which awareness pass chooses candidates: they read different senses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    /// Contact reconciliation, which reads only the eye scene.
    Reconciliation,
    /// A sound's listeners, who may hear it or, for an attack, see the
    /// attacker's body.
    Listeners,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AwarenessContexts(tor_world::Shared<Option<AwarenessWitness>>);

// A move-only, pre-mutation witness. It is never serialized or reconstructed
// from current positions; the validated primary publication consumes it once.
#[derive(Debug)]
pub(crate) struct AttackAwarenessWitness {
    source: ActorId,
    target: ActorId,
    /// Where the attack is heard from: the attacker's cell and, when the
    /// strike reaches, the target's.
    source_at: Location,
    impact_at: Option<Location>,
    reached_target: bool,
    cues: Vec<AttackAwarenessCue>,
}
#[cfg(test)]
impl AttackAwarenessWitness {
    /// Each cued listener and the location it heard, in listener order.
    pub(crate) fn alerts(&self) -> Vec<(ActorId, Option<Location>)> {
        self.cues
            .iter()
            .map(|cue| (cue.listener, cue.alert))
            .collect()
    }
}
#[derive(Debug)]
struct AttackAwarenessCue {
    listener: ActorId,
    alert: Option<Location>,
    reference: Option<crate::perception::ActorReferenceKind>,
    others: Vec<BattleContact>,
}
#[derive(Debug)]
struct BattleContact {
    subject: ActorId,
    observer_at: Location,
    source_at: Location,
    reference: crate::perception::ActorReferenceKind,
}

impl Game {
    /// Called only after the caller has disclosed a matching live body. Ordinary
    /// bodies need no stealth receipt, including personal engagements established
    /// without a faction encounter. A continual-stealth source does require one.
    pub(crate) fn awareness_allows_target(&self, observer: ActorId, subject: ActorId) -> bool {
        self.actors.get(&subject).is_some_and(|source| {
            source.perception().continual_stealth.is_none()
                || self
                    .actors
                    .get(&observer)
                    .is_some_and(|actor| actor.awareness.detected(subject))
        })
    }

    pub(crate) fn awareness_eligible(&self, id: ActorId) -> bool {
        // One actor lookup serves the voluntary input check as well.
        self.actors.get(&id).is_some_and(|a| {
            a.alive()
                && a.combat.is_some()
                && !(a.perception().readied_touch_ambush && a.guise.appearance().is_some())
                && !self.actor_frozen(id)
                && !self.actor_condition_restricts(
                    id,
                    a,
                    crate::rules::ConditionRestriction::VoluntaryActions,
                )
        })
    }
    pub(crate) fn awareness_valid(&self, id: ActorId, actor: &crate::Actor) -> bool {
        actor.awareness.valid_for(actor)
            && actor.awareness.contacts.iter().all(|c| {
                c.subject != id
                    && (self.actors.contains_key(&c.subject) || self.detached_actor(c.subject))
                    && self.world.knows(c.source_at)
                    && self.world.knows(c.observer_at)
            })
            && actor.awareness.alert.is_none_or(|a| {
                self.world.knows(a.location)
                    && actor.behavior_policy().is_some_and(|p| {
                        p.memory_ticks > 0
                            && self
                                .actor_clock(id)
                                .checked_add(p.memory_ticks)
                                .is_some_and(|latest| a.expires <= latest)
                    })
            })
    }
    /// Freeze only ordinary row membership and the old receipt snapshot. Live
    /// hostility, source state, capacity checks and contests retain their order.
    /// This compact vector owns one entry per subject, never one per body cell.
    fn awareness_subjects(
        &self,
        observer: ActorId,
    ) -> Result<(Location, Vec<AwarenessSubject>), GameError> {
        let owner = self.actors.get(&observer).ok_or(GameError::UnknownActor)?;
        let previous = |subject| {
            owner
                .awareness
                .contacts
                .binary_search_by_key(&subject, |c| c.subject)
                .ok()
                .map(|index| owner.awareness.contacts[index])
        };
        let snapshot = self.scene_snapshot_shared(observer)?;
        let projection = snapshot.classified_actors(self, observer)?;
        let subjects = projection
            .iter()
            .filter_map(|(&subject, perceived)| {
                if subject == observer
                    || self
                        .projected_actor_reference(
                            observer,
                            subject,
                            snapshot.projection_cells(),
                            &projection,
                        )
                        .is_none()
                {
                    return None;
                }
                Some(AwarenessSubject {
                    subject,
                    disclosure: perceived.disclosure,
                    previous: previous(subject),
                })
            })
            .collect::<Vec<_>>();
        let mut subjects = subjects;
        if self.planes.is_some() {
            // Actors perceived across the planes, as a cross-plane striker or
            // through a glimpse, are subjects like any seen creature.
            for subject in self.cross_plane_perceived_actors(observer) {
                if !subjects.iter().any(|known| known.subject == subject) {
                    subjects.push(AwarenessSubject {
                        subject,
                        disclosure: crate::perception::ActorDisclosure::Creature,
                        previous: previous(subject),
                    });
                }
            }
            subjects.sort_by_key(|known| known.subject);
        }
        crate::diagnostics::awareness_subject_candidates(subjects.len());
        Ok((owner.location, subjects))
    }

    /// Initial encounter, movement and renewed contact are causal events. A
    /// detected body's later movement does not make it disappear behind a ring.
    pub(crate) fn reconcile_awareness(&mut self) -> Result<(), GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("awareness");
        if self.lifecycle.initial_awareness_deferred {
            return Ok(());
        }
        let world = self.world.perception_snapshot();
        let previous = self.lifecycle.awareness_contexts.0.clone();
        let scope = self.awareness_record(&previous).and_then(|old| {
            let changes = self.changes_since_base(&old.base, [])?;
            Some((old, changes, self.combat.ai.changed_keys(&old.ai)))
        });
        if let Some((old, changes, ai_changed)) = &scope {
            if changes.observers.is_empty()
                && changes.regions.is_empty()
                && ai_changed.is_empty()
                && old.frozen.iter().all(|id| self.actor_frozen(*id))
            {
                // Nothing changed since every observer was reconciled, and
                // none thawed.
                return Ok(());
            }
        }
        // Every eligible observer, and the footprint stamp that proves it
        // unaffected, if one does.
        let candidates: Vec<(ActorId, Option<Option<MutationStamp>>)> = match &scope {
            Some((old, changes, ai_changed)) => self.awareness_candidates(
                old,
                changes,
                ai_changed,
                (&changes.regions).into(),
                Pass::Reconciliation,
            ),
            None => self.combat.ai.keys().map(|id| (*id, None)).collect(),
        };
        let mut eligible = Vec::with_capacity(candidates.len());
        let mut frozen = Vec::new();
        let mut reviewed = Vec::with_capacity(candidates.len());
        for &(observer, unaffected) in &candidates {
            if self.actor_frozen(observer) {
                frozen.push(observer);
                continue;
            }
            if let Some(stamp) = unaffected {
                #[cfg(debug_assertions)]
                crate::read_set::unrecorded(|| self.assert_awareness_unaffected(observer));
                crate::diagnostics::awareness_observers_unaffected();
                let (old, _, _) = scope.as_ref().expect("a proof has a record");
                eligible.push((old_entry(old, observer).0.clone(), stamp));
                continue;
            }
            if !self.awareness_eligible(observer) {
                continue;
            }
            let personal = self.personal_contact(observer);
            let (contacts, projected) = self.reconciled_contacts(observer)?;
            // Reclassification is causal even when its result is unchanged.
            // Avoid publishing a no-op actor write: it would detach snapshots
            // and falsely invalidate independent observer dependencies.
            if contacts != self.actors[&observer].awareness.contacts {
                self.actors
                    .awareness_mut(&observer)
                    .expect("observer")
                    .contacts = contacts;
            }
            if projected {
                reviewed.push(observer);
            }
            eligible.push((personal, None));
        }
        // Only projected observers have a scene to take a footprint from.
        self.note_observer_footprints(reviewed.iter().copied())?;
        for (personal, stamp) in &mut eligible {
            if stamp.is_none() && reviewed.binary_search(&personal.observer).is_ok() {
                *stamp = self.actors.mutation_stamp(&personal.observer);
            }
        }
        let witness = AwarenessWitness {
            tick: self.tick,
            world,
            hostility: self.combat.hostility.clone(),
            eligible,
            frozen,
            ai: self.combat.ai.clone(),
            base: self.change_base(),
        };
        self.lifecycle.awareness_contexts.0 = tor_world::Shared::new(Some(witness));
        Ok(())
    }

    /// The record a reconciliation or attack at this instant measures from:
    /// one taken at this tick, World perception and hostility. Using it reads
    /// whether it was left settled.
    fn awareness_record<'a>(
        &self,
        previous: &'a tor_world::Shared<Option<AwarenessWitness>>,
    ) -> Option<&'a AwarenessWitness> {
        let old = Option::as_ref(&**previous).filter(|old| {
            old.tick == self.tick
                && old.world == self.world.perception_snapshot()
                && old.hostility == self.combat.hostility
        })?;
        crate::read_set::world(crate::WorldState::AwarenessSettlement);
        Some(old)
    }

    /// Whether the latest reconciliation is the record a later one at this
    /// instant measures from, and if so whether nothing changed since. A
    /// transition that leaves an unsettled record, or changes its
    /// settlement, writes [`crate::WorldState::AwarenessSettlement`].
    pub(crate) fn awareness_settled(&self) -> Option<bool> {
        let old = Option::as_ref(&*self.lifecycle.awareness_contexts.0).filter(|old| {
            old.tick == self.tick
                && old.world == self.world.perception_snapshot()
                && old.hostility == self.combat.hostility
        })?;
        Some(crate::read_set::unrecorded(|| {
            self.combat.ai.changed_keys(&old.ai).is_empty()
                && self
                    .changes_since_base(&old.base, [])
                    .is_some_and(|changes| {
                        changes.observers.is_empty() && changes.regions.is_empty()
                    })
        }))
    }

    /// Each AI actor a sound may reach, ascending, and whether its footprint
    /// proves that it is unreached: it sees no body in `regions` and its own
    /// cell is in none of them. `regions` are the regions of a sound's field
    /// and, for an attack, the attacker's body.
    pub(crate) fn sound_listeners(&self, reach: Reach<'_>) -> Vec<(ActorId, bool)> {
        let previous = self.lifecycle.awareness_contexts.0.clone();
        if let Some(old) = self.awareness_record(&previous) {
            if let Some(changes) = self.changes_since_base(&old.base, []) {
                let ai_changed = self.combat.ai.changed_keys(&old.ai);
                return self
                    .awareness_candidates(old, &changes, &ai_changed, reach, Pass::Listeners)
                    .into_iter()
                    .map(|(id, proof)| (id, proof.is_some()))
                    .collect();
            }
        }
        // Without a record, the batched region exclusion.
        let unreached = self
            .footprint_view()
            .excluded(self.combat.ai.keys().copied(), reach);
        self.combat
            .ai
            .keys()
            .map(|id| (*id, unreached.contains(*id)))
            .collect()
    }

    fn personal_contact(&self, observer: ActorId) -> PersonalContactWitness {
        PersonalContactWitness {
            observer,
            contact: self.actors[&observer]
                .engagement_at(self.actor_clock(observer))
                .map(|contact| (contact.target, contact.reference)),
        }
    }

    /// The AI actors a pass at the record's tick considers, ascending, each
    /// with the footprint stamp that proves it unaffected, if one does: it was
    /// eligible then, with a current footprint that `reach` misses.
    /// Eligibility and personal engagement follow the record and the clock,
    /// and the frozen bit is checked live, so an unchanged observer stays
    /// eligible as it was; every other AI actor was ineligible then and still
    /// is. An actor `changes` names is read, as is one whose AI entry is in
    /// `ai_changed` (the directory's changes since the record), was frozen
    /// then, or had no footprint: it must still be eligible, and for a
    /// reconciliation keep its engagement. No other actor is read.
    ///
    /// A reconciliation reads each observer's contacts from its eye scene, so
    /// it is reached by what it sees; a sound's listener is reached by
    /// standing where the sound is heard or seeing the bodies that made it.
    fn awareness_candidates(
        &self,
        old: &AwarenessWitness,
        changes: &crate::affected_observers::ChangeScope,
        ai_changed: &[ActorId],
        reach: Reach<'_>,
        pass: Pass,
    ) -> Vec<(ActorId, Option<Option<MutationStamp>>)> {
        let view = self.footprint_view();
        let mut footprints = view.ascending();
        let mut unaffected = |observer, stamp| footprints.unreached(observer, stamp, reach);
        let personal = pass == Pass::Reconciliation;
        let mut read: Vec<ActorId> = changes
            .observers
            .iter()
            .chain(ai_changed)
            .chain(&old.frozen)
            // Without a recorded footprint, the proof reads the observer, as
            // its visit would.
            .chain(
                old.eligible
                    .iter()
                    .filter(|(_, stamp)| stamp.is_none())
                    .map(|(then, _)| &then.observer),
            )
            .copied()
            .collect();
        read.sort_unstable();
        read.dedup();
        read.retain(|id| self.combat.ai.contains_key(id));

        // Both lists ascend, so one merge visits each observer once, in
        // order, as the footprint probe requires.
        let mut candidates = Vec::with_capacity(read.len() + old.eligible.len());
        let mut read = read.into_iter().peekable();
        let mut eligible = old.eligible.iter().peekable();
        loop {
            let observer = match (read.peek(), eligible.peek()) {
                (None, None) => break,
                (Some(&id), None) => id,
                (None, Some((then, _))) => then.observer,
                (Some(&id), Some((then, _))) => id.min(then.observer),
            };
            let then = eligible.next_if(|(then, _)| then.observer == observer);
            let proof = if read.next_if_eq(&observer).is_some() {
                // A reconciliation also needs the engagement it settled then.
                let then = then.map(|(then, _)| then);
                if personal && then.is_none() {
                    None
                } else {
                    let stamp = self.actors.mutation_stamp(&observer);
                    let proven = stamp.is_some_and(|stamp| unaffected(observer, stamp))
                        && self.awareness_eligible(observer)
                        && then.is_none_or(|then| {
                            !personal || self.personal_contact(observer) == *then
                        });
                    proven.then_some(stamp)
                }
            } else {
                if !self.combat.ai.contains_key(&observer) {
                    continue;
                }
                let (_, stamp) = then.expect("an observer comes from one of the lists");
                stamp
                    .is_some_and(|stamp| unaffected(observer, stamp))
                    .then_some(*stamp)
            };
            candidates.push((observer, proof));
        }
        #[cfg(debug_assertions)]
        crate::read_set::unrecorded(|| {
            crate::diagnostics::uncounted(|| {
                assert_eq!(
                    candidates,
                    self.awareness_candidates_canonical(
                        &view, old, changes, ai_changed, reach, pass
                    ),
                    "merged awareness candidates are canonical"
                );
            });
        });
        candidates
    }

    /// [`Game::awareness_candidates`] as separate lookups per observer: the
    /// definition the merge must match.
    #[cfg(debug_assertions)]
    fn awareness_candidates_canonical(
        &self,
        view: &crate::affected_observers::FootprintView<'_>,
        old: &AwarenessWitness,
        changes: &crate::affected_observers::ChangeScope,
        ai_changed: &[ActorId],
        reach: Reach<'_>,
        pass: Pass,
    ) -> Vec<(ActorId, Option<Option<MutationStamp>>)> {
        let personal = pass == Pass::Reconciliation;
        let unaffected = |observer, stamp| view.unreached(observer, stamp, reach);
        let mut candidates: std::collections::BTreeMap<_, _> = changes
            .observers
            .iter()
            .chain(ai_changed)
            .chain(&old.frozen)
            .chain(
                old.eligible
                    .iter()
                    .filter(|(_, stamp)| stamp.is_none())
                    .map(|(then, _)| &then.observer),
            )
            .copied()
            .filter(|id| self.combat.ai.contains_key(id))
            .map(|id| (id, None))
            .collect();
        for (observer, proof) in &mut candidates {
            let then = old.entry(*observer).map(|(then, _)| then);
            if personal && then.is_none() {
                continue;
            }
            let stamp = self.actors.mutation_stamp(observer);
            if stamp.is_some_and(|stamp| unaffected(*observer, stamp))
                && self.awareness_eligible(*observer)
                && then.is_none_or(|then| !personal || self.personal_contact(*observer) == *then)
            {
                *proof = Some(stamp);
            }
        }
        for (then, stamp) in &old.eligible {
            let observer = then.observer;
            if candidates.contains_key(&observer) || !self.combat.ai.contains_key(&observer) {
                continue;
            }
            let proven = stamp.is_some_and(|stamp| unaffected(observer, stamp));
            candidates.insert(observer, proven.then_some(*stamp));
        }
        candidates.into_iter().collect()
    }

    #[cfg(debug_assertions)]
    fn assert_awareness_unaffected(&self, observer: ActorId) {
        let mut shadow = self.clone();
        let (contacts, _) = crate::diagnostics::uncounted(|| shadow.reconciled_contacts(observer))
            .expect("shadow awareness reconciliation");
        assert_eq!(
            contacts, self.actors[&observer].awareness.contacts,
            "an observer skipped by awareness reconciliation would change its contacts"
        );
        assert_eq!(
            shadow.draws, self.draws,
            "an observer skipped by awareness reconciliation would roll a contest"
        );
        assert_eq!(
            shadow.actors[&observer], self.actors[&observer],
            "an observer skipped by awareness reconciliation would change its actor state"
        );
    }

    /// One eligible observer's contacts as reconciliation would set them,
    /// and whether its view was projected to find them.
    fn reconciled_contacts(
        &mut self,
        observer: ActorId,
    ) -> Result<(Vec<Contact>, bool), GameError> {
        // Contacts hold only perceived-hostile subjects. An observer with
        // no engagement and no faction enemy present can perceive none,
        // whatever it sees, so its view need not be projected at all.
        if !self.may_perceive_hostility(observer) {
            crate::diagnostics::awareness_observers_without_hostility();
            return Ok((Vec::new(), false));
        }
        let (observer_at, subjects) = self.awareness_subjects(observer)?;
        let mut contacts = Vec::new();
        for candidate in subjects {
            let subject = candidate.subject;
            if !self.perceived_hostile(observer, subject, candidate.disclosure) {
                continue;
            }
            if contacts.len() == MAX_CONTACTS {
                return Err(GameError::InvalidLocation);
            }
            // Public projection rows are occupied body cells, not distinct
            // actors. A visible head still identifies one canonical anchor.
            let source_at = self.actors[&subject].location;
            let previous = candidate.previous;
            let unchanged =
                previous.is_some_and(|c| c.observer_at == observer_at && c.source_at == source_at);
            let unhidden = self.actors[&subject]
                .perception()
                .continual_stealth
                .is_none();
            let lair_adjacent = self.observed_lair_adjacency(observer, observer_at, source_at);
            let detected = if self.naturally_asleep(observer) {
                let entered_adjacent = lair_adjacent
                    && previous.is_some_and(|old| source_at != old.source_at && !old.lair_adjacent);
                if (previous.is_none() || entered_adjacent)
                    && self.resolve_awareness_contest_with_edge(
                        observer,
                        subject,
                        i64::from(lair_adjacent),
                    )?
                {
                    self.wake_from_natural_rest(observer)?;
                    true
                } else {
                    false
                }
            } else if unhidden || previous.is_some_and(|c| c.detected) {
                true
            } else if unchanged {
                previous.expect("receipt").detected
            } else {
                self.resolve_awareness_contest(observer, subject)?
            };
            contacts.push(Contact {
                subject,
                observer_at,
                source_at,
                detected,
                lair_adjacent,
            });
        }
        // Candidates are distinct and in canonical ActorId order; filtering
        // preserves the strictly ordered persisted contact invariant.
        Ok((contacts, true))
    }
    /// Whether `perceived_hostile` could hold for this observer and any
    /// subject: it needs an engagement, or a faction with enemies. Whether
    /// an enemy is there to perceive is the projection's question, asked of
    /// the observer's own scene rather than of every actor.
    fn may_perceive_hostility(&self, observer: ActorId) -> bool {
        let Some(actor) = self.actors.get(&observer) else {
            return true;
        };
        if actor.engagement_at(self.actor_clock(observer)).is_some() {
            return true;
        }
        actor
            .combat
            .as_ref()
            .and_then(|combat| self.combat.hostility.get(&combat.identity.faction))
            .is_some_and(|enemies| !enemies.is_empty())
    }
    fn observed_lair_adjacency(
        &self,
        observer: ActorId,
        observer_at: Location,
        subject_at: Location,
    ) -> bool {
        self.actors[&observer].natural_rest.is_some()
            && self.natural_wake_adjacent(observer_at, subject_at)
    }

    fn natural_wake_adjacent(&self, observer: Location, subject: Location) -> bool {
        // Original Rogue's neighboring floor squares, followed through the
        // world's ordinary planar reach rather than raw region coordinates.
        tor_world::Direction::HORIZONTAL.into_iter().any(|dir| {
            self.reach(observer, dir)
                .is_some_and(|(at, _)| at == subject)
        })
    }

    fn resolve_awareness_contest(
        &mut self,
        observer: ActorId,
        subject: ActorId,
    ) -> Result<bool, GameError> {
        self.resolve_awareness_contest_with_edge(observer, subject, 0)
    }

    fn resolve_awareness_contest_with_edge(
        &mut self,
        observer: ActorId,
        subject: ActorId,
        perception_edge: i64,
    ) -> Result<bool, GameError> {
        use crate::attributes::{Skill, SkillCheck};
        use crate::rules::{CheckActor, OutgoingEdgePolicy};
        let source = self.creature(subject).ok_or(GameError::UnknownActor)?;
        let recipient = self.creature(observer).ok_or(GameError::UnknownActor)?;
        let rules = self.content.rules();
        let mut operands = Vec::with_capacity(2);
        for (roller, opponent, actor, other, role, skill) in [
            (
                subject,
                observer,
                &source,
                &recipient,
                CheckActor::User,
                Skill::Stealth,
            ),
            (
                observer,
                subject,
                &recipient,
                &source,
                CheckActor::Target,
                Skill::Perception,
            ),
        ] {
            let edge = actor
                .derived()
                .check_edge_with_selection(
                    other.derived(),
                    rules,
                    crate::creatures::CheckContext {
                        ability: None,
                        roller_role: role,
                        roller,
                        opponent,
                        defense: None,
                    },
                    true,
                    OutgoingEdgePolicy::Ordinary,
                    &[],
                )
                .map_err(|_| GameError::Rule(crate::abilities::RuleError::InvalidDefinition))?
                + actor.derived().perception.skill_edge(skill)
                + if role == CheckActor::Target {
                    perception_edge
                } else {
                    0
                };
            let bonus = SkillCheck {
                skill,
                binding: actor.derived().binding(),
                modifier: 0,
                threshold: 0,
            }
            .bonus(actor.derived().attributes, actor.derived().skills);
            operands.push((bonus, edge));
        }
        let owner = crate::DrawOwner::Actor(observer);
        let mut rng = self.draws.stream(owner);
        let totals: Vec<_> = operands
            .into_iter()
            .map(|(bonus, edge)| {
                let balance = edge.clamp(-3, 3);
                let edge = crate::dice::Edge::from_counts(
                    balance.max(0) as u32,
                    balance.saturating_neg().max(0) as u32,
                );
                bonus + i64::from(crate::dice::roll_check(&mut rng, edge).kept)
            })
            .collect();
        self.draws.store(owner, rng);
        // Automatic awareness is not a paid check. It neither borrows nor
        // consumes next-check tokens, matching passive discovery ownership.
        Ok(totals[1] >= totals[0])
    }
    /// A floor-wide supernatural cue conveys this point only. It cannot license
    /// an attack or pierce a guise, and never cancels magical sleep.
    pub(crate) fn alert_location_pulse(&mut self, source: ActorId) -> Result<bool, GameError> {
        let location = self
            .actors
            .get(&source)
            .ok_or(GameError::UnknownActor)?
            .location;
        let listeners: Vec<_> = self
            .combat
            .ai
            .keys()
            .copied()
            .filter(|id| {
                *id != source
                    && self.awareness_eligible(*id)
                    && self.same_population_scope(self.actors[id].location, location)
            })
            .collect();
        let mut changed = false;
        for id in listeners {
            changed |= self.install_location_alert(id, location)?;
        }
        Ok(changed)
    }
    pub(crate) fn install_location_alert(
        &mut self,
        listener: ActorId,
        location: Location,
    ) -> Result<bool, GameError> {
        let actor = &self.actors[&listener];
        let Some(policy) = actor.behavior_policy() else {
            return Ok(false);
        };
        if !(policy.disposition == crate::behavior::Disposition::Mean || policy.investigate)
            || policy.memory_ticks == 0
        {
            return Ok(false);
        }
        let expires = self
            .actor_clock(listener)
            .checked_add(policy.memory_ticks)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        let alert = Some(LocationAlert { location, expires });
        if actor.awareness.alert == alert {
            return Ok(false);
        }
        let fresh = actor
            .awareness
            .alert_at(self.actor_clock(listener))
            .is_none_or(|current| current != location);
        self.set_location_alert(listener, alert, fresh);
        Ok(true)
    }

    /// Install an alert, noting `alerted` when it sends the creature
    /// somewhere new rather than renewing one it already had.
    pub(crate) fn set_location_alert(
        &mut self,
        listener: ActorId,
        alert: Option<LocationAlert>,
        fresh: bool,
    ) {
        self.actors
            .awareness_mut(&listener)
            .expect("listener")
            .alert = alert;
        if let Some(LocationAlert { location, .. }) = alert.filter(|_| fresh) {
            self.note_ai_hook(
                crate::scripting::HookKind::Alerted,
                listener,
                crate::scripting::FactSubject::Alerted { at: location },
            );
        }
    }
    pub(crate) fn settle_aggravation_for(&mut self, id: ActorId) -> Result<(), GameError> {
        let pending = self
            .actors
            .awareness_mut(&id)
            .and_then(|mut awareness| awareness.pending.take());
        if let Some(denominator) = pending {
            self.run_aggravation_trial(id, denominator)?;
        }
        Ok(())
    }
    pub(crate) fn run_aggravation_trial(
        &mut self,
        id: ActorId,
        denominator: u32,
    ) -> Result<(), GameError> {
        let word = self
            .draws
            .with(crate::DrawOwner::Actor(id), crate::dice::random_word);
        if word.is_multiple_of(u64::from(denominator)) {
            self.alert_location_pulse(id)?;
        }
        Ok(())
    }
    pub(crate) fn settle_aggravation(&mut self) -> Result<(), GameError> {
        let pending: Vec<_> = self.actors.pending_aggravation().collect();
        for id in pending {
            self.settle_aggravation_for(id)?;
        }
        Ok(())
    }
    pub(crate) fn can_investigate_projectile(&self, observer: ActorId) -> bool {
        // General awareness deliberately admits natural sleepers for wake
        // contests. An optical flyby is not one of those wake triggers.
        self.combat.ai.contains_key(&observer)
            && self.awareness_eligible(observer)
            && !self.naturally_asleep(observer)
            && self.actors[&observer]
                .behavior_policy()
                .is_some_and(|policy| {
                    policy.disposition == crate::behavior::Disposition::Mean
                        && policy.memory_ticks > 0
                })
    }

    pub(crate) fn investigate_projectile(
        &mut self,
        observer: ActorId,
        location: Location,
    ) -> Result<(), GameError> {
        if self.can_investigate_projectile(observer)
            && self.actors[&observer].location != location
            && self.actors[&observer]
                .awareness
                .alert_at(self.actor_clock(observer))
                .is_none()
        {
            self.install_location_alert(observer, location)?;
        }
        Ok(())
    }

    pub(crate) fn capture_attack_awareness(
        &self,
        source: ActorId,
        target: ActorId,
    ) -> Result<AttackAwarenessWitness, GameError> {
        self.capture_attack_awareness_with_impact(source, target, true)
    }
    pub(crate) fn capture_unavailable_attack_awareness(
        &self,
        source: ActorId,
        target: ActorId,
    ) -> Result<AttackAwarenessWitness, GameError> {
        self.capture_attack_awareness_with_impact(source, target, false)
    }
    fn capture_attack_awareness_with_impact(
        &self,
        source: ActorId,
        target: ActorId,
        impact: bool,
    ) -> Result<AttackAwarenessWitness, GameError> {
        let source_at = self
            .actors
            .get(&source)
            .ok_or(GameError::UnknownActor)?
            .location;
        let impact_at = impact
            .then(|| self.actors.get(&target).map(|actor| actor.location))
            .flatten();
        // A listener hears a sound only at its own cell and references only
        // actors whose bodies it sees, both inside its footprint.
        let sound = self.attack_sound(source_at, impact_at);
        let mut bodies = BTreeSet::new();
        self.extend_body_regions(source, &mut bodies);
        let heard = sound.regions();
        let mut cues = Vec::new();
        for (listener, unreached) in self.sound_listeners(Reach::sound(&heard, &bodies)) {
            if listener == source || self.actor_frozen(listener) {
                continue;
            }
            // An unreached listener was eligible and is unchanged, so it
            // still is; only a reached one is read.
            if !unreached && !self.awareness_eligible(listener) {
                continue;
            }
            if unreached {
                #[cfg(debug_assertions)]
                crate::read_set::unrecorded(|| {
                    crate::diagnostics::uncounted(|| {
                        let alert = sound.alert(&self.actors[&listener]);
                        let view = self.observe_actor_references(listener);
                        assert!(
                            alert.is_none()
                                && view.is_ok_and(|view| {
                                    view.visible_actors.iter().all(|actor| actor.id != source)
                                }),
                            "an attack listener outside the footprint would hear or see the attack"
                        );
                    })
                });
                crate::diagnostics::attack_listeners_unaffected();
                continue;
            }
            // Prefer the heard source point; an impact-only witness learns just
            // that point, never the remote attacker's current position.
            let alert = sound.alert(&self.actors[&listener]);
            // A listener that hears nothing and whose footprint misses the
            // attacker's body has no cue; it needs no scene work.
            if alert.is_none()
                && self
                    .actors
                    .mutation_stamp(&listener)
                    .is_some_and(|stamp| self.footprint_view().unreached(listener, stamp, &bodies))
            {
                #[cfg(debug_assertions)]
                crate::read_set::unrecorded(|| {
                    crate::diagnostics::uncounted(|| {
                        let view = self.observe_actor_references(listener);
                        assert!(
                            view.is_ok_and(|view| {
                                view.visible_actors.iter().all(|actor| actor.id != source)
                            }),
                            "an unheard listener outside the body footprint would see the attacker"
                        );
                    })
                });
                crate::diagnostics::attack_listener_unheard();
                continue;
            }
            let snapshot = self.scene_snapshot_shared(listener)?;
            // The source's own reference decides whether this listener has a
            // cue; only a cued listener needs its whole reference view.
            let projection = snapshot.classified_actors(self, listener)?;
            let reference = self.projected_actor_reference(
                listener,
                source,
                snapshot.projection_cells(),
                &projection,
            );
            if alert.is_none() && reference.is_none() {
                continue;
            }
            let view = self.observe_actor_references_in_snapshot(listener, &snapshot)?;
            if cues.len() >= MAX_CONTACTS {
                return Err(GameError::InvalidLocation);
            }
            let others: std::collections::BTreeMap<_, _> = view
                .visible_actors
                .iter()
                .filter(|other| {
                    other.id != source
                        && other.id != listener
                        && self.actors[&other.id]
                            .perception()
                            .continual_stealth
                            .is_some()
                        && !self.actors[&listener].awareness.detected(other.id)
                        && self.perceived_hostile(listener, other.id, other.disclosure)
                })
                .filter_map(|other| {
                    other.disclosure.reference().map(|reference| {
                        (
                            other.id,
                            BattleContact {
                                subject: other.id,
                                observer_at: view.location,
                                source_at: self.actors[&other.id].location,
                                reference,
                            },
                        )
                    })
                })
                .collect();
            // Match the existing per-observer contact bound; do not impose a
            // new global crowd limit on unrelated ordinary visible creatures.
            if others.len() > MAX_CONTACTS {
                return Err(GameError::InvalidLocation);
            }
            cues.push(AttackAwarenessCue {
                listener,
                alert,
                reference,
                others: others.into_values().collect(),
            });
        }
        Ok(AttackAwarenessWitness {
            source_at,
            impact_at,
            source,
            target,
            reached_target: impact_at.is_some(),
            cues,
        })
    }

    pub(crate) fn awareness_on_attack(
        &mut self,
        outcome: &crate::abilities::Outcome,
        witness: AttackAwarenessWitness,
    ) -> Result<(), GameError> {
        if witness.source != outcome.actor || witness.target != outcome.target {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        if outcome.actor == outcome.target
            || !outcome
                .ability
                .as_ref()
                .and_then(|id| self.content.rules().ability(id))
                .is_some_and(|a| a.interaction == crate::rules::Interaction::HostileToTarget)
        {
            return Ok(());
        }
        // Only an actual recipient wakes unconditionally. A missed roll still
        // reached that recipient; an unavailable aim supplied source noise only.
        if witness.reached_target {
            self.wake_from_natural_rest(witness.target)?;
        }
        let origins: &[Location] = match witness.impact_at {
            Some(impact) if impact != witness.source_at => &[witness.source_at, impact],
            _ => &[witness.source_at],
        };
        self.note_heard(
            Some(witness.source),
            origins,
            crate::scripting::HeardSound::Attack,
            crate::sound::ATTACK_LOUDNESS,
        );
        let parties = [witness.source, witness.target];
        let fresh = self.fight_is_fresh(&parties);
        self.tell_of_sound(
            &parties,
            origins,
            crate::sound::ATTACK_LOUDNESS,
            crate::hearing::Noise::Fighting { fresh },
        )?;
        self.apply_attack_awareness(witness)
    }

    fn awareness_contest_battle_contact(
        &mut self,
        observer: ActorId,
        contact: BattleContact,
    ) -> Result<(), GameError> {
        if !self.awareness_eligible(observer)
            || self.actors[&observer].location != contact.observer_at
            || self
                .actors
                .get(&contact.subject)
                .is_none_or(|subject| subject.location != contact.source_at)
            || self.actors[&observer].awareness.detected(contact.subject)
        {
            return Ok(());
        }
        let view = self.observe_actor_references(observer)?;
        if !view.visible_actors.iter().any(|other| {
            other.id == contact.subject
                && other.disclosure.reference() == Some(contact.reference)
                && self.perceived_hostile(observer, other.id, other.disclosure)
        }) {
            return Ok(());
        }
        let detected = if self.actors[&contact.subject]
            .perception()
            .continual_stealth
            .is_none()
        {
            true
        } else {
            self.resolve_awareness_contest(observer, contact.subject)?
        };
        let lair_adjacent =
            self.observed_lair_adjacency(observer, contact.observer_at, contact.source_at);
        let mut awareness = self
            .actors
            .awareness_mut(&observer)
            .expect("eligible observer");
        let contacts = &mut awareness.contacts;
        let receipt = Contact {
            subject: contact.subject,
            observer_at: contact.observer_at,
            source_at: contact.source_at,
            detected,
            lair_adjacent,
        };
        match contacts.binary_search_by_key(&contact.subject, |entry| entry.subject) {
            Ok(index) => contacts[index] = receipt,
            Err(index) => {
                if contacts.len() >= MAX_CONTACTS {
                    return Err(GameError::InvalidLocation);
                }
                contacts.insert(index, receipt);
            }
        }
        Ok(())
    }

    fn apply_attack_awareness(&mut self, witness: AttackAwarenessWitness) -> Result<(), GameError> {
        for cue in witness.cues {
            if !self.awareness_eligible(cue.listener) {
                continue;
            }
            if self.naturally_asleep(cue.listener) {
                // One independent hearing trial per committed attack, even a
                // miss. A visible body alone is not an audible attack.
                if let Some(location) = cue.alert {
                    if self.hearing_wake_check(cue.listener)? {
                        self.install_location_alert(cue.listener, location)?;
                    }
                }
                // A heard point is not proof of an attacker's identity.
                // Normal perception can classify combatants after waking.
                continue;
            }
            if let Some(location) = cue.alert {
                self.install_location_alert(cue.listener, location)?;
            }
            for other in cue.others {
                self.awareness_contest_battle_contact(cue.listener, other)?;
            }
            let Some(reference) = cue.reference else {
                continue;
            };
            let view = self.observe_actor_references(cue.listener)?;
            if !view.visible_actors.iter().any(|actor| {
                actor.id == witness.source && actor.disclosure.reference() == Some(reference)
            }) {
                continue;
            }
            let source_at = self.actors[&witness.source].location;
            let lair_adjacent =
                self.observed_lair_adjacency(cue.listener, view.location, source_at);
            let mut awareness = self
                .actors
                .awareness_mut(&cue.listener)
                .expect("eligible listener");
            let contacts = &mut awareness.contacts;
            match contacts.binary_search_by_key(&witness.source, |contact| contact.subject) {
                Ok(index) => contacts[index].detected = true,
                Err(index) => {
                    if contacts.len() >= MAX_CONTACTS {
                        return Err(GameError::InvalidLocation);
                    }
                    contacts.insert(
                        index,
                        Contact {
                            subject: witness.source,
                            observer_at: view.location,
                            source_at,
                            detected: true,
                            lair_adjacent,
                        },
                    );
                }
            }
        }
        // Listener writes publish their actors, so the base still localizes
        // them.
        Ok(())
    }
}

#[cfg(test)]
#[path = "awareness_tests.rs"]
mod tests;

#[cfg(test)]
mod event_tests {
    use super::*;
    use crate::perception::contract_fixtures::{at, fixture_with, OWNER, SUBJECT};
    use crate::perception::PerceptionValue;

    fn pair() -> Game {
        pair_with_disposition(crate::behavior::Disposition::Mean)
    }

    fn pair_with_disposition(disposition: crate::behavior::Disposition) -> Game {
        let mut game = fixture_with(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            |_, owner, _| {
                owner.behavior.disposition = disposition;
            },
        );
        game.actors
            .get_mut(&OWNER)
            .unwrap()
            .combat
            .as_mut()
            .unwrap()
            .identity
            .faction = "observer".into();
        game.combat
            .hostility
            .insert("observer".into(), ["private affiliation".into()].into());
        game.configure_ai(OWNER, crate::ai::AiProfile::default())
            .unwrap();
        game
    }

    #[test]
    fn opposed_roll_has_success_and_failure_and_unchanged_events_do_not_retry() {
        let base = pair();
        let mut outcomes = std::collections::BTreeSet::new();
        for seed in 0..64 {
            let mut game = base.clone();
            game.draws = crate::draws::Draws::new(seed);
            game.actors
                .get_mut(&OWNER)
                .unwrap()
                .awareness
                .contacts
                .clear();
            game.lifecycle.awareness_contexts = Default::default();
            game.reconcile_awareness().unwrap();
            outcomes.insert(game.actors[&OWNER].awareness.detected(SUBJECT));
            let rng = game.draws.clone();
            game.lifecycle.awareness_contexts = Default::default();
            game.reconcile_awareness().unwrap();
            assert_eq!(
                game.draws.clone(),
                rng,
                "cache eviction must not reroll persisted event"
            );
        }
        assert_eq!(outcomes, [false, true].into());
    }

    #[test]
    fn natural_rest_first_contact_and_adjacent_entry_are_distinct_trials() {
        let mut game = pair_with_disposition(crate::behavior::Disposition::Passive);
        game.teleport(SUBJECT, at(2, 4, 2)).unwrap();
        let anchor = game.actors[&OWNER].location;
        let rest = crate::natural_rest::LairRest::new(anchor, 1, 42);
        game.actors.get_mut(&OWNER).unwrap().natural_rest = Some(rest);
        let (seed, after_first, after_adjacent) = (0..256)
            .find_map(|seed| {
                let mut expected = game.clone();
                expected.draws = crate::draws::Draws::new(seed);
                if expected.resolve_awareness_contest(OWNER, SUBJECT).unwrap() {
                    return None;
                }
                let after_first = expected.draws.clone();
                let mut without_advantage = expected.clone();
                if without_advantage
                    .resolve_awareness_contest(OWNER, SUBJECT)
                    .unwrap()
                {
                    return None;
                }
                expected
                    .resolve_awareness_contest_with_edge(OWNER, SUBJECT, 1)
                    .unwrap()
                    .then_some((seed, after_first, expected.draws.clone()))
            })
            .expect("one seed fails the first contest and succeeds at adjacency");
        game.draws = crate::draws::Draws::new(seed);
        game.teleport(SUBJECT, at(1, 4, 2)).unwrap();
        assert!(game.naturally_asleep(OWNER));
        assert!(!game.actors[&OWNER].awareness.detected(SUBJECT));
        assert_eq!(game.draws.clone(), after_first);
        game.lifecycle.awareness_contexts = Default::default();
        game.reconcile_awareness().unwrap();
        assert_eq!(
            game.draws.clone(),
            after_first,
            "no duplicate first-contact trial"
        );
        game.teleport(SUBJECT, at(1, 5, 2)).unwrap();
        assert_eq!(
            game.draws.clone(),
            after_first,
            "more movement at range is not entry"
        );
        game.teleport(SUBJECT, at(1, 3, 2)).unwrap();
        assert!(!game.naturally_asleep(OWNER));
        assert!(game.actors[&OWNER].awareness.detected(SUBJECT));
        assert_eq!(game.draws.clone(), after_adjacent);
        let mut undetected = game.clone();
        undetected
            .actors
            .get_mut(&OWNER)
            .unwrap()
            .awareness
            .contacts
            .clear();
        assert!(undetected
            .choose_ai(OWNER)
            .unwrap()
            .behavior
            .engagement
            .is_none());

        let decision = game.choose_ai(OWNER).unwrap();
        assert_eq!(decision.behavior.engagement.unwrap().target, SUBJECT);
        assert!(game.actors[&OWNER].behavior.engagement.is_none());
        assert_eq!(game.draws, after_adjacent);
    }

    #[test]
    fn natural_rest_adjacent_hostile_does_not_reroll_when_its_body_blocks_old_diagonal() {
        let mut game = pair();
        let anchor = at(1, 2, 2);
        let diagonal = at(1, 3, 3);
        let cardinal = at(1, 3, 2);
        game.teleport(SUBJECT, at(2, 4, 2)).unwrap();
        game.set_wall(at(1, 2, 3), true).unwrap();
        game.actors.get_mut(&OWNER).unwrap().natural_rest =
            Some(crate::natural_rest::LairRest::new(anchor, 1, 42));
        assert!(game.actors[&OWNER].awareness.contacts.is_empty());
        assert!(game.natural_wake_adjacent(anchor, diagonal));
        let (seed, rolled_rng) = (0..256)
            .find_map(|seed| {
                let mut expected = game.clone();
                expected.draws = crate::draws::Draws::new(seed);
                (!expected
                    .resolve_awareness_contest_with_edge(OWNER, SUBJECT, 1)
                    .unwrap())
                .then_some((seed, expected.draws.clone()))
            })
            .expect("one seed fails the first advantaged contest");
        game.draws = crate::draws::Draws::new(seed);
        game.teleport(SUBJECT, diagonal).unwrap();
        assert_eq!(game.draws.clone(), rolled_rng);
        assert!(game.naturally_asleep(OWNER));
        assert_eq!(
            game.actors[&OWNER].awareness.contacts[0].source_at,
            diagonal
        );

        let bytes = serde_json::to_vec(&game.actors[&OWNER].awareness).unwrap();
        let restored: Awareness = serde_json::from_slice(&bytes).unwrap();
        assert!(restored.contacts[0].lair_adjacent);
        let mut restored_game = game.clone();
        restored_game.actors.get_mut(&OWNER).unwrap().awareness = restored;
        restored_game.lifecycle.awareness_contexts = Default::default();
        for (mode, mut game) in [("live", game), ("restored contact", restored_game)] {
            game.teleport(SUBJECT, cardinal).unwrap();
            assert!(game.natural_wake_adjacent(anchor, cardinal));
            assert!(
                !game.natural_wake_adjacent(anchor, diagonal),
                "the subject now blocks the only route to its former square"
            );
            assert_eq!(game.actors[&OWNER].awareness.contacts[0].subject, SUBJECT);
            assert_eq!(
                game.actors[&OWNER].awareness.contacts[0].source_at,
                cardinal
            );
            assert_eq!(
                game.draws.clone(),
                rolled_rng,
                "continuous adjacency must not get an extra trial"
            );
            assert!(game.naturally_asleep(OWNER), "{mode}");
        }
    }

    #[test]
    fn direct_detection_persists_until_contact_break_then_can_be_contested_again() {
        let mut game = pair();
        // A directly detected body remains detected on later movement.
        game.actors.get_mut(&OWNER).unwrap().awareness.contacts[0].detected = true;
        game.teleport(SUBJECT, at(1, 4, 2)).unwrap();
        assert!(game.actors[&OWNER].awareness.detected(SUBJECT));
        game.teleport(SUBJECT, at(2, 4, 2)).unwrap();
        assert!(!game.actors[&OWNER].awareness.detected(SUBJECT));
    }
}

#[cfg(test)]
mod cadence_tests {
    use super::*;
    use crate::perception::{
        contract_fixtures::{fixture_with, OWNER, SUBJECT},
        PerceptionValue,
    };

    #[test]
    fn analytic_advance_stops_at_single_nonstacking_pulse_without_nutrition_trigger() {
        let pulse = PerceptionValue::Aggravation {
            interval: 500,
            chance_denominator: 1,
            stealth_disadvantage: 1,
        };
        let mut game = fixture_with(&[pulse.clone(), pulse], &[], |document, _, listener| {
            assert!(!document.nutrition_condition_trigger.enabled());
            listener.behavior.disposition = crate::behavior::Disposition::Mean;
        });
        game.configure_ai(SUBJECT, crate::ai::AiProfile::default())
            .unwrap();
        let before = game.draw_stream(OWNER);
        let mut expected_rng = before;
        crate::dice::random_word(&mut expected_rng);
        assert_eq!(game.advance_physics(2000).unwrap(), 500);
        assert_eq!(
            game.draw_stream(OWNER),
            expected_rng,
            "one wearer stream, not one trial per source"
        );
        let source_at = game.actors[&OWNER].location;
        assert_eq!(
            game.actors[&SUBJECT].awareness.alert_at(500),
            Some(source_at)
        );
        let after = game.clone();
        for _ in 0..5 {
            game.observe(SUBJECT).unwrap();
            game.next_creature_event_tick();
        }
        assert_eq!(game, after);
        assert_eq!(game.next_creature_event_tick(), Some(1000));
    }

    #[test]
    fn malformed_location_records_and_unbounded_alerts_are_rejected() {
        let location = crate::perception::contract_fixtures::at(1, 2, 2);
        assert!(
            serde_json::from_value::<LocationAlert>(serde_json::json!([location, 1000])).is_err()
        );
        assert!(serde_json::from_value::<Contact>(serde_json::json!([
            2, location, location, true
        ]))
        .is_err());
        let mut game = fixture_with(&[], &[], |_, owner, _| owner.behavior.memory_ticks = 1000);
        game.actors.get_mut(&OWNER).unwrap().awareness.alert = Some(LocationAlert {
            location,
            expires: u64::MAX,
        });
        assert!(!game.awareness_valid(OWNER, &game.actors[&OWNER]));
    }
}

#[cfg(test)]
mod operand_tests {
    use crate::content_ids::ConditionId;
    use crate::perception::{
        contract_fixtures::{fixture_with, OWNER, SUBJECT},
        PerceptionValue,
    };

    #[test]
    fn opposed_awareness_uses_actual_opponent_for_source_scoped_edges() {
        let base = fixture_with(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            |document, _, _| {
                let mut condition = document
                    .conditions
                    .iter()
                    .find(|c| c.id.as_str() == "readied")
                    .unwrap()
                    .clone();
                condition.id = ConditionId::new("awareness_scoped").unwrap();
                condition.family =
                    crate::content_ids::ConditionFamilyId::new("awareness_scoped").unwrap();
                condition.lifecycle = crate::rules::ConditionLifecycle::Timed;
                condition.source_scoped = true;
                condition.modifiers = vec![crate::rules::Modifier {
                    cancellable: false,
                    scope: crate::rules::Scope::VersusSource,
                    op: crate::rules::ModifierOp::Add {
                        stat: crate::rules::Stat::CheckEdge,
                        value: -3,
                    },
                }];
                document.conditions.push(condition);
            },
        );
        let id = ConditionId::new("awareness_scoped").unwrap();
        let mut scoped = base.clone();
        scoped.apply_condition(SUBJECT, &id, OWNER, 1000).unwrap();
        let mut unrelated = base.clone();
        unrelated
            .apply_condition(SUBJECT, &id, SUBJECT, 1000)
            .unwrap();
        let mut changed = false;
        for seed in 0..64 {
            let mut plain = base.clone();
            let mut exact = scoped.clone();
            let mut other = unrelated.clone();
            plain.draws = crate::draws::Draws::new(seed);
            exact.draws = crate::draws::Draws::new(seed);
            other.draws = crate::draws::Draws::new(seed);
            let baseline = plain.resolve_awareness_contest(OWNER, SUBJECT).unwrap();
            assert_eq!(
                other.resolve_awareness_contest(OWNER, SUBJECT).unwrap(),
                baseline
            );
            changed |= exact.resolve_awareness_contest(OWNER, SUBJECT).unwrap() != baseline;
        }
        assert!(
            changed,
            "source-scoped penalty must affect the actual opposing observer"
        );
    }

    #[test]
    fn automatic_awareness_neither_borrows_nor_consumes_next_check_tokens() {
        let mut game = fixture_with(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            |_, _, _| {},
        );
        let distracted = ConditionId::new("distracted").unwrap();
        for actor in [OWNER, SUBJECT] {
            game.apply_condition(actor, &distracted, actor, 1000)
                .unwrap();
            assert!(game
                .creature(actor)
                .unwrap()
                .conditions()
                .has_active(&distracted));
        }
        let plain = fixture_with(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            |_, _, _| {},
        );
        for seed in 0..32 {
            let mut baseline = plain.clone();
            let mut prepared = game.clone();
            baseline.draws = crate::draws::Draws::new(seed);
            prepared.draws = crate::draws::Draws::new(seed);
            assert_eq!(
                prepared.resolve_awareness_contest(OWNER, SUBJECT).unwrap(),
                baseline.resolve_awareness_contest(OWNER, SUBJECT).unwrap()
            );
            assert_eq!(prepared.draws.clone(), baseline.draws.clone());
        }
        game.resolve_awareness_contest(OWNER, SUBJECT).unwrap();
        for actor in [OWNER, SUBJECT] {
            assert!(game
                .creature(actor)
                .unwrap()
                .conditions()
                .has_active(&distracted));
        }
    }
}

#[cfg(test)]
mod attack_witness_tests {
    use super::*;
    use crate::perception::{
        contract_fixtures::{at, spawn, OWNER, SUBJECT},
        PerceptionValue,
    };

    fn encounter() -> Game {
        encounter_with_height(1)
    }

    fn encounter_with_height(height: i32) -> Game {
        let mut game = crate::perception::contract_fixtures::fixture_with_height(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            height,
            |_, owner, _| {
                owner.behavior.disposition = crate::behavior::Disposition::Mean;
            },
        );
        game.configure_ai(OWNER, crate::ai::AiProfile::default())
            .unwrap();
        game
    }

    #[test]
    fn sleeper_checks_two_separate_audible_attacks_and_keeps_only_the_heard_point() {
        let mut game = encounter();
        let target = spawn(&mut game, "fixture_perception_subject", at(2, 2, 2));
        let anchor = game.actors[&OWNER].location;
        game.actors.get_mut(&OWNER).unwrap().natural_rest =
            Some(crate::natural_rest::LairRest::new(anchor, 1, 42));
        let creature = game.creature(OWNER).unwrap();
        let check = crate::discovery::FrozenDiscoveryCheck::capture_for(&creature, OWNER).unwrap();
        let seed = (0..512)
            .find(|&seed| {
                let mut rng = seed;
                check.roll(&mut rng, false) < 10 && check.roll(&mut rng, false) >= 10
            })
            .expect("fixture needs one failure then one success");
        game.pin_draws(OWNER, seed);
        let mut oracle_rng = seed;
        for expect_awake in [false, true] {
            let witness = game.capture_attack_awareness(SUBJECT, target).unwrap();
            let point = game.actors[&SUBJECT].location;
            assert!(
                witness
                    .cues
                    .iter()
                    .any(|cue| cue.listener == OWNER && cue.alert == Some(point)),
                "the committed source sound must genuinely reach the listener"
            );
            assert_eq!(check.roll(&mut oracle_rng, false) >= 10, expect_awake);
            game.apply_attack_awareness(witness).unwrap();
            assert_eq!(
                game.draw_stream(OWNER),
                oracle_rng,
                "one fresh hearing roll per attack"
            );
            assert_eq!(
                game.actors[&OWNER].natural_rest.unwrap().phase.sleeping(),
                !expect_awake
            );
            assert_eq!(
                game.actors[&OWNER].awareness.alert_at(game.tick),
                expect_awake.then_some(point)
            );
            assert!(!game.actors[&OWNER].awareness.detected(SUBJECT));
        }
    }

    #[test]
    fn a_visible_but_inaudible_attack_does_not_roll_a_natural_wake_check() {
        let mut game = encounter();
        game.teleport(OWNER, at(1, 0, 2)).unwrap();
        game.teleport(SUBJECT, at(1, 8, 2)).unwrap();
        let target = spawn(&mut game, "fixture_perception_subject", at(2, 2, 2));
        let anchor = game.actors[&OWNER].location;
        game.actors.get_mut(&OWNER).unwrap().natural_rest =
            Some(crate::natural_rest::LairRest::new(anchor, 1, 42));
        let witness = game.capture_attack_awareness(SUBJECT, target).unwrap();
        assert!(
            witness
                .cues
                .iter()
                .any(|cue| cue.listener == OWNER && cue.alert.is_none() && cue.reference.is_some()),
            "must be observable but inaudible"
        );
        let before = game.draws.clone();
        game.apply_attack_awareness(witness).unwrap();
        assert_eq!(game.draws.clone(), before);
        assert!(game.actors[&OWNER].natural_rest.unwrap().phase.sleeping());
        assert!(game.actors[&OWNER].awareness.alert.is_none());
    }

    #[test]
    fn impact_only_listener_gets_impact_snapshot_not_remote_source_identity() {
        let mut game = encounter();
        game.teleport(SUBJECT, at(2, 3, 2)).unwrap();
        let witness = game.capture_attack_awareness(SUBJECT, OWNER).unwrap();
        let cue = witness
            .cues
            .iter()
            .find(|cue| cue.listener == OWNER)
            .unwrap();
        assert_eq!(cue.alert, Some(at(1, 2, 2)));
        assert_eq!(cue.reference, None);
        game.apply_attack_awareness(witness).unwrap();
        assert_eq!(
            game.actors[&OWNER].awareness.alert_at(game.tick),
            Some(at(1, 2, 2))
        );
        assert!(!game.actors[&OWNER].awareness.detected(SUBJECT));
    }

    #[test]
    fn displaced_source_does_not_redirect_already_heard_battle() {
        let mut game = encounter();
        let before = game.actors[&SUBJECT].location;
        let witness = game.capture_attack_awareness(SUBJECT, OWNER).unwrap();
        game.teleport(SUBJECT, at(2, 3, 2)).unwrap();
        game.apply_attack_awareness(witness).unwrap();
        assert_eq!(
            game.actors[&OWNER].awareness.alert_at(game.tick),
            Some(before)
        );
        assert!(!game.actors[&OWNER].awareness.detected(SUBJECT));
    }

    #[test]
    fn newly_visible_source_does_not_acquire_event_time_identity() {
        let mut game = encounter();
        game.teleport(SUBJECT, at(2, 3, 2)).unwrap();
        let witness = game.capture_attack_awareness(SUBJECT, OWNER).unwrap();
        game.teleport(SUBJECT, at(1, 3, 2)).unwrap();
        // This fixture clears ordinary approach receipts to isolate the attack
        // witness. The attack must not manufacture a new visual grant.
        game.actors
            .get_mut(&OWNER)
            .unwrap()
            .awareness
            .contacts
            .clear();
        game.apply_attack_awareness(witness).unwrap();
        assert!(!game.actors[&OWNER].awareness.detected(SUBJECT));
        assert_eq!(
            game.actors[&OWNER].awareness.alert_at(game.tick),
            Some(at(1, 2, 2))
        );
    }

    #[test]
    fn visual_offense_beyond_sound_radius_still_breaks_stealth() {
        let mut game = encounter();
        game.teleport(OWNER, at(1, 0, 2)).unwrap();
        game.teleport(SUBJECT, at(1, 8, 2)).unwrap();
        let remote_target = spawn(&mut game, "fixture_perception_subject", at(2, 2, 2));
        let witness = game
            .capture_attack_awareness(SUBJECT, remote_target)
            .unwrap();
        let cue = witness
            .cues
            .iter()
            .find(|cue| cue.listener == OWNER)
            .unwrap();
        assert_eq!(cue.alert, None);
        assert!(cue.reference.is_some());
        game.actors
            .get_mut(&OWNER)
            .unwrap()
            .awareness
            .contacts
            .clear();
        game.apply_attack_awareness(witness).unwrap();
        assert!(game.actors[&OWNER].awareness.detected(SUBJECT));
    }

    #[test]
    fn future_listener_does_not_receive_reconstructed_noise() {
        let mut game = encounter();
        let witness = game.capture_attack_awareness(SUBJECT, OWNER).unwrap();
        let future = spawn(&mut game, "fixture_perception_owner", at(1, 4, 2));
        game.configure_ai(future, crate::ai::AiProfile::default())
            .unwrap();
        game.apply_attack_awareness(witness).unwrap();
        assert!(game.actors[&future].awareness.alert.is_none());
    }

    #[test]
    fn unrelated_stealth_battle_contact_is_contested_not_automatically_revealed() {
        let mut successes = std::collections::BTreeSet::new();
        for seed in 0..64 {
            let mut game = encounter_with_height(2);
            game.set_body(
                SUBJECT,
                crate::BodySpec {
                    cells: vec![[0, 0, 0], [0, 0, 1]],
                    eye: [0, 0, 1],
                    mass: 80,
                },
            )
            .unwrap();
            game.actors
                .get_mut(&OWNER)
                .unwrap()
                .combat
                .as_mut()
                .unwrap()
                .identity
                .faction = "observer".into();
            game.combat
                .hostility
                .insert("observer".into(), ["private affiliation".into()].into());
            let source = spawn(&mut game, "fixture_perception_owner", at(1, 4, 2));
            game.reconcile_awareness().unwrap();
            // Establish the failed encounter receipt BEFORE freezing the battle.
            // A successful encounter is intentionally excluded from the witness;
            // erasing it after capture would create a new unrelated encounter.
            game.actors
                .get_mut(&OWNER)
                .unwrap()
                .awareness
                .contacts
                .iter_mut()
                .find(|contact| contact.subject == SUBJECT)
                .expect("visible hostile has an encounter receipt")
                .detected = false;
            game.draws = crate::draws::Draws::new(seed);
            let witness = game.capture_attack_awareness(source, OWNER).unwrap();
            let contacts = &witness
                .cues
                .iter()
                .find(|cue| cue.listener == OWNER)
                .unwrap()
                .others;
            assert_eq!(
                contacts.len(),
                1,
                "one battle contest per actor, not body cell"
            );
            assert_eq!(contacts[0].subject, SUBJECT);
            assert_eq!(contacts[0].source_at, game.actors[&SUBJECT].location);
            let mut expected = game.clone();
            expected.resolve_awareness_contest(OWNER, SUBJECT).unwrap();
            game.apply_attack_awareness(witness).unwrap();
            assert_eq!(game.draws.clone(), expected.draws.clone());
            assert_ne!(
                game.draws.clone(),
                crate::draws::Draws::new(seed),
                "the battle must actually contest the failed contact"
            );
            successes.insert(game.actors[&OWNER].awareness.detected(SUBJECT));
            let before = game.draws.clone();
            game.reconcile_awareness().unwrap();
            assert_eq!(
                game.draws.clone(),
                before,
                "query/reconciliation must not repeat battle contest"
            );
        }
        assert_eq!(successes, [false, true].into());
    }
}

#[cfg(test)]
mod protected_battle_listener_tests {
    use crate::perception::contract_fixtures::{ambush, fixture_with, guise, OWNER, SUBJECT};

    #[test]
    fn battle_witness_neither_wakes_magical_sleep_nor_intact_ambush() {
        for sleeping in [false, true] {
            let modifiers = if sleeping {
                vec![]
            } else {
                vec![
                    guise(),
                    ambush(),
                    crate::perception::PerceptionValue::ReadiedTouchAmbush { enabled: true },
                ]
            };
            let mut game = fixture_with(&modifiers, &[], |document, owner, _| {
                owner.behavior.disposition = crate::behavior::Disposition::Mean;
                document.conditions.push(serde_json::from_value(serde_json::json!({
                    "id":"fixture_sleep", "family":"fixture_sleep", "name":"Sleep",
                    "lifecycle":"timed", "timing":{"kind":"actor_active","on_expiry":{"kind":"remove"}},
                    "restrictions":["voluntary_actions"], "preparation":"pause",
                    "modifiers":[], "stacking":{"kind":"keep"}, "source_scoped":false,
                    "descriptors":[], "capacity":"reject"
                })).unwrap());
            });
            game.configure_ai(OWNER, crate::ai::AiProfile::default())
                .unwrap();
            if sleeping {
                game.apply_condition(
                    OWNER,
                    &crate::content_ids::ConditionId::new("fixture_sleep").unwrap(),
                    SUBJECT,
                    1000,
                )
                .unwrap();
            }
            let witness = game.capture_attack_awareness(SUBJECT, OWNER).unwrap();
            assert!(witness.cues.iter().all(|cue| cue.listener != OWNER));
            game.apply_attack_awareness(witness).unwrap();
            assert!(game.actors[&OWNER].awareness.alert.is_none());
            if sleeping {
                assert!(!game.condition_allows_voluntary_input(OWNER));
            } else {
                assert!(game.actors[&OWNER].guise.appearance().is_some());
            }
        }
    }
}

#[cfg(test)]
mod unavailable_attack_tests {
    use crate::perception::{
        contract_fixtures::{at, fixture_with, spawn, OWNER, SUBJECT},
        PerceptionValue,
    };

    #[test]
    fn paid_unavailable_primary_breaks_source_stealth_without_target_application_or_impact() {
        let mut game = fixture_with(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            |_, owner, _| {
                owner.behavior.disposition = crate::behavior::Disposition::Mean;
            },
        );
        game.configure_ai(OWNER, crate::ai::AiProfile::default())
            .unwrap();
        let target = spawn(&mut game, "fixture_perception_subject", at(2, 3, 2));
        let outcome = crate::abilities::Outcome {
            actor: SUBJECT,
            target,
            ability: Some(crate::content_ids::AbilityId::new("basic_melee").unwrap()),
            intention: None,
            result: crate::abilities::OutcomeStatus::Miss,
            check: None,
            resistance: None,
            participation: crate::abilities::AttemptedParticipation::blocked(
                None,
                crate::abilities::UnselectedReason::UnavailableTarget,
            ),
            target_rider_participated: false,
            effects: vec![],
        };
        let target_before = game.actors[&target].clone();
        game.actors
            .get_mut(&OWNER)
            .unwrap()
            .awareness
            .contacts
            .clear();
        let witness = game
            .capture_unavailable_attack_awareness(SUBJECT, target)
            .unwrap();
        let origin = game.capture_event_origin(SUBJECT, target);
        let count = game.event_log.len();
        let receipt = game
            .publish_unavailable_primary(outcome.clone(), 0, origin, None)
            .unwrap();
        game.seal_participant_events().unwrap();
        assert_eq!(game.event_log.len(), count + 1);
        let mut forged = outcome.clone();
        forged.target = OWNER;
        let before = game.clone();
        let wrong_witness = game
            .capture_unavailable_attack_awareness(SUBJECT, OWNER)
            .unwrap();
        assert!(game
            .provoke_from_strike(&forged, receipt, wrong_witness)
            .is_err());
        assert_eq!(
            game, before,
            "publication mismatch must precede all side effects"
        );
        game.provoke_from_strike(&outcome, receipt, witness)
            .unwrap();
        assert!(game.actors[&OWNER].awareness.detected(SUBJECT));
        assert_eq!(game.actors[&target], target_before);
        assert!(!outcome.target_participated());
        assert!(outcome.effects.is_empty() && outcome.check.is_none());

        // A listener only at the unavailable remote target hears no fictional hit.
        game.configure_ai(target, crate::ai::AiProfile::default())
            .unwrap();
        let unavailable = game
            .capture_unavailable_attack_awareness(SUBJECT, target)
            .unwrap();
        assert!(unavailable.cues.iter().all(|cue| cue.listener != target));
    }

    #[test]
    fn ordinary_visible_crowd_does_not_expand_other_stealth_witnesses() {
        let mut game = fixture_with(&[], &[], |_, owner, _| {
            owner.behavior.disposition = crate::behavior::Disposition::Mean;
        });
        game.actors
            .get_mut(&OWNER)
            .unwrap()
            .combat
            .as_mut()
            .unwrap()
            .identity
            .faction = "observer".into();
        game.combat
            .hostility
            .insert("observer".into(), ["private affiliation".into()].into());
        game.configure_ai(OWNER, crate::ai::AiProfile::default())
            .unwrap();
        for x in 0..9 {
            spawn(&mut game, "fixture_perception_subject", at(1, x, 5));
        }
        let witness = game.capture_attack_awareness(SUBJECT, OWNER).unwrap();
        assert!(witness.cues.iter().all(|cue| cue.others.is_empty()));
    }
}

#[cfg(test)]
mod unavailable_execution_tests {
    use crate::perception::{
        contract_fixtures::{at, fixture_with, spawn, OWNER, SUBJECT},
        PerceptionValue,
    };

    #[test]
    fn actual_committed_primary_with_departed_target_emits_only_source_cue() {
        let mut game = fixture_with(
            &[],
            &[PerceptionValue::ContinualStealth { edge: 1 }],
            |_, owner, _| {
                owner.behavior.disposition = crate::behavior::Disposition::Mean;
            },
        );
        game.actors
            .get_mut(&OWNER)
            .unwrap()
            .combat
            .as_mut()
            .unwrap()
            .identity
            .faction = "observer".into();
        game.combat
            .hostility
            .insert("private affiliation".into(), ["observer".into()].into());
        let plan = game
            .ability_plan(
                SUBJECT,
                &crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                OWNER,
            )
            .unwrap();
        let listener = spawn(&mut game, "fixture_perception_owner", at(1, 4, 2));
        game.configure_ai(listener, crate::ai::AiProfile::default())
            .unwrap();
        game.teleport(OWNER, at(2, 2, 2)).unwrap();
        game.actors
            .get_mut(&listener)
            .unwrap()
            .awareness
            .contacts
            .clear();
        let health = game.health(OWNER);
        let result = game
            .resolve_strike(
                plan.as_ability().unwrap(),
                0,
                None,
                &mut crate::combat::PreparationProgress::Ability {
                    next_strike: 1,
                    successful_primaries: 0,
                    attempted_riders: [0; 2],
                    linked_hold: None,
                },
            )
            .unwrap();
        assert_eq!(result.result, crate::abilities::OutcomeStatus::Miss);
        assert!(result.check.is_none() && result.effects.is_empty());
        assert!(!result.target_participated());
        assert_eq!(game.health(OWNER), health);
        assert!(game.actors[&listener].awareness.detected(SUBJECT));
        assert_eq!(
            game.actors[&listener].awareness.alert_at(game.tick),
            Some(at(1, 3, 2))
        );
    }
}

fn old_entry(
    old: &AwarenessWitness,
    observer: ActorId,
) -> &(PersonalContactWitness, Option<MutationStamp>) {
    old.entry(observer)
        .expect("an unaffected observer was eligible then")
}
