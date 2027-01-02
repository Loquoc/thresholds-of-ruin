use super::*;
use tor_client_3d_model::{actor_model, creature_model, ItemModel, Wearing};
use tor_client_common::{Palette, ROGUE_CREATURE_ALIASES};
use tor_protocol::{ActorTarget, ActorView, PaletteBody, PaletteUpdate, Position};

fn palette(assets: &[&str]) -> Palette {
    let mut palette = Palette::default();
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: assets.iter().map(|s| (*s).to_owned()).collect(),
        },
    });
    palette
}

pub(super) fn figure(model: CreatureModel) -> Actor {
    Actor {
        airborne: false,
        appearance_seed: None,
        gender: None,
        model,
        wearing: Wearing::default(),
        attire: Default::default(),
        id: ActorTarget::from_digest([4; 32]),
        name: String::new(),
        description: String::new(),
        position: Position { x: 0, y: 0, z: 0 },
        hostile: false,
        injury: None,
        is_self: false,
    }
}

// Match opaque pixels in a magnified preview without depending on the
// exact scene position or sampling colors from its backdrop.
fn in_preview(c: &crate::canvas::Canvas, tile: &Tile) -> bool {
    let ink: Vec<_> = tile
        .0
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, p)| (p != 0).then_some(((i % 32) as i32, (i / 32) as i32, p)))
        .collect();
    let (ax, ay, anchor) = ink
        .iter()
        .copied()
        .find(|&(_, _, p)| p != 0x111327)
        .unwrap();
    for y in 70..c.h - 70 {
        for x in 0..c.w / 2 {
            if c.pixels[(y * c.w + x) as usize] != anchor {
                continue;
            }
            for scale in 5..=10 {
                if ink.iter().all(|&(dx, dy, p)| {
                    let x = x + (dx - ax) * scale;
                    let y = y + (dy - ay) * scale;
                    (0..c.w).contains(&x)
                        && (0..c.h).contains(&y)
                        && c.pixels[(y * c.w + x) as usize] == p
                }) {
                    return true;
                }
            }
        }
    }
    false
}

#[test]
fn bestiary_uses_the_real_idle_walk_and_attack_art_without_a_game() {
    use crate::{
        canvas::{Canvas, Picture},
        game::{Effect, Game},
        ui::Frame,
    };
    let mut g = Game::default();
    let mut f = Frame::default();
    let mut c = Canvas::new(960, 580);
    let art = Picture::title();
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    for (label, expected, delay) in [
        ("Bestiary", actor(&hero, 0), 0),
        ("Walk", walking(&hero, 2, 1, 0), 180),
        ("Attack", action(&hero, Motion::Melee, 4, 1, 0), 360),
        (
            "Red sentinel",
            action(&figure(CreatureModel::RedSentinel), Motion::Melee, 4, 1, 0),
            360,
        ),
    ] {
        f.draw(&mut g, &mut c, &art, 500);
        let a = f
            .buttons
            .iter()
            .find(|b| b.label == label)
            .unwrap_or_else(|| panic!("missing {label}"))
            .action
            .clone();
        assert!(matches!(g.act(a, 500), Effect::None));
        f.draw(&mut g, &mut c, &art, 500 + delay);
        assert!(
            in_preview(&c, &expected),
            "{label} did not show the expected pose"
        );
        assert!(g.view.is_none());
    }
}

#[test]
fn the_full_cast_has_distinct_inked_silhouettes_and_two_idle_poses() {
    let rows = gallery();
    assert_eq!(rows.len(), 64);
    for (i, (name, tile)) in rows.iter().enumerate() {
        for (other_name, other) in &rows[..i] {
            assert_ne!(name, other_name);
            assert!(tile != other, "{name} reuses {other_name}");
        }
        let alternate = atlas(i, 1);
        assert!(tile == atlas(i, 0), "{name} has a mismatched sheet index");
        assert!(tile != alternate, "{name} has no idle pose");
        for pose in [tile, alternate] {
            let painted = pose.0.iter().filter(|&&p| p != 0).count();
            assert!((50..850).contains(&painted), "{name}: {painted} pixels");
            assert!(pose.0.contains(&0x111327), "{name} is missing its outline");
            assert_eq!(pose.0[0], 0, "{name} bleeds into a corner");
            assert_eq!(pose.0[1023], 0, "{name} bleeds into a corner");
        }
    }
}

#[test]
fn rogue_aliases_render_distinct_bodies_and_lose_them_on_palette_gap() {
    let keys: Vec<_> = ROGUE_CREATURE_ALIASES
        .iter()
        .map(|&(alias, _)| alias)
        .collect();
    assert_eq!(keys.len(), 26);
    let mut approved = palette(&keys);
    let fallback = sprite(CreatureModel::Placeholder, false, 0);
    let mut seen = Vec::new();
    for &key in &keys {
        let model = creature_model(&approved, Some(key));
        let body = actor(&figure(model), 0);
        assert!(body != fallback, "{key} lacks a sprite");
        assert!(!seen.contains(&body), "{key} reuses another monster");
        seen.push(body);
    }

    assert!(approved.apply(&PaletteUpdate {
        revision: 3,
        body: PaletteBody::Delta {
            base: 2,
            added: Default::default(),
            removed: Default::default(),
        },
    }));
    for &key in &keys {
        assert!(sprite(creature_model(&approved, Some(key)), false, 0) == fallback);
    }
}

#[test]
fn plain_clothing_can_vary_only_by_public_appearance() {
    use tor_protocol::AppearanceSeed;
    use CreatureModel::*;
    for model in [Placeholder, Human, Humanoid] {
        let mut guest = figure(model);
        let bare = actor(&guest, 0);
        assert!(bare == sprite(model, false, 0));
        guest.appearance_seed = Some(AppearanceSeed::from_digest([1; 32]));
        let first = actor(&guest, 0);
        assert!(first != bare, "missing cloth variation for {model:?}");
        guest.name = "red sentinel".into();
        guest.description = "blue sentinel".into();
        guest.hostile = true;
        guest.id = ActorTarget::from_digest([9; 32]);
        guest.position.x = 25;
        assert!(first == actor(&guest, 0));
        guest.appearance_seed = Some(AppearanceSeed::from_digest([2; 32]));
        assert!(first != actor(&guest, 0));
        guest.is_self = true;
        assert!(actor(&guest, 0) == sprite(model, true, 0));
        guest.is_self = false;
        guest.wearing.guard_livery = Some(tor_protocol::livery::Livery::CRIMSON);
        let uniform = actor(&guest, 0);
        guest.appearance_seed = None;
        assert!(uniform == actor(&guest, 0));
    }
}

#[test]
fn a_stitched_hood_stays_on_the_same_figure_through_every_pose() {
    let plain = figure(CreatureModel::Placeholder);
    let mut guest = plain.clone();
    for seed in 1..=8 {
        guest.appearance_seed = Some(tor_protocol::AppearanceSeed::from_digest([seed; 32]));
        let trim = [0xffdf89, 0xaeefe4, 0xf8c6bb, 0xdbccff]
            .into_iter()
            .find(|color| actor(&guest, 0).0.contains(color))
            .expect("visible stitching on the hood");
        for phase in 0..8 {
            let dx = if phase % 2 == 0 { 1 } else { -1 };
            let check = |frame: Tile, neutral: Tile| {
                assert!(frame.0.iter().filter(|&&p| p == trim).count() >= 6);
                for (pixel, original) in frame.0.into_iter().zip(neutral.0) {
                    if !matches!(original, 0x343453 | 0x465575 | 0x748cb2 | 0xa8c8d2) {
                        assert_eq!(pixel, original, "a feature outside the cloth changed");
                    }
                }
            };
            check(resting(&guest, phase, dx, 1), resting(&plain, phase, dx, 1));
            check(walking(&guest, phase, dx, 1), walking(&plain, phase, dx, 1));
            for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                check(
                    action(&guest, motion, phase, dx, 1),
                    action(&plain, motion, phase, dx, 1),
                );
            }
        }
    }
}

#[test]
fn an_approved_mage_or_sentinel_keeps_its_own_colours() {
    use CreatureModel::*;
    for (key, model) in [
        ("creature.humanoid.human.sentinel.blue", BlueSentinel),
        ("creature.humanoid.human.sentinel.red", RedSentinel),
        ("creature.humanoid.human.mage.red", RedMage),
    ] {
        let approved = palette(&[key]);
        let mut guest = figure(creature_model(&approved, Some(key)));
        assert_eq!(guest.model, model);
        guest.appearance_seed = Some(tor_protocol::AppearanceSeed::from_digest([3; 32]));
        assert!(actor(&guest, 0) == sprite(model, false, 0));
        assert_eq!(creature_model(&approved, None), Placeholder);
        assert_eq!(creature_model(&Palette::default(), Some(key)), Placeholder);
    }
}

#[test]
fn labels_and_hidden_metadata_never_choose_a_visible_body() {
    let key = "creature.rogue.dragon";
    let mut visible = ActorView {
        airborne: false,
        appearance_seed: None,
        gender: None,
        name: "Dragon".into(),
        description: key.into(),
        id: ActorTarget::from_digest([7; 32]),
        position: Position { x: 3, y: 2, z: 0 },
        asset: None,
        worn: vec![],
    };
    let approved = palette(&[key]);
    for (asset, authorized) in [(None, &approved), (Some(key.into()), &Palette::default())] {
        visible.asset = asset;
        let mut projected = figure(actor_model(authorized, &visible));
        projected.name.clone_from(&visible.name);
        projected.description.clone_from(&visible.description);
        assert!(actor(&projected, 0) == sprite(CreatureModel::Placeholder, false, 0));
    }
    visible.asset = Some(key.into());
    let projected = figure(actor_model(&approved, &visible));
    assert!(actor(&projected, 0) == sprite(CreatureModel::Dragon, false, 0));
}

#[test]
fn the_delver_keeps_disclosed_transformations() {
    use CreatureModel::*;
    let hero = sprite(Human, true, 0);
    assert!(hero == sprite(Placeholder, true, 0));
    assert!(hero != sprite(Human, false, 0));
    for form in [Snake, Troll, Emu] {
        let mut projected = figure(form);
        projected.is_self = true;
        assert!(actor(&projected, 0) == sprite(form, false, 0));
        assert!(actor(&projected, 0) != hero);
    }
}

#[test]
fn the_delver_shows_weapon_changes_and_respects_the_shield_hand() {
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    let bare = actor(&hero, 0);
    hero.wearing.weapons[0] = Some(ItemModel::Mace);
    let mace = actor(&hero, 0);
    hero.wearing.weapons[0] = Some(ItemModel::Shortbow);
    let bow = actor(&hero, 0);
    assert!(mace != bare && bow != bare && bow != mace);
    hero.wearing.shield = Some(ItemModel::Shield);
    let guarded = actor(&hero, 0);
    assert!(bow != guarded);
    hero.wearing.weapons[1] = Some(ItemModel::Dagger);
    assert!(guarded == actor(&hero, 0));
    hero.wearing.shield = None;
    assert!(bow != actor(&hero, 0));
    hero.wearing.weapons[1] = None;
    hero.wearing.body = Some(ItemModel::RingMail);
    assert!(bow != actor(&hero, 0));
}

#[test]
fn livery_dyes_cloth_and_preserves_a_captured_shield() {
    use tor_protocol::livery::Livery;
    let mut guard = figure(CreatureModel::Sentinel);
    guard.wearing.guard_livery = Some(Livery::CRIMSON);
    guard.wearing.shield = Some(ItemModel::Shield);
    guard.wearing.shield_livery = Some(Livery::ROYAL);
    let captured = actor(&guard, 0);
    guard.wearing.shield_livery = Some(Livery::CRIMSON);
    let matching = actor(&guard, 0);
    assert!(matching != captured);
    guard.wearing.guard_livery = Some(Livery::ROYAL);
    let reversed = actor(&guard, 0);
    assert!(reversed != matching && reversed != captured);
}

#[test]
fn the_adventurers_gear_has_distinct_silhouettes_in_both_poses() {
    use tor_client_3d_model::WearableLook;
    use ItemModel::*;
    for frame in [0, 1] {
        let mut hero = figure(CreatureModel::Human);
        hero.is_self = true;
        let mut seen = vec![actor(&hero, frame)];
        let mut check = |worn: Wearing| {
            hero.wearing = worn;
            let result = actor(&hero, frame);
            assert!(!seen.contains(&result), "missing or duplicate {worn:?}");
            seen.push(result);
        };
        for weapon in [
            Mace, ShortSword, Dagger, Greatsword, Spear, Shortbow, Crossbow, Wand, Staff, Torch,
            Scythe, Pick, Spellbook, Pouch,
        ] {
            check(Wearing {
                weapons: [Some(weapon), None],
                ..Default::default()
            });
        }
        for armor in [LeatherArmor, RingMail, PlateMail] {
            check(Wearing {
                body: Some(armor),
                ..Default::default()
            });
        }
        for worn in [
            Wearing {
                head: Some(RingMail),
                ..Default::default()
            },
            Wearing {
                head: Some(LeatherArmor),
                head_look: Some(WearableLook::Fedora),
                ..Default::default()
            },
            Wearing {
                hands: Some(RingMail),
                ..Default::default()
            },
            Wearing {
                feet: Some(RingMail),
                ..Default::default()
            },
            Wearing {
                back: Some(RingMail),
                ..Default::default()
            },
            Wearing {
                shirt_look: Some(WearableLook::TShirt),
                ..Default::default()
            },
            Wearing {
                shield: Some(Shield),
                ..Default::default()
            },
        ] {
            check(worn);
        }
    }
}

#[test]
fn each_shield_device_is_readable_even_with_the_same_colors() {
    use tor_protocol::livery::{Emblem, Livery};
    let mut knight = figure(CreatureModel::Sentinel);
    knight.wearing.shield = Some(ItemModel::Shield);
    for frame in [0, 1] {
        let mut shields = Vec::new();
        for emblem in Emblem::ALL {
            knight.wearing.shield_livery = Some(Livery {
                emblem: Some(emblem),
                ..Livery::ROYAL
            });
            let result = actor(&knight, frame);
            assert!(!shields.contains(&result), "duplicate device {emblem:?}");
            shields.push(result);
        }
    }
}

#[test]
fn non_humanoid_shapes_never_gain_floating_human_gear() {
    let mut snake = figure(CreatureModel::Snake);
    snake.is_self = true;
    let transformed = actor(&snake, 1);
    snake.wearing.weapons[0] = Some(ItemModel::Mace);
    snake.wearing.body = Some(ItemModel::RingMail);
    assert!(transformed == actor(&snake, 1));
}

#[test]
fn every_model_has_movement_and_contact_poses() {
    for &model in MODELS {
        let mob = figure(model);
        let mut steps = Vec::new();
        for phase in 0..8 {
            let step = walking(&mob, phase, 1, 0);
            assert!(step.0.contains(&0x111327), "missing ink on {model:?}");
            if !steps.contains(&step) {
                steps.push(step);
            }
        }
        assert!(steps.len() >= 4, "missing steps for {model:?}");
        let windup = action(&mob, Motion::Melee, 2, 1, 0);
        let impact = action(&mob, Motion::Melee, 4, 1, 0);
        assert!(windup != impact, "no strike for {model:?}");
    }
}

#[test]
fn the_delver_changes_supporting_boot_and_turns_with_the_step() {
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    assert!(walking(&hero, 0, 0, 0) == actor(&hero, 0));
    let mut facings = Vec::new();
    for (dx, dy) in [(1, 0), (1, 1), (0, 1), (1, -1), (0, -1)] {
        let steps: Vec<_> = (0..8).map(|p| walking(&hero, p, dx, dy)).collect();
        assert!(!facings.contains(&steps[0]));
        facings.push(steps[0].clone());
        assert!(walking(&hero, 8, dx, dy) == steps[0]);
        for (phase, step) in steps.iter().enumerate() {
            assert!(
                !steps[..phase].contains(step),
                "repeated step {phase} toward {dx},{dy}"
            );
            let other = &steps[(phase + 4) % 8];
            assert!(
                step.0[26 * EDGE..] != other.0[26 * EDGE..],
                "same supporting boot at phase {phase} toward {dx},{dy}"
            );
        }
    }
    hero.wearing.weapons[0] = Some(ItemModel::Mace);
    for phase in 0..8 {
        let mut left = walking(&hero, phase, -1, 0);
        for row in left.0.as_chunks_mut::<EDGE>().0 {
            row.reverse();
        }
        assert!(left == walking(&hero, phase, 1, 0));
    }
}

