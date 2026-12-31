//! Universal 10-slot MMO hotbar (1-9, 0) and Right-Click active slot model.
//!
//! All slot contents are anchored to server-disclosed ability IDs or carried
//! `ItemTarget` handles. Missing/depleted entries remain visible as dimmed
//! placeholders rather than shifting other slots out of muscle memory.
use crate::{Ability, Carried, View};
use std::collections::BTreeSet;
use tor_protocol::{AbilityTargetKind, ItemTarget};

pub const HOTBAR_SLOTS: usize = 10;

/// What a hotbar slot or the Right-Click (RMB) active slot points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotbarEntry {
    /// A server-disclosed non-basic ability id (e.g. `"search"`, `"launch"`, `"throw"`).
    Ability(String),
    /// A carried consumable, wand, or portable light.
    Item(ItemTarget),
}

/// Live presentation state for one hotbar slot, resolved against the current `View`.
#[derive(Clone)]
pub enum ResolvedSlot<'a> {
    Empty,
    Ability { ability: &'a Ability, index: usize },
    UnavailableAbility { id: &'a str },
    Item { item: &'a Carried },
    DepletedItem { id: ItemTarget },
}

/// Session-local hotbar state. Never grants permissions; server admission remains authoritative.
#[derive(Clone, Debug, Default)]
pub struct Hotbar {
    pub slots: [Option<HotbarEntry>; HOTBAR_SLOTS],
    pub rmb: Option<HotbarEntry>,
    seeded_abilities: BTreeSet<String>,
}

impl Hotbar {
    /// Reset all bindings when starting a new game session.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Keycap label for slot index `0..10` (`"1"`..`"9"`, `"0"`).
    pub const fn key_label(index: usize) -> &'static str {
        match index {
            0 => "1",
            1 => "2",
            2 => "3",
            3 => "4",
            4 => "5",
            5 => "6",
            6 => "7",
            7 => "8",
            8 => "9",
            9 => "0",
            _ => "",
        }
    }

    /// Assign an entry to slot `0..10`. Returns `false` if `slot` is out of range.
    pub fn assign(&mut self, slot: usize, entry: HotbarEntry) -> bool {
        let Some(target) = self.slots.get_mut(slot) else {
            return false;
        };
        *target = Some(entry);
        true
    }

    /// Clear slot `0..10`.
    pub fn clear(&mut self, slot: usize) {
        if let Some(target) = self.slots.get_mut(slot) {
            *target = None;
        }
    }

    /// Swap two hotbar slots.
    pub fn swap(&mut self, a: usize, b: usize) {
        if a < HOTBAR_SLOTS && b < HOTBAR_SLOTS && a != b {
            self.slots.swap(a, b);
        }
    }

    /// Bind an entry to the Right-Click (RMB) active slot.
    pub fn bind_rmb(&mut self, entry: Option<HotbarEntry>) {
        self.rmb = entry;
    }

    /// Auto-seed newly disclosed core abilities into empty slots once per ability id,
    /// prioritizing Search, Launch, and Throw so new players immediately see them.
    pub fn reconcile(&mut self, view: &View) {
        let mut ordered: Vec<&Ability> = view.abilities.iter().collect();
        ordered.sort_by_key(|ability| ability_priority(ability));

        for ability in ordered {
            if self.seeded_abilities.contains(&ability.id) {
                continue;
            }
            let already_present = self
                .slots
                .iter()
                .any(|slot| matches!(slot, Some(HotbarEntry::Ability(id)) if id == &ability.id));
            self.seeded_abilities.insert(ability.id.clone());
            if already_present {
                continue;
            }
            if let Some(empty) = self.slots.iter_mut().find(|slot| slot.is_none()) {
                *empty = Some(HotbarEntry::Ability(ability.id.clone()));
            }
        }

        // Seed RMB once with the first directional projectile ability (or Search if none)
        // when RMB has never been set by the player.
        if self.rmb.is_none() {
            let preferred = view
                .abilities
                .iter()
                .find(|a| a.target == AbilityTargetKind::DirectionalProjectile)
                .or_else(|| view.abilities.iter().find(|a| is_search_ability(a)));
            if let Some(ability) = preferred {
                self.rmb = Some(HotbarEntry::Ability(ability.id.clone()));
            }
        }
    }

    /// Resolve a slot's entry against the current `View`.
    pub fn resolve<'a>(
        &'a self,
        view: &'a View,
        entry: Option<&'a HotbarEntry>,
    ) -> ResolvedSlot<'a> {
        match entry {
            None => ResolvedSlot::Empty,
            Some(HotbarEntry::Ability(id)) => {
                match view.abilities.iter().enumerate().find(|(_, a)| a.id == *id) {
                    Some((index, ability)) => ResolvedSlot::Ability { ability, index },
                    None => ResolvedSlot::UnavailableAbility { id: id.as_str() },
                }
            }
            Some(HotbarEntry::Item(id)) => {
                match view.inventory.iter().find(|item| item.id == *id) {
                    Some(item) => ResolvedSlot::Item { item },
                    None => ResolvedSlot::DepletedItem { id: *id },
                }
            }
        }
    }
}

/// Whether a disclosed ability is the Search ability (by id or lowercase label).
pub fn is_search_ability(ability: &Ability) -> bool {
    let id = ability.id.to_ascii_lowercase();
    let label = ability.label.to_ascii_lowercase();
    id == "search" || id.ends_with(".search") || id.ends_with(":search") || label == "search"
}

fn ability_priority(ability: &Ability) -> u8 {
    if is_search_ability(ability) {
        return 0;
    }
    let id = ability.id.to_ascii_lowercase();
    let label = ability.label.to_ascii_lowercase();
    if ability.target == AbilityTargetKind::DirectionalProjectile {
        if id.contains("launch") || label.contains("launch") || label.contains("fire") {
            return 1;
        }
        if id.contains("throw") || label.contains("throw") {
            return 2;
        }
        return 3;
    }
    4
}
