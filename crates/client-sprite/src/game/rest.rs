//! An explicit short rest is a sequence of ordinary waits. Request at most
//! one at a time, after the last turn settles and the player can interrupt.
use super::*;
use tor_protocol::{Hunger, NutritionView};

const BETWEEN_TURNS: u64 = 800;
pub const LIMIT: u8 = 5;
pub struct Rest {
    pub turn: u8,
    tick: u64,
    hp: u64,
    here: String,
    next: Option<u64>,
}
fn here(v: &View) -> Option<&str> {
    let mut cells = v.visible.iter().filter(|cell| cell.position == v.feet);
    let key = &cells.next()?.key;
    cells.next().is_none().then_some(key)
}

fn quiet(v: &View) -> bool {
    !v.hud.finished()
        && v.has_control
        && v.identify.is_none()
        && v.hud.hunger_warning.is_none()
        && v.hud.personal.active_condition().is_none()
        && v.hud.personal.sequence.is_none()
        && v.holds.is_empty()
        && v.actors.iter().all(|actor| actor.is_self)
        && !v.hud.travelling
        && match v.hud.personal.nutrition {
            Some(NutritionView::Required {
                hunger, fainting, ..
            }) => hunger == Hunger::Nourished && !fainting,
            _ => true,
        }
}

impl Rest {
    pub fn available(v: &View) -> bool {
        quiet(v)
            && v.picture_current
            && v.can_act
            && !v.can_cancel
            && !v.can_resume
            && v.hud.personal.action.is_none()
            && v.hp.is_some_and(|(hp, _)| hp > 0)
            && here(v).is_some()
    }
    fn undisturbed(&self, v: &View) -> bool {
        quiet(v) && v.hp.is_some_and(|(hp, _)| hp >= self.hp) && v.events.is_empty()
    }
}

impl Game {
    pub(super) fn start_rest(&mut self) -> Effect {
        let Some(v) = self
            .view
            .as_deref()
            .filter(|v| self.page == Page::Actions && self.ready && Rest::available(v))
        else {
            return Effect::None;
        };
        let plan = Rest {
            turn: 1,
            tick: v.shown.cursor.tick,
            hp: v.hp.unwrap().0,
            here: here(v).unwrap().to_owned(),
            next: None,
        };
        let shown = v.shown.clone();
        self.open(Page::Field);
        self.notice = None;
        self.pan = (0, 0);
        self.ready = false;
        self.rest = Some(plan);
        Effect::Send(Box::new(Input {
            shown,
            command: Cmd::Wait,
        }))
    }

    // An intermediate view can be busy or out of date, but an observed
    // danger cannot be undone by a later, uneventful picture.
    pub(super) fn observe_rest(&mut self, next: &View) {
        if self.rest.as_ref().is_some_and(|r| !r.undisturbed(next))
            || self.view.as_ref().is_some_and(|v| {
                v.context != next.context
                    || v.branch != next.branch
                    || v.shown.actor != next.shown.actor
            })
        {
            self.rest = None;
        }
    }

    pub(super) fn finish_rest_turn(&mut self, now: u64) {
        let Some(rest) = self.rest.as_mut() else {
            return;
        };
        let Some(v) = self.view.as_deref().filter(|v| {
            Rest::available(v)
                && rest.undisturbed(v)
                && v.shown.cursor.tick > rest.tick
                && here(v) == Some(&rest.here)
        }) else {
            self.rest = None;
            return;
        };
        let (hp, max) = v.hp.unwrap();
        if rest.turn >= LIMIT || (rest.hp < max && hp >= max) {
            self.rest = None;
            return;
        }
        rest.hp = hp;
        rest.tick = v.shown.cursor.tick;
        rest.next = Some(now.saturating_add(BETWEEN_TURNS));
    }