#[test]
fn motion_keeps_the_disclosed_body_and_visible_grips() {
    use tor_protocol::livery::Livery;
    let mut hero = figure(CreatureModel::Placeholder);
    hero.is_self = true;
    let mut human = figure(CreatureModel::Human);
    human.is_self = true;
    let mut snake = figure(CreatureModel::Snake);
    for pose in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
        for phase in 0..8 {
            let bare = action(&hero, pose, phase, 1, 0);
            assert!(bare == action(&human, pose, phase, 1, 0));
            let mut armed = hero.clone();
            armed.wearing.weapons[0] = Some(ItemModel::Shortbow);
            let bow = action(&armed, pose, phase, 1, 0);
            assert!(bare != bow);
            armed.wearing.shield = Some(ItemModel::Shield);
            armed.wearing.shield_livery = Some(Livery::ROYAL);
            let guarded = action(&armed, pose, phase, 1, 0);
            assert!(bow != guarded);
            armed.wearing.weapons[1] = Some(ItemModel::Dagger);
            assert!(guarded == action(&armed, pose, phase, 1, 0));
            armed.wearing.shield = None;
            assert!(bow != action(&armed, pose, phase, 1, 0));
            let transformed = action(&snake, pose, phase, 1, 0);
            snake.is_self = true;
            snake.wearing = armed.wearing;
            assert!(transformed == action(&snake, pose, phase, 1, 0));
            snake.is_self = false;
            snake.wearing = Wearing::default();
        }
    }
}

#[test]
fn windup_contact_and_recovery_are_distinct_in_full_gear() {
    use ItemModel::*;
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    hero.wearing = Wearing {
        body: Some(PlateMail),
        head: Some(RingMail),
        back: Some(LeatherArmor),
        feet: Some(LeatherArmor),
        hands: Some(LeatherArmor),
        ..Default::default()
    };
    for (pose, held) in [
        (Motion::Melee, Some(Greatsword)),
        (Motion::Bow, Some(Shortbow)),
        (Motion::Cast, Some(Staff)),
        (Motion::Reach, None),
    ] {
        hero.wearing.weapons[0] = held;
        for (dx, dy) in [(1, 0), (0, 1), (0, -1)] {
            let frames = [2, 3, 5, 7].map(|phase| action(&hero, pose, phase, dx, dy));
            for (i, frame) in frames.iter().enumerate() {
                assert!(!frames[..i].contains(frame), "{pose:?} toward {dx},{dy}");
            }
        }
    }
}

#[test]
fn a_shield_device_stays_inside_its_moving_rim() {
    use tor_protocol::livery::{Emblem, Livery};
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    hero.wearing.shield = Some(ItemModel::Shield);
    for phase in 0..8 {
        let draw = |emblem| {
            let mut knight = hero.clone();
            knight.wearing.shield_livery = Some(Livery {
                emblem: Some(emblem),
                ..Livery::ROYAL
            });
            walking(&knight, phase, 1, 0)
        };
        let lion = draw(Emblem::Lion);
        let crown = draw(Emblem::Crown);
        assert!(lion != crown);
        let shield = walking(&hero, phase, 1, 0);
        for (i, (&a, &b)) in lion.0.iter().zip(&crown.0).enumerate() {
            if a != b {
                assert!(!matches!(shield.0[i], 0 | 0x111327));
            }
        }
    }
}

#[test]
fn a_relaxed_delver_faces_every_direction_with_boots_planted() {
    use tor_protocol::livery::Livery;
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    for worn in [
        Wearing::default(),
        Wearing {
            head: Some(ItemModel::RingMail),
            body: Some(ItemModel::PlateMail),
            feet: Some(ItemModel::LeatherArmor),
            hands: Some(ItemModel::LeatherArmor),
            weapons: [Some(ItemModel::Mace), None],
            shield: Some(ItemModel::Shield),
            shield_livery: Some(Livery::ROYAL),
            ..Default::default()
        },
    ] {
        hero.wearing = worn;
        let mut seen = Vec::new();
        for (dx, dy) in [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ] {
            let exhale = resting(&hero, 0, dx, dy);
            let inhale = resting(&hero, 1, dx, dy);
            assert!(exhale != inhale && exhale == resting(&hero, 2, dx, dy));
            assert!(!seen.contains(&exhale), "duplicate view toward {dx},{dy}");
            if !worn.is_empty() {
                let mut bare = hero.clone();
                bare.wearing = Wearing::default();
                assert!(exhale != resting(&bare, 0, dx, dy));
            }
            for x in [12, 20] {
                let foot = 29 * EDGE + x;
                assert_ne!(exhale.0[foot], 0);
                assert_eq!(exhale.0[foot], inhale.0[foot]);
            }
            seen.push(exhale);
        }
    }
}

#[test]
fn resting_preserves_the_original_idle_for_unknown_directions_and_other_bodies() {
    for &model in MODELS {
        let mut who = figure(model);
        for beat in [0, 1] {
            who.is_self = false;
            let mut idle = actor(&who, beat);
            assert!(resting(&who, beat, 0, 0) == idle);
            assert!(resting(&who, beat, 1, 0) == idle);
            for row in idle.0.as_chunks_mut::<EDGE>().0 {
                row.reverse();
            }
            assert!(resting(&who, beat, -1, 0) == idle);
            who.is_self = true;
            assert!(resting(&who, beat, 0, 0) == actor(&who, beat));
            if !matches!(
                model,
                CreatureModel::Human | CreatureModel::Humanoid | CreatureModel::Placeholder
            ) {
                assert!(resting(&who, beat, 0, -1) == actor(&who, beat));
                assert!(resting(&who, beat, -1, 0) == idle);
            }
        }
    }
}

#[test]
fn a_westward_stop_keeps_the_same_facing_and_mirrors_the_finished_gear() {
    for model in [
        CreatureModel::Equine,
        CreatureModel::Dragon,
        CreatureModel::Sentinel,
    ] {
        let mut who = figure(model);
        if model == CreatureModel::Sentinel {
            who.wearing.weapons[0] = Some(ItemModel::Mace);
            who.wearing.shield = Some(ItemModel::Shield);
        }
        for beat in [0, 1] {
            let east = actor(&who, beat);
            let mut west = east.clone();
            for row in west.0.as_chunks_mut::<EDGE>().0 {
                row.reverse();
            }
            assert!(east != west);
            for dy in [-1, 0, 1] {
                assert!(resting(&who, beat, -1, dy) == west, "{model:?}");
                assert!(resting(&who, beat, 1, dy) == east, "{model:?}");
            }
        }
    }
}

#[test]
fn strike_accents_follow_only_the_shown_body_and_grip() {
    use CreatureModel::*;
    for (model, accent) in [
        (Human, Swing::Blunt),
        (Placeholder, Swing::Blunt),
        (Troll, Swing::Claw),
        (Griffin, Swing::Claw),
        (Snake, Swing::Bite),
        (Dragon, Swing::Bite),
        (Flytrap, Swing::Bite),
    ] {
        assert_eq!(swing(&figure(model)), accent);
    }
    let mut fighter = figure(Troll);
    fighter.wearing.weapons = [Some(ItemModel::Mace), Some(ItemModel::Dagger)];
    assert_eq!(swing(&fighter), Swing::Blunt);
    fighter.wearing.weapons[0] = None;
    fighter.wearing.shield = Some(ItemModel::Shield);
    assert_eq!(swing(&fighter), Swing::Crescent);
    fighter.model = Snake;
    assert_eq!(swing(&fighter), Swing::Bite);
    fighter.model = Placeholder;
    assert_eq!(swing(&fighter), Swing::Blunt);
    fighter.is_self = true;
    assert_eq!(swing(&fighter), Swing::Crescent);
}

#[test]
fn a_throw_has_an_open_hand_and_no_invented_bow() {
    use ItemModel::*;
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    for phase in [1, 2, 3, 4, 5] {
        hero.wearing.weapons = [None, None];
        let hand = action(&hero, Motion::Cast, phase, 1, 0);
        for thrown in [None, Some(Arrow), Some(Dart), Some(Shuriken)] {
            hero.wearing.weapons[0] = thrown;
            assert!(action(&hero, Motion::Bow, phase, 1, 0) == hand);
        }
        for bow in [Shortbow, Crossbow] {
            hero.wearing.weapons[0] = Some(bow);
            assert!(action(&hero, Motion::Bow, phase, 1, 0) != hand);
        }
        hero.wearing.weapons = [Some(Mace), Some(Shortbow)];
        hero.wearing.shield = Some(Shield);
        assert!(
            action(&hero, Motion::Bow, phase, 1, 0) == action(&hero, Motion::Cast, phase, 1, 0)
        );
        hero.wearing.shield = None;
    }
}

#[test]
fn every_cast_fall_preserves_source_colors_and_reaches_the_floor() {
    use std::collections::BTreeSet;
    // Optional actual 32-pixel art review on both falling directions.
    // This examines the shared projection; it is not a disclosure or
    // corpse-spawning operation, nor a screenshot comparison gate.
    let review = std::env::var_os("TOR_SPRITE_NATIVE_FALL_CAPTURE").map(std::path::PathBuf::from);
    if let Some(dir) = &review {
        std::fs::create_dir_all(dir).unwrap();
    }
    for portrait in PORTRAITS {
        let tile = portrait.frame(Cycle::Idle, 0);
        let colors: BTreeSet<_> = tile.0.into_iter().collect();
        let count = tile.0.iter().filter(|&&p| p != 0).count();
        for left in [false, true] {
            assert_eq!(fall::pose(&tile, portrait.fall, 0, left), tile);
            for phase in 1..=FALL_SETTLED {
                let pose = fall::pose(&tile, portrait.fall, phase, left);
                if let Some(dir) = &review {
                    if matches!(portrait.name, "Hellhound" | "Beetle" | "Spider" | "Imp")
                        && matches!(phase, 3 | FALL_SETTLED)
                    {
                        use crate::canvas::{Canvas, Rect};
                        let mut c = Canvas::new(EDGE as i32, EDGE as i32);
                        c.tile(&pose, Rect::new(0, 0, EDGE as i32, EDGE as i32));
                        c.save(&dir.join(format!("{}-{left}-{phase}.png", portrait.name)))
                            .unwrap();
                    }
                }
                assert!(
                    pose.0.iter().all(|p| colors.contains(p) || *p == 0),
                    "{} phase {phase} invented a pixel color",
                    portrait.name
                );
                let count_now = pose.0.iter().filter(|&&p| p != 0).count();
                assert!(
                    count_now * 3 >= count,
                    "{} phase {phase} lost its body",
                    portrait.name
                );
                if phase == FALL_SETTLED {
                    let bottom = pose.0.iter().rposition(|&p| p != 0).unwrap() / EDGE;
                    assert!(
                        bottom == fall::FLOOR as usize,
                        "{}: settled row {bottom}",
                        portrait.name
                    );
                }
            }
        }
    }
}

#[test]
fn known_corpse_uses_the_same_seeded_settled_body() {
    use tor_protocol::AppearanceSeed;
    for model in [
        CreatureModel::Human,
        CreatureModel::Humanoid,
        CreatureModel::Quagga,
        CreatureModel::Ghost,
        CreatureModel::Hellhound,
        CreatureModel::Beetle,
        CreatureModel::Spider,
        CreatureModel::Imp,
    ] {
        let mut a = figure(model);
        for seed in [1, 2, 7] {
            a.appearance_seed = Some(AppearanceSeed::from_digest([seed; 32]));
            assert_eq!(
                falling(&a, FALL_SETTLED),
                corpse(model, a.appearance_seed, a.gender)
            );
        }
    }
    let mut a = figure(CreatureModel::Human);
    a.wearing.weapons = [Some(ItemModel::Mace), None];
    assert_eq!(falling(&a, 0), actor(&a, 0));
    assert_ne!(
        falling(&a, FALL_SETTLED),
        corpse(a.model, a.appearance_seed, a.gender),
        "fall carries visible equipment, the corpse item cannot invent it"
    );
}

#[test]
fn hobgoblin_retains_its_signature_materials_during_motion() {
    // The concept's warm leather, dark hair, teal accent and olive cloth
    // must read throughout a cycle, not only in the gallery still.
    let mut hobgoblin = figure(CreatureModel::Hobgoblin);
    let check = |tile: &Tile| {
        for (name, ramp) in [
            ("teal collar", &[0x12606d, 0x1b9291, 0x53d5b7][..]),
            ("olive cloth", &[0x326643, 0x5b9943, 0x95c84d][..]),
        ] {
            assert!(
                tile.0.iter().any(|pixel| ramp.contains(pixel)),
                "missing {name} from a Hobgoblin pose"
            );
        }
        // The topknot is dark rather than a uniformly steel helmet.
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        assert!(tile.0[top * EDGE..(top + 7) * EDGE]
            .iter()
            .any(|p| matches!(p, 0x21203a | 0x3f2230 | 0x6e3437)));
    };
    for phase in 0..2 {
        check(&actor(&hobgoblin, phase));
    }
    for phase in 0..8 {
        check(&walking(&hobgoblin, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            let bare = action(&hobgoblin, motion, phase, 1, 0);
            check(&bare);
            hobgoblin.wearing.weapons[0] = Some(ItemModel::Mace);
            let held = action(&hobgoblin, motion, phase, 1, 0);
            assert!(held != bare, "held equipment disappeared");
            hobgoblin.wearing.weapons[0] = None;
            assert!(action(&hobgoblin, motion, phase, 1, 0) == bare);
        }
    }
}

#[test]
fn aquator_has_a_low_ridge_and_paired_contact_tendrils_across_poses() {
    let aquator = figure(CreatureModel::Aquator);
    let check = |tile: Tile| {
        // The top of the amphibian silhouette belongs to its central
        // dorsal ridge, not two raised antenna tips.
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        assert!(tile.0[top * EDGE..(top + 2) * EDGE]
            .as_chunks::<EDGE>()
            .0
            .iter()
            .all(|row| row[..7].iter().chain(&row[25..]).all(|&p| p == 0)));
        // Both contact tips are orange and below the head; the cream
        // lower jaw remains readable against the turquoise body.
        let lower = &tile.0[(top + 12) * EDGE..];
        for right in [false, true] {
            assert!(
                lower.iter().enumerate().any(|(i, p)| {
                    (i % EDGE >= EDGE / 2) == right && matches!(p, 0xf36e3b | 0xffa641 | 0xc27342)
                }),
                "missing lower contact tip"
            );
        }
        assert!(lower.iter().any(|p| matches!(p, 0xffd58e | 0xfff3bd)));
    };
    for phase in 0..2 {
        check(actor(&aquator, phase));
    }
    for phase in 0..8 {
        check(walking(&aquator, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&aquator, motion, phase, 1, 0));
        }
    }
}

#[test]
fn xeroc_retains_its_rocky_shell_and_visible_maw_across_poses() {
    let xeroc = figure(CreatureModel::Xeroc);
    let check = |tile: Tile| {
        // Warm-edged mauve scutes, amber eyes, ivory fangs and a red
        // mouth distinguish the true form from the green flytrap.
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        assert!(tile.0[top * EDGE..(top + 7) * EDGE]
            .iter()
            .any(|p| matches!(p, 0x504261 | 0x75628a | 0xac89a7)));
        assert!(tile.0.iter().any(|p| matches!(p, 0xffa641 | 0xffcf54)));
        assert!(tile.0.iter().any(|p| matches!(p, 0xfff7da | 0xdce6d7)));
        let mouth_rows = tile
            .0
            .as_chunks::<EDGE>()
            .0
            .iter()
            .filter(|row| {
                row.iter()
                    .any(|p| matches!(p, 0x541937 | 0x95203e | 0xcf333d))
            })
            .count();
        assert!(mouth_rows >= 3);
        mouth_rows
    };
    for phase in 0..2 {
        check(actor(&xeroc, phase));
    }
    let mut maw = Vec::new();
    for phase in 0..8 {
        check(walking(&xeroc, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            let rows = check(action(&xeroc, motion, phase, 1, 0));
            if motion == Motion::Melee {
                maw.push(rows);
            }
        }
    }
    assert!(
        *maw.iter().max().unwrap() > maw[0] + 2,
        "the combat maw should visibly gape rather than translate a fixed grin"
    );
}

#[test]
fn emu_retains_cream_neck_and_copper_crest_across_motion() {
    let emu = figure(CreatureModel::Emu);
    let check = |tile: Tile| {
        let eye = tile
            .0
            .iter()
            .position(|p| matches!(p, 0xffcf54 | 0xffed98))
            .expect("amber eye");
        let eye_row = eye / EDGE;
        let upper = &tile.0[..eye_row * EDGE];
        assert!(
            upper
                .iter()
                .any(|p| matches!(p, 0xc27342 | 0xe69858 | 0xffa641)),
            "the copper crest must stay above the amber eye"
        );
        let neck = &tile.0[eye_row * EDGE..(eye_row + 9).min(EDGE) * EDGE];
        assert!(
            neck.iter()
                .filter(|p| matches!(p, 0xa8c8d2 | 0xdce6d7 | 0xfff7da))
                .count()
                >= 8,
            "the pale head and neck should remain legible across poses"
        );
    };
    for phase in 0..2 {
        check(actor(&emu, phase));
    }
    for phase in 0..8 {
        check(walking(&emu, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&emu, motion, phase, 1, 0));
        }
    }
}

