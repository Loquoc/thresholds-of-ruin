//! One chosen item, one journey, at most one follow-up. Positions are
//! relative to the observer, so only the cell key and item identity survive.
use super::{Cmd, Effect, Game, Input, ItemTarget, Page, View};
use std::collections::BTreeSet;
use tor_protocol::{ActorId, ActorTarget, BranchId, EntryId, StreamContext, TravelPhase};

pub struct PendingFetch {
    item: ItemTarget,
    destination: String,
    previous: Option<EntryId>,
    context: StreamContext,
    actor: ActorId,
    branch: BranchId,
    sequence: u64,
    hp: Option<u64>,
    familiar: BTreeSet<ActorTarget>,
    hazard: bool,
}

impl PendingFetch {
    pub fn target<'v>(&self, v: &'v View) -> Option<&'v tor_client_3d_model::GroundItem> {
        if self.hazard {
            return None;
        }
        v.items.iter().find(|i| {
            i.id == self.item
                && v.visible
                    .iter()
                    .any(|c| c.key == self.destination && c.position == i.position)
        })
    }

    pub(super) fn new(view: &View, item: ItemTarget, key: &str) -> Self {
        Self {
            item,
            destination: key.to_owned(),
            previous: view.travel.as_ref().map(|t| t.id.clone()),
            context: view.context.clone(),
            actor: view.shown.actor,
            branch: view.branch.clone(),
            sequence: view.shown.cursor.sequence,
            hp: view.hp.map(|(hp, _)| hp),
            familiar: view.actors.iter().map(|a| a.id).collect(),
            hazard: false,
        }
    }

    // The server may have auto-collected the chosen stack on landing.
    // After merging into another stack it can have a different ID in the pack.
    fn collected(&self, v: &View) -> bool {
        v.work.iter().any(|cue| {
            matches!(cue,
            tor_client_3d_model::WorkCue::Took {item, ..} if *item == self.item)
        }) || v.inventory.iter().any(|i| i.id == self.item)
    }

    fn hurt(&self, v: &View) -> bool {
        self.hp
            .zip(v.hp)
            .is_some_and(|(before, (now, _))| now < before)
    }

    fn newcomer(&self, v: &View) -> bool {
        v.actors
            .iter()
            .any(|a| !a.is_self && !self.familiar.contains(&a.id))
    }

    // The journey status can outrun the picture that explains why we stopped.
    // Remember the cancellation immediately. Keep only enough context to
    // explain it on the next picture, or when the journey settles.
    pub(super) fn interrupted(&mut self, v: &View) -> bool {
        self.hazard |= v.travel.as_ref().is_some_and(|t| {
            self.previous.as_ref() != Some(&t.id)
                && t.destination == self.destination
                && t.phase == TravelPhase::Hazard
        });
        if self.hazard {
            return self.hurt(v) || self.newcomer(v) || !self.same_player(v) || self.collected(v);
        }
        !self.safe(v)
    }

    pub(super) fn stopped(&self) -> &'static str {
        if self.hazard {
            "Danger ahead. Pickup cancelled."
        } else {
            "You stopped without picking it up."
        }
    }

    fn same_player(&self, v: &View) -> bool {
        self.context == v.context
            && self.actor == v.shown.actor
            && self.branch == v.branch
            && v.has_control
    }

    // A refusal persists even if control, health or visibility later returns.
    // An intermediate picture may be stale or busy while the journey runs.
    pub(super) fn safe(&self, v: &View) -> bool {
        !self.hazard
            && self.same_player(v)
            && !self.collected(v)
            && !v.hud.dead
            && !v.hud.terminal
            && v.identify.is_none()
            && self
                .hp
                .is_none_or(|start| v.hp.is_some_and(|(hp, _)| hp >= start))
            && !self.newcomer(v)
            && v.travel.as_ref().is_none_or(|t| {
                self.previous.as_ref() == Some(&t.id)
                    || (t.destination == self.destination
                        && matches!(t.phase, TravelPhase::Active | TravelPhase::Arrived))
            })
    }

    // Only describe causes visible to this character, never the
    // previous player's uncollected item after a change of control.
    pub(super) fn interruption(&self, v: &View) -> Option<&'static str> {
        if !self.same_player(v) || self.collected(v) {
            return None;
        }
        Some(if self.hurt(v) {
            "You were hurt. Pickup cancelled."
        } else if self.newcomer(v) {
            "A creature comes into view. Pickup cancelled."
        } else if v
            .travel
            .as_ref()
            .is_some_and(|t| t.destination == self.destination && t.phase == TravelPhase::Blocked)
        {
            "Your path is blocked. Pickup cancelled."
        } else {
            self.stopped()
        })
    }

    fn arrived(&self, v: &View, receipt: &EntryId) -> bool {
        let mut underfoot = v.visible.iter().filter(|c| c.position == v.feet);
        self.safe(v)
            && v.can_act
            && v.picture_current
            && v.picture_sequence > self.sequence
            && self.previous.as_ref() != Some(receipt)
            && v.travel.as_ref().is_some_and(|t| {
                &t.id == receipt
                    && t.phase == TravelPhase::Arrived
                    && t.completed_steps > 0
                    && t.destination == self.destination
            })
            && underfoot.next().is_some_and(|c| c.key == self.destination)
            && underfoot.next().is_none()
            && !crate::controls::unsafe_step(v, v.feet)
            && self
                .target(v)
                .is_some_and(|i| i.position == v.feet && i.reachable)
    }
}

