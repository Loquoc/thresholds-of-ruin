//! Dynamic ability affordances from the server-disclosed personal catalog.
use tor_protocol::{
    AbilityInvocation, AbilityTargetKind, AbilityView, Action, ActorTarget, ItemTarget,
    Observation, SelectedSupply, SupplyAccess, SupplySelection, MAX_SUPPLY_FRAGMENTS,
};
pub fn available(view: &Observation) -> &[AbilityView] {
    view.combat
        .as_ref()
        .and_then(|combat| combat.own_stats.as_ref())
        .map_or(&[], |stats| &stats.abilities)
}
pub fn choices(view: &Observation) -> Vec<AbilityView> {
    available(view)
        .iter()
        .filter(|ability| !ability.basic_attack)
        .cloned()
        .collect()
}
pub fn basic_action(view: &Observation, target: ActorTarget) -> Result<Action, String> {
    basic_action_with_weapon(view, target, tor_protocol::WeaponSelection::Default)
}
pub fn basic_action_with_weapon(
    view: &Observation,
    target: ActorTarget,
    weapon: tor_protocol::WeaponSelection,
) -> Result<Action, String> {
    let ability = available(view)
        .iter()
        .find(|a| a.basic_attack)
        .ok_or("You don't have a basic attack.")?;
    invocation_action(
        view,
        &ability.id,
        AbilityInvocation {
            aim: tor_protocol::AbilityAim::ActorTarget { target },
            weapon,
        },
        SupplySelection::Carried,
    )
}
pub fn action(view: &Observation, id: &str, target: ActorTarget) -> Result<Action, String> {
    action_with_supplies(view, id, target, SupplySelection::Carried)
}
pub fn action_with_supplies(
    view: &Observation,
    id: &str,
    target: ActorTarget,
    supplies: SupplySelection,
) -> Result<Action, String> {
    invocation_action(
        view,
        id,
        tor_protocol::AbilityInvocation {
            aim: tor_protocol::AbilityAim::ActorTarget { target },
            weapon: tor_protocol::WeaponSelection::Default,
        },
        supplies,
    )
}
pub fn invocation_action(
    view: &Observation,
    id: &str,
    invocation: AbilityInvocation,
    supplies: SupplySelection,
) -> Result<Action, String> {
    let ability = available(view)
        .iter()
        .find(|ability| ability.id == id)
        .ok_or_else(|| format!("You don't have {id}."))?;
    if ability.target_kind == AbilityTargetKind::DirectionalProjectile {
        let (tor_protocol::AbilityAim::DirectionalProjectile { delivery, .. }
        | tor_protocol::AbilityAim::CellProjectile { delivery, .. }) = invocation.aim
        else {
            return Err("Choose an exact projectile delivery and direction.".into());
        };
        if invocation.weapon != tor_protocol::WeaponSelection::Default
            || supplies != SupplySelection::Carried
        {
            return Err("Projectile delivery owns its source; use carried supplies and the default outer weapon selector.".into());
        }
        crate::projectiles::validate_delivery(view, delivery)?;
    } else if matches!(
        invocation.aim,
        tor_protocol::AbilityAim::DirectionalProjectile { .. }
            | tor_protocol::AbilityAim::CellProjectile { .. }
    ) {
        return Err("That ability does not select a projectile.".into());
    }
    match invocation.aim {
        tor_protocol::AbilityAim::ActorTarget { target }
            if !target_eligible(view, ability, target) =>
        {
            return Err("That creature is not a valid visible target.".into());
        }
        tor_protocol::AbilityAim::SelfStep { .. }
            if ability.target_kind != AbilityTargetKind::SelfStep =>
        {
            return Err("That ability does not select a step.".into());
        }
        tor_protocol::AbilityAim::DirectionalRay { .. }
        | tor_protocol::AbilityAim::CellRay { .. }
            if ability.target_kind != AbilityTargetKind::DirectionalRay =>
        {
            return Err("That ability does not select a ray direction.".into());
        }
        _ => {}
    }
    if let tor_protocol::AbilityAim::CellRay { offset }
    | tor_protocol::AbilityAim::CellProjectile { offset, .. } = invocation.aim
    {
        validate_cell_aim(view, offset)?;
    }
    if invocation.weapon != tor_protocol::WeaponSelection::Default && !ability.weapon_selection {
        return Err("That ability does not select a weapon.".into());
    }
    crate::weapons::validate(view, invocation.weapon)?;
    if !supplies.valid() {
        return Err("Choose valid exact supplies.".into());
    }
    if let SupplySelection::Explicit { items } = &supplies {
        let selected = selection_from_items(
            view,
            ability,
            &items.iter().map(|row| row.item).collect::<Vec<_>>(),
        )?;
        if selected != supplies {
            return Err("Those supplies do not match the ability's costs.".into());
        }
    }
    Ok(Action::UseAbility {
        id: id.into(),
        invocation,
        supplies,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct SupplyCandidate {
    pub cost_ordinal: u8,
    pub item: ItemTarget,
    /// Bare disclosed name for text matching, not the rendered row.
    pub name: String,
    pub quantity: u64,
    pub carried: bool,
    #[serde(skip)]
    label: String,
}
impl SupplyCandidate {
    /// Presentation captured from the same observation as the exact operands.
    pub fn label(&self) -> &str {
        &self.label
    }
}
/// Only observed capability and contact facts are eligible; physical quantities
/// do not reveal private holds or promise that admission will succeed.
pub fn supply_candidates(view: &Observation, ability: &AbilityView) -> Vec<SupplyCandidate> {
    supply_candidates_for_costs(view, &ability.supply_costs)
}
/// Shared finite-supply selection also serves ordinary respec, without
/// fabricating an ability or reconstructing undisclosed held quantities.
pub fn supply_candidates_for_costs(
    view: &Observation,
    costs: &[tor_protocol::AbilitySupplyCost],
) -> Vec<SupplyCandidate> {
    let mut seen = std::collections::BTreeSet::new();
    let mut values = Vec::new();
    for (item, ground) in view.inventory.iter().map(|item| (item, None)).chain(
        view.ground_items
            .iter()
            .filter(|ground| ground.supply_reachable)
            .map(|ground| (&ground.item, Some(ground))),
    ) {
        let Some(supply) = item.known_supply.as_ref().filter(|_| item.identified) else {
            continue;
        };
        if !seen.insert(item.id) {
            continue;
        }
        let carried = ground.is_none();
        if let Some((ordinal, _)) = costs.iter().enumerate().find(|(_, cost)| {
            cost.supply == supply.id
                && (carried || cost.access == SupplyAccess::CarriedOrGroundTouch)
        }) {
            let (name, label) = if let Some(ground) = ground {
                (
                    crate::items::ground_name(ground),
                    crate::items::ground_item_label(view, ground, str::to_owned),
                )
            } else {
                (
                    item.name.as_str(),
                    crate::items::carried_item_label(Some(view), item, str::to_owned),
                )
            };
            values.push(SupplyCandidate {
                cost_ordinal: ordinal as u8,
                item: item.id,
                name: name.to_owned(),
                quantity: item.quantity,
                carried,
                label,
            });
        }
    }
    values.sort_by_key(|row| (row.cost_ordinal, row.item));
    values
}
pub fn selection_from_items(
    view: &Observation,
    ability: &AbilityView,
    items: &[ItemTarget],
) -> Result<SupplySelection, String> {
    selection_from_items_for_costs(view, &ability.supply_costs, items)
}
pub fn selection_from_items_for_costs(
    view: &Observation,
    costs: &[tor_protocol::AbilitySupplyCost],
    items: &[ItemTarget],
) -> Result<SupplySelection, String> {
    if items.is_empty() || items.len() > MAX_SUPPLY_FRAGMENTS {
        return Err(format!(
            "Choose between 1 and {MAX_SUPPLY_FRAGMENTS} exact supplies."
        ));
    }
    let candidates = supply_candidates_for_costs(view, costs);
    let mut totals = vec![0_u64; costs.len()];
    let mut counts = vec![0_u64; costs.len()];
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        if !seen.insert(*item) {
            return Err("Choose each supply only once.".into());
        }
        let candidate = candidates
            .iter()
            .find(|row| row.item == *item)
            .ok_or("That supply is not a known accessible source for this ability.")?;
        totals[usize::from(candidate.cost_ordinal)] =
            totals[usize::from(candidate.cost_ordinal)].saturating_add(candidate.quantity);
        counts[usize::from(candidate.cost_ordinal)] += 1;
        rows.push(SelectedSupply {
            cost_ordinal: candidate.cost_ordinal,
            item: *item,
        });
    }
    if costs
        .iter()
        .zip(totals)
        .any(|(cost, quantity)| quantity < cost.quantity)
    {
        return Err("Choose enough physical supplies for every cost.".into());
    }
    // Each accepted exact source contributes at least one unit. Do not infer
    // further surplus from physical stack sizes: private holds may reduce them.
    if costs
        .iter()
        .zip(counts)
        .any(|(cost, count)| count > cost.quantity)
    {
        return Err("Choose no more exact sources than the required supply units.".into());
    }
    rows.sort();
    Ok(SupplySelection::Explicit { items: rows })
}
/// Scripted and adventure inputs share a small optional exact-source clause.
pub fn split_supply_clause(text: &str) -> Result<(&str, Option<&str>), String> {
    let lower = text.to_ascii_lowercase();
    let split = if lower.starts_with("using ") {
        Some(("", &text[6..]))
    } else {
        lower
            .find(" using ")
            .map(|index| (&text[..index], &text[index + 7..]))
    };
    match split {
        Some((target, supplies)) if !supplies.trim().is_empty() => {
            Ok((target.trim(), Some(supplies.trim())))
        }
        Some(_) => Err("Name the supplies after 'using'.".into()),
        None if lower.trim() == "using" || lower.trim_end().ends_with(" using") => {
            Err("Name the supplies after 'using'.".into())
        }
        None => Ok((text.trim(), None)),
    }
}
pub fn selection_from_text(
    view: &Observation,
    ability: &AbilityView,
    text: &str,
) -> Result<SupplySelection, String> {
    selection_from_text_for_costs(view, &ability.supply_costs, text)
}
pub fn selection_from_text_for_costs(
    view: &Observation,
    costs: &[tor_protocol::AbilitySupplyCost],
    text: &str,
) -> Result<SupplySelection, String> {
    if text.trim().eq_ignore_ascii_case("carried") {
        return Ok(SupplySelection::Carried);
    }
    let candidates = supply_candidates_for_costs(view, costs);
    let mut selected = Vec::new();
    for phrase in text.split(',') {
        let phrase = phrase.trim();
        if phrase.is_empty() {
            return Err("Name each exact supply, separated by commas.".into());
        }
        let opaque = phrase
            .strip_prefix('#')
            .and_then(|s| s.parse::<ItemTarget>().ok());
        let exact: Vec<_> = candidates
            .iter()
            .filter(|row| row.name.eq_ignore_ascii_case(phrase) || opaque == Some(row.item))
            .collect();
        let found = if exact.is_empty() {
            candidates
                .iter()
                .filter(|row| row.name.to_lowercase().contains(&phrase.to_lowercase()))
                .collect()
        } else {
            exact
        };
        match found.as_slice() {
            [row] => selected.push(row.item),
            [] => return Err("No matching known accessible supply is visible.".into()),
            _ => return Err("Which supply? Use its full name or opaque #item handle.".into()),
        }
    }
    selection_from_items_for_costs(view, costs, &selected)
}
pub fn ability_label(ability: &AbilityView) -> String {
    let mut parts = Vec::new();
    if ability.weapon_selection {
        parts.push("weapon choice".into());
    }
    if ability.cooldown_remaining > 0 {
        parts.push(format!(
            "cooldown: {} active ticks",
            ability.cooldown_remaining
        ));
    }
    if !ability.supply_costs.is_empty() {
        parts.push(format!(
            "needs {}",
            ability
                .supply_costs
                .iter()
                .map(|cost| format!("{} {}", cost.quantity, cost.name))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if parts.is_empty() {
        ability.name.clone()
    } else {
        format!("{} ({})", ability.name, parts.join("; "))
    }
}
/// Uses only the server's disclosed target relationship. Reach remains authoritative.
pub fn target_eligible(view: &Observation, ability: &AbilityView, target: ActorTarget) -> bool {
    let visible = || view.visible_actors.iter().any(|actor| actor.id == target);
    match ability.target_kind {
        AbilityTargetKind::SelfStep
        | AbilityTargetKind::DirectionalRay
        | AbilityTargetKind::DirectionalProjectile => false,
        AbilityTargetKind::SelfOnly => target == view.self_target,
        AbilityTargetKind::Actor => target != view.self_target && visible(),
        AbilityTargetKind::SelfOrAlly => {
            target == view.self_target
                || (visible()
                    && view.combat.as_ref().is_some_and(|combat| {
                        combat
                            .actors
                            .iter()
                            .any(|actor| actor.actor == target && actor.allied && !actor.hostile)
                    }))
        }
    }
}
/// Match a disclosed name or ID at the start of input, preferring the longest
/// match and refusing ambiguous names. No game-specific vocabulary lives here.
pub fn match_command<'a, 'b>(
    view: &'a Observation,
    line: &'b str,
) -> Result<Option<(&'a AbilityView, &'b str)>, String> {
    let line = line.trim();
    let mut found = Vec::new();
    let boundaries: Vec<_> = line
        .char_indices()
        .filter(|(_, c)| c.is_whitespace())
        .map(|(index, _)| index)
        .chain(std::iter::once(line.len()))
        .collect();
    for ability in available(view).iter().filter(|a| !a.basic_attack) {
        let aliases = [
            ability.name.to_lowercase(),
            ability.id.to_lowercase(),
            ability.id.replace('_', " ").to_lowercase(),
            ability.name.to_lowercase().replace(' ', ""),
        ];
        let length = boundaries
            .iter()
            .copied()
            .filter(|&end| {
                aliases
                    .iter()
                    .any(|alias| line[..end].to_lowercase() == *alias)
            })
            .max();
        if let Some(length) = length {
            found.push((length, ability));
        }
    }
    found.sort_by_key(|(length, _)| std::cmp::Reverse(*length));
    match found.as_slice() {
        [] => Ok(None),
        [(length, ability), rest @ ..] => {
            if rest.iter().any(|(other, _)| other == length) {
                return Err("That ability name is ambiguous; use its ID.".into());
            }
            Ok(Some((ability, line.get(*length..).unwrap_or("").trim())))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cell_selection_requires_current_disclosure_and_strict_relative_syntax() {
        assert_eq!(parse_cell_aim("cell 4 -2 1").unwrap().unwrap(), [4, -2, 1]);
        assert!(parse_cell_aim("north").is_none());
        for invalid in [
            "cell 0 0 0",
            "cell 1 2",
            "cell 1 2 3 4",
            "cell 2147483648 0 0",
        ] {
            assert!(parse_cell_aim(invalid).unwrap().is_err());
        }
        let mut view = crate::test_support::observation();
        view.visible_cells.push(tor_protocol::CellView {
            object_presentation: None,
            lit: true,
            door: None,
            trap: None,
            material: String::new(),
            key: "visible".into(),
            stairs_up: false,
            stairs_down: false,
            position: tor_protocol::Position { x: 4, y: -2, z: 1 },
            wall: false,
            place_hint: false,
            asset: None,
            visible_faces: 0,
            face_overrides: vec![],
            style: None,
        });
        assert!(validate_cell_aim(&view, [0, 0, 0]).is_err());
        let cell = view
            .visible_cells
            .iter()
            .find(|c| [c.position.x, c.position.y, c.position.z] != [0, 0, 0])
            .unwrap();
        let offset = [cell.position.x, cell.position.y, cell.position.z];
        assert!(validate_cell_aim(&view, offset).is_ok());
        view.visible_cells.clear();
        assert!(validate_cell_aim(&view, offset).is_err());
    }

    #[test]
    fn projectile_selection_requires_exact_delivery_without_actor_or_ray_fallback() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("fixture_projectile");
        ability.target_kind = AbilityTargetKind::DirectionalProjectile;
        ability.reach = tor_protocol::AbilityReach::Projectile;
        ability.weapon_selection = false;
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability.clone());
        let before = view.clone();
        let target = view.visible_actors[0].id;
        assert!(!target_eligible(&view, &ability, target));
        for invocation in [
            AbilityInvocation::actor_target(target),
            AbilityInvocation::self_step(tor_protocol::Direction::North),
            AbilityInvocation::directional_ray(tor_protocol::Direction::North),
            AbilityInvocation::directional_projectile(
                tor_protocol::Direction::North,
                tor_protocol::ProjectileDeliverySelection::Throw {
                    source: tor_protocol::ThrownSourceSelection::Carried {
                        item: ItemTarget::from_digest([11; 32]),
                        socket: 0,
                    },
                },
            ),
        ] {
            let error = invocation_action(&view, &ability.id, invocation, SupplySelection::Carried)
                .unwrap_err();
            let expected = if matches!(
                invocation.aim,
                tor_protocol::AbilityAim::DirectionalProjectile { .. }
            ) {
                "The selected projectile item is no longer carried."
            } else {
                "Choose an exact projectile delivery and direction."
            };
            assert_eq!(error, expected);
        }
        assert_eq!(view, before);
    }

    #[test]
    fn exact_projectile_invocation_is_supported_and_always_requires_preview() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("fixture_projectile");
        ability.target_kind = AbilityTargetKind::DirectionalProjectile;
        ability.reach = tor_protocol::AbilityReach::Projectile;
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
        let item = ItemTarget::from_digest([17; 32]);
        view.inventory.push(tor_protocol::ItemView {
            id: item,
            name: "known throwing stone".into(),
            class: tor_protocol::ItemClass::Weapon,
            quantity: 2,
            appearance: "stone".into(),
            identified: true,
            identity: "item.weapon.fixture".parse().unwrap(),
            knowledge: Default::default(),
            known_currency: None,
            known_supply: None,
            description: String::new(),
            asset: None,
            corpse: None,
        });
        let slot = crate::test_support::equipment_slot("weapon", "in hand", true);
        view.interactions = Some(tor_protocol::InteractionView {
            identification: None,
            completed: vec![],
            refused: vec![],
            curse_blocked: vec![],
            slots: vec![slot.clone()],
            preparation: None,
            inventory: vec![tor_protocol::ItemInteractionView {
                item,
                slot: Some(slot),
                equipped_slot: None,
                known_projectile_bonus: None,
                known_equipment: None,
                known_cursed: None,
                known_protected: None,
                drinkable: false,
                edible: false,
                readable: false,
                zappable: false,
                portable_light: None,
                device_activation: None,
                charges: None,
            }],
        });
        let before = view.clone();
        let invocation = AbilityInvocation::directional_projectile(
            tor_protocol::Direction::North,
            tor_protocol::ProjectileDeliverySelection::Throw {
                source: tor_protocol::ThrownSourceSelection::Carried { item, socket: 0 },
            },
        );
        let action = invocation_action(
            &view,
            "fixture_projectile",
            invocation,
            SupplySelection::Carried,
        )
        .expect("a disclosed exact projectile selection is supported");
        assert_eq!(
            action,
            Action::UseAbility {
                id: "fixture_projectile".into(),
                invocation,
                supplies: SupplySelection::Carried
            }
        );
        assert!(
            crate::weapon_preview::explicit_action(&action),
            "projectile actions always require exact preview and confirmation"
        );
        assert_eq!(view, before);
    }

    #[test]
    fn arbitrary_disclosed_ability_matches_name_id_and_compact_name() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("shimmer_wave");
        ability.name = "Shimmer Wave".into();
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
        let before = view.clone();
        for line in [
            "shimmer wave sentinel",
            "shimmer_wave sentinel",
            "shimmerwave sentinel",
        ] {
            let (selected, target) = match_command(&view, line).unwrap().unwrap();
            assert_eq!(selected.id, "shimmer_wave");
            assert_eq!(target, "sentinel");
            assert_eq!(
                action(&view, &selected.id, view.visible_actors[0].id),
                Ok(Action::UseAbility {
                    id: "shimmer_wave".into(),
                    invocation: tor_protocol::AbilityInvocation {
                        aim: tor_protocol::AbilityAim::ActorTarget {
                            target: view.visible_actors[0].id
                        },
                        weapon: tor_protocol::WeaponSelection::Default
                    },
                    supplies: Default::default(),
                })
            );
        }
        assert_eq!(view, before);
        assert!(action(&view, "missing", view.visible_actors[0].id).is_err());
    }
    #[test]
    fn self_only_and_visible_actor_targets_are_distinct() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("mend");
        ability.reach = tor_protocol::AbilityReach::SelfOnly;
        ability.target_kind = AbilityTargetKind::SelfOnly;
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
        assert!(action(&view, "mend", view.self_target).is_ok());
        assert!(action(&view, "mend", view.visible_actors[0].id).is_err());
        assert!(basic_action(&view, view.self_target).is_err());
    }
    #[test]
    fn phase5_self_or_ally_requires_an_explicit_disclosed_relation() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("mend");
        ability.reach = tor_protocol::AbilityReach::SelfOrAlly {
            range: tor_protocol::AbilityAllyRange::Touch,
        };
        ability.target_kind = AbilityTargetKind::SelfOrAlly;
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
        let target = view.visible_actors[0].id;
        assert!(action(&view, "mend", view.self_target).is_ok());
        assert!(action(&view, "mend", target).is_err());
        view.combat
            .as_mut()
            .unwrap()
            .actors
            .push(tor_protocol::CombatActorView {
                actor: target,
                hostile: false,
                allied: false,
                injury: tor_protocol::Injury::Healthy,
            });
        assert!(action(&view, "mend", target).is_err());
        view.combat.as_mut().unwrap().actors[0].allied = true;
        assert!(action(&view, "mend", target).is_ok());
        view.visible_actors.clear();
        assert!(action(&view, "mend", target).is_err());
    }
    #[test]
    fn unicode_names_preserve_target_boundaries_and_ambiguous_names_require_id() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("glow");
        ability.name = "İşık".into();
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability.clone());
        assert_eq!(
            match_command(&view, "İşık sentinel").unwrap().unwrap().1,
            "sentinel"
        );
        ability.id = "other_glow".into();
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
        assert!(match_command(&view, "İşık sentinel").is_err());
        assert_eq!(
            match_command(&view, "glow sentinel").unwrap().unwrap().0.id,
            "glow"
        );
    }
}

