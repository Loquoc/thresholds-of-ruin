//! Touch and keyboard intentions on a validated snapshot. No client artwork
//! can manufacture an item use, identify a target or grant control.
use tor_client_3d_model::{self as model, AbilityTarget, Cmd, View};
use tor_client_common::{items::ItemOperation, test_support, ClientState, Palette};
use tor_protocol::{BearTrapStruggle, Perceived, 
    AbilityTargetKind, CellView, Direction, DoorTarget, DoorView, Position, Snapshot,
    StreamContext, StreamId, TrapTarget, TrapView,
};
use tor_sprite::{
    controls::{self, Aim},
    game::{Action, Effect, Game, Page},
};

fn picture() -> View {
    picture_with(|_| {})
}

fn picture_with(edit: impl FnOnce(&mut tor_protocol::Observation)) -> View {
    let mut observed = test_support::portable_light_observation(false);
    edit(&mut observed);
    observed.visible_cells = (0..5)
        .map(|x| CellView {
            position: Position { x, y: 0, z: 0 },
            key: format!("step{x}"),
            lit: true,
            wall: false,
            material: String::new(),
            asset: None,
            door: None,
            trap: None,
            object_presentation: None,
            stairs_up: false,
            stairs_down: false,
            style: None,
            visible_faces: 0,
            face_overrides: vec![],
            place_hint: false,
        })
        .collect();
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":StreamContext{stream:StreamId("play".into()),epoch:0},
        "actor":observed.actor,"branch":"play","cursor":{"sequence":"0","tick":"0"},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"play-sprite","wizard_game":false,"revision":"0","observation":observed}
    }))
    .unwrap();
    model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    )
}

#[test]
fn a_disclosed_appearance_reaches_the_field_and_portrait_without_choosing_a_model() {
    use tor_sprite::{
        board::{Board, Lens},
        canvas::Canvas,
        cast,
    };
    let portrait_and_field = |seed: Option<u8>| {
        let v = picture_with(|o| {
            o.visible_actors[0].appearance_seed =
                seed.map(|n| tor_protocol::AppearanceSeed::from_digest([n; 32]));
        });
        let guest = v.actors.iter().find(|a| !a.is_self).unwrap();
        assert_eq!(guest.model, model::CreatureModel::Placeholder);
        let mut board = Board::default();
        board.update(None, &v, 0);
        let mut c = Canvas::new(220, 180);
        let lens = Lens {
            x: 64,
            y: 90,
            size: 64,
        };
        board.draw(&v, &mut c, lens, 0, None, false);
        let portrait = cast::actor(guest, 0);
        (portrait, c.pixels)
    };
    let (guest, field) = portrait_and_field(Some(1));
    let (plain, neutral) = portrait_and_field(None);
    let (other, changed) = portrait_and_field(Some(2));
    assert!(guest != plain && guest != other);
    assert!(field != neutral && field != changed);
    let mut colours = guest
        .0
        .into_iter()
        .filter(|ink| !plain.0.contains(ink))
        .collect::<Vec<_>>();
    colours.sort_unstable();
    colours.dedup();
    assert!(colours.len() >= 4);
    assert!(colours.iter().all(|ink| field.contains(ink)));
}

#[test]
fn late_step_picture_blocks_both_a_repeated_tap_and_a_key_until_fresh() {
    use tor_sprite::{
        canvas::{Canvas, Picture},
        ui::Frame,
    };
    use winit::keyboard::KeyCode;
    let mut v = picture();
    v.actors.retain(|a| a.is_self);
    v.items.clear();
    let east = v.visible[1].position;
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(v.clone()), 0);
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    let title = Picture::title();
    let tap = |f: &Frame, g: &Game| {
        let (_, lens) = f.lens.unwrap();
        let (x, y) = lens.pixel(east);
        f.hit(g, x, y, false).unwrap()
    };
    f.draw(&mut g, &mut c, &title, 1);
    let first = tap(&f, &g);
    assert_eq!(first, Action::Cell(east, false));
    assert!(matches!(g.act(first, 2), Effect::Send(_)));

    // Permissions and the action tick have advanced, but geometry has not.
    v.shown.cursor.sequence += 1;
    v.shown.cursor.tick += 100;
    v.picture_current = false;
    g.receive(Box::new(v.clone()), 3);
    assert!(matches!(g.finish_input(4), Effect::None));
    f.draw(&mut g, &mut c, &title, 3400);
    let repeat = tap(&f, &g);
    assert!(matches!(g.act(repeat, 3401), Effect::None));
    let key = f.key(&mut g, KeyCode::ArrowRight).unwrap();
    assert!(matches!(g.act(key, 3402), Effect::None));

    v.shown.cursor.sequence += 1;
    v.picture_sequence = v.shown.cursor.sequence;
    v.picture_current = true;
    for cell in &mut v.visible {
        cell.position.x -= 1;
    }
    let fresh = v.shown.clone();
    g.receive(Box::new(v), 3500);
    f.draw(&mut g, &mut c, &title, 3900);
    let next = tap(&f, &g);
    let Effect::Send(input) = g.act(next, 3901) else {
        panic!("a fresh picture permits an intentional second step");
    };
    assert_eq!(input.shown, fresh);
    assert!(matches!(input.command, Cmd::Move(Direction::East)));
}

