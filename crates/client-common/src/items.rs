//! Item choices derived solely from the current disclosed inventory and anatomy.
use std::borrow::Cow;
use tor_protocol::disclosed_item_name as disclosed_name;
pub use tor_protocol::disclosed_wear;
use tor_protocol::{
    Action, Direction, EquipmentSlot, IdentificationChoiceView, ItemTarget, ItemView, Observation,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemOperation {
    Equip,
    Wield,
    Unequip,
    Drink,
    Eat,
    Read,
    Zap,
    Ignite,
    Extinguish,
}

/// The first disclosed, matching socket used by the Wield shortcut. This
/// is not necessarily the anatomy's separate default attack source.
pub fn wield_socket(slots: &[EquipmentSlot], kind: &EquipmentSlot) -> Option<u16> {
    if !kind.requires_attack {
        return None;
    }
    slots
        .iter()
        .take(u64::BITS as usize)
        .position(|slot| slot.id == kind.id)
        .map(|slot| slot as u16)
}

/// Potential choices in disclosed inventory order. A choice may still be blocked
/// by occupied anatomy; selecting it lets the client explain the current refusal.
pub fn item_choices(
    view: &Observation,
    operation: ItemOperation,
) -> impl Iterator<Item = &ItemView> {
    view.inventory.iter().filter(move |item| {
        let Some(affordance) = view.interactions.as_ref().and_then(|interactions| {
            interactions
                .inventory
                .iter()
                .find(|candidate| candidate.item == item.id)
        }) else {
            return false;
        };
        match operation {
            ItemOperation::Equip => affordance.slot.is_some() && affordance.equipped_slot.is_none(),
            ItemOperation::Wield => {
                affordance.equipped_slot.is_none()
                    && affordance
                        .slot
                        .as_ref()
                        .is_some_and(|slot| slot.requires_attack)
            }
            ItemOperation::Unequip => affordance.equipped_slot.is_some(),
            ItemOperation::Drink => affordance.drinkable,
            ItemOperation::Eat => affordance.edible,
            ItemOperation::Read => affordance.readable,
            ItemOperation::Zap => affordance.zappable,
            ItemOperation::Ignite => affordance
                .portable_light
                .as_ref()
                .is_some_and(|light| light.ignitable),
            ItemOperation::Extinguish => affordance
                .portable_light
                .as_ref()
                .is_some_and(|light| light.extinguishable),
        }
    })
}
impl ItemOperation {
    pub fn verb(self) -> &'static str {
        match self {
            Self::Equip => "equip",
            Self::Wield => "wield",
            Self::Unequip => "remove",
            Self::Drink => "drink",
            Self::Eat => "eat",
            Self::Read => "read",
            Self::Zap => "zap",
            Self::Ignite => "ignite",
            Self::Extinguish => "extinguish",
        }
    }
}