#[test]
fn troll_retains_ochre_skin_dark_topknot_and_tusks_across_poses() {
    let mut troll = figure(CreatureModel::Troll);
    let check = |tile: &Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let crest = &tile.0[top * EDGE..(top + 5) * EDGE];
        assert!(
            crest.iter().any(|p| matches!(p, 0x3f2230 | 0x6e3437)),
            "a dark leather-brown topknot should remain above the face"
        );
        assert!(
            tile.0
                .iter()
                .filter(|p| matches!(p, 0xe69858 | 0xe2c75d))
                .count()
                > 20,
            "the ochre skin should be distinct from the leather gear"
        );
        assert!(
            tile.0.iter().any(|p| matches!(p, 0xfff7da | 0xdce6d7)),
            "the tusks should remain readable"
        );
    };
    for phase in 0..2 {
        check(&actor(&troll, phase));
    }
    for phase in 0..8 {
        check(&walking(&troll, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            let bare = action(&troll, motion, phase, 1, 0);
            check(&bare);
            troll.wearing.weapons[0] = Some(ItemModel::Mace);
            assert!(action(&troll, motion, phase, 1, 0) != bare);
            troll.wearing.weapons[0] = None;
        }
    }
}

#[test]
fn zombie_retains_ashen_skin_ragged_cloth_and_pale_eyes_across_motion() {
    let zombie = figure(CreatureModel::Zombie);
    let check = |tile: Tile| {
        assert!(
            !tile
                .0
                .iter()
                .any(|p| matches!(p, 0x412765 | 0x7346a3 | 0xab71dc)),
            "the original saturated violet garment should be replaced by ragged earth tones"
        );
        assert!(
            tile.0
                .iter()
                .filter(|p| matches!(p, 0x6e3437 | 0x96513a | 0xc27342))
                .count()
                > 12,
            "warm brown hair and ragged garments must remain readable"
        );
        assert!(
            tile.0
                .iter()
                .any(|p| matches!(p, 0x666733 | 0xa1a045 | 0xf1f6aa)),
            "the skin should retain its sickly olive highlight"
        );
        assert!(
            tile.0.iter().any(|p| matches!(p, 0xfff7da | 0xdce6d7)),
            "the pale eyes should remain visible"
        );
    };
    for phase in 0..2 {
        check(actor(&zombie, phase));
    }
    for phase in 0..8 {
        check(walking(&zombie, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&zombie, motion, phase, 1, 0));
        }
    }
}

#[test]
fn black_unicorn_retains_violet_banded_horn_across_motion() {
    let unicorn = figure(CreatureModel::BlackUnicorn);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let horn = &tile.0[top * EDGE..(top + 6) * EDGE];
        assert!(
            horn.iter()
                .any(|p| matches!(p, 0x7346a3 | 0xab71dc | 0xd59bfb))
                && horn.iter().any(|p| matches!(p, 0xfff7da))
                && !horn.iter().any(|p| matches!(p, 0xffcf54 | 0xffed98)),
            "the black unicorn needs a violet horn with pale spiral bands"
        );
    };
    for phase in 0..2 {
        check(actor(&unicorn, phase));
    }
    for phase in 0..8 {
        check(walking(&unicorn, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&unicorn, motion, phase, 1, 0));
        }
    }
}

#[test]
fn bat_retains_warm_fur_pale_ruff_and_dark_membranes_across_flight() {
    let bat = figure(CreatureModel::Bat);
    let check = |tile: Tile| {
        assert!(
            tile.0
                .iter()
                .any(|p| matches!(p, 0x96513a | 0xc27342 | 0xe69858))
                && tile
                    .0
                    .iter()
                    .any(|p| matches!(p, 0xffd58e | 0xffdfb4 | 0xfff3bd))
                && tile
                    .0
                    .iter()
                    .any(|p| matches!(p, 0x3f2230 | 0x541937 | 0x6e3437)),
            "the bat needs russet fur and a pale ruff distinct from its dark wing membranes"
        );
        assert!(tile.0.iter().any(|p| matches!(p, 0xffed98 | 0xffcf54)));
    };
    for phase in 0..2 {
        check(actor(&bat, phase));
    }
    for phase in 0..8 {
        check(walking(&bat, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&bat, motion, phase, 1, 0));
        }
    }
}

#[test]
fn kestrel_retains_cream_breast_and_dark_primaries_across_motion() {
    let kestrel = figure(CreatureModel::Kestrel);
    let check = |tile: Tile| {
        assert!(
            tile.0.iter().any(|p| matches!(p, 0xffdfb4 | 0xfff3bd))
                && tile.0.iter().any(|p| matches!(p, 0x343453 | 0x21203a))
                && tile.0.iter().any(|p| matches!(p, 0x96513a | 0xc27342)),
            "the kestrel needs a cream breast distinct from the russet and dark primary feathers"
        );
        assert!(tile.0.iter().any(|p| matches!(p, 0xffcf54 | 0xffed98)));
    };
    for phase in 0..2 {
        check(actor(&kestrel, phase));
    }
    for phase in 0..8 {
        check(walking(&kestrel, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&kestrel, motion, phase, 1, 0));
        }
    }
}

#[test]
fn wraith_retains_an_ashen_face_beneath_the_hood_during_motion() {
    let wraith = figure(CreatureModel::Wraith);
    let check = |tile: Tile| {
        // Find the authored luminous eyes instead of assuming a fixed
        // position: the head moves across the reach and strike poses.
        let eyes: Vec<_> = tile
            .0
            .iter()
            .enumerate()
            .filter(|(i, p)| i / EDGE < 20 && matches!(p, 0xd3f5fb | 0xaff4d1))
            .map(|(i, _)| (i % EDGE, i / EDGE))
            .collect();
        assert!(!eyes.is_empty(), "the wraith's luminous eyes disappeared");
        let eye_y = eyes.iter().map(|p| p.1).min().unwrap();
        let left = eyes
            .iter()
            .filter(|p| p.1 == eye_y)
            .map(|p| p.0)
            .min()
            .unwrap();
        let mut face = 0;
        for y in eye_y + 1..=eye_y + 3 {
            for x in left.saturating_sub(1)..=(left + 5).min(EDGE - 1) {
                if matches!(
                    tile.0[y * EDGE + x],
                    0x465575 | 0x748cb2 | 0xa8c8d2 | 0xdce6d7
                ) {
                    face += 1;
                }
            }
        }
        assert!(face >= 8, "the hood should reveal the wraith's ashen face");
        assert!(tile.0.iter().any(|p| matches!(p, 0x12606d | 0x1b9291)));
    };
    for phase in 0..2 {
        check(actor(&wraith, phase));
    }
    for phase in 0..8 {
        check(walking(&wraith, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&wraith, motion, phase, 1, 0));
        }
    }
}

#[test]
fn griffin_retains_cream_ruff_and_teal_wings_during_motion() {
    let griffin = figure(CreatureModel::Griffin);
    let check = |tile: Tile| {
        let upper = tile.0.as_chunks::<EDGE>().0.iter().take(20);
        let ruff = upper
            .clone()
            .flat_map(|row| &row[EDGE / 2..])
            .filter(|p| matches!(p, 0xffdfb4 | 0xfff7da | 0xfff3bd))
            .count();
        let wing = upper
            .flat_map(|row| &row[..EDGE / 2])
            .filter(|p| matches!(p, 0x12606d | 0x1b9291))
            .count();
        assert!(
            ruff >= 30 && wing >= 25,
            "the griffin needs a cream eagle ruff and distinct teal flight feathers"
        );
        assert!(tile.0.iter().any(|p| matches!(p, 0xffcf54 | 0xffed98)));
    };
    for phase in 0..2 {
        check(actor(&griffin, phase));
    }
    for phase in 0..8 {
        check(walking(&griffin, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&griffin, motion, phase, 1, 0));
        }
    }
}

#[test]
fn griffin_cast_lifts_its_head_without_a_melee_step() {
    let griffin = figure(CreatureModel::Griffin);
    // Check ground contact rather than matching a whole sprite. Each pair
    // of feet stays at its baseline support while its head lifts to call.
    let support = |tile: &Tile, band: std::ops::Range<usize>| {
        (20..EDGE)
            .rev()
            .find(|y| band.clone().any(|x| tile.0[y * EDGE + x] != 0))
            .unwrap()
    };
    let baseline = actor(&griffin, 0);
    let planted = [support(&baseline, 4..11), support(&baseline, 14..22)];
    let head_top = |tile: &Tile| {
        (0..20)
            .find(|y| {
                (17..29).any(|x| matches!(tile.0[y * EDGE + x], 0xffdfb4 | 0xfff7da | 0xfff3bd))
            })
            .unwrap()
    };
    for phase in 0..8 {
        let call = action(&griffin, Motion::Cast, phase, 1, 0);
        assert_eq!(
            [support(&call, 4..11), support(&call, 14..22)],
            planted,
            "the griffin's roar should not lift the forefeet as if striking"
        );
    }
    let call = action(&griffin, Motion::Cast, 3, 1, 0);
    assert!(head_top(&call) < head_top(&baseline));
    let strike = action(&griffin, Motion::Melee, 3, 1, 0);
    assert!(support(&strike, 14..22) < planted[1]);
}

#[test]
fn medusa_retains_distinct_olive_skin_serpent_crown_and_garnet_gown() {
    let medusa = figure(CreatureModel::Medusa);
    let check = |tile: Tile| {
        let upper = &tile.0[..18 * EDGE];
        let lower = &tile.0[18 * EDGE..];
        let olive = upper
            .iter()
            .filter(|p| matches!(p, 0x666733 | 0xa1a045 | 0xc4df62))
            .count();
        let scales = upper
            .iter()
            .filter(|p| matches!(p, 0x1c4337 | 0x326643 | 0x5b9943 | 0x95c84d))
            .count();
        let garnet = lower
            .iter()
            .filter(|p| matches!(p, 0x541937 | 0x95203e | 0xbc3f83))
            .count();
        assert!(
            olive >= 20 && scales >= 50 && garnet >= 20,
            "Medusa needs warm olive skin, a distinct green serpent crown and garnet fabric"
        );
        assert!(lower.iter().any(|p| matches!(p, 0xffcf54 | 0xffed98)));
    };
    for phase in 0..2 {
        check(actor(&medusa, phase));
    }
    for phase in 0..8 {
        check(walking(&medusa, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&medusa, motion, phase, 1, 0));
        }
    }
}

#[test]
fn nymph_retains_warm_hair_beneath_the_leaf_crown_through_motion() {
    let nymph = figure(CreatureModel::Nymph);
    let check = |tile: Tile| {
        // Follow the moving face instead of asserting fixed hair pixels.
        let eyes: Vec<_> = tile
            .0
            .iter()
            .enumerate()
            .filter(|(i, p)| i / EDGE < 18 && i % EDGE >= 5 && i % EDGE < 27 && **p == 0xfff7da)
            .map(|(i, _)| (i % EDGE, i / EDGE))
            .collect();
        assert_eq!(eyes.len(), 2);
        let (left, eye_y) = eyes[0];
        let (right, _) = eyes[1];
        let mut locks = 0;
        for y in eye_y.saturating_sub(3)..eye_y + 5 {
            for x in left.saturating_sub(6)..(right + 5).min(EDGE) {
                if (x + 2 <= left || x > right)
                    && matches!(
                        tile.0[y * EDGE + x],
                        0x3f2230 | 0x6e3437 | 0x96513a | 0xc27342 | 0xe69858
                    )
                {
                    locks += 1;
                }
            }
        }
        let foliage = tile.0[..eye_y.saturating_sub(3) * EDGE]
            .iter()
            .filter(|p| matches!(p, 0x1c4337 | 0x326643 | 0x5b9943 | 0x95c84d | 0xc4df62))
            .count();
        assert!(
            locks >= 30 && foliage >= 20,
            "the nymph needs warm hair separate from the leafy crown"
        );
    };
    for phase in 0..2 {
        check(actor(&nymph, phase));
    }
    for phase in 0..8 {
        check(walking(&nymph, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&nymph, motion, phase, 1, 0));
        }
    }
}

#[test]
fn flytrap_retains_green_lobes_and_a_red_tooth_lined_maw() {
    let plant = figure(CreatureModel::Flytrap);
    let check = |tile: &Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let cap = &tile.0[top * EDGE..(top + 6) * EDGE];
        assert!(
            cap.iter()
                .filter(|p| matches!(p, 0x1c4337 | 0x326643 | 0x5b9943 | 0x95c84d | 0xc4df62))
                .count()
                >= 35,
            "the flytrap's outer lobe must read as green foliage"
        );
        let head = &tile.0[top * EDGE..(top + 14) * EDGE];
        assert!(head
            .iter()
            .any(|p| matches!(p, 0x541937 | 0x95203e | 0xcf333d)));
        assert!(head.iter().any(|p| matches!(p, 0xffd58e | 0xfff3bd)));
    };
    for phase in 0..2 {
        check(&actor(&plant, phase));
    }
    let rooted_base = action(&plant, Motion::Melee, 0, 1, 0);
    for phase in 0..8 {
        check(&walking(&plant, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            let tile = action(&plant, motion, phase, 1, 0);
            check(&tile);
            if motion == Motion::Melee {
                assert_eq!(&tile.0[25 * EDGE..], &rooted_base.0[25 * EDGE..]);
            }
        }
    }
}

#[test]
fn snake_retains_separated_gold_bands_on_green_coils_during_motion() {
    let snake = figure(CreatureModel::Snake);
    let gold = |p: u32| matches!(p, 0x666733 | 0xa1a045 | 0xe2c75d | 0xffeeae);
    let green = |p: u32| matches!(p, 0x1c4337 | 0x326643 | 0x5b9943 | 0x95c84d | 0xc4df62);
    let check = |tile: Tile| {
        let body = &tile.0[24 * EDGE..];
        assert!(
            body.iter().filter(|p| gold(**p)).count() >= 25,
            "snake coils should retain warm bands"
        );
        assert!(body.iter().filter(|p| green(**p)).count() >= 40);
        // Three discrete bands should remain, rather than one large
        // patch of yellow or a recolored rattle. Check the grounded coils,
        // not a fixed head pixel that moves during the strike.
        let groups = body
            .as_chunks::<EDGE>()
            .0
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .filter(|(i, p)| gold(**p) && (*i == 0 || !gold(row[*i - 1])))
                    .count()
            })
            .max()
            .unwrap();
        assert!(groups >= 3);
        assert!(tile.0.iter().any(|p| matches!(p, 0xffd58e | 0xfff3bd)));
    };
    for phase in 0..2 {
        check(actor(&snake, phase));
    }
    for phase in 0..8 {
        check(walking(&snake, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&snake, motion, phase, 1, 0));
        }
    }
}

#[test]
fn ice_monster_presents_a_floating_crystal_cluster_across_poses() {
    let ice = figure(CreatureModel::Ice);
    let check = |tile: Tile| {
        // The floating ice recipe has a separate body and crystal arms,
        // not boots on the standard sprite floor. Preserve that readable
        // silhouette even when the creature reaches or changes direction.
        assert!(
            tile.0[28 * EDGE..].iter().all(|&p| p == 0),
            "ice monster should hover instead of wearing a legged silhouette"
        );
        assert!(
            tile.0
                .iter()
                .filter(|&&p| matches!(p, 0x6097e0 | 0x92daf0 | 0xd3f5fb))
                .count()
                >= 60
        );
        assert!(
            tile.0
                .iter()
                .filter(|&&p| matches!(p, 0x243675 | 0x355fc0))
                .count()
                >= 25
        );
    };
    for phase in 0..2 {
        check(actor(&ice, phase));
    }
    for phase in 0..8 {
        check(walking(&ice, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&ice, motion, phase, 1, 0));
        }
    }
}

#[test]
fn crystal_cluster_settles_into_separate_floor_shards() {
    for seed in [
        None,
        Some(tor_protocol::AppearanceSeed::from_digest([7; 32])),
    ] {
        let mut ice = figure(CreatureModel::Ice);
        ice.appearance_seed = seed;
        let standing = actor(&ice, 0);
        assert_eq!(falling(&ice, 0), standing);
        let settled = falling(&ice, FALL_SETTLED);
        assert_eq!(settled, corpse(ice.model, seed, ice.gender));
        let mut pending = vec![false; EDGE * EDGE];
        let mut sizes = Vec::new();
        for i in 0..settled.0.len() {
            if pending[i] || settled.0[i] == 0 {
                continue;
            }
            let mut stack = vec![i];
            let mut size = 0;
            while let Some(j) = stack.pop() {
                if pending[j] || settled.0[j] == 0 {
                    continue;
                }
                pending[j] = true;
                size += 1;
                let (x, y) = ((j % EDGE) as i32, (j / EDGE) as i32);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (x, y) = (x + dx, y + dy);
                        if (0..EDGE as i32).contains(&x) && (0..EDGE as i32).contains(&y) {
                            stack.push(y as usize * EDGE + x as usize);
                        }
                    }
                }
            }
            sizes.push(size);
        }
        assert!(
            sizes.iter().filter(|&&size| size >= 15).count() >= 3,
            "crystal cluster needs a separate core and fallen hand shards: {sizes:?}"
        );
    }
}

