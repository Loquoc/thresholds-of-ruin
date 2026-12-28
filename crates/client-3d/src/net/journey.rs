//! A final step can both arrive and reveal danger. Inspect ordered outcomes
//! before pictures are coalesced, including during the final picture refresh.
use super::Event;
use std::collections::BTreeSet;
use tor_client_common::compositor::Settled;
use tor_protocol::{
    ActorTarget, EntryId, Observation, OutcomeFact, OutcomeFacts, ServerMessage, TravelPhase,
    UpdateBody, Waiting,
};

pub(super) struct Journey {
    familiar: BTreeSet<ActorTarget>,
    hp: Option<u64>,
    interrupted: bool,
}

impl Journey {
    pub(super) fn new(observation: &Observation) -> Self {
        Self {
            familiar: observation.visible_actors.iter().map(|a| a.id).collect(),
            hp: observation.combat.as_ref().map(|c| c.hp),
            interrupted: false,
        }
    }

    pub(super) fn observe(&mut self, message: &ServerMessage) {
        match message {
            ServerMessage::Update { update } => match &update.body {
                UpdateBody::Outcome { facts, .. } => self.outcome(facts),
                UpdateBody::Control { has_control: false } => self.interrupted = true,
                _ => {}
            },
            ServerMessage::Waiting { on } if *on != Waiting::You => self.interrupted = true,
            ServerMessage::Snapshot { .. } => self.interrupted = true,
            _ => {}
        }
    }

    fn outcome(&mut self, facts: &OutcomeFacts) {
        if let Some(status) = &facts.status {
            self.interrupted |=
                status.dead || status.terminal || self.hp.is_some_and(|before| status.hp < before);
            self.hp = Some(status.hp);
        }
        self.interrupted |= facts.facts.iter().any(|fact| match fact {
            OutcomeFact::Noticed { actor, .. } => {
                *actor != facts.self_target && !self.familiar.contains(actor)
            }
            OutcomeFact::Displaced | OutcomeFact::Impacted | OutcomeFact::TrapDiscovered { .. } => {
                true
            }
            _ => false,
        });
    }

    // Recheck this after each late outcome and on completion. Waiting(Some(Arrived))
    // reports the final location but explicitly yields control.
    pub(super) fn arrival_receipt<'a>(
        &self,
        result: &Settled,
        receipt: Option<&'a EntryId>,
    ) -> Option<&'a EntryId> {
        receipt.filter(|_| {
            !self.interrupted && matches!(result, Settled::Journey(TravelPhase::Arrived))
        })
    }

    pub(super) fn completion(self, result: Settled, receipt: Option<&EntryId>) -> Event {
        self.arrival_receipt(&result, receipt)
            .cloned()
            .map_or(Event::Ready, Event::Arrived)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::{OutcomeStatusFacts, Position};

    fn trip() -> Journey {
        Journey {
            familiar: [ActorTarget::from_digest([2; 32])].into(),
            hp: Some(10),
            interrupted: false,
        }
    }
    fn facts(hp: u64, facts: Vec<OutcomeFact>) -> OutcomeFacts {
        OutcomeFacts {
            self_target: ActorTarget::from_digest([1; 32]),
            actor_names: vec![],
            facts,
            status: Some(OutcomeStatusFacts {
                hp,
                max_hp: 10,
                dead: false,
                victory: false,
                terminal: false,
                sequence: None,
                preparation_remaining: None,
                preparation_active: false,
                recovery_remaining: 0,
            }),
        }
    }
    fn noticed(n: u8) -> OutcomeFact {
        OutcomeFact::Noticed {
            actor: ActorTarget::from_digest([n; 32]),
            name: String::new(),
            asset: None,
            position: Position { x: 1, y: 0, z: 0 },
        }
    }

    #[test]
    fn release_input_once_after_delivering_the_arrival_picture() {
        use super::super::{Cmd, Network};
        use crate::test_support::{input, view};
        let (mut network, mut commands, events) = Network::channels();
        let target = tor_protocol::ItemTarget::from_digest([7; 32]);
        events.send(Event::Ready).unwrap();
        network.next_event().unwrap();
        network
            .try_command(input(Cmd::Travel("far".into())))
            .unwrap();
        commands.try_recv().unwrap();
        events.send(Event::View(Box::new(view(2)))).unwrap();
        let receipt = EntryId("trip".into());
        events.send(Event::Arrived(receipt.clone())).unwrap();
        assert!(matches!(network.frame_events().as_slice(), [Event::View(v)] if v.revision == 2));
        assert!(network.try_command(input(Cmd::Take(target))).is_err());
        assert!(
            matches!(network.frame_events().as_slice(), [Event::Arrived(id)] if id == &receipt)
        );
        network.try_command(input(Cmd::Take(target))).unwrap();
        commands.try_recv().unwrap();
        assert!(network.try_command(input(Cmd::Take(target))).is_err());
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn only_a_confirmed_arrival_can_wait_for_a_late_picture() {
        let id = EntryId("walk".into());
        let arrived = Settled::Journey(TravelPhase::Arrived);
        let mut walk = trip();
        assert_eq!(walk.arrival_receipt(&arrived, None), None);
        for stop in [
            Settled::Done,
            Settled::Journey(TravelPhase::Hazard),
            Settled::Waiting(Some(TravelPhase::Arrived)),
            Settled::Lost,
        ] {
            assert_eq!(walk.arrival_receipt(&stop, Some(&id)), None);
        }
        assert_eq!(walk.arrival_receipt(&arrived, Some(&id)), Some(&id));
        walk.observe(&ServerMessage::Waiting {
            on: Waiting::Others,
        });
        assert_eq!(walk.arrival_receipt(&arrived, Some(&id)), None);
        assert!(matches!(walk.completion(arrived, Some(&id)), Event::Ready));
    }

    #[test]
    fn late_hazards_survive_picture_folding_and_recovery() {
        for danger in [
            facts(9, vec![]),
            facts(10, vec![noticed(3)]),
            facts(10, vec![OutcomeFact::Impacted]),
            facts(10, vec![OutcomeFact::Displaced]),
            facts(10, vec![OutcomeFact::TrapDiscovered { family: None }]),
        ] {
            let mut journey = trip();
            journey.outcome(&danger);
            journey.outcome(&facts(10, vec![]));
            assert!(journey
                .arrival_receipt(
                    &Settled::Journey(TravelPhase::Arrived),
                    Some(&EntryId("trip".into())),
                )
                .is_none());
            assert!(matches!(
                journey.completion(
                    Settled::Journey(TravelPhase::Arrived),
                    Some(&EntryId("trip".into()))
                ),
                Event::Ready
            ));
        }
    }

    #[test]
    fn only_an_uninterrupted_settlement_identifies_the_arrival() {
        let receipt = EntryId("trip".into());
        let arrived = Settled::Journey(TravelPhase::Arrived);
        for stop in [
            Settled::Waiting(Some(TravelPhase::Arrived)),
            Settled::Journey(TravelPhase::Blocked),
            Settled::Journey(TravelPhase::Hazard),
            Settled::Pending,
            Settled::Lost,
        ] {
            assert!(matches!(
                trip().completion(stop, Some(&receipt)),
                Event::Ready
            ));
        }
        assert!(matches!(
            trip().completion(arrived.clone(), None),
            Event::Ready
        ));
        let mut quiet = trip();
        quiet.outcome(&facts(10, vec![noticed(1), noticed(2)]));
        assert!(
            matches!(quiet.completion(arrived, Some(&receipt)), Event::Arrived(id) if id == receipt)
        );
    }
}