#[cfg(test)]
mod supply_tests {
    use super::*;
    use tor_protocol::*;

    fn fixture() -> Observation {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("mend");
        ability.reach = AbilityReach::SelfOnly;
        ability.target_kind = AbilityTargetKind::SelfOnly;
        ability.cooldown_remaining = 25;
        ability.supply_costs = vec![AbilitySupplyCost {
            supply: "bandage".into(),
            name: "Bandage".into(),
            quantity: 1,
            access: SupplyAccess::CarriedOrGroundTouch,
        }];
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
        view.ground_items.push(GroundItemView {
            presentation: None,
            reachable: false,
            supply_reachable: true,
            position: Position { x: 1, y: 0, z: 0 },
            item: ItemView {
                corpse: None,
                id: ItemTarget::from_digest([3; 32]),
                name: "clean bandage".into(),
                description: String::new(),
                class: ItemClass::Misc,
                quantity: 1,
                appearance: "bandage".into(),
                identified: true,
                identity: "item.misc.fixture".parse().unwrap(),
                knowledge: Default::default(),
                asset: None,
                known_currency: None,
                known_supply: Some(SupplyView {
                    id: "bandage".into(),
                    name: "Bandage".into(),
                }),
            },
        });
        view
    }
    #[test]
    fn cosmetic_supply_labels_keep_only_actual_supply_authority() {
        let mut view = fixture();
        let ability = choices(&view).pop().unwrap();
        view.ground_items[0].item.name = "object".into();
        view.ground_items[0].item.appearance = "object".into();
        view.ground_items[0].item.knowledge.buc = tor_protocol::BucStatus::Cursed;
        let real = view.ground_items[0].item.clone();
        view.remembered_charge_facts
            .push(tor_protocol::RememberedChargeFact {
                item: real.id,
                charges: 0,
            });
        assert_eq!(
            supply_candidates(&view, &ability)[0].label(),
            "cursed object [last known charges: 0]"
        );
        view.ground_items[0].presentation = Some(ObjectPresentation {
            name: "stairs".into(),
            asset: None,
            kind: ObjectPresentationKind::Stairs,
        });
        let rows = supply_candidates(&view, &ability);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "stairs");
        assert_eq!(rows[0].label(), "stairs");
        assert_eq!(rows[0].item, real.id);
        assert_eq!(view.ground_items[0].item, real);
        view.ground_items[0].item.known_supply = None;
        assert!(supply_candidates(&view, &ability).is_empty());
    }

    #[test]
    fn phase5_exact_ground_selection_uses_disclosed_touch_and_no_private_availability() {
        let mut view = fixture();
        let ability = choices(&view).pop().unwrap();
        let target = view.ground_items[0].item.id;
        let before = view.clone();
        assert!(matches!(
            action(&view, "mend", view.self_target).unwrap(),
            Action::UseAbility {
                supplies: SupplySelection::Carried,
                ..
            }
        ));
        let candidates = supply_candidates(&view, &ability);
        assert_eq!(candidates.len(), 1);
        assert!(!candidates[0].carried);
        let selection = selection_from_items(&view, &ability, &[target]).unwrap();
        assert_eq!(
            selection,
            SupplySelection::Explicit {
                items: vec![SelectedSupply {
                    cost_ordinal: 0,
                    item: target
                }]
            }
        );
        assert!(action_with_supplies(&view, "mend", view.self_target, selection).is_ok());
        assert_eq!(
            view, before,
            "cooldown and quantities are never spent locally"
        );
        view.ground_items[0].supply_reachable = false;
        assert!(supply_candidates(&view, &ability).is_empty());
        assert!(selection_from_items(&view, &ability, &[target]).is_err());
        view.ground_items[0].supply_reachable = true;
        view.ground_items[0].item.known_supply = None;
        assert!(supply_candidates(&view, &ability).is_empty());
    }
    #[test]
    fn phase5_supply_selection_rejects_duplicate_hidden_wrong_cost_and_missing_fragments() {
        let view = fixture();
        let ability = choices(&view).pop().unwrap();
        let target = view.ground_items[0].item.id;
        assert!(selection_from_items(&view, &ability, &[]).is_err());
        assert!(selection_from_items(&view, &ability, &[target, target]).is_err());
        assert!(
            selection_from_items(&view, &ability, &[ItemTarget::from_digest([9; 32])]).is_err()
        );
        let mut expensive = ability.clone();
        expensive.supply_costs[0].quantity = 2;
        assert!(selection_from_items(&view, &expensive, &[target]).is_err());
        let bad = SupplySelection::Explicit {
            items: vec![SelectedSupply {
                cost_ordinal: 1,
                item: target,
            }],
        };
        assert!(action_with_supplies(&view, "mend", view.self_target, bad).is_err());
        let mut carried = ability;
        carried.supply_costs[0].access = SupplyAccess::CarriedOnly;
        assert!(supply_candidates(&view, &carried).is_empty());
    }
    #[test]
    fn phase5_supply_text_uses_disclosed_names_or_opaque_handles_only() {
        let view = fixture();
        let ability = choices(&view).pop().unwrap();
        let item = view.ground_items[0].item.id;
        let expected = selection_from_items(&view, &ability, &[item]).unwrap();
        assert_eq!(
            selection_from_text(&view, &ability, "clean bandage").unwrap(),
            expected
        );
        assert_eq!(
            selection_from_text(&view, &ability, &format!("#{item}")).unwrap(),
            expected
        );
        assert_eq!(
            selection_from_text(&view, &ability, "carried").unwrap(),
            SupplySelection::Carried
        );
        assert!(selection_from_text(&view, &ability, "#3").is_err());
        assert_eq!(
            split_supply_clause("me using clean bandage").unwrap(),
            ("me", Some("clean bandage"))
        );
        assert!(split_supply_clause("me using ").is_err());
        assert!(ability_label(&ability).contains("25 active ticks"));
        assert!(ability_label(&ability).contains("1 Bandage"));
    }
    #[test]
    fn phase5_fragmented_costs_keep_exact_sources_and_canonical_ordinals() {
        let mut view = fixture();
        let mut ability = choices(&view).pop().unwrap();
        ability.supply_costs[0].quantity = 2;
        ability.supply_costs.push(AbilitySupplyCost {
            supply: "ration".into(),
            name: "Ration".into(),
            quantity: 1,
            access: SupplyAccess::CarriedOnly,
        });
        let ground = view.ground_items[0].item.id;
        let mut carried = view.ground_items[0].item.clone();
        carried.id = ItemTarget::from_digest([4; 32]);
        view.inventory.push(carried.clone());
        let bandage = carried.id;
        carried.id = ItemTarget::from_digest([5; 32]);
        carried.name = "travel ration".into();
        carried.known_supply = Some(SupplyView {
            id: "ration".into(),
            name: "Ration".into(),
        });
        let ration = carried.id;
        view.inventory.push(carried);
        // A second projected occurrence is not another physical stack.
        view.ground_items.push(view.ground_items[0].clone());
        assert_eq!(supply_candidates(&view, &ability).len(), 3);
        assert_eq!(
            selection_from_items(&view, &ability, &[ration, bandage, ground]).unwrap(),
            SupplySelection::Explicit {
                items: vec![
                    SelectedSupply {
                        cost_ordinal: 0,
                        item: ground
                    },
                    SelectedSupply {
                        cost_ordinal: 0,
                        item: bandage
                    },
                    SelectedSupply {
                        cost_ordinal: 1,
                        item: ration
                    }
                ]
            }
        );
    }

    #[test]
    fn phase5_supply_selection_rejects_more_rows_than_required_units() {
        let mut view = fixture();
        let ability = choices(&view).pop().unwrap();
        let first = view.ground_items[0].item.id;
        let mut second = view.ground_items[0].item.clone();
        second.id = ItemTarget::from_digest([4; 32]);
        let second_id = second.id;
        view.inventory.push(second);
        // Every explicit row must contribute at least one unit, regardless of
        // hidden holds or the backend's private exact-item ordering.
        assert!(selection_from_items(&view, &ability, &[first, second_id]).is_err());

        let mut two_units = ability;
        two_units.supply_costs[0].quantity = 2;
        view.ground_items[0].item.quantity = 3;
        view.inventory.last_mut().unwrap().quantity = 3;
        // Physical quantities cannot tell us whether either stack is partly
        // held. This possible two-row allocation remains server-authoritative.
        assert!(selection_from_items(&view, &two_units, &[first, second_id]).is_ok());
    }
    // Append to the existing client-common abilities tests module.
    #[test]
    fn typed_self_step_selection_uses_disclosed_metadata_and_shared_exact_supplies() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("unrelated_content_name");
        ability.reach = tor_protocol::AbilityReach::SelfOnly;
        ability.target_kind = AbilityTargetKind::SelfStep;
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability.clone());
        let before = view.clone();
        for direction in [
            tor_protocol::Direction::North,
            tor_protocol::Direction::East,
            tor_protocol::Direction::South,
            tor_protocol::Direction::West,
            tor_protocol::Direction::NorthEast,
            tor_protocol::Direction::SouthEast,
            tor_protocol::Direction::SouthWest,
            tor_protocol::Direction::NorthWest,
            tor_protocol::Direction::Up,
            tor_protocol::Direction::Down,
        ] {
            let invocation = tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::SelfStep { direction },
                weapon: tor_protocol::WeaponSelection::Default,
            };
            assert_eq!(
                invocation_action(&view, &ability.id, invocation, SupplySelection::Carried)
                    .unwrap(),
                Action::UseAbility {
                    id: ability.id.clone(),
                    invocation,
                    supplies: SupplySelection::Carried
                }
            );
        }
        assert!(action(&view, &ability.id, view.self_target).is_err());
        assert!(invocation_action(
            &view,
            "missing",
            tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::SelfStep {
                    direction: tor_protocol::Direction::North
                },
                weapon: tor_protocol::WeaponSelection::Default
            },
            SupplySelection::Carried
        )
        .is_err());
        assert_eq!(view, before);
        let mut supplied = fixture();
        let supplied_ability = supplied
            .combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .last_mut()
            .unwrap();
        supplied_ability.target_kind = AbilityTargetKind::SelfStep;
        let id = supplied_ability.id.clone();
        let supply = supplied.ground_items.last().unwrap().item.id;
        let selection =
            selection_from_items(&supplied, available(&supplied).last().unwrap(), &[supply])
                .unwrap();
        assert!(invocation_action(
            &supplied,
            &id,
            tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::SelfStep {
                    direction: tor_protocol::Direction::West
                },
                weapon: tor_protocol::WeaponSelection::Default
            },
            selection
        )
        .is_ok());
    }
    #[test]
    fn typed_ray_selection_uses_disclosed_metadata_without_actor_or_collision_preview() {
        let mut view = crate::test_support::observation();
        let mut ability = crate::test_support::ability("unrelated_content_name");
        ability.reach = tor_protocol::AbilityReach::Sight { range: 6 };
        ability.target_kind = AbilityTargetKind::DirectionalRay;
        view.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability.clone());
        let before = view.clone();
        for direction in [
            tor_protocol::Direction::North,
            tor_protocol::Direction::East,
            tor_protocol::Direction::South,
            tor_protocol::Direction::West,
            tor_protocol::Direction::NorthEast,
            tor_protocol::Direction::SouthEast,
            tor_protocol::Direction::SouthWest,
            tor_protocol::Direction::NorthWest,
            tor_protocol::Direction::Up,
            tor_protocol::Direction::Down,
        ] {
            let invocation = tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::DirectionalRay { direction },
                weapon: tor_protocol::WeaponSelection::Default,
            };
            assert_eq!(
                invocation_action(&view, &ability.id, invocation, SupplySelection::Carried)
                    .unwrap(),
                Action::UseAbility {
                    id: ability.id.clone(),
                    invocation,
                    supplies: SupplySelection::Carried
                }
            );
        }
        assert!(action(&view, &ability.id, view.self_target).is_err());
        assert!(invocation_action(
            &view,
            "missing",
            tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::DirectionalRay {
                    direction: tor_protocol::Direction::North
                },
                weapon: tor_protocol::WeaponSelection::Default
            },
            SupplySelection::Carried
        )
        .is_err());
        assert!(invocation_action(
            &view,
            &ability.id,
            tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::SelfStep {
                    direction: tor_protocol::Direction::North
                },
                weapon: tor_protocol::WeaponSelection::Default
            },
            SupplySelection::Carried
        )
        .is_err());
        for target_kind in [AbilityTargetKind::Actor, AbilityTargetKind::SelfStep] {
            let mut other = view.clone();
            other
                .combat
                .as_mut()
                .unwrap()
                .own_stats
                .as_mut()
                .unwrap()
                .abilities
                .last_mut()
                .unwrap()
                .target_kind = target_kind;
            assert!(invocation_action(
                &other,
                &ability.id,
                tor_protocol::AbilityInvocation {
                    aim: tor_protocol::AbilityAim::DirectionalRay {
                        direction: tor_protocol::Direction::North
                    },
                    weapon: tor_protocol::WeaponSelection::Default
                },
                SupplySelection::Carried
            )
            .is_err());
        }
        // Direction selection is available even without a disclosed creature or
        // path; clients cannot predict the first authoritative collision.
        view.visible_actors.clear();
        view.visible_cells.clear();
        assert!(invocation_action(
            &view,
            &ability.id,
            tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::DirectionalRay {
                    direction: tor_protocol::Direction::North
                },
                weapon: tor_protocol::WeaponSelection::Default
            },
            SupplySelection::Carried
        )
        .is_ok());
        assert_eq!(before.combat, view.combat);
        let mut supplied = fixture();
        let supplied_ability = supplied
            .combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .last_mut()
            .unwrap();
        supplied_ability.target_kind = AbilityTargetKind::DirectionalRay;
        let id = supplied_ability.id.clone();
        let supply = supplied.ground_items.last().unwrap().item.id;
        let selection =
            selection_from_items(&supplied, available(&supplied).last().unwrap(), &[supply])
                .unwrap();
        assert!(invocation_action(
            &supplied,
            &id,
            tor_protocol::AbilityInvocation {
                aim: tor_protocol::AbilityAim::DirectionalRay {
                    direction: tor_protocol::Direction::West
                },
                weapon: tor_protocol::WeaponSelection::Default
            },
            selection
        )
        .is_ok());
    }
}