#[test]
fn jabberwock_retains_its_cream_chest_swept_horns_and_long_tail() {
    let jabberwock = figure(CreatureModel::Jabberwock);
    let check = |tile: Tile| {
        // The green body, orange crown and cream underside distinguish the
        // Jabberwock from other stocky beasts at actual play resolution.
        let cream_chest = (12..22)
            .flat_map(|y| (14..25).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0xe2c75d | 0xffeeae | 0xa1a045))
            .count();
        assert!(
            cream_chest >= 10,
            "cream underside must read beneath the jaw: {cream_chest}"
        );
        let tail = (17..26)
            .flat_map(|y| (0..8).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0x1c4337 | 0x326643 | 0x5b9943))
            .count();
        assert!(tail >= 7, "long tapered tail: {tail}");
        assert!(
            (0..11)
                .flat_map(|y| (9..28).map(move |x| y * EDGE + x))
                .filter(|&i| matches!(tile.0[i], 0x96513a | 0xc27342 | 0xe69858))
                .count()
                >= 6
        );
    };
    check(actor(&jabberwock, 0));
    check(actor(&jabberwock, 1));
    for frame in 0..8 {
        check(walking(&jabberwock, frame, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&jabberwock, motion, frame, 1, 0));
        }
    }
}

#[test]
fn yeti_retains_dark_slate_paws_ivory_claws_and_bright_eyes() {
    let yeti = figure(CreatureModel::Yeti);
    let check = |tile: Tile| {
        let exposed = &tile.0[21 * EDGE..];
        assert!(
            exposed
                .iter()
                .filter(|&&p| matches!(p, 0x163552 | 0x12606d | 0x1b9291 | 0x53d5b7 | 0xaff4d1))
                .count()
                <= 2,
            "exposed paws should read as dark slate, not glowing turquoise mittens"
        );
        assert!(
            exposed.iter().filter(|&&p| p == 0xfff7da).count() >= 4,
            "ivory claws should remain legible on the moving paws"
        );
        assert!(
            tile.0[..21 * EDGE]
                .iter()
                .filter(|&&p| matches!(p, 0x53d5b7 | 0xaff4d1 | 0x92daf0))
                .count()
                >= 2,
            "the face retains its luminous eyes"
        );
    };
    for phase in 0..2 {
        check(actor(&yeti, phase));
    }
    for phase in 0..8 {
        check(walking(&yeti, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&yeti, motion, phase, 1, 0));
        }
    }
}

#[test]
fn rattlesnake_keeps_ochre_diamonds_and_a_pale_segmented_rattle_across_poses() {
    let rattler = figure(CreatureModel::Rattlesnake);
    let check = |tile: Tile| {
        // Use the coil's visible left edge rather than hard-coding the
        // walking body's position. The terminal rattle remains readable
        // and warm, separate from the dark dorsal markings and red tongue.
        let left = (26..30)
            .flat_map(|y| (0..EDGE).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                matches!(
                    tile.0[y * EDGE + x],
                    0x666733
                        | 0xa1a045
                        | 0x3f2230
                        | 0x6e3437
                        | 0x96513a
                        | 0xc27342
                        | 0xe69858
                        | 0xffd58e
                )
            })
            .map(|(x, _)| x)
            .min()
            .expect("a coiled body");
        let pale_tail = (17..24)
            .flat_map(|y| ((left + 16)..EDGE).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0xffd58e | 0xe69858))
            .count();
        assert!(
            pale_tail >= 8,
            "pale articulated rattle lost in the body pattern: {pale_tail}"
        );
        let marks = tile.0[24 * EDGE..29 * EDGE]
            .iter()
            .filter(|&&p| matches!(p, 0x3f2230 | 0x6e3437))
            .count();
        assert!(
            marks >= 20,
            "the dark diamonds should remain readable: {marks}"
        );
        assert!(tile.0.iter().any(|&p| matches!(p, 0x95203e | 0xcf333d)));
    };
    for phase in 0..2 {
        check(actor(&rattler, phase));
    }
    for phase in 0..8 {
        check(walking(&rattler, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&rattler, motion, phase, 1, 0));
        }
    }
}

#[test]
fn phantom_keeps_pale_spectral_eyes_and_luminous_robe_trim() {
    let phantom = figure(CreatureModel::Phantom);
    let check = |tile: Tile| {
        // The native Phantom has ash-pale hair and face, luminous eyes,
        // and a separate cyan trim on the violet robe.
        let face = &tile.0[..14 * EDGE];
        assert!(
            face.iter().filter(|&&p| p == 0xd3f5fb).count() >= 3,
            "the eye highlights should stay distinct from the pale face"
        );
        let robe = &tile.0[14 * EDGE..23 * EDGE];
        assert!(
            robe.iter()
                .filter(|&&p| matches!(p, 0x12606d | 0x1b9291 | 0x53d5b7 | 0xaff4d1))
                .count()
                >= 8,
            "the luminous robe trim and cuffs should remain readable"
        );
    };
    for phase in 0..2 {
        check(actor(&phantom, phase));
    }
    for phase in 0..8 {
        check(walking(&phantom, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&phantom, motion, phase, 1, 0));
        }
    }
}

#[test]
fn quagga_retains_pale_neck_bands_stockings_and_chestnut_rump() {
    let quagga = figure(CreatureModel::Quagga);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let right = tile
            .0
            .iter()
            .enumerate()
            .filter(|&(_, &p)| p != 0)
            .map(|(i, _)| i % EDGE)
            .max()
            .unwrap();
        let at = |x, y| tile.0[y * EDGE + x];
        let cream = |p| matches!(p, 0xffd58e | 0xfff3bd);
        let rump = (top + 8..23.min(top + 20))
            .flat_map(|y| (0..right - 17).map(move |x| (x, y)))
            .filter(|&(x, y)| cream(at(x, y)))
            .count();
        let neck = (top + 3..top + 16)
            .flat_map(|y| (right - 16..right - 6).map(move |x| (x, y)))
            .filter(|&(x, y)| cream(at(x, y)))
            .count();
        assert!(
            rump <= 5 && neck >= 24,
            "pale neck stripes must not cover the chestnut rump: {neck}/{rump}"
        );
        // Stockings follow the actual hoof position, including the lifted
        // forefoot in the attack, and do not require a fixed floor row.
        let hooves: Vec<_> = (18..EDGE)
            .flat_map(|y| (0..EDGE).map(move |x| (x as i32, y as i32)))
            .filter(|&(x, y)| matches!(at(x as usize, y as usize), 0x21203a | 0x343453))
            .collect();
        let socks = (0..EDGE)
            .flat_map(|y| (0..EDGE).map(move |x| (x as i32, y as i32)))
            .filter(|&(x, y)| {
                matches!(at(x as usize, y as usize), 0xe69858 | 0xffd58e | 0xfff3bd)
                    && hooves.iter().any(|&(hx, hy)| {
                        ((x - hx).abs() <= 1 && (1..=3).contains(&(hy - y)))
                            || (hx > 15
                                && hy < 26
                                && (1..=3).contains(&(hx - x))
                                && (hy - y).abs() <= 1)
                    })
            })
            .count();
        assert!(
            socks >= 15,
            "pale stockings lost from the moving legs: {socks}"
        );
    };
    for phase in 0..2 {
        check(actor(&quagga, phase));
    }
    for phase in 0..8 {
        check(walking(&quagga, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&quagga, motion, phase, 1, 0));
        }
    }
}

#[test]
fn centaur_retains_a_distinct_rider_torso_harness_and_pale_stockings() {
    let centaur = figure(CreatureModel::Centaur);
    let check = |tile: Tile| {
        let at = |x, y| tile.0[y * EDGE + x];
        let (eye_x, eye_y) = tile.0[..16 * EDGE]
            .iter()
            .position(|&p| p == 0xfff7da)
            .map(|i| (i % EDGE, i / EDGE))
            .unwrap_or_else(|| {
                // At the peak of a rearing strike the authored eye
                // highlight disappears. Locate the rider by the visible
                // body extent rather than imposing a new art requirement.
                let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
                let right = tile
                    .0
                    .iter()
                    .enumerate()
                    .filter(|&(_, &p)| p != 0)
                    .map(|(i, _)| i % EDGE)
                    .max()
                    .unwrap();
                (right - 5, top + 6)
            });
        let torso = (eye_y + 2..eye_y + 11)
            .flat_map(|y| (eye_x - 11..(eye_x + 5).min(EDGE)).map(move |x| (x, y)));
        let skin = torso
            .clone()
            .filter(|&(x, y)| matches!(at(x, y), 0xc96c4d | 0xffa878 | 0xffdfb4))
            .count();
        let leather = torso
            .filter(|&(x, y)| matches!(at(x, y), 0x3f2230 | 0x6e3437 | 0x96513a))
            .count();
        assert!(
            skin >= 45 && leather >= 20,
            "rider must read separately from the equine coat, skin {skin}, leather {leather}"
        );
        let hooves: Vec<_> = (18..EDGE)
            .flat_map(|y| (0..EDGE).map(move |x| (x as i32, y as i32)))
            .filter(|&(x, y)| matches!(at(x as usize, y as usize), 0x21203a | 0x343453))
            .collect();
        let socks = (0..EDGE)
            .flat_map(|y| (0..EDGE).map(move |x| (x as i32, y as i32)))
            .filter(|&(x, y)| {
                matches!(at(x as usize, y as usize), 0xe69858 | 0xffd58e | 0xfff3bd)
                    && hooves.iter().any(|&(hx, hy)| {
                        ((x - hx).abs() <= 1 && (1..=3).contains(&(hy - y)))
                            || (hx > 15
                                && hy < 26
                                && (1..=3).contains(&(hx - x))
                                && (hy - y).abs() <= 1)
                    })
            })
            .count();
        assert!(
            socks >= 15,
            "pale stockings should follow the actual moving hooves: {socks}"
        );
    };
    for phase in 0..2 {
        check(actor(&centaur, phase));
    }
    for phase in 0..8 {
        check(walking(&centaur, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&centaur, motion, phase, 1, 0));
        }
    }
}

#[test]
fn mounted_sprite_grips_follow_each_pose_without_inventing_other_hands() {
    non_biped_grips(CreatureModel::Centaur);
}

#[test]
fn drider_grips_follow_the_humanoid_hands_without_inventing_spider_grips() {
    non_biped_grips(CreatureModel::Drider);
}

fn non_biped_grips(model: CreatureModel) {
    use ItemModel::*;
    let bare = figure(model);
    let check = |draw: &dyn Fn(&Actor) -> Tile| {
        let baseline = draw(&bare);
        let mut armed = bare.clone();
        armed.wearing.weapons[0] = Some(Spear);
        let spear = draw(&armed);
        let changed = |a: &Tile, b: &Tile| a.0.iter().zip(&b.0).filter(|(a, b)| a != b).count();
        assert!(
            changed(&baseline, &spear) >= 10,
            "disclosed spear must be visible"
        );
        armed.wearing.weapons[0] = Some(Mace);
        let mace = draw(&armed);
        assert!(changed(&baseline, &mace) >= 8 && changed(&spear, &mace) >= 10);
        armed.wearing.weapons[1] = Some(Dagger);
        let dual = draw(&armed);
        assert!(changed(&mace, &dual) >= 5);
        armed.wearing.shield = Some(Shield);
        let guarded = draw(&armed);
        assert!(guarded != dual);
        armed.wearing.weapons[1] = None;
        assert!(guarded == draw(&armed), "shield owns the occupied grip");
        armed.wearing.shield = None;
        armed.wearing.weapons[0] = Some(Shortbow);
        assert!(attire::has_bow(&armed), "{model:?}: actual bow grip");
        assert!(changed(&baseline, &draw(&armed)) >= 8);
        armed.model = CreatureModel::Snake;
        assert!(
            draw(&armed) == draw(&figure(CreatureModel::Snake)),
            "no unsupported hands"
        );
    };
    for beat in 0..2 {
        check(&|who| actor(who, beat));
    }
    for phase in 0..8 {
        check(&|who| walking(who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(&|who| action(who, motion, phase, 1, 0));
            let mut armed = bare.clone();
            armed.wearing.weapons[0] = Some(Spear);
            let mut left = action(&armed, motion, phase, -1, 0);
            for row in left.0.as_chunks_mut::<EDGE>().0 {
                row.reverse();
            }
            assert!(left == action(&armed, motion, phase, 1, 0));
        }
    }
}

#[test]
fn mounted_shield_keeps_its_own_livery_and_the_bare_rider() {
    use tor_protocol::livery::Livery;
    let mut mounted = figure(CreatureModel::Centaur);
    let bare = actor(&mounted, 0);
    mounted.wearing.guard_livery = Some(Livery::ROYAL);
    assert_eq!(bare, actor(&mounted, 0));
    mounted.wearing.shield = Some(ItemModel::Shield);
    mounted.wearing.shield_livery = Some(Livery::ROYAL);
    let guarded = actor(&mounted, 0);
    mounted.wearing.shield_livery = Some(Livery::CRIMSON);
    assert_ne!(guarded, actor(&mounted, 0));
    mounted.wearing.shield = None;
    assert_eq!(bare, actor(&mounted, 0));
}

#[test]
fn dragon_retains_wine_wing_membranes_warm_ridges_and_cream_breast() {
    let dragon = figure(CreatureModel::Dragon);
    let check = |tile: Tile| {
        let occupied = tile
            .0
            .iter()
            .enumerate()
            .filter(|&(_, p)| *p != 0)
            .map(|(i, _)| (i % EDGE, i / EDGE));
        let left = occupied.clone().map(|(x, _)| x).min().unwrap();
        let right = occupied.clone().map(|(x, _)| x).max().unwrap() + 1;
        let top = occupied.map(|(_, y)| y).min().unwrap();
        let wing = (top..(top + 17).min(EDGE))
            .flat_map(|y| (left..(left + 15).min(EDGE)).map(move |x| y * EDGE + x));
        let wine = wing
            .clone()
            .filter(|&i| matches!(tile.0[i], 0x541937 | 0x95203e))
            .count();
        let ridges = wing
            .filter(|&i| matches!(tile.0[i], 0xf36e3b | 0xffa641 | 0xffcf54 | 0xffed98))
            .count();
        assert!(
            ridges >= 10 && wine >= 4 * ridges,
            "dark wing membranes need warm, readable ridges; membrane {wine}, ridges {ridges}"
        );
        let cream = (top + 12..(top + 25).min(EDGE))
            .flat_map(|y| (right.saturating_sub(11)..right).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0xffd58e | 0xfff3bd))
            .count();
        assert!(cream >= 10, "pale ventral plates lost: {cream}");
    };
    for phase in 0..2 {
        check(actor(&dragon, phase));
    }
    for phase in 0..8 {
        check(walking(&dragon, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&dragon, motion, phase, 1, 0));
        }
    }
}

#[test]
fn leprechaun_has_red_hair_a_violet_waistcoat_and_visible_reaching_hand() {
    let leprechaun = figure(CreatureModel::Leprechaun);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let eyes: Vec<_> = (5..24)
            .flat_map(|y| (0..EDGE).map(move |x| (x, y)))
            .filter(|&(x, y)| tile.0[y * EDGE + x] == 0xfff7da)
            .collect();
        let eye_y = eyes.iter().map(|&(_, y)| y).min().unwrap();
        let eye_x = if eyes.len() == 1 {
            let x = eyes[0].0;
            if x > 20 {
                x - 3
            } else {
                x + 3
            }
        } else {
            eyes.iter().map(|&(x, _)| x).sum::<usize>() / eyes.len()
        };
        let red_hair = (top..(top + 7).min(EDGE))
            .flat_map(|y| (8..28).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0x95203e | 0xf36e3b | 0xffa641))
            .count();
        assert!(
            red_hair >= 40,
            "swept red hair must read above eyes: {red_hair}"
        );
        let vest = (eye_y + 4..(eye_y + 7).min(EDGE))
            .flat_map(|y| (eye_x - 4..eye_x + 4).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0x412765 | 0x7346a3 | 0xab71dc))
            .count();
        assert!(vest >= 6, "visible violet waistcoat: {vest}");
    };
    for phase in 0..2 {
        check(actor(&leprechaun, phase));
    }
    for phase in 0..8 {
        check(walking(&leprechaun, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&leprechaun, motion, phase, 1, 0));
        }
    }
    // The raised hand overlaps the previous hat silhouette. Restyling
    // the hair must not erase the actual exposed fingertips of the pose.
    let raised = action(&leprechaun, Motion::Cast, 2, 1, 0);
    assert_eq!(raised.0[11 * EDGE + 23], 0xc96c4d);
    assert_eq!(raised.0[11 * EDGE + 24], 0xffa878);
}