/// Equip keeps the first free matching socket. Wield uses the first matching
/// weapon socket even if held; the server checks removal, fit, and timing
/// as one action. Neither chooses a destination using undisclosed facts.
pub fn item_action(
    view: &Observation,
    item: ItemTarget,
    operation: ItemOperation,
) -> Result<Action, String> {
    if !view.inventory.iter().any(|candidate| candidate.id == item) {
        return Err("You aren't carrying that item.".into());
    }
    let interactions = view
        .interactions
        .as_ref()
        .ok_or("That item has no usable interaction.")?;
    let affordance = interactions
        .inventory
        .iter()
        .find(|candidate| candidate.item == item)
        .ok_or("That item has no usable interaction.")?;
    match operation {
        ItemOperation::Ignite
            if affordance
                .portable_light
                .as_ref()
                .is_some_and(|light| light.ignitable) =>
        {
            Ok(Action::Ignite { item })
        }
        ItemOperation::Ignite => Err("You can't ignite that item now.".into()),
        ItemOperation::Extinguish
            if affordance
                .portable_light
                .as_ref()
                .is_some_and(|light| light.extinguishable) =>
        {
            Ok(Action::Extinguish { item })
        }
        ItemOperation::Extinguish => Err("You can't extinguish that item now.".into()),
        ItemOperation::Drink if affordance.drinkable && view.combat.is_some() => {
            Ok(Action::Drink { item })
        }
        ItemOperation::Drink => Err("You can't drink that item.".into()),
        ItemOperation::Eat if affordance.edible && view.combat.is_some() => {
            Ok(Action::Eat { item })
        }
        ItemOperation::Eat => Err("You can't eat that item.".into()),
        ItemOperation::Read if affordance.readable && view.combat.is_some() => {
            Ok(Action::Read { item })
        }
        ItemOperation::Read => Err("You can't read that item.".into()),
        ItemOperation::Zap if affordance.zappable && view.combat.is_some() => {
            match affordance.device_activation {
                Some(tor_protocol::DeviceActivation::SelfTarget) => Ok(Action::Zap {
                    item,
                    aim: tor_protocol::DeviceAim::SelfTarget {},
                }),
                Some(tor_protocol::DeviceActivation::DirectionOrSelf) => {
                    Err("Choose a direction or yourself to zap.".into())
                }
                Some(tor_protocol::DeviceActivation::Direction) => {
                    Err("Choose a direction to zap.".into())
                }
                None => Err("You can't zap that item.".into()),
            }
        }
        ItemOperation::Zap => Err("You can't zap that item.".into()),
        ItemOperation::Unequip if affordance.equipped_slot.is_some() => {
            Ok(Action::Unequip { item })
        }
        ItemOperation::Unequip => Err("That item isn't equipped.".into()),
        ItemOperation::Equip | ItemOperation::Wield => {
            if affordance.equipped_slot.is_some() {
                return Err("That item is already equipped.".into());
            }
            let kind = affordance
                .slot
                .as_ref()
                .ok_or("You can't equip that item.")?;
            let slot = if operation == ItemOperation::Wield {
                if !kind.requires_attack {
                    return Err("That item isn't wielded as a weapon.".into());
                }
                wield_socket(&interactions.slots, kind)
                    .ok_or("You have no matching weapon socket.")?
            } else {
                let occupied = interactions
                    .inventory
                    .iter()
                    .fold(0_u64, |slots, candidate| {
                        let bit = candidate
                            .equipped_slot
                            .and_then(|index| 1_u64.checked_shl(u32::from(index)))
                            .unwrap_or(0);
                        slots | bit
                    });
                interactions
                    .slots
                    .iter()
                    .enumerate()
                    .find_map(|(index, slot)| {
                        let index = u16::try_from(index).ok()?;
                        let free = 1_u64
                            .checked_shl(u32::from(index))
                            .is_some_and(|bit| occupied & bit == 0);
                        (slot.id == kind.id && free).then_some(index)
                    })
                    .ok_or("There is no free matching equipment slot. Remove an item first.")?
            };
            Ok(Action::Equip { item, slot })
        }
    }
}

/// Use only the disclosed device affordance. Unknown or empty charge counts must
/// never become an eligibility oracle; the backend owns paid no-op settlement.
pub fn zap_action(
    view: &Observation,
    item: ItemTarget,
    direction: Direction,
) -> Result<Action, String> {
    if view.combat.is_none()
        || !item_choices(view, ItemOperation::Zap).any(|candidate| candidate.id == item)
    {
        return Err("You can't zap that item.".into());
    }
    Ok(Action::Zap {
        item,
        aim: tor_protocol::DeviceAim::Direction { direction },
    })
}

