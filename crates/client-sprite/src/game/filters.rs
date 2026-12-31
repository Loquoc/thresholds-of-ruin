//! Live preferences change only after a correlated acknowledgement.
//! They do not belong to a save. A new controller starts with an empty set.
use super::{Cmd, Effect, Game, Input, Page, View};
use tor_client_3d_model::ItemModel;
use tor_protocol::{AutoPickupPolicy, ItemClass, MAX_AUTO_PICKUP_CATEGORIES};

pub(crate) const GROUPS: [(ItemClass, ItemModel, &str); MAX_AUTO_PICKUP_CATEGORIES] = [
    (ItemClass::Coin, ItemModel::Coins, "Coins"),
    (ItemClass::Food, ItemModel::Ration, "Food"),
    (ItemClass::Potion, ItemModel::Potion, "Potions"),
    (ItemClass::Scroll, ItemModel::Scroll, "Scrolls"),
    (ItemClass::Weapon, ItemModel::LongSword, "Weapons"),
    (ItemClass::Armor, ItemModel::RingMail, "Armor"),
    (ItemClass::Ring, ItemModel::Ring, "Rings"),
    (ItemClass::Amulet, ItemModel::Amulet, "Amulets"),
    (ItemClass::Wand, ItemModel::Wand, "Wands"),
    (ItemClass::Spellbook, ItemModel::Spellbook, "Spellbooks"),
    (ItemClass::Tool, ItemModel::Pick, "Tools"),
    (ItemClass::Gem, ItemModel::Gem, "Gems"),
    (ItemClass::Corpse, ItemModel::Corpse, "Corpses"),
    (ItemClass::Misc, ItemModel::Pouch, "Miscellaneous"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Category(ItemClass),
    OwnShots,
    All,
    Clear,
    Apply,
}

#[derive(Default)]
pub struct Filters {
    pub(crate) draft: AutoPickupPolicy,
    pub(crate) waiting: bool,
    confirmed: AutoPickupPolicy,
    uncertain: bool,
    revision: u64,
}

impl Filters {
    pub(crate) fn label(&self) -> &'static str {
        if self.uncertain {
            "Auto-pickup · Check settings"
        } else if self.confirmed.recover_own || !self.confirmed.categories.is_empty() {
            "Auto-pickup · On"
        } else {
            "Auto-pickup · Off"
        }
    }

    pub(crate) fn changed(&self) -> bool {
        self.uncertain || self.draft != self.confirmed
    }

    pub(super) fn observe(&mut self, old: &View, v: &View) {
        if old.has_control != v.has_control
            || old.shown.actor != v.shown.actor
            || old.context != v.context
            || old.branch != v.branch
        {
            // A stream repair need not end control. Don't report a previous
            // preference as either on or off until the player can confirm it.
            *self = Self {
                revision: self.revision,
                uncertain: old.has_control
                    && v.has_control
                    && old.shown.actor == v.shown.actor
                    && (self.waiting
                        || self.uncertain
                        || self.confirmed != AutoPickupPolicy::default()),
                ..Self::default()
            };
        }
    }
}

impl Game {
    pub(super) fn edit_filters(&mut self) {
        if self.page == Page::Pause
            && self.ready
            && self.view.as_ref().is_some_and(|v| v.has_control)
        {
            self.filters.draft.clone_from(&self.filters.confirmed);
            self.notice = None;
            self.open(Page::AutoPickup);
        }
    }

    pub(super) fn filter(&mut self, action: Filter) -> Effect {
        let Some(v) = self.view.as_deref().filter(|v| v.has_control) else {
            return Effect::None;
        };
        let f = &mut self.filters;
        if self.page != Page::AutoPickup || f.waiting || !self.ready {
            return Effect::None;
        }
        let draft = &mut f.draft;
        match action {
            Filter::Category(class) => {
                if draft.categories.contains(&class) {
                    draft.categories.retain(|c| *c != class);
                } else {
                    draft.categories.push(class);
                    // Selection order must not change the meaning of "Apply".
                    draft.categories.sort_unstable();
                }
            }
            Filter::OwnShots => draft.recover_own = !draft.recover_own,
            Filter::All => {
                draft.categories = GROUPS.map(|(class, ..)| class).to_vec();
                draft.categories.sort_unstable();
            }
            Filter::Clear => *draft = AutoPickupPolicy::default(),
            Filter::Apply => {
                if !f.changed() {
                    return Effect::None;
                }
                let Some(revision) = f.revision.checked_add(1) else {
                    return Effect::None;
                };
                f.revision = revision;
                f.waiting = true;
                self.ready = false;
                return Effect::Send(Box::new(Input {
                    shown: v.shown.clone(),
                    command: Cmd::AutoPickup {
                        revision,
                        policy: f.draft.clone(),
                    },
                }));
            }
        }
        Effect::None
    }