#[test]
fn adjacent_contacts_open_or_attack_only_disclosed_targets() {
    let mut v = picture();
    let pos = v.visible[1].position;
    let foe = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
    assert_eq!(foe.position, pos);
    let id = foe.id;
    assert!(controls::tap(&v, pos).is_none());
    v.actors.iter_mut().find(|a| a.id == id).unwrap().hostile = true;
    assert!(matches!(controls::tap(&v,pos),Some(Cmd::Attack(target)) if target==id));
    v.actors.retain(|a| a.is_self);
    let door = DoorTarget::from_digest([9; 32]);
    v.visible[1].door = Some(DoorView {
        id: door,
        name: "Oak door".into(),
        description: String::new(),
        open: false,
        reachable: true,
        approaches: vec![],
        asset: None,
    });
    assert!(matches!(controls::tap(&v,pos),Some(Cmd::Door(target,true)) if target==door));
    assert!(
        matches!(controls::direction(&v,Direction::East),Cmd::Door(target,true) if target==door)
    );
    v.visible[1].door.as_mut().unwrap().open = true;
    assert!(matches!(
        controls::tap(&v, pos),
        Some(Cmd::Move(Direction::East))
    ));
    v.visible[1].door = None;
    let t = TrapTarget::from_digest([6; 32]);
    v.visible[1].trap = Some(TrapView {
        id: t,
        reachable: true,
        family: None,
    });
    assert!(matches!(controls::tap(&v,pos),Some(Cmd::ExamineTrap(id)) if id==t));
    v.visible[1].trap.as_mut().unwrap().reachable = false;
    assert!(controls::tap(&v, pos).is_none());
}

#[test]
fn covered_loot_respects_the_presented_name_and_never_replaces_a_melee_tap() {
    use tor_protocol::{
        GroundItemView, ItemClass, ItemTarget, ObjectPresentation, ObjectPresentationKind,
    };
    use tor_sprite::{
        canvas::{Canvas, Picture},
        ui::Frame,
    };
    use winit::keyboard::KeyCode;
    let at = Position { x: 1, y: 0, z: 0 };
    let mut v = picture_with(|o| {
        let mut item = o.inventory[0].clone();
        item.id = ItemTarget::from_digest([93; 32]);
        item.identity = ItemClass::Misc.unknown_identity();
        item.knowledge = Default::default();
        item.name = "object".into();
        item.appearance = "object".into();
        item.description.clear();
        item.quantity = 1;
        item.asset = None;
        item.known_supply = None;
        o.ground_items = vec![GroundItemView {
            item,
            position: at,
            reachable: false,
            supply_reachable: false,
            presentation: Some(ObjectPresentation {
                name: "silver flask".into(),
                asset: None,
                kind: ObjectPresentationKind::Item {
                    class: ItemClass::Potion,
                },
            }),
        }];
    });
    let foe = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
    foe.hostile = true;
    let target = foe.id;
    let mut head = foe.clone();
    head.position.z += 1;
    v.actors.push(head);
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    assert_eq!(g.board.at(g.view.as_ref().unwrap(), (at.x, at.y)), Some(at));
    assert!(matches!(g.act(Action::Cell(at, true), 1), Effect::None));
    assert_eq!(g.page, Page::Inspect(at));
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    let title = Picture::title();
    f.draw(&mut g, &mut c, &title, 2);
    assert_eq!(f.key(&mut g, KeyCode::Enter), Some(Action::Interact(at)));
    let row = f
        .buttons
        .iter()
        .find(|b| b.label == "Silver flask")
        .unwrap();
    let (x, y) = row.rect.center();
    let read = f.hit(&g, x, y, false).unwrap();
    assert_eq!(f.key(&mut g, KeyCode::Digit2), Some(read.clone()));
    assert!(matches!(g.act(read, 3), Effect::None));
    f.draw(&mut g, &mut c, &title, 4);
    assert_eq!(f.buttons.len(), 1);
    assert_eq!(f.buttons[0].action, Action::Back);
    assert!(matches!(
        g.act(Action::Step(Direction::East), 5),
        Effect::None
    ));
    assert!(g.ready && g.fetch.is_none());
    g.act(Action::Back, 6);
    assert_eq!(g.page, Page::Inspect(at));
    g.act(Action::Back, 7);
    assert_eq!(g.page, Page::Field);
    let Effect::Send(input) = g.act(Action::Cell(at, false), 8) else {
        panic!("the creature keeps the main tap");
    };
    assert!(matches!(input.command, Cmd::Attack(id) if id == target));
}

#[test]
fn creature_above_an_item_is_the_top_tap_target() {
    let mut v = picture();
    let above = Position { x: 1, y: 0, z: 1 };
    let foe = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
    foe.position = above;
    foe.hostile = true;
    let actor = foe.id;
    let i = &v.inventory[0];
    v.items = vec![model::GroundItem {
        surface: i.surface,
        model: i.model,
        id: i.id,
        class: i.class,
        name: "Ring".into(),
        quantity: 1,
        description: String::new(),
        position: v.visible[1].position,
        reachable: true,
        corpse_seed: None,
        corpse_gender: None,
        corpse_model: model::CreatureModel::Human,
    }];
    for _ in 0..2 {
        let mut board = tor_sprite::board::Board::default();
        board.update(None, &v, 0);
        assert_eq!(board.at(&v, (1, 0)), Some(above));
        assert!(matches!(controls::tap(&v,above),Some(Cmd::Attack(id)) if id==actor));
        v.items.reverse();
        v.actors.reverse();
    }
}

