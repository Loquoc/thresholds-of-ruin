//! Assignment at creation and provenance after capture.
use super::*;
use crate::attributes::{ManaBinding, Skill};
use crate::checkpoint::{SharedState, Snapshot};
use crate::creatures::{Content, CreatureBuild};
use crate::progression::{HdLedger, HdSource, HitDie};
use std::num::NonZeroU64;
use tor_world::{Location, Position, RegionId};

const GUARD: &str = "creature.humanoid.human.sentinel";
const SHIELD: &str = "item.armor.shield";
const CRIMSON: &str = ".liv1-aa162c-201d23-1-efbf56-201d23-1";
const ROYAL: &str = ".liv1-224aa7-faf8ee-2-d7e0e8-814427-2";

fn pair(suffix: &str) -> (String, String) {
    (format!("{GUARD}{suffix}"), format!("{SHIELD}{suffix}"))
}

#[test]
fn generated_liveries_form_a_permutation_independent_of_lookup_order() {
    let plain = test_creatures::content();
    let pool = vec![pair(CRIMSON), pair(ROYAL)];
    let mut roster = BTreeMap::from([("west".into(), pool.clone()), ("east".into(), pool)]);
    let generated = Content::with_liveries(&plain, roster.clone());
    roster.insert("mid".into(), vec![pair("")]);
    let content = Content::with_liveries(&plain, roster);
    let mut seen = BTreeSet::new();
    for seed in 0..64 {
        let west = content.faction_livery(seed, "west").unwrap();
        let east = content.faction_livery(seed, "east").unwrap();
        assert_ne!(west.0, east.0);
        assert_ne!(west.1, east.1);
        assert_eq!(content.faction_livery(seed, "mid"), Some((GUARD, SHIELD)));
        assert_eq!(generated.faction_livery(seed, "east"), Some(east));
        assert_eq!(generated.faction_livery(seed, "west"), Some(west));
        assert_eq!(plain.faction_livery(seed, "east"), None);
        seen.insert(west);
    }
    assert_eq!(seen.len(), 2);
}

fn guard(game: &mut Game, x: i32, faction: &str, before: bool) -> ActorId {
    let actor = game
        .spawn_actor(
            Location {
                region: RegionId(1),
                position: Position { x, y: 1, z: 0 },
            },
            NonZeroU64::new(100).unwrap(),
        )
        .unwrap();
    if before {
        game.set_actor_asset(actor, Some(GUARD.into())).unwrap();
    }
    let build = CreatureBuild::new(
        game.content().clone(),
        test_creatures::species().id,
        HdLedger::new(vec![HitDie::new(HdSource::Racial, 42)]).unwrap(),
        ManaBinding::Intellect,
        [Skill::Deception, Skill::Persuasion],
    )
    .unwrap();
    game.configure_creature(
        actor,
        CreatureIdentity {
            corpse_identity: "item.corpse.test.guard".parse().unwrap(),
            name: "Guard".into(),
            faction: faction.into(),
        },
        build,
    )
    .unwrap();
    if !before {
        game.set_actor_asset(actor, Some(GUARD.into())).unwrap();
    }
    actor
}

fn shield() -> ItemSpec {
    let mut spec = ItemSpec::ordinary("item.armor.shield".parse().unwrap(), "shield".into());
    spec.asset = Some(SHIELD.into());
    spec.class = ItemClass::Armor;
    spec.equipment = Some(EquipmentSpec {
        slot: EquipmentSlot::new("shield").unwrap(),
        periodic_relocation: None,
        armor: None,
        attack: None,
        weapon_profile: None,
        modifiers: vec![],
        potency_modifiers: vec![],
    });
    spec
}