    pub fn pickup_reply(&mut self, revision: u64, applied: Option<bool>, now: u64) {
        let f = &mut self.filters;
        if !f.waiting || revision != f.revision {
            return;
        }
        f.waiting = false;
        match applied {
            Some(true) => {
                f.confirmed.clone_from(&f.draft);
                f.uncertain = false;
                self.notice = None;
                if self.page == Page::AutoPickup {
                    self.open(Page::Pause);
                }
            }
            Some(false) => self.tell("Couldn't change auto-pickup. Review your choices.", now),
            None => {
                f.uncertain = true;
                self.tell(
                    "Auto-pickup couldn't be confirmed. Check your choices.",
                    now,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;

    fn editor() -> Game {
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(crate::tests::view()), 0);
        g.open(Page::Pause);
        assert!(matches!(
            g.act(Action::Open(Page::AutoPickup), 1),
            Effect::None
        ));
        assert_eq!(g.page, Page::AutoPickup);
        g
    }

    fn edit(g: &mut Game, choice: Filter) {
        assert!(matches!(g.act(Action::Filter(choice), 2), Effect::None));
    }

    fn submit(g: &mut Game) -> (u64, AutoPickupPolicy) {
        let Effect::Send(input) = g.act(Action::Filter(Filter::Apply), 3) else {
            panic!()
        };
        assert_eq!(input.shown, g.view.as_ref().unwrap().shown);
        assert!(g.filters.waiting && !g.ready);
        let Cmd::AutoPickup { revision, policy } = input.command else {
            panic!()
        };
        (revision, policy)
    }

    #[test]
    fn a_local_draft_can_be_cancelled_and_shots_can_be_recovered_alone() {
        let mut g = editor();
        edit(&mut g, Filter::Apply);
        edit(&mut g, Filter::All);
        let mut classes = g.filters.draft.categories.clone();
        classes.dedup();
        assert_eq!(classes.len(), MAX_AUTO_PICKUP_CATEGORIES);
        assert!(!g.filters.draft.recover_own);
        g.act(Action::Back, 3);
        assert_eq!(g.page, Page::Pause);
        g.act(Action::Open(Page::AutoPickup), 4);
        assert_eq!(g.filters.draft, AutoPickupPolicy::default());
        edit(&mut g, Filter::OwnShots);
        let (id, choice) = submit(&mut g);
        assert!(choice.categories.is_empty() && choice.recover_own);
        edit(&mut g, Filter::Apply);
        edit(&mut g, Filter::Clear);
        g.act(Action::Back, 5);
        g.pickup_reply(id + 1, Some(true), 6);
        assert_eq!(g.page, Page::AutoPickup);
        assert_eq!(g.filters.label(), "Auto-pickup · Off");
        g.pickup_reply(id, Some(true), 7);
        g.finish_input(8);
        assert_eq!(g.filters.confirmed, choice);
        assert_eq!(g.page, Page::Pause);
        g.act(Action::Open(Page::AutoPickup), 9);
        edit(&mut g, Filter::Clear);
        let (next, off) = submit(&mut g);
        assert!(next > id);
        assert_eq!(off, AutoPickupPolicy::default());
        g.pickup_reply(next, Some(false), 10);
        g.finish_input(11);
        assert_eq!(g.filters.confirmed, choice);
        let (again, _) = submit(&mut g);
        g.pickup_reply(again, Some(true), 12);
        assert_eq!(g.filters.label(), "Auto-pickup · Off");
    }

    #[test]
    fn a_lost_receipt_requires_an_explicit_choice_and_control_loss_discards_it() {
        let mut g = editor();
        edit(&mut g, Filter::Category(ItemClass::Food));
        edit(&mut g, Filter::Category(ItemClass::Gem));
        edit(&mut g, Filter::Category(ItemClass::Gem));
        let (id, choice) = submit(&mut g);
        assert_eq!(choice.categories, [ItemClass::Food]);
        g.pickup_reply(id, None, 4);
        g.finish_input(5);
        assert!(g.filters.uncertain);
        edit(&mut g, Filter::Clear);
        let (next, _) = submit(&mut g);
        assert!(next > id);
        let mut v = crate::tests::view();
        v.has_control = false;
        g.receive(Box::new(v), 6);
        g.pickup_reply(next, Some(true), 7);
        g.finish_input(8);
        g.act(Action::Open(Page::AutoPickup), 9);
        assert_ne!(g.page, Page::AutoPickup);
        edit(&mut g, Filter::Apply);
        assert_eq!(g.filters.label(), "Auto-pickup · Off");
    }

    #[test]
    fn a_stale_editor_or_readiness_alone_cannot_apply_a_filter() {
        let mut g = editor();
        edit(&mut g, Filter::All);
        let mut next = crate::tests::view();
        next.shown.input.readiness_revision += 1;
        g.receive(Box::new(next), 2);
        assert_eq!(g.page, Page::Pause);
        edit(&mut g, Filter::Apply);
        g.act(Action::Open(Page::AutoPickup), 3);
        edit(&mut g, Filter::Category(ItemClass::Potion));
        let (id, _) = submit(&mut g);
        g.finish_input(4);
        g.pickup_reply(id, Some(true), 5);
        assert_eq!(g.filters.label(), "Auto-pickup · Off");
    }
}