/// Explicit self aim is offered only by the current disclosed capability.
pub fn zap_self_action(view: &Observation, item: ItemTarget) -> Result<Action, String> {
    if view.combat.is_none()
        || !item_choices(view, ItemOperation::Zap).any(|candidate| candidate.id == item)
    {
        return Err("You can't zap that item.".into());
    }
    let mode = view
        .interactions
        .as_ref()
        .and_then(|interactions| interactions.inventory.iter().find(|row| row.item == item))
        .and_then(|row| row.device_activation);
    if !matches!(
        mode,
        Some(
            tor_protocol::DeviceActivation::SelfTarget
                | tor_protocol::DeviceActivation::DirectionOrSelf
        )
    ) {
        return Err("That device does not offer self targeting.".into());
    }
    Ok(Action::Zap {
        item,
        aim: tor_protocol::DeviceAim::SelfTarget {},
    })
}

fn pending_identification(view: &Observation) -> Result<&IdentificationChoiceView, &'static str> {
    view.interactions
        .as_ref()
        .and_then(|interaction| interaction.identification.as_ref())
        .ok_or("There is no identification choice waiting.")
}

fn offered_identification_items<'a>(
    view: &'a Observation,
    pending: &'a IdentificationChoiceView,
) -> impl Iterator<Item = &'a ItemView> {
    view.inventory
        .iter()
        .filter(|item| pending.items.contains(&item.id) && pending.classes.contains(&item.class))
}

/// The carried candidates in the current server-offered choice. Clients
/// narrow this set by input; they do not infer which items can teach facts.
pub fn identification_items(
    view: &Observation,
) -> Result<impl Iterator<Item = &ItemView>, &'static str> {
    Ok(offered_identification_items(
        view,
        pending_identification(view)?,
    ))
}

/// Resolve or abandon the current paid owner choice using its exact opaque token.
pub fn identification_action(
    view: &Observation,
    item: Option<ItemTarget>,
) -> Result<Action, String> {
    let pending = pending_identification(view)?;
    if let Some(item) = item {
        if !offered_identification_items(view, pending).any(|candidate| candidate.id == item) {
            return Err("That item is not an available identification choice.".into());
        }
    }
    Ok(Action::Identify {
        choice: pending.choice.clone(),
        item,
    })
}

pub fn identification_prompt(view: &Observation) -> Option<String> {
    let items = identification_items(view)
        .ok()?
        .map(|item| {
            format!(
                "{} (#{})",
                label_with_charges(
                    display_item_name(item, None).into_owned(),
                    carried_charge_label(view, item.id)
                )
                .chars()
                .filter(|ch| !ch.is_control())
                .collect::<String>(),
                item.id
            )
        })
        .collect::<Vec<_>>();
    Some(format!("Choose an item to identify: {}. Use identify <item> or identify cancel. The scroll has already been used.", if items.is_empty() { "no eligible carried items".into() } else { items.join(", ") }))
}

/// Instance counts are displayed only when explicitly disclosed, never by type.
pub fn charges(view: &Observation, item: ItemTarget) -> Option<u16> {
    view.interactions
        .as_ref()?
        .inventory
        .iter()
        .find(|candidate| candidate.item == item)?
        .charges
}

/// Physical fuel facts come only from the controlled carried-item disclosure.
pub fn portable_light_details(view: &Observation, item: ItemTarget) -> Option<String> {
    let light = view
        .interactions
        .as_ref()?
        .inventory
        .iter()
        .find(|offer| offer.item == item)?
        .portable_light
        .as_ref()?;
    Some(format!(
        "{}; fuel: {} ticks",
        if light.lit { "lit" } else { "unlit" },
        light.remaining
    ))
}