#[test]
fn automatic_approach_does_not_walk_into_a_trap() {
    let mut v = picture();
    let foe = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
    let at = v.visible[2].position;
    foe.position = at;
    foe.hostile = true;
    assert!(matches!(
        controls::tap(&v, at),
        Some(Cmd::Move(Direction::East))
    ));
    v.visible[1].trap = Some(TrapView {
        id: TrapTarget::from_digest([22; 32]),
        reachable: true,
        family: None,
    });
    assert!(controls::tap(&v, at).is_none());
    assert!(matches!(
        controls::direction(&v, Direction::East),
        Cmd::Move(Direction::East)
    ));
}

#[test]
fn item_menu_uses_only_the_authorized_operations_and_real_item() {
    let v = picture();
    let item = &v.inventory[0];
    let id = item.id;
    let menu = controls::operations(&v, item);
    assert!(menu.contains(&ItemOperation::Ignite));
    assert!(!menu.contains(&ItemOperation::Drink));
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g.act(Action::Open(Page::Item(id)), 0);
    assert!(matches!(
        g.act(Action::Use(id, ItemOperation::Drink), 0),
        Effect::None
    ));
    let Effect::Send(input) = g.act(Action::Use(id, ItemOperation::Ignite), 0) else {
        panic!()
    };
    assert!(matches!(input.command,Cmd::Use(item,ItemOperation::Ignite) if item==id));
}

#[test]
fn weapon_swaps_only_use_an_offered_attack_slot() {
    let mut v = picture();
    let id = v.inventory[0].id;
    let mut weapon = tor_protocol::EquipmentSlot {
        id: "weapon".into(),
        name: "Weapon".into(),
        equipped_phrase: "in hand".into(),
        requires_attack: true,
    };
    v.inventory[0].can_equip = true;
    v.inventory[0].equipped = None;
    let index = v.equipment.items.iter().position(|i| i.item == id).unwrap();
    v.equipment.items[index].slot = Some(weapon.clone());
    v.equipment.items[index].equipped_slot = None;
    v.equipment.slots = vec![weapon.clone()];
    assert!(controls::operations(&v, &v.inventory[0]).contains(&ItemOperation::Wield));
    v.equipment.slots.clear();
    assert!(!controls::operations(&v, &v.inventory[0]).contains(&ItemOperation::Wield));
    weapon.requires_attack = false;
    v.equipment.items[index].slot = Some(weapon.clone());
    v.equipment.slots = vec![weapon];
    assert!(!controls::operations(&v, &v.inventory[0]).contains(&ItemOperation::Wield));
    assert!(controls::operations(&v, &v.inventory[0]).contains(&ItemOperation::Equip));
}

fn occupied_weapon_slot() -> (View, tor_protocol::ItemTarget, tor_protocol::ItemTarget) {
    let mut v = picture();
    let id = v.inventory[0].id;
    let old = tor_protocol::ItemTarget::from_digest([33; 32]);
    let weapon = tor_protocol::EquipmentSlot {
        id: "weapon".into(),
        name: "Weapon".into(),
        equipped_phrase: "in hand".into(),
        requires_attack: true,
    };
    v.can_act = true;
    v.inventory[0].can_equip = true;
    v.inventory[0].equipped = None;
    let index = v.equipment.items.iter().position(|i| i.item == id).unwrap();
    v.equipment.items[index].slot = Some(weapon.clone());
    v.equipment.items[index].equipped_slot = None;
    v.equipment.slots = vec![weapon];
    let mut held = v.inventory[0].clone();
    held.id = old;
    held.can_equip = false;
    held.equipped = Some("in hand".into());
    v.inventory.push(held);
    let mut use_item = v.equipment.items[index].clone();
    use_item.item = old;
    use_item.equipped_slot = Some(0);
    v.equipment.items.push(use_item);
    (v, id, old)
}

#[test]
fn replacement_is_one_wield_choice_and_only_continues_after_a_confirmed_removal() {
    let (v, id, old) = occupied_weapon_slot();
    let start = || {
        let mut game = Game::default();
        game.receive(Box::new(v.clone()), 1);
        game.ready = true;
        let Effect::Send(input) = game.act(Action::Use(id, ItemOperation::Wield), 2) else {
            panic!("no removal")
        };
        assert!(matches!(input.command, Cmd::Use(which,ItemOperation::Unequip) if which == old));
        assert!(!game.ready);
        game
    };
    let mut unchanged = start();
    assert!(matches!(unchanged.finish_input(3), Effect::None));
    let mut success = start();
    let mut removed = v.clone();
    removed.inventory.last_mut().unwrap().equipped = None;
    removed.equipment.items.last_mut().unwrap().equipped_slot = None;
    success.receive(Box::new(removed.clone()), 4);
    assert!(!success.ready);
    let Effect::Send(next) = success.finish_input(5) else {
        panic!("no replacement")
    };
    assert!(matches!(next.command,Cmd::Use(which,ItemOperation::Equip) if which==id));
    assert!(matches!(success.finish_input(6), Effect::None));
    assert!(success.ready);
    for mutation in [0, 1, 2, 3, 4] {
        let mut aborted = start();
        let mut stale = removed.clone();
        match mutation {
            0 => stale.has_control = false,
            1 => stale.context.epoch += 1,
            2 => stale.inventory.retain(|item| item.id != id),
            3 => stale.equipment.slots.clear(),
            _ => stale.can_act = false,
        }
        aborted.receive(Box::new(stale), 7);
        assert!(matches!(aborted.finish_input(8), Effect::None));
        aborted.receive(Box::new(removed.clone()), 9);
        assert!(matches!(aborted.finish_input(10), Effect::None));
    }
}

