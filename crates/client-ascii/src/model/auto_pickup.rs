//! Live preferences are confirmed by the server. The editor owns only a draft.
use super::*;

const CLASSES: [(ItemClass, &str); MAX_AUTO_PICKUP_CATEGORIES] = [
    (ItemClass::Misc, "Miscellaneous"),
    (ItemClass::Amulet, "Amulets"),
    (ItemClass::Armor, "Armor"),
    (ItemClass::Coin, "Coins"),
    (ItemClass::Corpse, "Corpses"),
    (ItemClass::Food, "Food"),
    (ItemClass::Gem, "Gems"),
    (ItemClass::Potion, "Potions"),
    (ItemClass::Ring, "Rings"),
    (ItemClass::Scroll, "Scrolls"),
    (ItemClass::Spellbook, "Spellbooks"),
    (ItemClass::Tool, "Tools"),
    (ItemClass::Wand, "Wands"),
    (ItemClass::Weapon, "Weapons"),
];

fn all_classes() -> Vec<ItemClass> {
    CLASSES.map(|(class, _)| class).to_vec()
}

fn enabled(policy: &AutoPickupPolicy) -> bool {
    !policy.categories.is_empty() || policy.recover_own
}

pub struct PickupOptions {
    pub selected: usize,
    pub draft: AutoPickupPolicy,
}

impl PickupOptions {
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, bool)> + '_ {
        CLASSES
            .iter()
            .map(|(class, label)| (*label, self.draft.categories.contains(class)))
            .chain([("Recover my fired or thrown items", self.draft.recover_own)])
    }
}

impl App {
    pub fn pickup_applied(&mut self, policy: AutoPickupPolicy) {
        self.auto_pickup_on = enabled(&policy);
        if self.auto_pickup_on {
            self.pickup_filters = policy;
            self.status = "Auto-pickup ON. Press O to change filters.".into();
        } else {
            self.status = "Auto-pickup OFF. Press @ to restore filters.".into();
        }
    }

    fn saved_filters(&self) -> AutoPickupPolicy {
        if enabled(&self.pickup_filters) {
            self.pickup_filters.clone()
        } else {
            AutoPickupPolicy {
                categories: all_classes(),
                recover_own: false,
            }
        }
    }

    pub(super) fn auto_pickup_key(&mut self, key: Key) -> Effect {
        if !self.state.as_ref().is_some_and(ClientState::has_control) {
            self.status = "Acquire control before changing auto-pickup.".into();
            return Effect::None;
        }
        if key == Key::PickupOptions {
            self.pickup_options = Some(PickupOptions {
                selected: 0,
                draft: self.saved_filters(),
            });
            return Effect::None;
        }
        let policy = if self.auto_pickup_on {
            AutoPickupPolicy::default()
        } else {
            self.saved_filters()
        };
        self.send_pickup_policy(policy)
    }

    fn send_pickup_policy(&mut self, policy: AutoPickupPolicy) -> Effect {
        let Some(state) = self.state.as_ref().filter(|s| s.has_control()) else {
            self.status = "Acquire control before changing auto-pickup.".into();
            return Effect::None;
        };
        // Revision one is reserved for applying preferences on control acquisition.
        self.pickup_revision += 1;
        self.request(Request::SetAutoPickup {
            context: state.input_context(),
            branch: state.branch().clone(),
            revision: self.pickup_revision,
            policy,
        })
    }

    pub(super) fn pickup_options_input(&mut self, input: Input) -> Effect {
        let menu = self.pickup_options.as_mut().expect("open pickup options");
        let Input::Key { key } = input else {
            return Effect::None;
        };
        match key {
            Key::Up => menu.selected = menu.selected.saturating_sub(1),
            Key::Down => menu.selected = (menu.selected + 1).min(CLASSES.len()),
            Key::Tab => {
                if menu.draft.categories.len() == CLASSES.len() {
                    menu.draft.categories.clear();
                } else {
                    menu.draft.categories = all_classes();
                }
            }
            Key::Wait => {
                if let Some(&(class, _)) = CLASSES.get(menu.selected) {
                    let categories = &mut menu.draft.categories;
                    if categories.contains(&class) {
                        categories.retain(|c| *c != class);
                    } else {
                        categories.push(class);
                    }
                } else {
                    menu.draft.recover_own = !menu.draft.recover_own;
                }
            }
            Key::Enter => {
                let menu = self.pickup_options.take().unwrap();
                return self.send_pickup_policy(menu.draft);
            }
            Key::Escape => {
                self.pickup_options = None;
                self.status = "Auto-pickup unchanged.".into();
            }
            _ => {}
        }
        Effect::None
    }
}