/// Display only the owner's remembered instance facts, never inferred bonuses.
pub fn equipment_details(view: &Observation, item: ItemTarget) -> Option<String> {
    let offer = view
        .interactions
        .as_ref()?
        .inventory
        .iter()
        .find(|offer| offer.item == item)?;
    let mut parts = Vec::new();
    if let Some(light) = portable_light_details(view, item) {
        parts.push(light);
    }
    if let Some(known) = &offer.known_equipment {
        if let Some(attack) = &known.attack {
            parts.push(format!(
                "attack {:+}, damage enchantment {:+}",
                attack.bonus, attack.damage_enchantment
            ));
        }
        for modifier in &known.modifiers {
            parts.extend(crate::combat_diagnostics::trace_lines(modifier));
        }
    }
    if let Some(bonus) = &offer.known_projectile_bonus {
        parts.push(format!(
            "remembered projectile hit bonus {:+}, damage bonus {:+}",
            bonus.hit, bonus.damage
        ));
    }
    if let Some(cursed) = offer.known_cursed {
        parts.push(if cursed { "cursed" } else { "uncursed" }.into());
    }
    if let Some(protected) = offer.known_protected {
        parts.push(
            if protected {
                "rust protected"
            } else {
                "not rust protected"
            }
            .into(),
        );
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// A cosmetic name never falls back to the real object's hidden identity.
pub fn object_name(presentation: &tor_protocol::ObjectPresentation) -> &str {
    if !presentation.name.trim().is_empty() {
        &presentation.name
    } else {
        match presentation.kind {
            tor_protocol::ObjectPresentationKind::Item { .. } => "object",
            tor_protocol::ObjectPresentationKind::Stairs => "stairs",
        }
    }
}

pub fn ground_name(ground: &tor_protocol::GroundItemView) -> &str {
    ground
        .presentation
        .as_ref()
        .map_or(&ground.item.name, object_name)
}

/// Format the facts captured by an action, using the live item's naming rules.
pub fn captured_item_name(
    name: &str,
    knowledge: Option<tor_protocol::ItemKnowledge>,
) -> Cow<'_, str> {
    disclosed_name(name, knowledge.unwrap_or_default(), None)
}

/// The current label for a disclosed item instance. Keep matching user commands
/// against the original name/handle, and never derive a historical label here.
pub fn display_item_name(item: &ItemView, charges: Option<u16>) -> Cow<'_, str> {
    disclosed_name(&item.name, item.knowledge, charges)
}

/// The noun phrase for a ground item, separate from its charge annotation.
/// An illusion is rendered on its own terms, not with the real item's facts.
pub fn display_ground_name(ground: &tor_protocol::GroundItemView) -> Cow<'_, str> {
    if let Some(presentation) = &ground.presentation {
        Cow::Borrowed(object_name(presentation))
    } else {
        display_item_name(&ground.item, None)
    }
}

/// Look up the observer's last-known count for this disclosed physical row.
pub fn ground_charges(view: &Observation, ground: &tor_protocol::GroundItemView) -> Option<u16> {
    if ground.presentation.is_some() || !ground.item.identified {
        return None;
    }
    remembered_charges(view, ground.item.id)
}

fn remembered_charges(view: &Observation, item: ItemTarget) -> Option<u16> {
    let facts = &view.remembered_charge_facts;
    let index = facts.binary_search_by_key(&item, |fact| fact.item).ok()?;
    Some(facts[index].charges)
}

/// Presentation semantics only. The interaction offer stays separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChargeLabel {
    LastKnown(u16),
    Current(u16),
}

/// Both known and stale balances render as last known when the server supplies
/// the presentation fact. Retain the exact wording for legacy observations.
pub fn carried_charge_label(view: &Observation, item: ItemTarget) -> Option<ChargeLabel> {
    remembered_charges(view, item)
        .map(ChargeLabel::LastKnown)
        .or_else(|| charges(view, item).map(ChargeLabel::Current))
}

/// Annotate a rendered noun phrase after articles, quantities, and inflection.
pub fn label_with_charges(mut label: String, charges: Option<ChargeLabel>) -> String {
    use std::fmt::Write as _;
    match charges {
        Some(ChargeLabel::LastKnown(count)) => return with_last_known_charges(label, Some(count)),
        Some(ChargeLabel::Current(count)) => {
            let _ = write!(label, " [charges: {count}]");
        }
        None => {}
    }
    label
}