fn interrupt_replacement(swap: bool, key: winit::keyboard::KeyCode) {
    use tor_sprite::ui::Frame;
    use winit::keyboard::KeyCode;

    let (mut removed, next, old) = occupied_weapon_slot();
    let mut game = Game::default();
    game.receive(Box::new(removed.clone()), 1);
    game.ready = true;
    let mut frame = Frame::default();
    game.act(Action::Open(Page::Item(next)), 2);
    let command = if swap {
        assert!(matches!(game.act(Action::Secondary(next), 3), Effect::None));
        assert_eq!(game.loadout.secondary, Some(next));
        frame.key(&mut game, KeyCode::KeyV).unwrap()
    } else {
        Action::Use(next, ItemOperation::Wield)
    };
    let Effect::Send(input) = game.act(command, 4) else {
        panic!("expected to put the held weapon away")
    };
    assert!(matches!(input.command, Cmd::Use(id, ItemOperation::Unequip) if id == old));
    assert!(!game.ready);
    let back = frame.key(&mut game, key).unwrap();
    assert_eq!(back, Action::Back);
    assert!(matches!(game.act(back, 5), Effect::None));
    assert_eq!(game.page, Page::Pause);
    assert!(!game.ready);

    // The server still completes the removal. Its next Ready must not
    // spend a second turn on the replacement behind the menu.
    removed.inventory.last_mut().unwrap().equipped = None;
    removed.equipment.items.last_mut().unwrap().equipped_slot = None;
    game.receive(Box::new(removed), 6);
    assert!(matches!(game.finish_input(7), Effect::None));
    assert_eq!(game.page, Page::Pause);
    assert!(game.ready);
    assert_eq!(game.loadout.secondary, swap.then_some(next));
    assert!(matches!(game.act(Action::Back, 8), Effect::None));
    assert_eq!(game.page, Page::Field);
    if swap {
        let Effect::Send(retry) = game.act(Action::SwapWeapons, 9) else {
            panic!("expected a fresh swap to draw the secondary")
        };
        assert!(matches!(retry.command, Cmd::Use(id, ItemOperation::Wield) if id == next));
    }
}

#[test]
fn escape_stops_the_unsent_half_of_a_weapon_swap() {
    interrupt_replacement(true, winit::keyboard::KeyCode::Escape);
}

#[test]
fn android_back_stops_the_unsent_half_of_pack_wield() {
    interrupt_replacement(false, winit::keyboard::KeyCode::BrowserBack);
}

#[test]
fn opening_the_menu_preserves_an_already_sent_single_weapon_stow() {
    let (mut removed, _, old) = occupied_weapon_slot();
    let mut game = Game::default();
    game.receive(Box::new(removed.clone()), 1);
    game.ready = true;
    let Effect::Send(input) = game.act(Action::SwapWeapons, 2) else {
        panic!("expected a single stow")
    };
    assert!(matches!(input.command, Cmd::Use(id, ItemOperation::Unequip) if id == old));
    assert!(matches!(game.act(Action::Back, 3), Effect::None));
    assert_eq!(game.loadout.secondary, None);
    removed.inventory.last_mut().unwrap().equipped = None;
    removed.equipment.items.last_mut().unwrap().equipped_slot = None;
    game.receive(Box::new(removed), 4);
    assert!(matches!(game.finish_input(5), Effect::None));
    assert_eq!(game.loadout.secondary, Some(old));
    assert_eq!(game.page, Page::Pause);
}