#[test]
fn vampire_retains_the_native_crimson_vest_cape_lining_and_ashen_face() {
    let vampire = figure(CreatureModel::Vampire);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let mouth = top + 13;
        let fangs: Vec<_> = (0..EDGE)
            .filter(|&x| tile.0[mouth * EDGE + x] == 0xfff7da)
            .collect();
        let occupied = tile.0.iter().enumerate().filter(|&(_, p)| *p != 0);
        let left = occupied.clone().map(|(i, _)| i % EDGE).min().unwrap();
        let right = occupied.clone().map(|(i, _)| i % EDGE).max().unwrap() + 1;
        let bottom = occupied.map(|(i, _)| i / EDGE).max().unwrap() + 1;
        let center = if fangs.is_empty() {
            (left + right) / 2
        } else {
            fangs.iter().sum::<usize>() / fangs.len()
        };
        let red = |p| matches!(p, 0x541937 | 0x95203e | 0xcf333d);
        let face = (top..(mouth + 2).min(EDGE))
            .flat_map(|y| (8..26).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0x75628a | 0xac89a7))
            .count();
        let vest = (mouth + 2..(mouth + 9).min(EDGE))
            .flat_map(|y| (center - 5..center + 6).map(move |x| y * EDGE + x))
            .filter(|&i| red(tile.0[i]))
            .count();
        let lining = (mouth + 7..(bottom - 1).min(EDGE))
            .flat_map(|y| (0..EDGE).map(move |x| (x, y)))
            .filter(|&(x, y)| x.abs_diff(center) > 4 && red(tile.0[y * EDGE + x]))
            .count();
        assert!(
            face >= 30 && vest >= 40 && lining >= 28,
            "native ashen face/crimson vest/lining: {face}/{vest}/{lining}"
        );
        assert!(!fangs.is_empty(), "preserve the ivory fangs");
    };
    for phase in 0..2 {
        check(actor(&vampire, phase));
    }
    for phase in 0..8 {
        check(walking(&vampire, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&vampire, motion, phase, 1, 0));
        }
    }
}

#[test]
fn orc_keeps_olive_skin_and_brown_topknot_separate_from_red_regalia() {
    let orc = figure(CreatureModel::Orc);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let hair = (top..top + 4)
            .flat_map(|y| (0..EDGE).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0x3f2230 | 0x6e3437 | 0x96513a | 0xc27342))
            .count();
        let face = (top + 6..(top + 16).min(EDGE)).flat_map(|y| (5..29).map(move |x| y * EDGE + x));
        let olive = face
            .clone()
            .filter(|&i| matches!(tile.0[i], 0x666733 | 0xa1a045))
            .count();
        let green = face
            .filter(|&i| matches!(tile.0[i], 0x1c4337 | 0x95c84d))
            .count();
        assert!(
            hair >= 14 && olive >= 65 && green >= 30,
            "topknot/olive skin/green shadows and highlights: {hair}/{olive}/{green}"
        );
    };
    for phase in 0..2 {
        check(actor(&orc, phase));
    }
    for phase in 0..8 {
        check(walking(&orc, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&orc, motion, phase, 1, 0));
        }
    }
}

#[test]
fn disclosed_body_variants_preserve_identity_across_poses() {
    for model in [CreatureModel::Hobgoblin, CreatureModel::Vampire] {
        variant_poses(model, false, false);
        variant_poses(model, true, false);
    }
    for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
        variant_poses(model, false, true);
    }
}

fn variant_poses(model: CreatureModel, bow: bool, male_variant: bool) {
    use tor_protocol::AppearanceGender::{Female, Male, Neither};
    let mut man = figure(model);
    if bow {
        man.wearing.weapons[0] = Some(ItemModel::Shortbow);
        assert!(
            attire::has_bow(&man),
            "{model:?} must support actual bow art"
        );
    }
    man.gender = Some(Male);
    let mut woman = man.clone();
    woman.gender = Some(Female);
    let mut neither = man.clone();
    neither.gender = Some(Neither);
    let mut unknown = man.clone();
    unknown.gender = None;
    let check = |pose: &str, draw: &dyn Fn(&Actor) -> Tile| {
        let baseline = draw(&man);
        let neutral = draw(&unknown);
        assert_eq!(draw(&neither), neutral);
        if male_variant {
            assert!(baseline != neutral, "{model:?}: disclosed male body");
        } else {
            assert_eq!(baseline, neutral);
        }
        let alternate = draw(&woman);
        let changed = baseline
            .0
            .iter()
            .zip(&alternate.0)
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            changed >= 12,
            "{model:?}/{pose}/bow={bow}: disclosed alternate body must actually change art: {changed}"
        );
        let mut renamed = woman.clone();
        renamed.name = "An unrelated name".into();
        renamed.hostile = !renamed.hostile;
        assert_eq!(draw(&renamed), alternate);
    };
    for beat in 0..2 {
        check(&format!("idle {beat}"), &|who| actor(who, beat));
        check(&format!("resting {beat} left"), &|who| {
            resting(who, beat, -1, 0)
        });
    }
    for phase in 0..8 {
        check(&format!("walk {phase}"), &|who| walking(who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(&format!("{motion:?} {phase}"), &|who| {
                action(who, motion, phase, 1, 0)
            });
        }
    }
    assert_ne!(falling(&man, FALL_SETTLED), falling(&woman, FALL_SETTLED));
}

#[test]
fn disclosed_body_variant_matches_its_settled_corpse_without_inventing_gender() {
    for model in [CreatureModel::Hobgoblin, CreatureModel::Vampire] {
        variant_corpse(model, false);
    }
    for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
        variant_corpse(model, true);
    }
}

fn variant_corpse(model: CreatureModel, male_variant: bool) {
    use tor_protocol::{
        AppearanceGender::{Female, Male, Neither},
        AppearanceSeed,
    };
    let mut who = figure(model);
    who.appearance_seed = Some(AppearanceSeed::from_digest([71; 32]));
    who.gender = Some(Female);
    let female = corpse(who.model, who.appearance_seed, who.gender);
    assert_eq!(falling(&who, FALL_SETTLED), female);
    let male = corpse(who.model, who.appearance_seed, Some(Male));
    assert!(female != male, "{model:?}: disclosed corpse bodies");
    who.gender = Some(Male);
    assert_eq!(falling(&who, FALL_SETTLED), male);
    let neutral = corpse(who.model, who.appearance_seed, None);
    assert_eq!(
        corpse(who.model, who.appearance_seed, Some(Neither)),
        neutral
    );
    if male_variant {
        assert_ne!(male, neutral);
        assert_ne!(female, neutral);
    } else {
        assert_eq!(male, neutral);
    }
}

#[test]
fn magic_eye_retains_the_central_glow_and_separate_ocular_stalks() {
    let who = figure(CreatureModel::MagicEye);
    let check = |tile: Tile| {
        let mut tips = 0;
        let mut stalks = 0;
        let mut iris = 0;
        for (i, &pixel) in tile.0.iter().enumerate() {
            let (x, y) = (i % EDGE, i / EDGE);
            let peripheral = !(8..24).contains(&x) || !(7..24).contains(&y);
            if peripheral && matches!(pixel, 0xffcf54 | 0xffed98) {
                tips += 1;
            }
            if matches!(pixel, 0x702059 | 0xbc3f83 | 0xfa78a9 | 0x541937 | 0x95203e) {
                stalks += 1;
            }
            if !peripheral && matches!(pixel, 0xcf333d | 0xf36e3b | 0xffa641 | 0xffcf54 | 0xffed98)
            {
                iris += 1;
            }
        }
        assert!(
            tips >= 4 && stalks >= 100 && iris >= 30,
            "separate ocular tips, magenta stalks and warm central iris: {tips}/{stalks}/{iris}"
        );
    };
    for beat in 0..2 {
        check(actor(&who, beat));
    }
    for phase in 0..8 {
        check(walking(&who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&who, motion, phase, 1, 0));
        }
    }
    let gold = |tile: Tile| {
        (7..24)
            .flat_map(|y| (9..23).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0xffa641 | 0xffcf54 | 0xffed98))
            .count()
    };
    assert!(
        gold(action(&who, Motion::Cast, 3, 1, 0)) > gold(action(&who, Motion::Cast, 0, 1, 0)) + 8,
        "the redrawn center must still flash during the cue"
    );
}

#[test]
fn bile_demon_keeps_native_terracotta_body_horn_weights_and_gold_braces() {
    let who = figure(CreatureModel::BileDemon);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let mut skin = 0;
        let mut belly = 0;
        let mut ivory = 0;
        let mut weights = 0;
        let mut cuffs = 0;
        for (i, &color) in tile.0.iter().enumerate() {
            let (x, y) = (i % EDGE, i / EDGE);
            if matches!(
                color,
                0x541937
                    | 0x95203e
                    | 0xcf333d
                    | 0xf36e3b
                    | 0x6e3437
                    | 0x96513a
                    | 0xc27342
                    | 0xe69858
            ) {
                skin += 1;
            }
            if (8..25).contains(&x) && y >= top + 12 && color == 0xe69858 {
                belly += 1;
            }
            if y < top + 7
                && !(14..=18).contains(&x)
                && matches!(color, 0xa8c8d2 | 0xdce6d7 | 0xfff7da)
            {
                ivory += 1;
            }
            if (top + 4..top + 13).contains(&y) && !(12..=20).contains(&x) && color == 0x465575 {
                weights += 1;
            }
            if y >= top + 12 && matches!(color, 0xffcf54 | 0xffed98) {
                cuffs += 1;
            }
        }
        assert!(
            skin >= 300 && belly >= 25 && ivory >= 12 && weights >= 4 && cuffs >= 3,
            "native skin/belly/ivory/iron/gold landmarks: {skin}/{belly}/{ivory}/{weights}/{cuffs}"
        );
    };
    for beat in 0..2 {
        check(actor(&who, beat));
    }
    for phase in 0..8 {
        check(walking(&who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&who, motion, phase, 1, 0));
        }
    }
}

#[test]
fn drider_keeps_the_native_warm_face_chitin_and_heraldic_platform() {
    let who = figure(CreatureModel::Drider);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let (mut chitin, mut face, mut panel, mut false_eyes, mut gold) = (0, 0, 0, 0, 0);
        for (i, &color) in tile.0.iter().enumerate() {
            let (x, y) = (i % EDGE, i / EDGE);
            if y >= top + 12
                && !(10..=22).contains(&x)
                && matches!(
                    color,
                    0x3f2230 | 0x6e3437 | 0x96513a | 0xc27342 | 0xe69858 | 0xffd58e
                )
            {
                chitin += 1;
            }
            if y < top + 13 && matches!(color, 0x96513a | 0xc27342 | 0xe69858 | 0xffd58e | 0xfdd7be)
            {
                face += 1;
            }
            if y >= top + 18
                && (9..24).contains(&x)
                && matches!(color, 0x702059 | 0xbc3f83 | 0x541937 | 0xc27342)
            {
                panel += 1;
            }
            if y >= top + 20
                && (9..24).contains(&x)
                && matches!(color, 0x95203e | 0xcf333d | 0xf36e3b | 0xffed98)
            {
                false_eyes += 1;
            }
            if y >= top + 12
                && !(9..=24).contains(&x)
                && matches!(color, 0xffcf54 | 0xffed98 | 0xe69858 | 0xffd58e)
            {
                gold += 1;
            }
        }
        assert!(
            chitin >= 60 && face >= 60 && panel >= 30 && false_eyes <= 8 && gold >= 2,
            "warm legs/face/panel/old false-eye pigment/gold: {chitin}/{face}/{panel}/{false_eyes}/{gold}"
        );
    };
    for beat in 0..2 {
        check(actor(&who, beat));
    }
    for phase in 0..8 {
        check(walking(&who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&who, motion, phase, 1, 0));
        }
    }
}

#[test]
fn magic_colossus_keeps_carved_sandstone_and_its_violet_keystone() {
    let who = figure(CreatureModel::MagicColossus);
    let check = |tile: Tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let (mut stone, mut core, mut cap, mut obsolete_teal) = (0, 0, 0, 0);
        for (i, &color) in tile.0.iter().enumerate() {
            let (x, y) = (i % EDGE, i / EDGE);
            if matches!(color, 0x574a40 | 0x8c7863 | 0xc5ad89 | 0xeedbc0) {
                stone += 1;
                cap += usize::from(y < top + 3);
            }
            if (10..=22).contains(&x)
                && (8..=23).contains(&y)
                && matches!(color, 0xab71dc | 0xd59bfb)
            {
                core += 1;
            }
            obsolete_teal += usize::from(matches!(color, 0x1b9291 | 0x53d5b7 | 0xaff4d1));
        }
        assert!(
            stone >= 330 && core >= 12 && cap >= 18 && obsolete_teal == 0,
            "carved body/violet core/low cap/old teal: {stone}/{core}/{cap}/{obsolete_teal}"
        );
    };
    for beat in 0..2 {
        check(actor(&who, beat));
    }
    for phase in 0..8 {
        check(walking(&who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&who, motion, phase, 1, 0));
        }
    }
}

/// Check the full authored motion palette, including poses that are not
/// normally selected by the board for a particular creature.
fn for_each_native_pose(model: CreatureModel, check: impl Fn(Tile)) {
    let who = figure(model);
    for beat in 0..2 {
        check(actor(&who, beat));
    }
    for phase in 0..8 {
        check(walking(&who, phase, 1, 0));
        for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
            check(action(&who, motion, phase, 1, 0));
        }
    }
}

fn assert_native_art_landmarks(model: CreatureModel, groups: &[(&[u32], usize, usize)]) {
    for_each_native_pose(model, |tile| {
        for (colors, low, high) in groups {
            let count = tile.0.iter().filter(|p| colors.contains(p)).count();
            assert!(
                (*low..=*high).contains(&count),
                "{model:?} palette landmarks: {colors:?}: {count} not in {low}..={high}"
            );
        }
    });
}

#[test]
fn tentacle_native_art_has_green_chitin_and_golden_hook() {
    assert_native_art_landmarks(
        CreatureModel::Tentacle,
        &[
            (&[0x1c4337, 0x326643, 0x5b9943, 0x95c84d], 140, usize::MAX),
            (&[0x666733, 0xa1a045, 0xe2c75d, 0xffeeae], 22, usize::MAX),
            (&[0x96513a, 0xe69858, 0xffd58e, 0xfff3bd], 20, usize::MAX),
        ],
    );
}

#[test]
fn guardian_native_art_keeps_weathered_stone_and_teal_rune() {
    assert_native_art_landmarks(
        CreatureModel::Guardian,
        &[
            (&[0x574a40, 0x8c7863, 0xc5ad89, 0xeedbc0], 340, usize::MAX),
            (&[0x326643, 0x5b9943, 0x95c84d], 30, usize::MAX),
            (&[0x12606d, 0x1b9291, 0x53d5b7, 0xaff4d1], 20, usize::MAX),
        ],
    );
}

#[test]
fn salamander_native_art_has_copper_scales_and_tan_throat() {
    assert_native_art_landmarks(
        CreatureModel::Salamander,
        &[
            (&[0x6e3437, 0xc96c4d, 0xf6874b, 0xe69858], 190, usize::MAX),
            (&[0xffd58e, 0xffdfb4], 26, usize::MAX),
            (&[0xffa641, 0xffcf54, 0xffed98], 0, 8),
        ],
    );
}

#[test]
fn hellhound_native_art_keeps_warm_fur_and_both_ember_eye_cues() {
    for_each_native_pose(CreatureModel::Hellhound, |tile| {
        let (mut fur, mut far_glow, mut near_glow) = (0, 0, 0);
        for (i, &color) in tile.0.iter().enumerate() {
            let (x, y) = (i % EDGE, i / EDGE);
            fur += usize::from(matches!(
                color,
                0x3f2230
                    | 0x6e3437
                    | 0x96513a
                    | 0xc27342
                    | 0xe69858
                    | 0xffd58e
                    | 0xfff3bd
                    | 0x561f34
                    | 0xc96c4d
            ));
            // A distinct warm eye cue on the upper/far muzzle, and a lower
            // foreground eye and tooth group. These deliberately tolerate
            // incidental pose motion rather than pinning individual pixels.
            if (12..24).contains(&x) && y < 14 && color == 0xffed98 {
                far_glow += 1;
            }
            if (20..30).contains(&x)
                && (13..25).contains(&y)
                && matches!(color, 0xffcf54 | 0xffed98 | 0xfff7da)
            {
                near_glow += 1;
            }
        }
        assert!(
            fur >= 260 && far_glow > 0 && near_glow >= 4,
            "russet fur / far eye / near eye and teeth: {fur}/{far_glow}/{near_glow}"
        );
    });
}

#[test]
fn beetle_native_art_keeps_a_bronze_shell_and_golden_eyes() {
    assert_native_art_landmarks(
        CreatureModel::Beetle,
        &[
            (&[0x3f2230, 0x6e3437, 0x96513a, 0xc27342], 180, usize::MAX),
            (&[0xe69858, 0xffd58e, 0xfff3bd], 55, usize::MAX),
            (&[0x243675, 0x355fc0, 0x6097e0, 0x92daf0], 0, 0),
        ],
    );
}

