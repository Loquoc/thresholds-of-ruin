//! A live ending plays once. Opening a finished save only shows its record.
use super::*;

// A reported ability can affect the player without causing damage. Describe
// the last exchange only, with the same names the player could already see.
fn exchange(before: &View, after: &View) -> Option<String> {
    use tor_client_3d_model::Happening;

    let own = before.actors.iter().find(|a| a.is_self)?.id;
    let (source, ability) = after.events.iter().rev().find_map(|event| match event {
        Happening::Ability {
            caster,
            target: Some(target),
            name,
            ..
        } if *target == own && *caster != Some(own) && event.is_applied() => {
            Some((*caster, name.trim()))
        }
        _ => None,
    })?;
    let source = source?;
    let actor = after
        .actors
        .iter()
        .chain(&before.actors)
        .find(|a| a.id == source && !a.is_self && !a.name.trim().is_empty())?;
    (!ability.is_empty()).then(|| format!("{} used {ability} on you.", capital(actor.name.trim())))
}

impl Game {
    pub fn finished(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.hud.finished())
    }

    pub(super) fn observe_ending(&mut self, v: &View, now: u64) -> bool {
        let previous = self.view.as_ref().filter(|o| {
            o.context == v.context && o.branch == v.branch && o.shown.actor == v.shown.actor
        });
        if !v.hud.finished() {
            let won = v.hud.victorious && previous.is_none_or(|o| !o.hud.victorious);
            self.last_exchange = None;
            if self.finished() {
                self.open(Page::Field);
            }
            if won {
                self.tell("Victory! Your adventure continues.", now);
            }
            return false;
        }
        if previous.is_some_and(|o| {
            o.hud.finished() && o.hud.dead == v.hud.dead && o.hud.victorious == v.hud.victorious
        }) {
            // A late picture must not restart the animation or close the journal.
            return true;
        }
        let live = previous.is_some_and(|o| !o.hud.finished());
        self.last_exchange = previous
            .filter(|_| live && v.hud.dead)
            .and_then(|before| exchange(before, v));
        self.pan = (0, 0);
        self.swap = None;
        self.shot = None;
        self.notice = None;
        self.open(if live { Page::Finale(None) } else { Page::End });
        true
    }

    // A held step or a tap on a newly fallen enemy must not start another
    // action. Inspection and the journal's read-only charts remain available.
    pub(super) fn review_action(&self, action: &Action) -> bool {
        match action {
            Action::Open(
                Page::End
                | Page::Field
                | Page::Journal
                | Page::PlaneSight
                | Page::Entries
                | Page::Places
                | Page::Map
                | Page::Stairs
                | Page::Inspect(_)
                | Page::Ground(..),
            )
            | Action::Back
            | Action::PageBy(_)
            | Action::Leave(_)
            | Action::ReadChart(_) => true,
            Action::Step(_) | Action::Cell(..) => matches!(self.page, Page::Field | Page::Map),
            Action::Zoom(_) | Action::Center => matches!(self.page, Page::Field | Page::Map),
            _ => false,
        }
    }
}