#[test]
fn the_player_picks_one_of_two_visible_bodies_for_shots_rays_wands_and_skills() {
    use model::ProjectileStep;
    use tor_protocol::{ActorTarget, DeviceActivation};
    use tor_sprite::{
        canvas::{Canvas, Picture},
        game::Shot,
        ui::Frame,
    };
    use winit::keyboard::KeyCode;
    let mut v = picture();
    let mut obs = test_support::observation();
    let mut bat = obs.visible_actors[0].clone();
    bat.name = "bat".into();
    bat.position.z += 1;
    bat.id = ActorTarget::from_digest([9; 32]);
    let above = bat.position;
    let bat_id = bat.id;
    obs.visible_actors.push(bat);
    let mut bird = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
    bird.position = above;
    bird.id = bat_id;
    bird.name = "bat".into();
    v.actors.push(bird);
    let mut high = v.visible[1].clone();
    high.position = above;
    high.key = "sky".into();
    v.visible.push(high);
    let mut ray = test_support::ability("ray");
    ray.target_kind = AbilityTargetKind::DirectionalRay;
    v.abilities = vec![
        model::Ability::project(&obs, test_support::ability("strike")),
        model::Ability::project(&obs, ray),
    ];
    let wand = v.inventory[0].id;
    v.inventory[0].device = Some(DeviceActivation::Direction);
    let mut frame = Frame::default();
    let mut c = Canvas::new(1120, 700);
    let title = Picture::title();
    for aim in [
        Aim::Shot,
        Aim::Ability("ray".into(), AbilityTargetKind::DirectionalRay),
        Aim::Ability("strike".into(), AbilityTargetKind::Actor),
        Aim::Device(wand, DeviceActivation::Direction),
    ] {
        let mut g = Game {
            ready: true,
            touch: true,
            ..Game::default()
        };
        g.receive(Box::new(v.clone()), 1);
        if aim == Aim::Shot {
            g.projectile(Some(Shot {
                aiming: true,
                ..Shot::default()
            }));
        } else {
            g.aim = Some(aim.clone());
        }
        frame.draw(&mut g, &mut c, &title, 2);
        let tap = frame.hit(&g, c.w / 2 + 64, c.h / 2, false).unwrap();
        assert!(
            matches!(g.act(tap, 3), Effect::None),
            "{aim:?} fired without a choice"
        );
        assert!(g.ready);
        frame.draw(&mut g, &mut c, &title, 4);
        let label = if aim == Aim::Shot {
            "At your level · Sentinel"
        } else {
            "1 tile above · Bat"
        };
        let (index, row) = frame
            .buttons
            .iter()
            .enumerate()
            .find(|(_, b)| b.label == label)
            .unwrap();
        let (x, y) = row.rect.center();
        let choice = frame.hit(&g, x, y, false).unwrap();
        let key = [KeyCode::Digit1, KeyCode::Digit2][index];
        assert_eq!(frame.key(&mut g, key), Some(choice.clone()));
        let Effect::Send(sent) = g.act(choice.clone(), 5) else {
            panic!("expected one commitment")
        };
        match aim {
            Aim::Shot => assert!(matches!(
                sent.command,
                Cmd::Projectile(ProjectileStep::FireCell([1, 0, 0]))
            )),
            Aim::Ability(_, AbilityTargetKind::Actor) => assert!(
                matches!(sent.command, Cmd::Ability(_, AbilityTarget::Actor(id)) if id == bat_id)
            ),
            Aim::Ability(_, _) => assert!(matches!(
                sent.command,
                Cmd::Ability(_, AbilityTarget::Cell([1, 0, 1]))
            )),
            Aim::Device(_, _) => {
                assert!(matches!(sent.command, Cmd::ZapCell(id, [1, 0, 1]) if id == wand))
            }
            _ => unreachable!(),
        }
        assert!(matches!(g.act(choice, 6), Effect::None));
    }
}

#[test]
fn two_disclosed_parts_of_the_same_tall_creature_still_take_one_tap() {
    let mut v = picture();
    let mut head = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
    let feet = head.position;
    head.position.z += 1;
    v.actors.push(head);
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g.projectile(Some(tor_sprite::game::Shot {
        aiming: true,
        ..Default::default()
    }));
    let Effect::Send(sent) = g.act(Action::Cell(feet, false), 1) else {
        panic!("single target")
    };
    assert!(matches!(
        sent.command,
        Cmd::Projectile(model::ProjectileStep::FireCell([1, 0, 0]))
    ));
}

#[test]
fn projectile_picker_uses_the_disclosed_item_and_keeps_its_choice_index() {
    use tor_client_3d_model::ProjectileStep;
    use tor_sprite::{
        canvas::{Canvas, Picture},
        game::Shot,
        ui::Frame,
    };
    let mut v = picture();
    let item = &mut v.inventory[0];
    item.name = "Throwing knife".into();
    let id = item.id;
    let absent = tor_protocol::ItemTarget::from_digest([187; 32]);
    assert_ne!(absent, id);
    let mut g = Game {
        ready: true,
        ..Default::default()
    };
    g.receive(Box::new(v), 0);
    g.projectile(Some(Shot {
        items: vec![absent, id],
        ..Default::default()
    }));
    let mut f = Frame::default();
    f.draw(&mut g, &mut Canvas::new(1080, 600), &Picture::title(), 0);
    let available = f
        .buttons
        .iter()
        .find(|b| b.label.starts_with("Throwing knife"))
        .unwrap();
    assert!(matches!(
        available.action,
        Action::Projectile(ProjectileStep::Choose(1))
    ));
    assert!(!f
        .buttons
        .iter()
        .any(|b| matches!(b.action, Action::Projectile(ProjectileStep::Choose(0)))));
    assert!(f.buttons.iter().all(|b| !b.label.contains("socket")));
}

