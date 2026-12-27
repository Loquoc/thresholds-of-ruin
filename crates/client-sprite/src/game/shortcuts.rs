//! Two explicit bindings into the existing graphical hotbar. Slots are local
//! to control of one character. A shortcut never stores a target or command.
use super::{Action, Game, Page, View};
use tor_client_3d_model::{Hotbar, HotbarEntry, ResolvedSlot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    One,
    Two,
}

impl Slot {
    pub(crate) const BOTH: [Self; 2] = [Self::One, Self::Two];

    pub(crate) fn key(self) -> &'static str {
        Hotbar::key_label(self as usize)
    }
}

impl Page {
    pub(super) fn edits_shortcuts(self) -> bool {
        matches!(
            self,
            Self::Shortcuts | Self::Assign(_) | Self::AssignItem(_) | Self::AssignSkill(_)
        )
    }
}

impl Game {
    pub(crate) fn can_edit_shortcuts(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|v| v.has_control && v.identify.is_none() && v.picture_current)
    }

    pub(crate) fn shortcut<'a>(&'a self, v: &'a View, slot: Slot) -> ResolvedSlot<'a> {
        self.shortcuts
            .resolve(v, self.shortcuts.slots[slot as usize].as_ref())
    }

    pub(super) fn bind(&mut self, slot: Slot, entry: Option<HotbarEntry>) {
        let Some(v) = self.view.as_deref().filter(|_| self.can_edit_shortcuts()) else {
            return;
        };
        let current = match (self.page, self.shortcuts.resolve(v, entry.as_ref())) {
            (Page::AssignItem(i), ResolvedSlot::Item { item }) if item.quantity > 0 => i,
            (Page::AssignSkill(i), ResolvedSlot::Ability { .. }) => i,
            (Page::Assign(i), ResolvedSlot::Empty) => i,
            _ => return,
        };
        if slot != current {
            return;
        }
        if let Some(entry) = entry {
            self.shortcuts.assign(slot as usize, entry);
        } else {
            self.shortcuts.clear(slot as usize);
        }
        self.open(Page::Shortcuts);
    }

    /// Recheck on dispatch as well as when drawing. Taking a shortcut must
    /// still visit the same supplies, projectile and targeting choices.
    pub(crate) fn shortcut_action(&self, slot: Slot) -> Option<Action> {
        let v = self.view.as_deref()?;
        if self.page != Page::Field
            || !self.ready
            || !self.can_edit_shortcuts()
            || !v.can_act
            || self.finished()
            || self.aim.is_some()
            || self.shot.is_some()
            || self.rest.is_some()
            || self.waiting.is_some()
            || self.swap.is_some()
            || self.fetch.is_some()
        {
            return None;
        }
        match self.shortcut(v, slot) {
            ResolvedSlot::Item { item } if item.quantity > 0 => {
                Some(Action::Open(Page::Item(item.id)))
            }
            ResolvedSlot::Ability { ability, .. } if ability.cooldown_remaining == 0 => {
                Some(Action::Ability(ability.id.clone()))
            }
            _ => None,
        }
    }
}
