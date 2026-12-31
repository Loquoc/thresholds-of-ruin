//! Choose exact sources locally after aiming. Only the connection owner turns
//! those choices into an action, against the same picture and live authority.
use tor_client_3d_model::{Ability, AbilityTarget, Cmd, View};
use tor_protocol::{ItemTarget, ReplyContext, MAX_SUPPLY_FRAGMENTS};

pub struct PendingSkill {
    shown: ReplyContext,
    id: String,
    pub(crate) target: AbilityTarget,
    selected: Vec<ItemTarget>,
}

impl PendingSkill {
    pub(super) fn start(v: &View, command: &Cmd) -> Option<Self> {
        let Cmd::Ability(id, target) = command else {
            return None;
        };
        let pending = Self {
            shown: v.shown.clone(),
            id: id.clone(),
            target: *target,
            selected: Vec::new(),
        };
        pending.ability(v)?;
        Some(pending)
    }

    pub(crate) fn ability<'a>(&self, v: &'a View) -> Option<&'a Ability> {
        if !v.has_control || self.shown != v.shown {
            return None;
        }
        let a = v
            .abilities
            .iter()
            .find(|a| a.id == self.id && a.cooldown_remaining == 0 && !a.supply_costs.is_empty())?;
        if let AbilityTarget::Actor(id) = self.target {
            if !a.accepts_actor(id) || !v.actors.iter().any(|actor| actor.id == id) {
                return None;
            }
        }
        self.selected
            .iter()
            .all(|id| a.supplies.iter().any(|row| row.item == *id))
            .then_some(a)
    }

    pub(crate) fn selected(&self, item: ItemTarget) -> bool {
        self.selected.contains(&item)
    }

    pub(crate) fn automatic(&self) -> bool {
        self.selected.is_empty()
    }

    pub(super) fn toggle(&mut self, v: &View, item: ItemTarget) {
        let Some(a) = self.ability(v) else { return };
        if let Some(index) = self.selected.iter().position(|id| *id == item) {
            self.selected.remove(index);
            return;
        }
        let Some(row) = a.supplies.iter().find(|row| row.item == item) else {
            return;
        };
        let units = a.supply_costs[usize::from(row.cost_ordinal)].quantity;
        let same_cost = |id: &ItemTarget| {
            a.supplies
                .iter()
                .any(|r| r.item == *id && r.cost_ordinal == row.cost_ordinal)
        };
        // A one-unit cost works like a radio button. For larger costs each
        // chosen stack must be able to contribute at least one physical unit.
        if units == 1 {
            self.selected.retain(|id| !same_cost(id));
        } else if self.selected.iter().filter(|id| same_cost(id)).count() as u64 >= units {
            return;
        }
        if self.selected.len() < MAX_SUPPLY_FRAGMENTS {
            self.selected.push(item);
        }
    }

    /// These are physical quantities only. Other actors might already have
    /// reserved some units, so the server can still decline the attempt.
    pub(crate) fn missing<'a>(&self, a: &'a Ability) -> Option<(u64, &'a str)> {
        a.supply_costs.iter().enumerate().find_map(|(index, cost)| {
            let selected = a
                .supplies
                .iter()
                .filter(|row| usize::from(row.cost_ordinal) == index && self.selected(row.item))
                .fold(0u64, |n, row| n.saturating_add(row.quantity));
            let missing = cost.quantity.saturating_sub(selected);
            (missing != 0).then_some((missing, cost.name.as_str()))
        })
    }

    pub(super) fn confirm(&self, v: &View, automatic: bool) -> Option<Cmd> {
        let a = self.ability(v)?;
        if automatic != self.automatic() {
            return None;
        }
        if automatic {
            return (!v.inventory.is_empty()).then(|| Cmd::Ability(self.id.clone(), self.target));
        }
        self.missing(a)
            .is_none()
            .then(|| Cmd::AbilityWithSupplies(self.id.clone(), self.target, self.selected.clone()))
    }
}
