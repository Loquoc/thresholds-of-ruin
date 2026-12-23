//! Visible equipment disclosure: only what the items would show lying on the
//! ground, in canonical order, and nothing that depends on private facts.
use super::*;
use crate::interactions::{AnatomySpec, EquipmentSlot, EquipmentSlotId};
use std::num::NonZeroU64;
use tor_world::{Position, RegionId};

const SLOTS: [&str; 5] = ["weapon", "body_armor", "ring", "ring", "weapon"];

fn spec(identity: &str, name: &str, appearance: &str, class: ItemClass, asset: &str) -> ItemSpec {
    let mut spec = ItemSpec::ordinary(identity.parse().unwrap(), name.into());
    spec.appearance = appearance.into();
    spec.class = class;
    spec.asset = Some(asset.into());
    spec
}

/// A wearer with two weapon sockets, body armour and two ring sockets, and an
/// observer beside it. Returns the game, wearer and observer.
fn fixture() -> (Game, ActorId, ActorId) {
    let mut game = Game::region_corridor(42, 1, crate::test_creatures::content());
    let at = Location {
        region: RegionId(1),
        position: Position { x: 1, y: 1, z: 0 },
    };
    let wearer = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
    let observer = game
        .spawn_actor(
            Location {
                position: Position {
                    x: 2,
                    ..at.position
                },
                ..at
            },
            NonZeroU64::new(100).unwrap(),
        )
        .unwrap();
    let anatomy = crate::Anatomy::resolved(
        AnatomySpec {
            slots: SLOTS
                .iter()
                .map(|s| EquipmentSlot::new(s).unwrap())
                .collect(),
            // Weapon sockets share the rules' grip capacity.
            capacities: AnatomySpec::from_rules(&game.content.rules).capacities,
            ..AnatomySpec::default()
        },
        &game.content.rules,
    );
    game.actors.get_mut(&wearer).unwrap().anatomy = anatomy;
    (game, wearer, observer)
}

fn wear(game: &mut Game, wearer: ActorId, id: u64, socket: u16, spec: ItemSpec) -> ItemId {
    let at = game.actors[&wearer].location;
    let item = game
        .place_item_stack(id, at, Some(wearer), 1, spec)
        .unwrap();
    game.actors
        .get_mut(&wearer)
        .unwrap()
        .equipment
        .insert(EquipmentSlotId(socket), item);
    item
}

fn worn(game: &Game, wearer: ActorId) -> Vec<(String, u8, String)> {
    game.worn_view(&game.actors[&wearer])
        .into_iter()
        .map(|w| (w.slot.as_str().to_owned(), w.occurrence, w.appearance))
        .collect()
}

#[test]
fn weapons_and_armour_are_worn_visibly_and_rings_are_not() {
    let (mut game, wearer, _) = fixture();
    wear(
        &mut game,
        wearer,
        10,
        4,
        spec(
            "item.test.dagger",
            "dagger",
            "dagger",
            ItemClass::Weapon,
            "item.weapon",
        ),
    );
    wear(
        &mut game,
        wearer,
        11,
        1,
        spec(
            "item.test.ring-mail",
            "ring mail",
            "ring mail",
            ItemClass::Armor,
            "item.armor.mail",
        ),
    );
    wear(
        &mut game,
        wearer,
        12,
        3,
        spec(
            "item.test.ring-of-stealth",
            "ring of stealth",
            "jade ring",
            ItemClass::Ring,
            "item.ring",
        ),
    );
    wear(
        &mut game,
        wearer,
        13,
        0,
        spec(
            "item.test.mace",
            "mace",
            "mace",
            ItemClass::Weapon,
            "item.weapon.mace",
        ),
    );
    assert_eq!(
        worn(&game, wearer),
        [
            ("body_armor".into(), 0, "ring mail".into()),
            ("weapon".into(), 0, "mace".into()),
            ("weapon".into(), 1, "dagger".into()),
        ],
        "canonical slot order; the second weapon socket is occurrence 1; rings hidden"
    );
    let view = game.worn_view(&game.actors[&wearer]);
    assert_eq!(view[0].asset.as_deref(), Some("item.armor.mail"));
    assert_eq!(view[0].class, ItemClass::Armor);
}

