//! Local loopback integration witness: actual server and production Sprite
//! session, with headless presentation through the same board painter.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tor_protocol::{Direction, ItemClass};
use tor_server::in_process::{Host, HostConfig};
use tor_sprite::{
    canvas::Canvas,
    game::{Action, Filter, Game, Page},
    session::{Options, Session},
};

fn action(session: &mut Session, game: &mut Game, now: u64, action: Action) {
    let effect = game.act(action, now);
    session.apply(game, effect, now);
}

fn present_until(
    session: &mut Session,
    game: &mut Game,
    now: &mut u64,
    label: &str,
    ready: impl Fn(&Game) -> bool,
) -> Vec<&'static str> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut canvas = Canvas::new(480, 240);
    let mut poses = Vec::new();
    let mut previous = None;
    let mut frame = 0;
    while Instant::now() < deadline {
        *now += 20;
        session.poll(game, *now);
        assert_ne!(game.page, Page::Error, "{}", game.message);
        if let Some(view) = game.view.as_deref() {
            let lens = game.board.lens(view, &canvas, (0, 0), 72, *now);
            game.board.draw(view, &mut canvas, lens, *now, None, false);
            let sample = game.board.sample(view);
            if poses.last() != Some(&sample.pose) {
                poses.push(sample.pose);
            }
            let state = (sample.pose, sample.phase, game.picture_number);
            if previous != Some(state) {
                previous = Some(state);
                if let Some(dir) = std::env::var_os("TOR_SPRITE_LIVE_PICKUP_CAPTURE") {
                    let dir = PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    canvas
                        .save(&dir.join(format!(
                            "{label}-{frame:03}-{}-{}.png",
                            sample.pose, sample.phase
                        )))
                        .unwrap();
                }
                frame += 1;
            }
        }
        if ready(game) && !game.board.presenting(*now) {
            return poses;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    panic!(
        "timed out at {label}: {:?}, ready {}",
        game.page, game.ready
    );
}

fn settled(game: &Game, page: Page) -> bool {
    game.page == page
        && game.ready
        && game
            .view
            .as_ref()
            .is_some_and(|v| v.can_act && v.picture_current)
}

#[test]
#[ignore = "local connected board review; no desktop or screenshot fixture"]
fn actual_auto_pickup_presents_one_transfer_and_no_residual_ground_item() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
    let temp = std::env::temp_dir().join(format!("tor-sprite-live-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp).unwrap();
    let token = "local-pickup-review-token".to_string();
    let host = Host::start_with_travel_pictures(HostConfig::new(
        root,
        temp.join("game.sqlite"),
        42,
        token.clone(),
    ))
    .unwrap();
    let (mut session, mut game) = Session::join(
        &Options {
            address: Some(host.address()),
            actor: 1,
            data: temp.clone(),
            ..Options::default()
        },
        token,
    )
    .unwrap();
    let mut now = 0;
    present_until(&mut session, &mut game, &mut now, "initial", |g| {
        settled(g, Page::Field)
    });
    let token = game
        .view
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|item| item.reachable && item.class == ItemClass::Misc)
        .unwrap()
        .id;

    for change in [
        Action::Open(Page::Pause),
        Action::Open(Page::AutoPickup),
        Action::Filter(Filter::Category(ItemClass::Misc)),
        Action::Filter(Filter::Apply),
    ] {
        action(&mut session, &mut game, now, change);
    }
    present_until(&mut session, &mut game, &mut now, "preference", |g| {
        settled(g, Page::Pause)
    });
    action(&mut session, &mut game, now, Action::Open(Page::Field));
    assert!(
        game.view.as_ref().unwrap().inventory.is_empty(),
        "opting in must not take the underfoot item"
    );
    action(&mut session, &mut game, now, Action::Step(Direction::East));
    present_until(&mut session, &mut game, &mut now, "away", |g| {
        settled(g, Page::Field)
    });
    let away = game.view.as_ref().unwrap();
    assert!(away.items.iter().any(|item| item.id == token));
    assert!(away.inventory.is_empty());
    action(&mut session, &mut game, now, Action::Step(Direction::West));
    let poses = present_until(&mut session, &mut game, &mut now, "return", |g| {
        settled(g, Page::Field)
    });
    let end = game.view.as_ref().unwrap();
    assert!(end.items.iter().all(|item| item.id != token));
    assert_eq!(end.inventory.len(), 1);
    assert_eq!(end.inventory[0].quantity, 1);
    let walk = poses
        .iter()
        .position(|&pose| pose == "walk")
        .expect("actual step must be animated");
    let reach = poses
        .iter()
        .position(|&pose| pose == "reach")
        .expect("actual transfer must be animated");
    assert!(walk < reach, "arrival must precede pickup: {poses:?}");
    assert!(
        !poses[reach..].contains(&"walk"),
        "no delayed walk after pickup: {poses:?}"
    );
    eprintln!(
        "actual pickup poses: {poses:?}; final inventory {:?}; tick {}",
        end.inventory[0].id, end.tick
    );
    session.shutdown().unwrap();
    host.shutdown().unwrap();
    std::fs::remove_dir_all(temp).unwrap();
}
