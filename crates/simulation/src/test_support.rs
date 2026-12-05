//! Private fixture support for this crate’s unit tests.
use crate::rules::{Ruleset, RulesetDocument, DEFAULT_RULESET_TOML};
use std::sync::Arc;

/// The bundled canonical fixture, loaded through production validation.
pub fn test_ruleset() -> Arc<Ruleset> {
    let document: RulesetDocument =
        toml::from_str(DEFAULT_RULESET_TOML).expect("bundled rules fixture must parse");
    Ruleset::validate(document).expect("bundled rules fixture must validate")
}

/// Place a valid cloak carried by `owner`, through ordinary placement.
pub fn place_carried_cloak(
    game: &mut crate::Game,
    owner: crate::ActorId,
    id: u64,
) -> crate::ItemId {
    let location = game.actors[&owner].location;
    let mut spec =
        crate::ItemSpec::ordinary("item.armor.test-cloak".parse().unwrap(), "cloak".into());
    spec.class = crate::ItemClass::Armor;
    spec.equipment = Some(crate::EquipmentSpec {
        slot: crate::EquipmentSlot::new("cloak").unwrap(),
        periodic_relocation: None,
        armor: None,
        attack: None,
        weapon_profile: None,
        modifiers: vec![],
        potency_modifiers: vec![],
    });
    game.place_item_stack(id, location, Some(owner), 1, spec)
        .expect("valid carried cloak")
}

/// Bypass item validation to model a malformed definition: point an item's
/// equipment at a slot the game's rules do not define.
pub fn rename_equipment_slot(game: &mut crate::Game, item: crate::ItemId, slot: &str) {
    game.items
        .edit(item, |entry| {
            let mut spec = (*entry.spec).clone();
            spec.equipment.as_mut().expect("equipment").slot =
                crate::EquipmentSlot::new(slot).unwrap();
            entry.spec = tor_world::Shared::new(spec);
        })
        .expect("item");
}