    /// Called only with a live, foreground surface. A long stall cancels
    /// the remaining waits instead of advancing an unattended game.
    pub fn next_rest(&mut self, now: u64) -> Option<Effect> {
        let rest = self.rest.as_mut()?;
        let when = rest.next?;
        if !self.ready || now < when {
            return None;
        }
        let Some(v) = self.view.as_deref().filter(|v| {
            self.page == Page::Field
                && self.waiting.is_none()
                && now - when < BETWEEN_TURNS
                && rest.turn < LIMIT
                && Rest::available(v)
                && rest.undisturbed(v)
                && here(v) == Some(&rest.here)
                && v.shown.cursor.tick == rest.tick
        }) else {
            self.rest = None;
            return None;
        };
        rest.turn += 1;
        rest.next = None;
        self.ready = false;
        Some(Effect::Send(Box::new(Input {
            shown: v.shown.clone(),
            command: Cmd::Wait,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};
    fn field() -> Game {
        let mut v = view();
        v.actors.retain(|a| a.is_self);
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0)];
        v.hp = Some((3, 6));
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        g.open(Page::Actions);
        g
    }
    fn start() -> Game {
        let mut g = field();
        assert!(matches!(g.act(Action::Rest,0),Effect::Send(i) if matches!(i.command,Cmd::Wait)));
        g
    }
    fn settled(g: &mut Game, change: fn(&mut View)) {
        let mut v = g.view.as_deref().unwrap().clone();
        v.shown.cursor.tick += 100;
        change(&mut v);
        g.receive(Box::new(v), 100);
        assert!(matches!(g.finish_input(101), Effect::None));
    }
    #[test]
    fn five_waits_need_five_confirmations_and_a_chance_to_stop_between_them() {
        let mut g = start();
        for turn in 1..=LIMIT {
            assert!(g.next_rest(999).is_none());
            settled(&mut g, |_| {});
            assert!(g.next_rest(899).is_none());
            let wait = g.next_rest(901);
            if turn == LIMIT {
                assert!(wait.is_none() && g.ready && g.rest.is_none());
            } else {
                assert!(matches!(wait,Some(Effect::Send(i)) if matches!(i.command,Cmd::Wait)));
            }
        }
    }
    #[test]
    fn rest_stops_for_danger_changes_in_control_full_health_or_a_stall() {
        let changes: &[fn(&mut View)] = &[
            |v| v.hp.as_mut().unwrap().0 -= 1,
            |v| v.hp.as_mut().unwrap().0 = 6,
            |v| v.branch.0.push('x'),
            |v| v.context.epoch += 1,
            |v| v.visible[0].key.push('x'),
            |v| v.has_control = false,
            |v| v.picture_current = false,
            |v| v.can_resume = true,
            |v| {
                v.hud
                    .personal
                    .conditions
                    .push(tor_protocol::PersonalCondition {
                        condition: tor_protocol::ContentRef {
                            id: "unsteady".into(),
                            name: "Unsteady".into(),
                        },
                        phase: tor_protocol::ConditionPhase::Active,
                        remaining_ticks: Some(60),
                        appearance: tor_protocol::EffectAppearance::StatusIndicator,
                        cue: tor_protocol::EffectCue::Status,
                        bear_trap: false,
                    })
            },
            |v| v.identify = Some(vec![]),
            |v| {
                v.actors
                    .push(view().actors.into_iter().find(|a| !a.is_self).unwrap())
            },
            |v| v.hud.personal.action = Some(tor_client_3d_model::PersonalAction::Queued),
            |v| v.shown.cursor.tick -= 100,
            |v| v.hud.hunger_warning = Some(tor_client_common::status::HungerWarning::Starving),
        ];
        for change in changes {
            let mut g = start();
            settled(&mut g, *change);
            assert!(g.rest.is_none() && g.next_rest(950).is_none());
        }
        let mut g = start();
        settled(&mut g, |_| {});
        assert!(g.next_rest(9000).is_none() && g.rest.is_none());
        let mut g = start();
        settled(&mut g, |_| {});
        assert!(matches!(
            g.act(Action::Step(Direction::East), 150),
            Effect::None
        ));
        assert!(g.ready && g.next_rest(905).is_none());
    }
}