#[test]
fn touch_and_key_choices_use_the_same_skill_and_the_exact_stack() {
    use tor_protocol::{AbilityCost, AbilityReach, AbilitySupplyCost, SupplyAccess, SupplyView};
    use tor_sprite::{
        canvas::{Canvas, Picture},
        ui::Frame,
    };
    use winit::keyboard::KeyCode;
    let v = picture_with(|o| {
        o.inventory[0].known_supply = Some(SupplyView {
            id: "private.fuel".into(),
            name: "Fuel".into(),
        });
        let mut a = test_support::ability("private.fire");
        a.name = "Tend the fire".into();
        a.target_kind = AbilityTargetKind::SelfOnly;
        a.reach = AbilityReach::SelfOnly;
        a.cost = Some(AbilityCost {
            resource: test_support::content("concentration"),
            start: 3,
            resolution: 4,
        });
        a.supply_costs.push(AbilitySupplyCost {
            supply: "private.fuel".into(),
            name: "Fuel".into(),
            quantity: 1,
            access: SupplyAccess::CarriedOnly,
        });
        o.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(a);
    });
    let item = v.inventory[0].id;
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g.open(Page::Skills);
    let mut f = Frame::default();
    let mut c = Canvas::new(760, 520);
    let title = Picture::title();
    f.draw(&mut g, &mut c, &title, 1);
    let skill = &f.buttons[0];
    assert_eq!(skill.label, "Tend the fire");
    assert!(
        skill.rect.h > 65,
        "a long cost needs a second line inside the hit target"
    );
    let (x, _) = skill.rect.center();
    let action = f
        .hit(&g, x, skill.rect.y + skill.rect.h - 4, false)
        .unwrap();
    assert_eq!(f.key(&mut g, KeyCode::Digit1), Some(action.clone()));
    assert!(matches!(g.act(action, 2), Effect::None));
    assert_eq!(g.page, Page::Supplies);
    f.draw(&mut g, &mut c, &title, 3);
    assert!(f.buttons.iter().all(|b| !b.label.contains("private.")));
    let source = f
        .buttons
        .iter()
        .find(|b| b.action == Action::ChooseSupply(item))
        .unwrap();
    let (x, y) = source.rect.center();
    let click = f.hit(&g, x, y, false).unwrap();
    assert!(matches!(g.act(click, 4), Effect::None));
    f.draw(&mut g, &mut c, &title, 5);
    let confirm = f.key(&mut g, KeyCode::Enter).unwrap();
    assert_eq!(confirm, Action::UseSelectedSupplies);
    let Effect::Send(input) = g.act(confirm, 6) else {
        panic!()
    };
    assert!(
        matches!(input.command, Cmd::AbilityWithSupplies(id, _, items) if id == "private.fire" && items == [item])
    );
}

#[test]
fn aiming_tracks_the_kind_of_target_and_physical_offsets() {
    let mut v = picture();
    let at = v.visible[3].position;
    let mut ray = test_support::ability("ray");
    ray.name = "A beam".into();
    ray.target_kind = AbilityTargetKind::DirectionalRay;
    v.abilities
        .push(model::Ability::project(&test_support::observation(), ray));
    let aim = Aim::Ability("ray".into(), AbilityTargetKind::DirectionalRay);
    assert!(matches!(
        controls::aim_at(&v, &aim, at),
        Some(Cmd::Ability(_, AbilityTarget::Cell([3, 0, 0])))
    ));
    assert!(controls::aim_at(&v, &aim, v.feet).is_none());
    assert!(controls::aim_at(&v, &aim, Position { x: 50, ..at }).is_none());
    v.abilities.clear();
    assert!(controls::aim_at(&v, &aim, at).is_none());
}

#[test]
fn selecting_a_foe_only_animates_after_work_is_confirmed() {
    use tor_client_common::compositor::{ActorSpan, SpanEnd, SpanKind, StrikeMark};
    use tor_sprite::{board::Lens, canvas::Canvas};
    let mut g = Game::default();
    let mut before = picture();
    let mut after = picture();
    for v in [&mut before, &mut after] {
        let actor = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
        actor.position = Position { x: 1, y: 0, z: 0 };
        actor.hostile = true;
    }
    let hero = before.actors.iter().find(|a| a.is_self).unwrap().id;
    let target = before.actors.iter().find(|a| !a.is_self).unwrap();
    let at = target.position;
    let id = target.id;
    g.receive(Box::new(before), 10);
    g.ready = true;
    let Effect::Send(input) = g.act(Action::Cell(at, false), 30) else {
        panic!("expected a melee intention")
    };
    assert!(matches!(input.command,Cmd::Attack(t) if t==id));
    g.board.intend(g.view.as_deref().unwrap(), &input.command);
    assert!(!g.board.animated(30));
    after.activity.spans.push((
        0,
        ActorSpan {
            actor: hero,
            kind: SpanKind::OwnWork,
            start: 0,
            strikes: vec![StrikeMark {
                tick: 40,
                ordinal: None,
            }],
            end: SpanEnd::Exact(100),
            frame: 1,
        },
    ));
    g.receive(Box::new(after), 50);
    let v = g.view.as_deref().unwrap();
    let mut c = Canvas::new(320, 240);
    let mut phases = Vec::new();
    for t in (50..410).step_by(30) {
        g.board.draw(
            v,
            &mut c,
            Lens {
                x: 160,
                y: 120,
                size: 64,
            },
            t,
            None,
            false,
        );
        let pose = g.board.sample(v);
        if pose.pose == "melee" {
            phases.push(pose.phase);
        }
    }
    assert!(phases.contains(&0) && phases.contains(&3) && phases.contains(&7));
    assert!(!g.ready, "cosmetic playback may never grant another turn");
}