#[test]
fn spider_native_art_preserves_wine_red_chitin_and_warm_eye_cluster() {
    assert_native_art_landmarks(
        CreatureModel::Spider,
        &[
            (
                &[0x3f2230, 0x561f34, 0x95203e, 0xc96c4d, 0xffa878],
                110,
                usize::MAX,
            ),
            (&[0xf36e3b, 0xffa641, 0xffcf54, 0xffed98], 7, usize::MAX),
            (&[0x412765, 0x7346a3], 15, usize::MAX),
        ],
    );
}

#[test]
fn imp_native_art_preserves_terracotta_and_warm_face_highlights() {
    assert_native_art_landmarks(
        CreatureModel::Imp,
        &[
            (
                &[0x3f2230, 0x6e3437, 0xc96c4d, 0xf6874b, 0xe69858],
                140,
                usize::MAX,
            ),
            (&[0xffcf54, 0xffed98, 0xffd58e, 0xfff3bd], 5, usize::MAX),
        ],
    );
}

#[test]
fn darkangel_disclosed_native_body_forms_are_distinct_across_poses() {
    variant_poses(CreatureModel::DarkAngel, false, true);
    variant_poses(CreatureModel::DarkAngel, true, true);
    variant_corpse(CreatureModel::DarkAngel, true);
}

#[test]
fn darkangel_native_wings_keep_plum_and_wine_red_feathers() {
    assert_native_art_landmarks(
        CreatureModel::DarkAngel,
        &[
            (
                &[0x541937, 0x95203e, 0xcf333d, 0x702059, 0xbc3f83],
                35,
                usize::MAX,
            ),
            (&[0x412765, 0x7346a3, 0xab71dc], 130, usize::MAX),
            (
                &[0xc27342, 0xe69858, 0xffd58e, 0xffcf54, 0xffed98],
                12,
                usize::MAX,
            ),
        ],
    );
}

#[test]
fn fairy_native_body_forms_follow_disclosed_appearance() {
    variant_poses(CreatureModel::Fairy, false, true);
    variant_corpse(CreatureModel::Fairy, true);
}

#[test]
fn fairy_native_gold_veins_are_visible_through_the_teal_wings() {
    for_each_native_pose(CreatureModel::Fairy, |tile| {
        let veins = tile
            .0
            .iter()
            .enumerate()
            .filter(|&(i, &pixel)| {
                let x = i % EDGE;
                !(9..=23).contains(&x) && matches!(pixel, 0xe2c75d | 0xffeeae)
            })
            .count();
        assert!(veins >= 6, "peripheral wing veins: {veins}");
    });
}

#[test]
fn horned_reaper_native_body_forms_follow_disclosed_appearance() {
    variant_poses(CreatureModel::HornedReaper, false, true);
    variant_poses(CreatureModel::HornedReaper, true, true);
    variant_corpse(CreatureModel::HornedReaper, true);
}

#[test]
fn horned_reaper_native_pale_horns_remain_distinct_from_gold_regalia() {
    for_each_native_pose(CreatureModel::HornedReaper, |tile| {
        let top = tile.0.iter().position(|&p| p != 0).unwrap() / EDGE;
        let horns = tile
            .0
            .iter()
            .enumerate()
            .filter(|&(i, &pixel)| {
                let x = i % EDGE;
                let y = i / EDGE;
                y < top + 8
                    && !(10..=21).contains(&x)
                    && matches!(pixel, 0xffd58e | 0xfff3bd | 0x8c7863)
            })
            .count();
        assert!(horns >= 25, "pale native horn pigment: {horns}");
    });
}

#[test]
fn goblin_native_ragged_cloth_follows_the_belt_through_motion() {
    for_each_native_pose(CreatureModel::Goblin, |tile| {
        let bottom = tile.0.iter().rposition(|&p| p != 0).unwrap() / EDGE;
        let belt = tile.0.iter().rposition(|&p| p == 0xffcf54).unwrap() / EDGE;
        assert!(belt >= bottom.saturating_sub(10));
        let warm = tile.0[(belt + 1) * EDGE..((belt + 4).min(bottom)) * EDGE]
            .iter()
            .filter(|&&p| matches!(p, 0x96513a | 0xc27342 | 0xc96c4d | 0xf6874b))
            .count();
        assert!(warm >= 3, "warm ragged cloth below the moving belt: {warm}");
    });
}

#[test]
fn giant_native_body_forms_follow_disclosed_appearance() {
    variant_poses(CreatureModel::Giant, false, true);
    variant_poses(CreatureModel::Giant, true, true);
    variant_corpse(CreatureModel::Giant, true);
}

#[test]
fn giant_native_pelt_and_russet_panel_remain_readable() {
    for_each_native_pose(CreatureModel::Giant, |tile| {
        let cream = tile
            .0
            .iter()
            .filter(|&&p| matches!(p, 0xc5ad89 | 0xeedbc0 | 0xfff3bd | 0xffed98))
            .count();
        assert!(cream >= 16, "cream pelt fringe: {cream}");
    });
}

#[test]
fn darkelf_native_body_forms_follow_disclosed_appearance() {
    variant_poses(CreatureModel::DarkElf, false, true);
    variant_poses(CreatureModel::DarkElf, true, true);
    variant_corpse(CreatureModel::DarkElf, true);
}

#[test]
fn darkelf_native_olive_attire_remains_readable() {
    for_each_native_pose(CreatureModel::DarkElf, |tile| {
        let cloth = tile
            .0
            .iter()
            .filter(|&&p| matches!(p, 0x666733 | 0xa1a045 | 0xe2c75d | 0x5b9943))
            .count();
        assert!(cloth >= 16, "native olive cloth: {cloth}");
    });
}

#[test]
fn skeleton_native_bone_and_recessed_eye_palette_remain_readable() {
    assert_native_art_landmarks(
        CreatureModel::Skeleton,
        &[
            (
                &[0x574a40, 0x8c7863, 0xc5ad89, 0xeedbc0, 0xfff3bd],
                220,
                usize::MAX,
            ),
            (&[0xf36e3b, 0x95203e], 0, 0),
        ],
    );
}

#[test]
fn firefly_native_amber_wings_and_luminous_abdomen_remain_readable() {
    assert_native_art_landmarks(
        CreatureModel::Firefly,
        &[
            (
                &[0x6e3437, 0x96513a, 0xc27342, 0xe69858, 0xffd58e],
                70,
                usize::MAX,
            ),
            (&[0xf36e3b], 2, usize::MAX),
            (&[0xffa641, 0xffcf54, 0xffed98, 0xfff7da], 40, usize::MAX),
        ],
    );
}

#[test]
fn fly_native_pale_wings_blue_chitin_and_red_eyes_remain_readable() {
    assert_native_art_landmarks(
        CreatureModel::Fly,
        &[
            (&[0x8c7863, 0xc5ad89, 0xeedbc0], 20, usize::MAX),
            (&[0x163552, 0x12606d, 0x1b9291, 0x53d5b7], 30, usize::MAX),
            (&[0x95203e, 0xcf333d, 0xf36e3b], 12, usize::MAX),
        ],
    );
}

#[test]
fn resting_atlas_uses_transparency_for_clear_pixels() {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!(
        "../../assets/cast.png"
    )))
    .read_info()
    .expect("resting atlas");
    let mut bytes = vec![0; reader.output_buffer_size().expect("resting pixels")];
    let info = reader.next_frame(&mut bytes).expect("resting pixels");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    // The Tile representation reserves zero RGB for clear pixels. Keep
    // the source atlas's explicit alpha consistent with that contract.
    assert!(
        bytes[..info.buffer_size()]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|rgba| rgba[..3] != [0, 0, 0] || rgba[3] == 0)
    );
}

#[test]
fn held_focus_material_follows_the_disclosed_surface_across_grips_and_poses() {
    use std::collections::HashSet;
    use tor_client_3d_model::ItemSurface;
    use tor_protocol::livery::{Livery, Rgb};

    let finish = Livery {
        trim: Some(Rgb::hex(0x8cc8ff)),
        ..Livery::default()
    };
    for (kind, a, b, invalid, mismatch) in [
        (
            ItemModel::Wand,
            ItemSurface::Wand(1),
            ItemSurface::Wand(10),
            ItemSurface::Wand(14),
            ItemSurface::Staff(1),
        ),
        (
            ItemModel::Staff,
            ItemSurface::Staff(1),
            ItemSurface::Staff(6),
            ItemSurface::Staff(14),
            ItemSurface::Wand(1),
        ),
    ] {
        for model in [
            CreatureModel::Human,
            CreatureModel::Centaur,
            CreatureModel::Drider,
        ] {
            for hand in 0..2 {
                let mut who = figure(model);
                who.is_self = model == CreatureModel::Human;
                who.wearing.weapons[hand] = Some(kind);
                let draw = |surface, pose: &dyn Fn(&Actor) -> Tile| {
                    let mut actor = who.clone();
                    actor.wearing.weapon_surfaces[hand] = surface;
                    pose(&actor)
                };
                let check = |pose: &dyn Fn(&Actor) -> Tile| {
                    let x = draw(a, pose);
                    let y = draw(b, pose);
                    assert_ne!(x, y, "{model:?} {kind:?} hand {hand}");
                    assert!(x.0.iter().zip(y.0).all(|(&a, b)| (a == 0) == (b == 0)));
                    let neutral = draw(ItemSurface::Neutral, pose);
                    assert_eq!(draw(invalid, pose), neutral);
                    assert_eq!(draw(mismatch, pose), neutral);
                    assert_ne!(
                        draw(a.with_finish(finish), pose),
                        draw(b.with_finish(finish), pose)
                    );
                };
                check(&|who| actor(who, 0));
                for phase in [0, 2, 4, 6] {
                    check(&|who| walking(who, phase, 1, 0));
                    check(&|who| action(who, Motion::Cast, phase, -1, 0));
                }
            }
        }
        let mut who = figure(CreatureModel::Human);
        who.wearing.weapons[0] = Some(kind);
        let distinct: HashSet<_> = (0..14)
            .map(|i| {
                who.wearing.weapon_surfaces[0] = if kind == ItemModel::Wand {
                    ItemSurface::Wand(i)
                } else {
                    ItemSurface::Staff(i)
                };
                actor(&who, 0).0
            })
            .collect();
        assert!(
            distinct.len() >= 12,
            "{kind:?}: material palette is not distinct"
        );
    }
}

#[test]
fn dragon_whelp_native_ivory_horns_and_copper_scales_follow_every_pose() {
    for_each_native_pose(CreatureModel::DragonWhelp, |tile| {
        let top = (0..EDGE)
            .find(|&y| (14..EDGE).any(|x| tile.0[y * EDGE + x] != 0))
            .expect("whelp head");
        let ivory = (top..(top + 6).min(EDGE))
            .flat_map(|y| (15..30).map(move |x| y * EDGE + x))
            .filter(|&i| matches!(tile.0[i], 0xfff7da | 0xeedbc0 | 0xc5ad89 | 0xfff3bd))
            .count();
        let copper = tile
            .0
            .iter()
            .filter(|&&p| matches!(p, 0x6e3437 | 0xc96c4d | 0xf6874b))
            .count();
        assert!(
            ivory >= 10,
            "whelp head must have readable ivory horns: {ivory}"
        );
        assert!(copper >= 120, "native copper body scales: {copper}");
    });
}

#[test]
fn orc_native_body_forms_follow_disclosed_appearance() {
    variant_poses(CreatureModel::Orc, false, true);
    variant_poses(CreatureModel::Orc, true, true);
    variant_corpse(CreatureModel::Orc, true);
}