#[test]
fn captured_shield_keeps_its_mark_and_stats_through_equipment_and_checkpoint() {
    let roster = BTreeMap::from([
        ("east".into(), vec![pair(CRIMSON), pair(ROYAL)]),
        ("west".into(), vec![pair(CRIMSON), pair(ROYAL)]),
    ]);
    let content = Content::with_liveries(&test_creatures::content(), roster.clone());
    let mut game = Game::region_corridor(42, 1, content.clone());
    let issuer = guard(&mut game, 1, "east", true);
    let wearer = guard(&mut game, 2, "west", false);
    let (issued, mark) = content.faction_livery(game.seed(), "east").unwrap();
    let (coat, _) = content.faction_livery(game.seed(), "west").unwrap();
    assert_eq!(
        game.actors[&issuer].current_body_asset().as_deref(),
        Some(issued)
    );
    let at = game.actors[&issuer].location;
    let mut spec = shield();
    let item = game
        .spawn_setup_item_stack(at, Some(issuer), 1, spec.clone())
        .unwrap();
    let plan = game
        .prepare_owned_transfer(item, issuer, wearer, 1)
        .unwrap();
    game.apply_owned_transfer(plan).unwrap();
    game.equip_authored(wearer, item, EquipmentSlotId(1))
        .unwrap();
    spec.asset = Some(mark.into());
    assert_eq!(*game.items[&item].spec, spec);

    let mut shared = SharedState::default();
    let snapshot = game.checkpoint(&mut shared);
    let encoded = serde_json::to_vec(&(snapshot, shared)).unwrap();
    let (snapshot, shared): (Snapshot, SharedState) = serde_json::from_slice(&encoded).unwrap();
    let rebuilt = Content::with_liveries(&test_creatures::content(), roster);
    let restored = Game::restore_checkpoint(snapshot, &shared, rebuilt).unwrap();
    let actor = &restored.actors[&wearer];
    assert_eq!(actor.current_body_asset().as_deref(), Some(coat));
    assert_eq!(actor.combat.as_ref().unwrap().identity.faction, "west");
    assert_eq!(restored.worn_view(actor)[0].asset.as_deref(), Some(mark));
    assert_eq!(*restored.items[&item].spec, spec);
}

#[test]
fn livery_keeps_native_models_and_capture_preserves_issued_armor() {
    let content = Content::with_liveries(
        &test_creatures::content(),
        BTreeMap::from([
            ("east".into(), vec![pair(CRIMSON)]),
            ("west".into(), vec![pair(ROYAL)]),
        ]),
    );
    let mut game = Game::region_corridor(42, 1, content);
    let issuer = guard(&mut game, 1, "east", false);
    let wearer = guard(&mut game, 2, "west", true);
    for base in [
        "creature.humanoid.human.scout",
        "creature.monstrous-humanoid.equine.centaur",
        "creature.monstrous-humanoid.gorgon.medusa",
        "creature.undead.incorporeal.ghost",
        "creature.humanoid.human.mage",
    ] {
        game.set_actor_asset(issuer, Some(base.into())).unwrap();
        assert_eq!(
            game.actors[&issuer].current_body_asset(),
            Some(format!("{base}{CRIMSON}"))
        );
    }
    for base in [
        "creature.centaurian",
        "creature.animal.bird.emu",
        "creature.monstrous-humanoid.ape.yeti",
        "creature.elemental.cold.ice-monster",
        "creature.plant.carnivorous.venus-flytrap",
    ] {
        game.set_actor_asset(issuer, Some(base.into())).unwrap();
        assert_eq!(
            game.actors[&issuer].current_body_asset().as_deref(),
            Some(base)
        );
    }
    let at = game.actors[&issuer].location;
    let mut armor = shield();
    armor.identity = "item.armor.plate".parse().unwrap();
    armor.asset = Some("item.armor.plate".into());
    armor.equipment.as_mut().unwrap().slot = EquipmentSlot::new("body_armor").unwrap();
    let item = game
        .spawn_setup_item_stack(at, Some(issuer), 1, armor.clone())
        .unwrap();
    let transfer = game
        .prepare_owned_transfer(item, issuer, wearer, 1)
        .unwrap();
    game.apply_owned_transfer(transfer).unwrap();
    armor.asset = Some(format!("item.armor.plate{CRIMSON}"));
    assert_eq!(*game.items[&item].spec, armor);
}

#[test]
fn existing_art_and_unissued_shields_keep_their_authored_assets() {
    let content = Content::with_liveries(
        &test_creatures::content(),
        BTreeMap::from([("east".into(), vec![pair(CRIMSON)])]),
    );
    let mut game = Game::region_corridor(42, 1, content);
    let wearer = guard(&mut game, 1, "east", false);
    let (coat, mark) = pair(ROYAL);
    game.set_actor_asset(wearer, Some(coat.clone())).unwrap();
    assert_eq!(game.actors[&wearer].current_body_asset(), Some(coat));
    let at = game.actors[&wearer].location;
    let mut other = shield();
    other.asset = Some(mark);
    let item = game
        .place_item_stack(10, at, Some(wearer), 1, other.clone())
        .unwrap();
    assert_eq!(*game.items[&item].spec, other);
    let ground = game.place_item_stack(11, at, None, 1, shield()).unwrap();
    assert_eq!(*game.items[&ground].spec, shield());
}