#[test]
fn private_item_facts_never_change_the_worn_record() {
    let (mut game, wearer, _) = fixture();
    let mail = wear(
        &mut game,
        wearer,
        11,
        1,
        spec(
            "item.test.ring-mail",
            "ring mail",
            "ring mail",
            ItemClass::Armor,
            "item.armor",
        ),
    );
    let before = game.worn_view(&game.actors[&wearer]);
    // Enchantment, true name and the hidden ring beneath are private.
    game.items
        .edit(mail, |item| item.condition.hit_enchantment = 3);
    wear(
        &mut game,
        wearer,
        12,
        2,
        spec(
            "item.test.ring-of-teleportation",
            "ring of teleportation",
            "opal ring",
            ItemClass::Ring,
            "item.ring",
        ),
    );
    assert_eq!(game.worn_view(&game.actors[&wearer]), before);
    // A different item with the same look is indistinguishable.
    game.actors
        .get_mut(&wearer)
        .unwrap()
        .equipment
        .remove(&EquipmentSlotId(1));
    wear(
        &mut game,
        wearer,
        14,
        1,
        spec(
            "item.test.cursed-ring-mail",
            "cursed ring mail",
            "ring mail",
            ItemClass::Armor,
            "item.armor",
        ),
    );
    assert_eq!(game.worn_view(&game.actors[&wearer]), before);
}

#[test]
fn onlookers_and_the_wearer_receive_the_same_worn_record() {
    let (mut game, wearer, observer) = fixture();
    wear(
        &mut game,
        wearer,
        11,
        1,
        spec(
            "item.test.ring-mail",
            "ring mail",
            "ring mail",
            ItemClass::Armor,
            "item.armor",
        ),
    );
    let own = game.observe(wearer).unwrap();
    assert_eq!(own.worn, game.worn_view(&game.actors[&wearer]));
    let seen = game.observe(observer).unwrap();
    let views: Vec<_> = seen
        .visible_actors
        .iter()
        .filter(|actor| actor.id == wearer)
        .collect();
    assert!(!views.is_empty(), "the observer sees the wearer");
    for view in views {
        assert_eq!(
            view.worn, own.worn,
            "every visible cell carries the same record"
        );
    }
}

/// A weapon spec, with a launcher when `shoots`.
fn weapon_spec(identity: &str, appearance: &str, shoots: bool) -> ItemSpec {
    use crate::weapon_profiles::{
        LauncherProfile, RangeBands, WeaponProfileSpec, WeaponTraitChanges,
    };
    let mut spec = spec(
        identity,
        appearance,
        appearance,
        ItemClass::Weapon,
        identity,
    );
    spec.equipment = Some(crate::EquipmentSpec {
        slot: EquipmentSlot::new("weapon").unwrap(),
        periodic_relocation: None,
        armor: None,
        attack: None,
        weapon_profile: Some(WeaponProfileSpec {
            expertise: crate::content_ids::ExpertiseId::new("fixture.weapon").unwrap(),
            launcher: shoots.then(|| LauncherProfile {
                family: crate::content_ids::LauncherFamilyId::new("fixture.bow").unwrap(),
                range: RangeBands {
                    short_feet: 80,
                    long_feet: 320,
                },
            }),
            thrown_payload: None,
            base_traits: vec![],
            expert_traits: WeaponTraitChanges {
                add: vec![],
                remove: vec![],
            },
        }),
        modifiers: vec![],
        potency_modifiers: vec![],
    });
    spec
}

#[test]
fn only_a_weapon_with_a_launcher_shows_as_shooting() {
    use crate::observation::shoots;
    assert!(shoots(&weapon_spec("item.test.bow", "curved stave", true)));
    assert!(!shoots(&weapon_spec(
        "item.test.blade",
        "plain blade",
        false
    )));
    // A launcher profile on something that is not a weapon shows nothing.
    let mut armour = weapon_spec("item.test.odd", "odd plate", true);
    armour.class = ItemClass::Armor;
    assert!(!shoots(&armour));
    // Nor does a weapon with no profile at all.
    let mut bare = weapon_spec("item.test.club", "knobbly club", false);
    bare.equipment = None;
    assert!(!shoots(&bare));
}

#[test]
fn an_ordinary_weapon_is_worn_without_the_shooting_mark() {
    let (mut game, wearer, observer) = fixture();
    wear(
        &mut game,
        wearer,
        10,
        0,
        spec(
            "item.test.dagger",
            "dagger",
            "dull blade",
            ItemClass::Weapon,
            "item.weapon.dagger",
        ),
    );
    let worn = game.worn_view(&game.actors[&wearer]);
    assert_eq!(worn.len(), 1);
    assert!(!worn[0].ranged);
    let view = game.observe(observer).unwrap();
    let row = view
        .visible_actors
        .iter()
        .find(|row| row.id == wearer)
        .unwrap();
    assert_eq!(row.worn, worn);
}