/// Cell aim uses only an offset in the current disclosed observation. The server
/// separately verifies physical visibility, range and collision; remembered map
/// cells are deliberately not eligible here.
pub fn validate_cell_aim(view: &Observation, offset: [i32; 3]) -> Result<(), String> {
    if offset == [0, 0, 0]
        || !view
            .visible_cells
            .iter()
            .any(|cell| [cell.position.x, cell.position.y, cell.position.z] == offset)
    {
        return Err("Choose a currently visible cell other than your own.".into());
    }
    Ok(())
}

/// Explicit relative-cell syntax shared by the interactive clients.
pub fn parse_cell_aim(text: &str) -> Option<Result<[i32; 3], String>> {
    let mut words = text.split_whitespace();
    if !words
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("cell"))
    {
        return None;
    }
    let coordinates: Vec<_> = words.collect();
    Some((|| {
        if coordinates.len() != 3 {
            return Err("Use cell <x> <y> <z> relative to your character.".into());
        }
        let mut offset = [0; 3];
        for (out, token) in offset.iter_mut().zip(coordinates) {
            *out = token
                .parse::<i32>()
                .map_err(|_| "Cell coordinates must be signed 32-bit integers.".to_string())?;
        }
        if offset == [0, 0, 0] {
            return Err("Choose a cell other than your own.".into());
        }
        Ok(offset)
    })())
}