#[test]
fn choosing_a_mage_changes_only_the_selected_adventure() {
    use tor_sprite::{
        game::{Action, Adventurer, Game},
        ui::Frame,
    };
    use winit::keyboard::KeyCode;
    let mut g = Game {
        scenarios: vec!["sunken-wilds".into(), "rogue".into()],
        ..Game::default()
    };
    let mut f = Frame::default();
    g.act(Action::Scenario(0), 0);
    assert_eq!(g.adventurer.for_scenario(&g.scenarios[0]), Some(1));
    let choose = f.key(&mut g, KeyCode::KeyM).unwrap();
    assert_eq!(choose, Action::SelectHero(Adventurer::Mage));
    g.act(choose, 5);
    assert_eq!(g.adventurer.for_scenario(&g.scenarios[0]), Some(2));
    g.act(Action::Back, 6);
    g.act(Action::Scenario(1), 7);
    assert_eq!(g.adventurer, Adventurer::Warrior);
    assert_eq!(g.adventurer.for_scenario(&g.scenarios[1]), None);
    assert_eq!(f.key(&mut g, KeyCode::KeyM), None);
}

fn through_the_veil() -> View {
    use tor_protocol::{EchoActor, EchoCell, PlaneEcho, PlaneRef, PlaneView};
    picture_with(|o| {
        o.position = Position { x: 0, y: 0, z: 0 };
        o.visible_actors.clear();
        o.ground_items.clear();
        o.plane = Some(PlaneView {
            plane: PlaneRef {
                key: "away".into(),
                description: "a sea of mist".into(),
                known: false,
            },
            echoes: vec![PlaneEcho {
                plane: PlaneRef {
                    key: "neighbor".into(),
                    description: "the material world".into(),
                    known: true,
                },
                cells: vec![EchoCell {
                    key: "no-travel".into(),
                    position: Position { x: 1, y: 0, z: 0 },
                    wall: true,
                    material: "slate".into(),
                }],
                actors: vec![EchoActor {
                    position: Position { x: -1, y: 0, z: 0 },
                    name: "guardian".into(),
                }],
            }],
        });
    })
}

#[test]
fn echoes_trace_only_disclosed_space_without_changing_targets_or_overpainting_danger() {
    use tor_sprite::{board::Board, canvas::Canvas};
    let draw = |v: &View, aim: bool| {
        let mut b = Board::default();
        b.update(None, v, 1);
        let mut c = Canvas::new(480, 280);
        let lens = b.lens(v, &c, (0, 0), 48, 1);
        b.draw(v, &mut c, lens, 1, None, aim);
        let count = |x| {
            let (cx, cy) = lens.pixel(Position { x, y: 0, z: 0 });
            (cy - 24..cy + 24)
                .map(|y| {
                    let start = (y * c.w + cx - 24) as usize;
                    c.pixels[start..start + 48]
                        .iter()
                        .filter(|p| **p == 0x739eb5)
                        .count()
                })
                .sum::<usize>()
        };
        (b, count(-1), count(1))
    };
    let mut v = through_the_veil();
    let (board, figure, wall) = draw(&v, false);
    assert!(
        figure > 0 && wall > 0,
        "separate traces for the figure and stone"
    );
    assert!(board.at(&v, (-1, 0)).is_none());
    assert!(controls::tap(&v, v.echoes[0].actors[0].position).is_none());
    assert!(matches!(
        controls::tap(&v, v.echoes[0].cells[0].position),
        Some(Cmd::Move(Direction::East))
    ));
    let (_, figure, wall) = draw(&v, true);
    assert_eq!((figure, wall), (0, 0), "keep aim clear of echoes");
    v.echoes[0].actors[0].position.z = 1;
    v.visible[1].trap = Some(TrapView {
        id: TrapTarget::from_digest([42; 32]),
        family: None,
        reachable: false,
    });
    let (_, figure, wall) = draw(&v, false);
    assert_eq!((figure, wall), (0, 0));
    v.visible[1].trap = None;
    v.echoes.clear();
    let (_, figure, wall) = draw(&v, false);
    assert_eq!((figure, wall), (0, 0), "echoes never become terrain memory");
}

#[test]
fn returning_requires_an_explicit_current_attempt_from_plane_travel() {
    use tor_sprite::{
        canvas::{Canvas, Picture},
        ui::Frame,
    };
    let mut g = Game {
        ready: true,
        ..Default::default()
    };
    let v = through_the_veil();
    g.receive(Box::new(v.clone()), 0);
    let art = Picture::title();
    let choose = |g: &mut Game, name: &str| {
        let mut frame = Frame::default();
        frame.draw(g, &mut Canvas::new(960, 580), &art, 3);
        let (x, y) = frame
            .buttons
            .iter()
            .find(|b| b.label == name)
            .unwrap_or_else(|| panic!("missing {name}"))
            .rect
            .center();
        frame.hit(g, x, y, false).unwrap()
    };
    g.open(Page::Journal);
    let read = choose(&mut g, "Plane sight");
    assert!(matches!(g.act(read, 4), Effect::None));
    assert!(matches!(g.act(Action::Wait, 5), Effect::None));
    assert!(matches!(g.act(Action::Return, 6), Effect::None));
    g.act(Action::Back, 7);
    assert_eq!(g.page, Page::Journal);
    g.open(Page::Actions);
    let open = choose(&mut g, "Plane travel");
    assert!(matches!(g.act(open.clone(), 8), Effect::None));
    assert!(matches!(
        g.act(Action::Step(Direction::East), 9),
        Effect::None
    ));
    let attempt = choose(&mut g, "Try to return home");
    g.act(Action::Back, 10);
    assert_eq!(g.page, Page::Actions);
    assert!(matches!(g.act(attempt.clone(), 11), Effect::None));
    g.act(open.clone(), 12);
    let mut observer = v.clone();
    observer.has_control = false;
    g.receive(Box::new(observer), 13);
    assert_eq!(g.page, Page::Field);
    assert!(matches!(g.act(attempt.clone(), 14), Effect::None));
    g.receive(Box::new(v.clone()), 15);
    g.open(Page::Actions);
    g.act(open, 16);
    let Effect::Send(input) = g.act(attempt.clone(), 17) else {
        panic!("ordinary return")
    };
    assert_eq!(input.shown, v.shown);
    assert!(matches!(input.command, Cmd::ReturnPlane));
    assert!(matches!(g.act(attempt, 18), Effect::None));
}

