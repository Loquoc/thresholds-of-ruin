//! Explain a walk that ended early, once the last step has played.
use super::View;
use tor_protocol::{EntryId, TravelPhase};

/// Describes the destination the player chose. It never authorizes a move.
/// The last journey remains in the view until the server starts a new one.
pub struct PendingWalk {
    destination: String,
    previous: Option<EntryId>,
}

impl PendingWalk {
    pub(super) fn new(v: &View, destination: &str) -> Self {
        Self {
            destination: destination.into(),
            previous: v.travel.as_ref().map(|t| t.id.clone()),
        }
    }

    pub(super) fn stop_reason(&self, v: &View) -> Option<&'static str> {
        let trip = v.travel.as_ref()?;
        if !v.has_control
            || v.hud.terminal
            || v.hud.dead
            || trip.destination != self.destination
            || Some(&trip.id) == self.previous.as_ref()
        {
            return None;
        }
        Some(match trip.phase {
            TravelPhase::Blocked => "Your path is blocked.",
            TravelPhase::Hazard => "You stop at a sign of danger.",
            TravelPhase::DecisionRequired => "You stop to choose your next move.",
            TravelPhase::WorldChanged => "The route has changed.",
            TravelPhase::Failed => "You couldn't reach that spot.",
            TravelPhase::Active | TravelPhase::Arrived | TravelPhase::ControlLost => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::game::{Action, Cmd, Effect, Game, Page, View};
    use crate::tests::{cell, view};

    fn distant_walk(previous: Option<tor_protocol::TravelStatus>) -> (Game, View) {
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.actors.retain(|a| a.is_self);
        v.items.clear();
        v.visible = vec![cell(0, 0), cell(4, 1)];
        v.travel = previous;
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v.clone()), 0);
        let Effect::Send(input) = g.act(Action::Cell(cell(4, 1).position, false), 1) else {
            panic!("a distant tile starts a walk");
        };
        assert!(matches!(input.command, Cmd::Travel(ref key) if key == "floor4,1"));
        assert!(!g.ready && g.fetch.is_none());
        (g, v)
    }

    fn trip(phase: tor_protocol::TravelPhase) -> tor_protocol::TravelStatus {
        tor_protocol::TravelStatus {
            id: tor_protocol::EntryId("new-walk".into()),
            destination: "floor4,1".into(),
            completed_steps: 2,
            phase,
        }
    }

    #[test]
    fn a_walk_reports_the_reason_for_stopping_once_at_the_end() {
        use tor_protocol::TravelPhase::*;
        for (phase, message) in [
            (Blocked, Some("Your path is blocked.")),
            (Hazard, Some("You stop at a sign of danger.")),
            (DecisionRequired, Some("You stop to choose your next move.")),
            (WorldChanged, Some("The route has changed.")),
            (Failed, Some("You couldn't reach that spot.")),
            (ControlLost, None),
            (Active, None),
            (Arrived, None),
        ] {
            let (mut g, mut v) = distant_walk(None);
            v.travel = Some(trip(phase));
            g.receive(Box::new(v), 10);
            assert_eq!(g.banner(11), None);
            assert!(matches!(g.finish_input(12), Effect::None));
            assert!(g.ready);
            assert_eq!(g.banner(13), message, "{phase:?}");
            g.notice = None;
            assert!(matches!(g.finish_input(14), Effect::None));
            assert_eq!(g.banner(15), None);
        }
    }

    #[test]
    fn a_walk_does_not_explain_an_old_trip_or_replace_a_specific_refusal() {
        use tor_protocol::TravelPhase::Blocked;
        for case in 0..7 {
            let (mut g, mut v) = distant_walk((case == 0).then(|| trip(Blocked)));
            v.travel = Some(trip(Blocked));
            match case {
                0 => {}
                1 => v.travel.as_mut().unwrap().destination = "elsewhere".into(),
                2 => v.branch = tor_protocol::BranchId("other".into()),
                3 => v.has_control = false,
                4 => g.tell("You are caught in a trap.", 2),
                5 => g.open(Page::Pause),
                _ => v.travel = None,
            }
            g.receive(Box::new(v), 3);
            assert!(matches!(g.finish_input(4), Effect::None));
            assert_eq!(
                g.banner(5),
                (case == 4).then_some("You are caught in a trap."),
                "case {case}"
            );
        }
    }
}