impl Game {
    /// This releases the same input slot as finish_input. The transport
    /// passes a receipt only for the actual uninterrupted journey it sent.
    pub fn finish_arrival(&mut self, receipt: EntryId, now: u64) -> Effect {
        self.waiting = None;
        self.walk = None;
        self.ready = true;
        let Some(plan) = self.fetch.take() else {
            return Effect::None;
        };
        if let Some(v) = self.view.as_deref() {
            if self.page == Page::Field && self.aim.is_none() && plan.arrived(v, &receipt) {
                self.ready = false;
                return Effect::Send(Box::new(Input {
                    shown: v.shown.clone(),
                    command: Cmd::Take(plan.item),
                }));
            }
        }
        self.tell(plan.stopped(), now);
        Effect::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirmed_pickup_ends_only_its_own_fetch_even_when_the_stack_merged() {
        use tor_client_3d_model::WorkCue;
        let item = ItemTarget::from_digest([4; 32]);
        let other = ItemTarget::from_digest([5; 32]);
        let mut v = crate::tests::view();
        let mut g = Game::default();
        g.receive(Box::new(v.clone()), 0);
        g.fetch = Some(PendingFetch::new(&v, item, "far"));
        v.work.push(WorkCue::Took {
            item: other,
            result: other,
            quantity: 1,
            sequence: v.picture_sequence + 1,
        });
        g.receive(Box::new(v.clone()), 1);
        assert!(g.fetch.is_some());
        v.work = vec![WorkCue::Took {
            item,
            result: other,
            quantity: 1,
            sequence: v.picture_sequence + 2,
        }];
        g.receive(Box::new(v), 2);
        assert!(g.fetch.is_none());
        assert!(matches!(
            g.finish_arrival(EntryId("journey".into()), 3),
            Effect::None
        ));
        assert!(g.ready && g.notice.is_none());
    }

    #[test]
    fn journey_updates_may_be_busy_but_cannot_change_the_party_or_hurt_the_hero() {
        let mut view = crate::tests::view();
        let plan = PendingFetch::new(&view, ItemTarget::from_digest([4; 32]), "far");
        view.can_act = false;
        view.picture_current = false;
        assert!(plan.safe(&view));
        let mut stranger = view.actors.iter().find(|a| !a.is_self).unwrap().clone();
        stranger.id = ActorTarget::from_digest([7; 32]);
        stranger.hostile = false;
        view.actors.push(stranger);
        assert!(!plan.safe(&view));
        view.actors.pop();
        view.hp.as_mut().unwrap().0 -= 1;
        assert!(!plan.safe(&view));
    }
}