#[test]
fn troll_native_body_forms_follow_disclosed_appearance() {
    variant_poses(CreatureModel::Troll, false, true);
    variant_poses(CreatureModel::Troll, true, true);
    variant_corpse(CreatureModel::Troll, true);
}
// Install only when headwear art study becomes active.
#[test]
fn disclosed_helm_shapes_are_distinct_without_losing_directional_motion() {
    use tor_client_3d_model::WearableLook::{IronSkullCap, VisoredHelmet};
    let mut a = figure(CreatureModel::Human);
    a.is_self = true;
    a.wearing.head = Some(ItemModel::RingMail);
    a.wearing.head_look = Some(IronSkullCap);
    let mut b = a.clone();
    b.wearing.head_look = Some(VisoredHelmet);
    for frame in 0..2 {
        assert!(actor(&a, frame) != actor(&b, frame), "idle {frame}");
    }
    for (dx, dy) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (1, -1),
        (0, -1),
        (-1, 0),
        (-1, 1),
        (-1, -1),
    ] {
        for phase in 0..8 {
            assert!(
                walking(&a, phase, dx, dy) != walking(&b, phase, dx, dy),
                "walk {dx}/{dy} {phase}"
            );
            for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                assert!(
                    action(&a, motion, phase, dx, dy) != action(&b, motion, phase, dx, dy),
                    "{motion:?} {dx}/{dy} {phase}"
                );
            }
        }
        assert!(resting(&a, 0, dx, dy) != resting(&b, 0, dx, dy));
    }
    a.wearing.weapons[0] = Some(ItemModel::Shortbow);
    b.wearing.weapons[0] = Some(ItemModel::Shortbow);
    for (dx, dy) in [(1, 0), (1, 1), (0, 1), (1, -1), (0, -1)] {
        for phase in 0..8 {
            assert!(action(&a, Motion::Bow, phase, dx, dy) != action(&b, Motion::Bow, phase, dx, dy));
        }
    }
    a.wearing.weapons[0] = None;
    b.wearing.weapons[0] = None;
    // A robe can own its decorative hat independently of the head slot.
    // Bodies without supported headwear art must not gain a generic human
    // helmet just because the wearable appearance is recognized.
    a.is_self = false;
    b.is_self = false;
    for (model, supports_headwear) in [
        (CreatureModel::Mage, true),
        (CreatureModel::RedMage, true),
        (CreatureModel::Drider, false),
    ] {
        a.model = model;
        b.model = model;
        assert_eq!(actor(&a, 0) != actor(&b, 0), supports_headwear);
    }
}
// Stage: verify the equipped head slot owns the visible crown, not just
// an additional cutout painted on top of the default native uniform.
#[test]
fn equipped_headwear_replaces_the_uniforms_decorative_crest() {
    use tor_client_3d_model::WearableLook;
    for (model, ramp) in [
        (
            CreatureModel::Sentinel,
            &[0x163552, 0x12606d, 0x1b9291, 0x53d5b7, 0xaff4d1][..],
        ),
        (
            CreatureModel::RedSentinel,
            &[0x541937, 0x95203e, 0xcf333d, 0xf36e3b][..],
        ),
        (
            CreatureModel::BlueSentinel,
            &[0x243675, 0x355fc0, 0x6097e0, 0x92daf0, 0xd3f5fb][..],
        ),
    ] {
        let mut actor_with_slot = figure(model);
        let native = actor(&actor_with_slot, 0);
        let in_crown = |tile: &Tile| {
            tile.0[..EDGE * 10]
                .iter()
                .filter(|p| ramp.contains(p))
                .count()
        };
        assert!(in_crown(&native) > 12, "{model:?} native crest");
        actor_with_slot.wearing.head = Some(ItemModel::RingMail);
        // Unspecified equipment, as well as a disclosed different design,
        // takes ownership of this same slot.
        for look in [
            None,
            Some(WearableLook::IronSkullCap),
            Some(WearableLook::VisoredHelmet),
        ] {
            actor_with_slot.wearing.head_look = look;
            let worn = actor(&actor_with_slot, 0);
            assert_eq!(
                in_crown(&worn),
                0,
                "{model:?}/{look:?}: original plume still visible"
            );
        }
        actor_with_slot.wearing.head = None;
        actor_with_slot.wearing.head_look = None;
        assert_eq!(actor(&actor_with_slot, 0), native);
    }
}
// Future body-layer study: a real shirt replaces the native decorative
// breastplate/shoulders, not merely its central colored panel. A real
// worn armor piece still takes priority.
#[test]
fn equipped_shirt_replaces_the_uniform_decorative_torso_not_real_armor() {
    use tor_client_3d_model::WearableLook;
    for model in [
        CreatureModel::Sentinel,
        CreatureModel::RedSentinel,
        CreatureModel::BlueSentinel,
    ] {
        let mut who = figure(model);
        let native = actor(&who, 0);
        let shoulder_steel = |tile: &Tile| {
            (18..22)
                .flat_map(|y| (5..10).chain(23..27).map(move |x| y * EDGE + x))
                .filter(|&i| {
                    matches!(
                        tile.0[i],
                        0x343453 | 0x465575 | 0x748cb2 | 0xa8c8d2 | 0xdce6d7
                    )
                })
                .count()
        };
        let before = shoulder_steel(&native);
        assert!(before > 10, "{model:?} native decorative torso");
        who.wearing.shirt_look = Some(WearableLook::TShirt);
        let shirt = actor(&who, 0);
        // A torso replacement cannot remove or recolor the independent
        // native head slot, including the exact original crest livery.
        assert_eq!(&shirt.0[..EDGE * 10], &native.0[..EDGE * 10]);
        assert!(
            shoulder_steel(&shirt) < before / 2,
            "{model:?}: decorative steel still owns the cloth shoulders"
        );
        who.wearing.body = Some(ItemModel::PlateMail);
        let armor = actor(&who, 0);
        assert!(
            shoulder_steel(&armor) > shoulder_steel(&shirt),
            "equipped armor must retain its own visible steel"
        );
    }
}
#[test]
fn uniform_torso_uses_equipped_shirt_material_without_tinting_native_head_or_boots() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::{Livery, Rgb};

    for model in [
        CreatureModel::Sentinel,
        CreatureModel::RedSentinel,
        CreatureModel::BlueSentinel,
    ] {
        let mut guard = figure(model);
        guard.wearing.guard_livery = Some(Livery::ROYAL);
        guard.wearing.shirt_look = Some(WearableLook::TShirt);
        guard.wearing.finishes.shirt = Some(Livery {
            primary: Some(Rgb::hex(0xaa162c)),
            ..Default::default()
        });
        for head in [
            None,
            Some(WearableLook::IronSkullCap),
            Some(WearableLook::VisoredHelmet),
        ] {
            guard.wearing.head = head.map(|_| ItemModel::RingMail);
            guard.wearing.head_look = head;
            let red = actor(&guard, 0);
            guard.wearing.finishes.shirt = Some(Livery {
                primary: Some(Rgb::hex(0x215637)),
                ..Default::default()
            });
            let green = actor(&guard, 0);
            assert_eq!(
                &red.0[..EDGE * 16],
                &green.0[..EDGE * 16],
                "shirt dye cannot change the head"
            );
            assert_eq!(
                &red.0[EDGE * 26..],
                &green.0[EDGE * 26..],
                "shirt dye cannot change native footwear"
            );
            let side_fabric =
                (18..22).flat_map(|y| (5..10).chain(23..27).map(move |x| y * EDGE + x));
            assert!(
                side_fabric.filter(|&i| red.0[i] != green.0[i]).count() >= 4,
                "shirt material must reach the sleeves"
            );
            guard.wearing.finishes.shirt = Some(Livery {
                primary: Some(Rgb::hex(0xaa162c)),
                ..Default::default()
            });
        }
        // Actual independently worn armor and headwear keep their own
        // silhouettes even with a shirt underneath, in every motion cycle.
        let mut plate = guard.clone();
        plate.wearing.body = Some(ItemModel::PlateMail);
        let mut leather = guard.clone();
        leather.wearing.body = Some(ItemModel::LeatherArmor);
        for phase in 0..8 {
            for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                let shirt = action(&guard, motion, phase, 1, 0);
                assert!(shirt != action(&plate, motion, phase, 1, 0));
                assert!(shirt != action(&leather, motion, phase, 1, 0));
            }
        }
    }
}
#[test]
fn disclosed_fedora_has_its_own_shape_and_a_reversible_delver_head_layer() {
    use tor_client_3d_model::WearableLook::{Fedora, LeatherHat, VisoredHelmet};
    let mut hero = figure(CreatureModel::Human);
    hero.is_self = true;
    let mut fedora = hero.clone();
    fedora.wearing.head = Some(ItemModel::LeatherArmor);
    fedora.wearing.head_look = Some(Fedora);
    let mut leather = fedora.clone();
    leather.wearing.head_look = Some(LeatherHat);
    let mut visor = fedora.clone();
    visor.wearing.head_look = Some(VisoredHelmet);
    // A narrow hat may replace the decorative hood only where its real
    // worn slot and underlying rendered Delver body both exist.
    let hood_pixels = |tile: &Tile| {
        tile.0[..EDGE * 10]
            .iter()
            .filter(|&&p| matches!(p, 0x163552 | 0x12606d | 0x1b9291 | 0x53d5b7 | 0xaff4d1))
            .count()
    };
    let native = actor(&hero, 0);
    assert!(hood_pixels(&native) > 10);
    assert!(
        actor(&fedora, 0) != actor(&leather, 0),
        "Fedora still has the generic hat shape"
    );
    assert_eq!(
        hood_pixels(&actor(&fedora, 0)),
        0,
        "decorative hood still peeks through the worn crown"
    );
    for (dx, dy) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (1, -1),
        (0, -1),
        (-1, 0),
        (-1, 1),
        (-1, -1),
    ] {
        assert!(resting(&fedora, 0, dx, dy) != resting(&leather, 0, dx, dy));
        for phase in 0..8 {
            assert!(walking(&fedora, phase, dx, dy) != walking(&leather, phase, dx, dy));
            for pose in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                assert!(
                    action(&fedora, pose, phase, dx, dy) != action(&leather, pose, phase, dx, dy)
                );
            }
        }
    }
    let helmet_after_hat = actor(&visor, 0);
    let hat_after_helmet = actor(&fedora, 0);
    assert_eq!(helmet_after_hat, actor(&visor, 0));
    assert_eq!(hat_after_helmet, actor(&fedora, 0));
    fedora.wearing.head = None;
    fedora.wearing.head_look = None;
    assert_eq!(actor(&fedora, 0), native);
    // A transformed self uses the actual native Sentinel body recipe.
    // It must not inherit the controlled Delver's directional slots.
    leather.model = CreatureModel::Sentinel;
    leather.wearing.head_look = Some(Fedora);
    let transformed = actor(&leather, 0);
    leather.is_self = false;
    assert_eq!(transformed, actor(&leather, 0));
}

#[test]
fn robed_torso_slot_is_visible_without_replacing_beard_or_other_slots() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::{Livery, Rgb};
    let mut hidden = Vec::new();
    for (model, native_cloth) in [
        (
            CreatureModel::Mage,
            &[0x21203a, 0x412765, 0x7346a3, 0xab71dc, 0xd59bfb][..],
        ),
        (
            CreatureModel::RedMage,
            &[0x541937, 0x95203e, 0xcf333d, 0xf36e3b][..],
        ),
    ] {
        let mut native = figure(model);
        for head in [None, Some(WearableLook::IronSkullCap)] {
            native.wearing.head = head.map(|_| ItemModel::RingMail);
            native.wearing.head_look = head;
            let mut shirt = native.clone();
            shirt.wearing.shirt_look = Some(WearableLook::TShirt);
            let mut dyed = shirt.clone();
            dyed.wearing.finishes.shirt = Some(Livery {
                primary: Some(Rgb::hex(0x819427)),
                ..Default::default()
            });
            let mut leather = native.clone();
            leather.wearing.body = Some(ItemModel::LeatherArmor);
            let mut mail = native.clone();
            mail.wearing.body = Some(ItemModel::RingMail);
            let mut plate = native.clone();
            plate.wearing.body = Some(ItemModel::PlateMail);
            let mut layered = plate.clone();
            layered.wearing.shirt_look = shirt.wearing.shirt_look;
            layered.wearing.finishes.shirt = dyed.wearing.finishes.shirt;
            let figures = [&native, &shirt, &dyed, &leather, &mail, &plate, &layered];
            let mut check = |tiles: [Tile; 7], label: &str| {
                let original = &tiles[0];
                for (i, tile) in tiles.iter().enumerate().take(6).skip(1) {
                    let changed = original
                        .0
                        .iter()
                        .zip(tile.0.iter())
                        .filter(|(a, b)| a != b)
                        .count();
                    if changed < 6 {
                        hidden.push(format!(
                            "{model:?}/{head:?}/{label}/slot {i}: {changed} pixels"
                        ));
                    }
                    for (a, b) in original.0.iter().zip(tile.0.iter()) {
                        assert!(
                            a == b || native_cloth.contains(a),
                            "{model:?}/{head:?}/{label}: changed native non-torso ink {a:06x}"
                        );
                    }
                }
                for i in 1..6 {
                    for j in i + 1..6 {
                        if tiles[i] == tiles[j] {
                            hidden.push(format!(
                                "{model:?}/{head:?}/{label}: slots {i}/{j} indistinguishable"
                            ));
                        }
                    }
                }
                assert_eq!(
                    tiles[5], tiles[6],
                    "a decorative shirt cannot paint over actually worn plate"
                );
            };
            for phase in 0..2 {
                check(
                    figures.map(|who| actor(who, phase)),
                    &format!("idle {phase}"),
                );
            }
            for (dx, dy) in [
                (1, 0),
                (1, 1),
                (0, 1),
                (1, -1),
                (0, -1),
                (-1, 0),
                (-1, 1),
                (-1, -1),
            ] {
                for phase in 0..8 {
                    check(
                        figures.map(|who| walking(who, phase, dx, dy)),
                        &format!("walk {dx}/{dy}/{phase}"),
                    );
                    for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                        check(
                            figures.map(|who| action(who, motion, phase, dx, dy)),
                            &format!("{motion:?} {dx}/{dy}/{phase}"),
                        );
                    }
                }
            }
        }
    }
    assert!(
        hidden.is_empty(),
        "{} missing or indistinguishable torso slots: {:?}",
        hidden.len(),
        hidden.iter().take(12).collect::<Vec<_>>()
    );
}

#[test]
fn fitted_robe_footwear_owns_only_the_visible_toes_during_native_motion() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::{Livery, Metal};
    const NATIVE_SHOES: [u32; 5] = [0x3f2230, 0x6e3437, 0x96513a, 0xc27342, 0xe69858];
    let mut failures = Vec::new();
    for model in [CreatureModel::Mage, CreatureModel::RedMage] {
        for other_slots in [false, true] {
            let mut native = figure(model);
            if other_slots {
                native.wearing.body = Some(ItemModel::PlateMail);
                native.wearing.head = Some(ItemModel::RingMail);
                native.wearing.head_look = Some(WearableLook::IronSkullCap);
            }
            native.wearing.weapons[0] = Some(ItemModel::Shortbow);
            let mut fitted = native.clone();
            fitted.wearing.feet = Some(ItemModel::LeatherArmor);
            fitted.wearing.feet_look = Some(WearableLook::HardShoes);
            let mut dyed = fitted.clone();
            dyed.wearing.finishes.feet = Some(Livery {
                metal: Some(Metal::Bronze),
                ..Default::default()
            });
            let fixtures = [&native, &fitted, &dyed];
            let mut check = |tiles: [Tile; 3], visible: bool, label: &str| {
                let [old, new, finished] = tiles;
                if visible {
                    if old == new || new == finished {
                        failures.push(format!(
                            "{model:?}/{other_slots}/{label}: visible boot or finish ignored"
                        ));
                    }
                } else {
                    assert_eq!(old, new, "{model:?}/{label}: robe hides the feet");
                    assert_eq!(new, finished);
                }
                for ((&a, &b), &c) in old.0.iter().zip(&new.0).zip(&finished.0) {
                    if a != b || a != c {
                        assert!(NATIVE_SHOES.contains(&a), "{model:?}/{label}: footwear covered another slot or extended the silhouette ({a:06x})");
                    }
                    assert_eq!(
                        a == b,
                        a == c,
                        "footwear finish must keep its authored footprint"
                    );
                }
            };
            for phase in 0..2 {
                check(
                    fixtures.map(|a| actor(a, phase)),
                    true,
                    &format!("idle/{phase}"),
                );
            }
            for (dx, dy) in [
                (1, 0),
                (1, 1),
                (0, 1),
                (1, -1),
                (0, -1),
                (-1, 0),
                (-1, 1),
                (-1, -1),
            ] {
                for phase in 0..8 {
                    check(
                        fixtures.map(|a| walking(a, phase, dx, dy)),
                        true,
                        &format!("walk/{dx}/{dy}/{phase}"),
                    );
                    for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                        let visible = motion != Motion::Reach || ![1, 6].contains(&phase);
                        check(
                            fixtures.map(|a| action(a, motion, phase, dx, dy)),
                            visible,
                            &format!("{motion:?}/{dx}/{dy}/{phase}"),
                        );
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} ignored visible footwear/finish cases: {:?}",
        failures.len(),
        failures.iter().take(12).collect::<Vec<_>>()
    );
}

#[test]
fn disclosed_footwear_form_is_independent_of_finish_and_pose() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::Rgb;
    use tor_protocol::livery::{Livery, Metal};
    let mut differences = Vec::new();
    for all_slots in [false, true] {
        let mut native = figure(CreatureModel::Human);
        native.is_self = true;
        if all_slots {
            native.wearing.body = Some(ItemModel::ChainMail);
            native.wearing.head = Some(ItemModel::RingMail);
            native.wearing.head_look = Some(WearableLook::IronSkullCap);
            native.wearing.weapons[0] = Some(ItemModel::Shortbow);
        }
        for finish in [
            None,
            Some(Livery {
                metal: Some(Metal::Bronze),
                leather: Some(Rgb([94, 52, 30])),
                ..Livery::default()
            }),
        ] {
            let mut generic = native.clone();
            generic.wearing.feet = Some(ItemModel::LeatherArmor);
            generic.wearing.finishes.feet = finish;
            let mut shoe = generic.clone();
            shoe.wearing.feet_look = Some(WearableLook::WalkingShoes);
            let mut boot = generic.clone();
            boot.wearing.feet_look = Some(WearableLook::RidingBoots);
            let mut removed = boot.clone();
            removed.wearing.feet = None;
            let check = |tiles: [Tile; 5], label: &str, differences: &mut Vec<String>| {
                assert_eq!(tiles[0], tiles[4], "removal restores native: {label}");
                if tiles[2] == tiles[3] {
                    differences.push(format!("{all_slots}/{finish:?}/{label}"));
                }
            };
            for phase in 0..2 {
                check(
                    [&native, &generic, &shoe, &boot, &removed].map(|who| actor(who, phase)),
                    &format!("idle/{phase}"),
                    &mut differences,
                );
            }
            for (dx, dy) in [
                (1, 0),
                (1, 1),
                (0, 1),
                (1, -1),
                (0, -1),
                (-1, 0),
                (-1, 1),
                (-1, -1),
            ] {
                for phase in 0..8 {
                    check(
                        [&native, &generic, &shoe, &boot, &removed]
                            .map(|who| walking(who, phase, dx, dy)),
                        &format!("walk/{dx}/{dy}/{phase}"),
                        &mut differences,
                    );
                    for motion in [Motion::Melee, Motion::Bow, Motion::Cast] {
                        check(
                            [&native, &generic, &shoe, &boot, &removed]
                                .map(|who| action(who, motion, phase, dx, dy)),
                            &format!("{motion:?}/{dx}/{dy}/{phase}"),
                            &mut differences,
                        );
                    }
                }
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} indistinguishable footwear poses: {:?}",
        differences.len(),
        differences.iter().take(8).collect::<Vec<_>>()
    );
}

#[test]
fn disclosed_footwear_respects_supported_body_layers_and_mirrors() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::{Livery, Rgb};
    let finish = Livery {
        leather: Some(Rgb([95, 62, 38])),
        ..Livery::default()
    };
    for model in [
        CreatureModel::Human,
        CreatureModel::Scout,
        CreatureModel::Sentinel,
        CreatureModel::DarkElf,
        CreatureModel::Mage,
        CreatureModel::RedMage,
    ] {
        let mut native = figure(model);
        native.wearing.body = Some(ItemModel::RingMail);
        native.wearing.head = Some(ItemModel::LeatherArmor);
        native.wearing.head_look = Some(WearableLook::Fedora);
        native.wearing.weapons[0] = Some(ItemModel::Mace);
        let mut worn = native.clone();
        worn.wearing.feet = Some(ItemModel::LeatherArmor);
        worn.wearing.finishes.feet = Some(finish);
        for look in [WearableLook::WalkingShoes, WearableLook::RidingBoots] {
            worn.wearing.feet_look = Some(look);
            for phase in 0..8 {
                let east = walking(&worn, phase, 1, 0);
                let mut flipped = east.clone();
                for row in flipped.0.as_chunks_mut::<EDGE>().0 {
                    row.reverse();
                }
                assert_eq!(
                    walking(&worn, phase, -1, 0),
                    flipped,
                    "{model:?}/{look:?}/{phase}"
                );
                assert_ne!(east, walking(&native, phase, 1, 0));
                let mut removed = worn.clone();
                removed.wearing.feet = None;
                assert_eq!(
                    walking(&removed, phase, 1, 0),
                    walking(&native, phase, 1, 0)
                );
                if matches!(model, CreatureModel::Mage | CreatureModel::RedMage)
                    && [1, 6].contains(&phase)
                {
                    assert_eq!(
                        action(&worn, Motion::Reach, phase, 1, 0),
                        action(&native, Motion::Reach, phase, 1, 0)
                    );
                }
            }
        }
    }
}