/// Phrase the observer's current carried item name without re-deriving knowledge.
pub fn carried_item_label(
    view: Option<&Observation>,
    item: &ItemView,
    phrase: impl FnOnce(&str) -> String,
) -> String {
    let label = display_item_name(item, None);
    label_with_charges(
        phrase(&label),
        view.and_then(|view| carried_charge_label(view, item.id)),
    )
}

/// Resolve an exact carried handle for display, not for lexing or admission.
pub fn carried_item_label_for(
    view: &Observation,
    target: ItemTarget,
    phrase: impl FnOnce(&str) -> String,
) -> Option<String> {
    view.inventory
        .iter()
        .find(|item| item.id == target)
        .map(|item| carried_item_label(Some(view), item, phrase))
}

/// Phrase the disclosed ground item before appending any exact remembered count.
pub fn ground_item_label(
    view: &Observation,
    ground: &tor_protocol::GroundItemView,
    phrase: impl FnOnce(&str) -> String,
) -> String {
    with_last_known_charges(
        phrase(&display_ground_name(ground)),
        ground_charges(view, ground),
    )
}

pub use tor_protocol::annotate_last_known_charges as with_last_known_charges;

pub fn map_item_name(item: &tor_protocol::MapItemAppearance) -> Cow<'_, str> {
    if let Some(presentation) = &item.presentation {
        return Cow::Borrowed(object_name(presentation));
    }
    disclosed_name(&item.name, item.knowledge, None)
}

/// Cell targeting retains the same disclosed device admission and never guesses
/// its hidden activation effect or remaining charges.
pub fn zap_cell_action(
    view: &Observation,
    item: ItemTarget,
    offset: [i32; 3],
) -> Result<Action, String> {
    zap_action(view, item, Direction::North)?;
    crate::abilities::validate_cell_aim(view, offset)?;
    Ok(Action::Zap {
        item,
        aim: tor_protocol::DeviceAim::Cell { offset },
    })
}

#[cfg(test)]
mod name_tests {
    use super::*;
    use tor_protocol::{BucStatus, ItemKnowledge};

    #[test]
    fn labels_distinguish_unknown_and_known_zero() {
        let mut knowledge = ItemKnowledge::default();
        assert!(matches!(
            disclosed_name("mace", knowledge, None),
            Cow::Borrowed("mace")
        ));
        knowledge.enchantments.hit = Some(0);
        knowledge.enchantments.damage = Some(0);
        assert_eq!(disclosed_name("mace", knowledge, None), "+0 mace");
        assert_eq!(
            disclosed_name("staff", ItemKnowledge::default(), Some(0)),
            "staff [charges: 0]"
        );
    }

    #[test]
    fn names_show_differing_disclosed_values_without_inventing_a_pair() {
        let mut knowledge = ItemKnowledge::default();
        knowledge.enchantments.hit = Some(2);
        assert_eq!(disclosed_name("mace", knowledge, None), "+2 hit mace");
        knowledge.enchantments.damage = Some(-1);
        assert_eq!(
            disclosed_name("mace", knowledge, None),
            "+2 hit -1 damage mace"
        );
    }

    #[test]
    fn condition_and_curse_precede_signed_armor_bonus() {
        let mut knowledge = ItemKnowledge {
            buc: BucStatus::Uncursed,
            ..ItemKnowledge::default()
        };
        knowledge.condition.corrosion = Some(2);
        knowledge.enchantments.armor = Some(2);
        assert_eq!(
            disclosed_name("scale mail", knowledge, None),
            "uncursed rusted +2 scale mail"
        );
        let cursed = ItemKnowledge {
            buc: BucStatus::Cursed,
            ..ItemKnowledge::default()
        };
        assert_eq!(disclosed_name("ring", cursed, None), "cursed ring");
    }
}
