//! Script effects on creature AI. They change what a creature knows or wants,
//! never which action it takes: its next decision reads the change through
//! the ordinary stages.

use crate::behavior::{BehaviorPolicy, Engagement, Fright, MAX_FRIGHT_TICKS};
use crate::{ActorId, Game};
use tor_world::Location;

impl Game {
    /// A live creature with an AI, and its behavior policy.
    fn scripted_creature(&self, actor: ActorId) -> Result<BehaviorPolicy, &'static str> {
        let creature = self.actors.get(&actor).ok_or("unknown actor")?;
        if !creature.alive() || !self.combat.ai.contains_key(&actor) {
            return Err("actor has no AI");
        }
        creature.behavior_policy().ok_or("actor has no AI")
    }

    /// Replace a creature's behavior record, then settle what depends on it.
    fn replace_behavior(
        &mut self,
        actor: ActorId,
        edit: impl FnOnce(&mut crate::behavior::Behavior),
    ) -> Result<(), &'static str> {
        let mut behavior = self.actors[&actor].behavior.clone();
        edit(&mut behavior);
        self.install_behavior(actor, behavior)
            .map_err(|_| "time exhausted")?;
        self.reconcile_recovery_contexts()
            .map_err(|_| "actor unavailable")
    }

    /// `ctx:alert`: send a creature to look at a known cell for as long as
    /// it remembers, whether or not it would heed a sound there itself.
    pub(super) fn script_alert(
        &mut self,
        actor: ActorId,
        at: Location,
    ) -> Result<(), &'static str> {
        let policy = self.scripted_creature(actor)?;
        if policy.memory_ticks == 0 {
            return Err("creature remembers nothing");
        }
        if !self.world.knows(at) {
            return Err("unknown cell");
        }
        let clock = self.actor_clock(actor);
        let expires = clock
            .checked_add(policy.memory_ticks)
            .ok_or("time exhausted")?;
        let fresh = self.actors[&actor].awareness.alert_at(clock) != Some(at);
        self.set_location_alert(
            actor,
            Some(crate::awareness::LocationAlert {
                location: at,
                expires,
            }),
            fresh,
        );
        Ok(())
    }

    /// `ctx:engage`: make a creature fight a foe it perceives right now,
    /// through the reference it perceives it by.
    pub(super) fn script_engage(
        &mut self,
        actor: ActorId,
        target: ActorId,
    ) -> Result<(), &'static str> {
        let policy = self.scripted_creature(actor)?;
        if policy.memory_ticks == 0 {
            return Err("creature remembers nothing");
        }
        if actor == target {
            return Err("a creature cannot engage itself");
        }
        let view = self.observe(actor).map_err(|_| "actor cannot perceive")?;
        let (reference, location) = view
            .visible_actors
            .iter()
            .find(|other| other.id == target)
            .and_then(|other| Some((other.disclosure.reference()?, other.location)))
            .ok_or("target not perceived")?;
        let clock = self.actor_clock(actor);
        clock
            .checked_add(policy.memory_ticks)
            .ok_or("time exhausted")?;
        let held = self.actors[&actor]
            .engagement_at(clock)
            .map(|entry| entry.target);
        self.replace_behavior(actor, |behavior| {
            behavior.engagement = Some(Engagement {
                reference,
                target,
                location,
                last_seen: clock,
            });
        })?;
        self.note_engagement_change(actor, held, held, Some(target));
        Ok(())
    }

    /// `ctx:calm`: a creature forgets its foes, fear, fright, provocation
    /// and alert. One that is hostile by nature and still sees a foe takes
    /// it up again on its next turn.
    pub(super) fn script_calm(&mut self, actor: ActorId) -> Result<(), &'static str> {
        self.scripted_creature(actor)?;
        self.replace_behavior(actor, |behavior| {
            behavior.aggressive = false;
            behavior.engagement = None;
            behavior.morale = None;
            behavior.foes.clear();
            behavior.fright = None;
        })?;
        if self.actors[&actor].awareness.alert.is_some() {
            self.set_location_alert(actor, None, false);
        }
        if let Some(ai) = self.combat.ai.get_mut(&actor) {
            ai.state = crate::ai::State::Search;
        }
        Ok(())
    }

    /// `ctx:frighten`: a creature flees from `from`, or from where it
    /// stands, for `ticks` of its own time, whatever its settings.
    pub(super) fn script_frighten(
        &mut self,
        actor: ActorId,
        ticks: std::num::NonZeroU64,
        from: Option<Location>,
    ) -> Result<(), &'static str> {
        self.scripted_creature(actor)?;
        if ticks.get() > MAX_FRIGHT_TICKS {
            return Err("fright too long");
        }
        let from = from.unwrap_or(self.actors[&actor].location);
        if !self.world.knows(from) {
            return Err("unknown cell");
        }
        let until = self
            .actor_clock(actor)
            .checked_add(ticks.get())
            .ok_or("time exhausted")?;
        self.replace_behavior(actor, |behavior| {
            behavior.fright = Some(Fright { until, from });
        })
    }

    /// `ctx:set_profile`: switch a creature to a named profile of the
    /// scenario, resolved against its species' behavior.
    pub(super) fn script_set_ai_profile(
        &mut self,
        actor: ActorId,
        name: &str,
    ) -> Result<(), &'static str> {
        let policy = self.scripted_creature(actor)?;
        let profile = self
            .content
            .ai_profile(name)
            .ok_or("unknown AI profile")?
            .resolve(policy);
        let ai = self.combat.ai.get_mut(&actor).ok_or("actor has no AI")?;
        ai.profile = profile;
        Ok(())
    }

    /// `ctx:set_home`: the cell a creature's idle wandering keeps about.
    pub(super) fn script_set_home(
        &mut self,
        actor: ActorId,
        at: Location,
    ) -> Result<(), &'static str> {
        self.scripted_creature(actor)?;
        if !self.world.knows(at) {
            return Err("unknown cell");
        }
        self.replace_behavior(actor, |behavior| behavior.haunt.home = Some(at))
    }

    /// `ctx:set_patrol`: a loop of cells to walk while idle, starting at the
    /// first; no cells ends the patrol.
    pub(super) fn script_set_patrol(
        &mut self,
        actor: ActorId,
        points: &[Location],
    ) -> Result<(), &'static str> {
        self.scripted_creature(actor)?;
        let patrol = if points.is_empty() {
            None
        } else {
            if !points.iter().all(|point| self.world.knows(*point)) {
                return Err("unknown cell");
            }
            Some(crate::behavior::Patrol::new(points.to_vec()).ok_or("too many patrol points")?)
        };
        self.replace_behavior(actor, |behavior| behavior.haunt.patrol = patrol)
    }

    /// `ctx:set_pack`: the pack a creature follows while idle, or none.
    pub(super) fn script_set_pack(
        &mut self,
        actor: ActorId,
        pack: Option<u32>,
    ) -> Result<(), &'static str> {
        self.scripted_creature(actor)?;
        self.replace_behavior(actor, |behavior| behavior.haunt.pack = pack)
    }
}