#[test]
fn a_paid_step_in_place_does_not_prove_the_way_is_blocked() {
    let stayed = "You try to move but stay in place.";
    assert_eq!(controls::explanation(stayed), stayed);
    for line in ["Movement blocked", "The path is obstructed"] {
        assert_eq!(controls::explanation(line), "The way is blocked.");
    }
}

#[test]
fn a_step_in_place_uses_only_the_current_characters_disclosed_struggle() {
    let mut v = picture();
    let stayed = "You try to move but stay in place.";
    for (struggle, result) in [
        (BearTrapStruggle::Free, "You break free of the bear trap."),
        (
            BearTrapStruggle::HeldByAnother,
            "You break free of one bear trap, but another still holds you.",
        ),
        (
            BearTrapStruggle::Held,
            "You struggle, but the bear trap still holds you.",
        ),
    ] {
        v.perceived = vec![
            Perceived::BearTrap { result: struggle },
            Perceived::NothingHappened {},
        ];
        assert_eq!(controls::action_feedback(stayed, Some(&v)), result);
        assert_eq!(
            controls::action_feedback("Movement blocked", Some(&v)),
            "The way is blocked."
        );
        v.has_control = false;
        assert_eq!(controls::action_feedback(stayed, Some(&v)), stayed);
        v.has_control = true;
        // An author's words about a trap are not the character's struggle.
        v.perceived = vec![Perceived::NothingHappened {}];
        v.narration = vec![result.into()];
        assert_eq!(controls::action_feedback(stayed, Some(&v)), stayed);
    }
}

#[test]
fn no_ammunition_explains_why_the_bow_could_not_fire() {
    assert_eq!(
        controls::action_feedback("No compatible ammunition for this launcher.", None),
        "No compatible ammunition for this weapon."
    );
    assert_eq!(
        controls::explanation("No accessible supply: fuel"),
        "You lack the supplies for that."
    );
}

#[test]
fn refusals_do_not_echo_wire_errors() {
    for line in [
        "no control over actor:42",
        "denied by stream 0xdeadbeef",
        "stale ReplyContext at 3",
    ] {
        let text = controls::explanation(line);
        assert!(!text.contains(':') && !text.contains("0x") && !text.contains("ReplyContext"));
    }
}

// A flying enemy's crest can extend into the square above. Both inspection
// and primary click must select the painted body, not that empty floor.
#[test]
fn clicking_the_badge_of_a_flying_target_aims_the_equipped_bow() {
    use tor_sprite::{
        canvas::{Canvas, Picture, ROSE},
        ui::Frame,
    };
    let mut v = picture_with(|o| {
        let mut ability = test_support::ability("launch");
        ability.target_kind = AbilityTargetKind::DirectionalProjectile;
        ability.reach = tor_protocol::AbilityReach::Projectile;
        o.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(ability);
    });
    v.inventory[0].equipped = Some("in hand".into());
    v.inventory[0].launch_range = Some(tor_protocol::ProjectileRangeView {
        short_cells: 3,
        long_cells: 6,
    });
    let at = Position { x: 2, y: 0, z: 0 };
    let foe = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
    foe.hostile = true;
    foe.airborne = true;
    foe.position = at;
    let mut above = v.visible[2].clone();
    above.key = "above".into();
    above.position.y -= 1;
    v.visible.push(above);
    let mut g = Game {
        touch: true,
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    let mut f = Frame::default();
    let mut c = Canvas::new(1120, 700);
    let title = Picture::title();
    f.draw(&mut g, &mut c, &title, 0);
    let lens = f.lens.unwrap().1;
    let (x, y) = lens.pixel(at);
    let crest = (y - lens.size..y)
        .find_map(|py| {
            (x..x + lens.size / 2)
                .find(|px| c.pixels[(py * c.w + px) as usize] == ROSE)
                .map(|px| (px, py))
        })
        .expect("visible hostile crest");
    f.mouse = Some(crest);
    f.draw(&mut g, &mut c, &title, 1);
    assert_eq!(f.highlighted, Some(at));
    assert_eq!(
        f.hit(&g, crest.0, crest.1, true),
        Some(Action::Cell(at, true))
    );
    let action = f.hit(&g, crest.0, crest.1, false).unwrap();
    let Effect::Send(input) = g.act(action, 2) else {
        panic!("expected shot")
    };
    assert!(
        matches!(input.command,Cmd::Projectile(model::ProjectileStep::Start(id)) if id=="launch")
    );
}
