//! The same worker feeds the 3D and sprite windows. Assert what a window has
//! actually received at each input boundary, including the real server's shot.
use super::*;
use tor_client_3d_model::ProjectileStep;
use tor_client_common::items::ItemOperation;

fn through_ready(
    network: &mut Network,
    picture: &mut View,
    command: Option<Cmd>,
) -> (Option<ProjectilePrompt>, bool) {
    if let Some(command) = command {
        network
            .try_command(Input {
                shown: picture.shown.clone(),
                command,
            })
            .unwrap();
    }
    let mut prompt = None;
    let mut flight = false;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        for event in network.frame_events() {
            match event {
                Event::View(next) => {
                    flight |= next.events.iter().any(|e| {
                        if matches!(e, Happening::Effect {
                            delivery: EffectDelivery::Projectile, segments, ..
                        } if !segments.is_empty())
                        {
                            let release =
                                crate::presentation::release_for(e, bevy::prelude::IVec3::ZERO)
                                    .expect("visible tutorial shot owns an animation cue");
                            assert_eq!(
                                release.motion,
                                crate::creatures::Move::Projectile(
                                    crate::creatures::ProjectileMotion::Launch(
                                        crate::creatures::GripSide::Right,
                                        tor_client_3d_model::ItemModel::Shortbow,
                                    ),
                                )
                            );
                            true
                        } else {
                            false
                        }
                    });
                    *picture = *next;
                }
                Event::Projectile(choice) => prompt = choice,
                Event::Ready => return (prompt, flight),
                Event::Fatal(message)
                | Event::Status(message)
                | Event::StorageWarning(message)
                | Event::SaveRefused(message) => panic!("{message}"),
                _ => {}
            }
        }
        assert!(Instant::now() < deadline, "input did not reopen");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn shoot(step: ProjectileStep) {
    use crate::local_host::{new_game, ScenarioChoice};
    let root = crate::launch::repo_root();
    let scratch = root
        .join(".local/3d-shots")
        .join(uuid::Uuid::new_v4().to_string());
    let scenario = ScenarioChoice {
        id: "rogue-tutorial".into(),
        version: "0.1".into(),
        path: root.join("scenarios/rogue-tutorial"),
    };
    let game = new_game(&scenario, 42, &scratch).unwrap();
    let mut network = Network::start(game.host.address(), game.token, ActorId(1), false);
    let mut picture = crate::test_support::view(0);
    let _ = through_ready(&mut network, &mut picture, None);
    assert!(picture.has_control && picture.picture_current);
    let item = |v: &View, name: &str| {
        let i = v.inventory.iter().find(|i| i.name == name).unwrap();
        (i.id, i.quantity)
    };
    let (mace, _) = item(&picture, "mace");
    let (bow, _) = item(&picture, "shortbow");
    let (ammo, count) = item(&picture, "arrow");
    for cmd in [
        Cmd::Use(mace, ItemOperation::Unequip),
        Cmd::Use(bow, ItemOperation::Equip),
    ] {
        let _ = through_ready(&mut network, &mut picture, Some(cmd));
    }
    let before = picture.shown.cursor.tick;
    let mut choice = ProjectileStep::Start("rogue.launch".into());
    for select in [Some(bow), Some(ammo), None] {
        let (menu, flight) =
            through_ready(&mut network, &mut picture, Some(Cmd::Projectile(choice)));
        let menu = menu.expect("projectile prompt");
        assert_eq!(picture.shown.cursor.tick, before);
        assert!(!flight);
        let Some(target) = select else {
            assert!(menu.aiming);
            break;
        };
        let index = menu.items.iter().position(|id| *id == target).unwrap();
        choice = ProjectileStep::Choose(index);
    }
    let (menu, flight) = through_ready(&mut network, &mut picture, Some(Cmd::Projectile(step)));
    network.shutdown().unwrap();
    game.host.shutdown().unwrap();
    std::fs::remove_dir_all(scratch).unwrap();
    assert!(menu.is_none());
    assert!(
        flight,
        "input reopened before the projectile reached the window"
    );
    assert!(picture.picture_current && picture.can_act);
    assert!(picture.shown.cursor.tick > before);
    assert_eq!(item(&picture, "arrow").1, count - 1);
}

#[test]
fn direction_shot_plays_and_updates_ammunition_before_ready() {
    shoot(ProjectileStep::Fire(Direction::East));
}

#[test]
fn cell_shot_plays_and_updates_ammunition_before_ready() {
    shoot(ProjectileStep::FireCell([2, 0, 0]));
}

fn point(x: i32) -> Position {
    Position { x, y: 0, z: 0 }
}
fn cell(key: i32, x: i32) -> CellView {
    CellView {
        key: format!("{key:040x}"),
        position: point(x),
        wall: false,
        material: "stone".into(),
        asset: None,
        lit: true,
        door: None,
        trap: None,
        object_presentation: None,
        stairs_up: false,
        stairs_down: false,
        place_hint: false,
        style: None,
        visible_faces: 0,
        face_overrides: Vec::new(),
    }
}
fn arrow(path: Vec<Position>) -> Happening {
    Happening::Effect {
        caster: None,
        source: None,
        ability: None,
        tick: 1,
        timing: EffectTiming::Instant,
        presentation: EffectPresentation::neutral(EffectAppearance::Missile),
        object_model: Some(tor_client_3d_model::ItemModel::Arrow),
        delivery: EffectDelivery::Projectile,
        cue: EffectCue::Physical,
        segments: vec![path],
    }
}

#[test]
fn deferred_picture_reanchors_earlier_missiles_once_and_leaves_newer_ones_alone() {
    use tor_client_common::compositor::{ActorSpan, SpanKind};
    let (mut network, _, out) = Network::channels();
    let mut step = Box::new(crate::test_support::view(1));
    step.visible = vec![cell(1, 1), cell(2, 2)];
    step.picture_current = false;
    step.activity.spans.push((
        0,
        ActorSpan {
            actor: ActorTarget::from_digest([1; 32]),
            start: 0,
            end: SpanEnd::Exact(100),
            kind: SpanKind::OwnStep {
                direction: Direction::East,
            },
            strikes: vec![],
            frame: 1,
        },
    ));
    step.events.push(arrow(vec![point(1), point(2)]));
    out.send(Event::View(step)).unwrap();
    assert!(network.frame_events().is_empty());

    let mut fresh = Box::new(crate::test_support::view(2));
    fresh.visible = vec![cell(1, 0), cell(2, 1)];
    fresh.events.push(arrow(vec![point(1), point(0)]));
    out.send(Event::View(fresh)).unwrap();
    out.send(Event::Ready).unwrap();
    let batch = network.frame_events();
    let [Event::View(view)] = batch.as_slice() else {
        panic!("one folded step")
    };
    assert_eq!(view.picture_sequence, 2);
    let [Happening::Effect {
        segments: before,
        object_model,
        ..
    }, Happening::Effect {
        segments: after, ..
    }] = view.events.as_slice()
    else {
        panic!("both effects in order")
    };
    assert_eq!(*object_model, Some(tor_client_3d_model::ItemModel::Arrow));
    assert_eq!(*before, [vec![point(0), point(1)]]);
    assert_eq!(*after, [vec![point(1), point(0)]]);
    assert!(matches!(network.frame_events().as_slice(), [Event::Ready]));
}

#[test]
fn folded_missiles_never_bridge_missing_ambiguous_or_rotated_cells() {
    let mut earlier = Box::new(crate::test_support::view(1));
    earlier.visible = (1..=5).map(|i| cell(i, i)).collect();
    earlier.visible.extend([cell(6, 6), cell(6, 7)]);
    earlier.events.push(arrow((1..=5).map(point).collect()));
    earlier.events.push(arrow(vec![point(6)]));
    let mut current = Box::new(crate::test_support::view(2));
    // The new x=2 is unrelated. Key 3 is ambiguous now, key 6 was earlier.
    current.visible = vec![
        cell(1, 0),
        cell(9, 2),
        cell(3, 3),
        cell(3, 4),
        cell(4, 5),
        cell(5, 6),
        cell(6, 7),
    ];
    current.visible[5].position = Position { x: 5, y: 1, z: 0 };
    let v = merge(earlier, current);
    let [Happening::Effect { segments, .. }, Happening::Effect {
        segments: hidden, ..
    }] = v.events.as_slice()
    else {
        panic!("retain the authoritative effects, even without visible geometry")
    };
    assert_eq!(
        *segments,
        [
            vec![point(0)],
            vec![point(5)],
            vec![Position { x: 5, y: 1, z: 0 }]
        ]
    );
    assert!(hidden.is_empty(), "lost anchors cannot leave stale pixels");
}

#[test]
fn folded_projectile_retains_only_its_source_picture_grip() {
    use crate::creatures::{GripSide, Move, ProjectileMotion};
    use tor_client_3d_model::ItemModel;
    use tor_protocol::ContentRef;
    for source_visible in [true, false] {
        let mut before = Box::new(crate::test_support::view(1));
        let mut actor = crate::test_support::actor(11);
        actor.wearing.weapons = [Some(ItemModel::Shortbow), None];
        let mut shot = arrow(vec![point(0), point(1)]);
        if let Happening::Effect {
            caster, ability, ..
        } = &mut shot
        {
            *caster = Some(actor.id);
            *ability = Some(ContentRef {
                id: "rogue.launch".into(),
                name: "Launch".into(),
            });
        }
        if source_visible {
            before.actors.push(actor.clone());
        }
        before.visible = vec![cell(1, 0), cell(2, 1)];
        if let Happening::Effect { caster, source, .. } = &mut shot {
            *source =
                tor_client_3d_model::EffectSource::from_picture(*caster, point(0), &before.actors);
        }
        before.events.push(shot);
        let mut after = Box::new(crate::test_support::view(2));
        after.visible = vec![cell(1, 0), cell(2, 1)];
        actor.wearing.weapons = [Some(ItemModel::Crossbow), None];
        after.actors.push(actor);
        let folded = merge(before, after);
        let release =
            crate::presentation::release_for(&folded.events[0], bevy::prelude::IVec3::ZERO);
        let expected = source_visible.then_some(Move::Projectile(ProjectileMotion::Launch(
            GripSide::Right,
            ItemModel::Shortbow,
        )));
        assert_eq!(
            release.map(|r| r.motion),
            expected,
            "a later picture cannot supply the release's source or weapon"
        );
    }
}