#[test]
fn disclosed_hobgoblin_headwear_is_independent_of_native_gender_and_motion() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::AppearanceGender::{Female, Male};
    use tor_protocol::livery::{Livery, Metal};
    let mut missing = Vec::new();
    for gender in [Male, Female] {
        let mut native = figure(CreatureModel::Hobgoblin);
        native.gender = Some(gender);
        native.wearing.weapons[0] = Some(ItemModel::Mace);
        let mut cap = native.clone();
        cap.wearing.head = Some(ItemModel::RingMail);
        cap.wearing.head_look = Some(WearableLook::IronSkullCap);
        let mut bronze = cap.clone();
        bronze.wearing.finishes.head = Some(Livery {
            metal: Some(Metal::Bronze),
            ..Livery::default()
        });
        let mut hat = cap.clone();
        hat.wearing.head = Some(ItemModel::LeatherArmor);
        hat.wearing.head_look = Some(WearableLook::LeatherHat);
        let mut removed = cap.clone();
        removed.wearing.head = None;
        let check = |tiles: [Tile; 5], label: &str, missing: &mut Vec<String>| {
            assert_eq!(
                tiles[0], tiles[4],
                "removal restores native {gender:?}/{label}"
            );
            for i in 1..4 {
                if tiles[0] == tiles[i] {
                    missing.push(format!("{gender:?}/{label}/{i}"));
                }
            }
            if tiles[1] == tiles[2] || tiles[1] == tiles[3] {
                missing.push(format!("{gender:?}/{label}/form-or-finish"));
            }
        };
        for phase in 0..2 {
            check(
                [&native, &cap, &bronze, &hat, &removed].map(|a| actor(a, phase)),
                &format!("idle/{phase}"),
                &mut missing,
            );
        }
        for (dx, dy) in [(1, 0), (-1, 0), (1, 1), (-1, -1)] {
            for phase in 0..8 {
                check(
                    [&native, &cap, &bronze, &hat, &removed].map(|a| walking(a, phase, dx, dy)),
                    &format!("walk/{phase}/{dx}/{dy}"),
                    &mut missing,
                );
                for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                    check(
                        [&native, &cap, &bronze, &hat, &removed]
                            .map(|a| action(a, motion, phase, dx, dy)),
                        &format!("{motion:?}/{phase}/{dx}/{dy}"),
                        &mut missing,
                    );
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} missing physical head-slot form/finish poses: {:?}",
        missing.len(),
        missing.iter().take(8).collect::<Vec<_>>()
    );
}

#[test]
fn hobgoblin_head_slot_preserves_other_layers_and_mirrors() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::AppearanceGender::{Female, Male};
    use tor_protocol::livery::{Livery, Metal};
    for gender in [Male, Female] {
        let mut native = figure(CreatureModel::Hobgoblin);
        native.gender = Some(gender);
        native.wearing.weapons[0] = Some(ItemModel::Mace);
        let mut unrelated = native.clone();
        unrelated.wearing.guard_livery = Some(Livery::CRIMSON);
        // A uniform livery alone still cannot recolor the native vest.
        assert_eq!(actor(&native, 0), actor(&unrelated, 0));
        // Real body armor now owns its independent fitted slot. Headwear
        // must leave that equipped layer alone, not hide or repaint it.
        unrelated.wearing.body = Some(ItemModel::PlateMail);
        assert_ne!(actor(&native, 0), actor(&unrelated, 0));
        for look in [
            WearableLook::IronSkullCap,
            WearableLook::LeatherHat,
            WearableLook::Fedora,
            WearableLook::ConicalHat,
            WearableLook::DentedPot,
            WearableLook::HardHat,
            WearableLook::EtchedHelmet,
            WearableLook::CrestedHelmet,
            WearableLook::PlumedHelmet,
            WearableLook::VisoredHelmet,
            WearableLook::CrystalHelmet,
        ] {
            let mut dressed = unrelated.clone();
            dressed.wearing.head = Some(ItemModel::RingMail);
            dressed.wearing.head_look = Some(look);
            dressed.wearing.finishes.head = Some(Livery {
                metal: Some(Metal::Bronze),
                ..Livery::default()
            });
            let mut removed = dressed.clone();
            removed.wearing.head = None;
            let mut generic = dressed.clone();
            generic.wearing.head_look = None;
            for phase in 0..8 {
                let east = walking(&dressed, phase, 1, 0);
                let before = walking(&unrelated, phase, 1, 0);
                assert_ne!(east, before, "{gender:?}/{look:?}/{phase}");
                assert_eq!(
                    &east.0[20 * EDGE..],
                    &before.0[20 * EDGE..],
                    "headwear owns no torso or legs"
                );
                let mut west = east.clone();
                for row in west.0.as_chunks_mut::<EDGE>().0 {
                    row.reverse();
                }
                assert_eq!(walking(&dressed, phase, -1, 0), west);
                assert_eq!(walking(&removed, phase, 1, 0), before);
                if look == WearableLook::CrystalHelmet {
                    assert_eq!(
                        east,
                        walking(&generic, phase, 1, 0),
                        "un-authored form uses fitted generic art"
                    );
                }
            }
        }
    }
}

#[test]
fn hobgoblin_real_torso_gear_replaces_native_outfit_without_owning_other_slots() {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::AppearanceGender::{Female, Male};
    use tor_protocol::livery::{Livery, Rgb};
    let mut missing = Vec::new();
    for gender in [Male, Female] {
        for head in [None, Some(WearableLook::IronSkullCap)] {
            let mut native = figure(CreatureModel::Hobgoblin);
            native.gender = Some(gender);
            native.wearing.head = head.map(|_| ItemModel::RingMail);
            native.wearing.head_look = head;
            native.wearing.weapons[0] = Some(ItemModel::Mace);
            let mut shirt = native.clone();
            shirt.wearing.shirt_look = Some(WearableLook::TShirt);
            let mut dyed = shirt.clone();
            dyed.wearing.finishes.shirt = Some(Livery {
                primary: Some(Rgb::hex(0x819427)),
                ..Livery::default()
            });
            let mut leather = native.clone();
            leather.wearing.body = Some(ItemModel::LeatherArmor);
            let mut mail = native.clone();
            mail.wearing.body = Some(ItemModel::RingMail);
            let mut plate = native.clone();
            plate.wearing.body = Some(ItemModel::PlateMail);
            let mut layered = plate.clone();
            layered.wearing.shirt_look = shirt.wearing.shirt_look;
            layered.wearing.finishes.shirt = dyed.wearing.finishes.shirt;
            let fixtures = [&native, &shirt, &dyed, &leather, &mail, &plate, &layered];
            let check = |tiles: [Tile; 7], label: &str, missing: &mut Vec<String>| {
                assert_eq!(
                    tiles[5], tiles[6],
                    "actual armor owns the outer torso layer"
                );
                for i in 1..6 {
                    if tiles[i] == tiles[0] {
                        missing.push(format!("{gender:?}/{head:?}/{label}/{i}"));
                    }
                    for j in 1..i {
                        if tiles[i] == tiles[j] {
                            missing.push(format!("{gender:?}/{head:?}/{label}/{i}={j}"));
                        }
                    }
                }
            };
            for phase in 0..2 {
                check(
                    fixtures.map(|a| actor(a, phase)),
                    &format!("idle/{phase}"),
                    &mut missing,
                );
            }
            for (dx, dy) in [(1, 0), (-1, 0)] {
                for phase in 0..8 {
                    check(
                        fixtures.map(|a| walking(a, phase, dx, dy)),
                        &format!("walk/{phase}/{dx}"),
                        &mut missing,
                    );
                    for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                        check(
                            fixtures.map(|a| action(a, motion, phase, dx, dy)),
                            &format!("{motion:?}/{phase}/{dx}"),
                            &mut missing,
                        );
                    }
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} missing or indistinguishable torso slots: {:?}",
        missing.len(),
        missing.iter().take(8).collect::<Vec<_>>()
    );
}

fn fitted_torso_changes_only_its_authored_slot(
    model: CreatureModel,
    genders: &[Option<tor_protocol::AppearanceGender>],
    mask: &body_art::PoseArt,
    headwear: bool,
) {
    use motion::PoseCycle;
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::{Livery, Rgb};
    for &gender in genders {
        let mut native = figure(model);
        native.gender = gender;
        native.wearing.head = headwear.then_some(ItemModel::RingMail);
        native.wearing.head_look = headwear.then_some(WearableLook::IronSkullCap);
        let check = |native: &Actor, cycle, phase, draw: &dyn Fn(&Actor) -> Tile| {
            let mask = mask.frame(cycle, usize::from(phase));
            let base = draw(native);
            let mut shirt = native.clone();
            shirt.wearing.shirt_look = Some(WearableLook::TShirt);
            shirt.wearing.finishes.shirt = Some(Livery {
                primary: Some(Rgb::hex(0x819427)),
                ..Livery::default()
            });
            let mut plate = shirt.clone();
            plate.wearing.body = Some(ItemModel::PlateMail);
            for worn in [&shirt, &plate] {
                let art = draw(worn);
                assert_ne!(art, base);
                for (i, (a, b)) in base.0.iter().zip(&art.0).enumerate() {
                    if a != b {
                        assert_ne!(mask.0[i], 0, "torso escaped its fit at pixel {i}");
                    }
                }
            }
            assert_ne!(draw(&shirt), draw(&plate));
            plate.wearing.body = None;
            assert_eq!(draw(&shirt), draw(&plate));
        };
        for phase in 0..2 {
            check(&native, PoseCycle::Idle, phase, &|a| actor(a, phase));
        }
        for phase in 0..8 {
            native.wearing.weapons[0] = Some(ItemModel::Mace);
            check(&native, PoseCycle::Walk, phase, &|a| {
                walking(a, phase, 1, 0)
            });
            for (motion, cycle, grip) in [
                (Motion::Melee, PoseCycle::Melee, ItemModel::Mace),
                (Motion::Bow, PoseCycle::Bow, ItemModel::Shortbow),
                (Motion::Cast, PoseCycle::Spell, ItemModel::Staff),
                (Motion::Reach, PoseCycle::Reach, ItemModel::Mace),
            ] {
                native.wearing.weapons[0] = Some(grip);
                check(&native, cycle, phase, &|a| action(a, motion, phase, 1, 0));
            }
        }
    }
}

#[test]
fn hobgoblin_fitted_torso_changes_only_its_authored_slot_including_real_bows() {
    use tor_protocol::AppearanceGender::{Female, Male};
    static FIT: body_art::PoseArt =
        body_art::PoseArt::new(include_bytes!("../../assets/hobgoblin-torso-plate.png"));
    fitted_torso_changes_only_its_authored_slot(
        CreatureModel::Hobgoblin,
        &[Some(Male), Some(Female)],
        &FIT,
        true,
    );
}

#[test]
fn orc_fitted_torso_changes_only_its_authored_slot_including_real_bows() {
    use tor_protocol::AppearanceGender::{Female, Male};
    static FIT: body_art::PoseArt =
        body_art::PoseArt::new(include_bytes!("../../assets/orc-torso-plate.png"));
    fitted_torso_changes_only_its_authored_slot(
        CreatureModel::Orc,
        &[None, Some(Male), Some(Female)],
        &FIT,
        false,
    );
}
fn fitted_real_torso_gear_replaces_native_outfit_without_owning_other_slots(model: CreatureModel) {
    use tor_client_3d_model::WearableLook;
    use tor_protocol::AppearanceGender::{Female, Male};
    use tor_protocol::livery::{Livery, Rgb};
    let mut missing = Vec::new();
    for gender in [None, Some(Male), Some(Female)] {
        for grip in [ItemModel::Mace, ItemModel::Shortbow] {
            let mut native = figure(model);
            native.gender = gender;
            native.wearing.weapons[0] = Some(grip);
            let mut shirt = native.clone();
            shirt.wearing.shirt_look = Some(WearableLook::TShirt);
            let mut dyed = shirt.clone();
            dyed.wearing.finishes.shirt = Some(Livery {
                primary: Some(Rgb::hex(0x819427)),
                ..Livery::default()
            });
            let mut leather = native.clone();
            leather.wearing.body = Some(ItemModel::LeatherArmor);
            let mut mail = native.clone();
            mail.wearing.body = Some(ItemModel::RingMail);
            let mut plate = native.clone();
            plate.wearing.body = Some(ItemModel::PlateMail);
            let mut layered = plate.clone();
            layered.wearing.shirt_look = shirt.wearing.shirt_look;
            layered.wearing.finishes.shirt = dyed.wearing.finishes.shirt;
            let fixtures = [&native, &shirt, &dyed, &leather, &mail, &plate, &layered];
            let check = |tiles: [Tile; 7],
                         bare: Option<[Tile; 7]>,
                         label: &str,
                         missing: &mut Vec<String>| {
                // A visible weapon may own every pixel distinguishing two
                // otherwise different fitted garments. Prove that from the
                // same native pose with and without the grip, not a named
                // pose exemption.
                let hidden_by_grip = |i: usize, j: usize| {
                    bare.as_ref().is_some_and(|bare| {
                        bare[i] != bare[j]
                            && bare[i].0.iter().zip(&bare[j].0).enumerate().all(
                                |(k, (left, right))| {
                                    left == right
                                        || (tiles[i].0[k] == tiles[0].0[k]
                                            && tiles[j].0[k] == tiles[0].0[k]
                                            && tiles[0].0[k] != bare[0].0[k])
                                },
                            )
                    })
                };
                assert_eq!(
                    tiles[5], tiles[6],
                    "actual armor owns the outer torso layer"
                );
                for i in 1..6 {
                    if tiles[i] == tiles[0] && !hidden_by_grip(i, 0) {
                        missing.push(format!("{gender:?}/{grip:?}/{label}/{i}"));
                    }
                    for j in 1..i {
                        if tiles[i] == tiles[j] && !hidden_by_grip(i, j) {
                            missing.push(format!("{gender:?}/{grip:?}/{label}/{i}={j}"));
                        }
                    }
                }
            };
            for phase in 0..2 {
                check(
                    fixtures.map(|a| actor(a, phase)),
                    None,
                    &format!("idle/{phase}"),
                    &mut missing,
                );
            }
            for (dx, dy) in [(1, 0), (-1, 0)] {
                for phase in 0..8 {
                    check(
                        fixtures.map(|a| walking(a, phase, dx, dy)),
                        Some(fixtures.map(|a| {
                            let mut bare = (*a).clone();
                            bare.wearing.weapons[0] = None;
                            walking(&bare, phase, dx, dy)
                        })),
                        &format!("walk/{phase}/{dx}"),
                        &mut missing,
                    );
                    for motion in [Motion::Melee, Motion::Bow, Motion::Cast, Motion::Reach] {
                        check(
                            fixtures.map(|a| action(a, motion, phase, dx, dy)),
                            None,
                            &format!("{motion:?}/{phase}/{dx}"),
                            &mut missing,
                        );
                    }
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} missing or indistinguishable torso slots: {:?}",
        missing.len(),
        missing.iter().take(8).collect::<Vec<_>>()
    );
}
#[test]
fn troll_fitted_torso_changes_only_its_authored_slot_including_real_bows() {
    use tor_protocol::AppearanceGender::{Female, Male};
    static FIT: body_art::PoseArt =
        body_art::PoseArt::new(include_bytes!("../../assets/troll-torso-plate.png"));
    fitted_torso_changes_only_its_authored_slot(
        CreatureModel::Troll,
        &[None, Some(Male), Some(Female)],
        &FIT,
        false,
    );
}
#[test]
fn orc_real_torso_gear_replaces_native_outfit_without_owning_other_slots() {
    fitted_real_torso_gear_replaces_native_outfit_without_owning_other_slots(CreatureModel::Orc);
}

#[test]
fn troll_real_torso_gear_replaces_native_outfit_without_owning_other_slots() {
    fitted_real_torso_gear_replaces_native_outfit_without_owning_other_slots(CreatureModel::Troll);
}

#[test]
fn torso_only_fit_does_not_prepare_an_unfitted_head_slot() {
    use tor_client_3d_model::WearableLook;
    for gender in [
        None,
        Some(tor_protocol::AppearanceGender::Male),
        Some(tor_protocol::AppearanceGender::Female),
    ] {
        let mut native = figure(CreatureModel::Orc);
        native.gender = gender;
        native.wearing.body = Some(ItemModel::RingMail);
        native.wearing.weapons[0] = Some(ItemModel::Mace);
        for look in [
            WearableLook::ConicalHat,
            WearableLook::DentedPot,
            WearableLook::HardHat,
        ] {
            let mut head = native.clone();
            head.wearing.head = Some(ItemModel::RingMail);
            head.wearing.head_look = Some(look);
            for phase in 0..2 {
                assert_eq!(
                    actor(&head, phase),
                    actor(&native, phase),
                    "unfitted head must not erase native crown"
                );
            }
            for phase in 0..8 {
                assert_eq!(
                    walking(&head, phase, 1, 0),
                    walking(&native, phase, 1, 0),
                    "unfitted head must not erase native crown"
                );
            }
        }
    }
}
