//! Exercise the journal through rendered touch targets and normal keyboard input.
use tor_client_3d_model::{self as model, Cmd};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::*;
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page},
    ui::Frame,
};
use winit::keyboard::KeyCode;

fn journal(control: bool) -> Game {
    let mut o = test_support::observation();
    o.places = vec![PlaceView {
        key: "known-cell-42".into(),
        name: "Docks".into(),
        origin: PlaceNameOrigin::Authored,
    }];
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":control,"resume":[],"cancel":[]},
        "context":{"stream":"journal","epoch":"0"}, "actor":o.actor,
        "branch":"test","cursor":{"sequence":"0","tick":"0"},
        "has_control":control,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"start","wizard_game":false,"revision":"0","observation":o}
    }))
    .unwrap();
    let v = model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    );
    let mut g = Game {
        ready: true,
        touch: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g.open(Page::Journal);
    g
}

fn button(g: &mut Game, label: &str) -> Option<Action> {
    let mut c = Canvas::new(960, 600);
    let picture = Picture::title();
    let mut frame = Frame::default();
    g.page_index = 0;
    loop {
        frame.draw(g, &mut c, &picture, 5);
        assert!(frame
            .buttons
            .iter()
            .all(|b| !b.label.contains("known-cell-42")));
        if let Some(b) = frame.buttons.iter().find(|b| b.label == label) {
            let (x, y) = b.rect.center();
            return frame.hit(g, x, y, false);
        }
        if g.page_index + 1 >= frame.page_count {
            return None;
        }
        g.page_index += 1;
    }
}

fn tap(g: &mut Game, label: &str) -> Effect {
    let a = button(g, label).unwrap_or_else(|| panic!("missing {label}"));
    g.act(a, 6)
}

#[test]
fn a_note_uses_the_opening_moment_and_is_always_private() {
    let mut g = journal(true);
    let opened = g.view.as_ref().unwrap().shown.clone();
    for key in ["Write private note", "a", "123", "7"] {
        assert!(matches!(tap(&mut g, key), Effect::None));
    }
    let Effect::Send(input) = tap(&mut g, "Save note") else {
        panic!("note was not sent")
    };
    assert_eq!(input.shown, opened);
    assert!(
        matches!(input.command, Cmd::Note { snapshot, text, private: true }
        if snapshot == opened.snapshot && text == "a7")
    );
    assert_eq!(g.page, Page::Journal);
    assert!(!g.ready);
}

#[test]
fn choose_a_known_place_then_edit_and_confirm_with_keyboard_controls() {
    let mut g = journal(true);
    for key in ["Known places", "Docks", "Shift", "B", "a", "r"] {
        assert!(matches!(tap(&mut g, key), Effect::None));
    }
    let mut frame = Frame::default();
    let erase = frame.key(&mut g, KeyCode::Backspace).unwrap();
    assert!(matches!(g.act(erase, 7), Effect::None));
    assert!(matches!(tap(&mut g, "y"), Effect::None));
    let save = frame.key(&mut g, KeyCode::Enter).unwrap();
    let Effect::Send(input) = g.act(save, 8) else {
        panic!("name was not sent")
    };
    assert!(matches!(input.command, Cmd::RenamePlace {key, name}
        if key == "known-cell-42" && name == "Bay"));
}

#[test]
fn battle_journal_jumps_between_recent_and_saved_pages_by_touch_and_keyboard() {
    let mut g = journal(false);
    g.recent = (0..24).map(|i| format!("Strike {i}.")).collect();
    let v = g.view.as_mut().unwrap();
    v.history = (0..24)
        .map(|i| format!("T:{i}  Private note: Entry {i}"))
        .collect();
    assert!(matches!(tap(&mut g, "Notes & history"), Effect::None));
    assert_eq!(g.page, Page::Entries);
    let mut f = Frame::default();
    let mut c = Canvas::new(760, 520);
    let art = Picture::title();
    let jump = |f: &Frame, g: &Game, label: &str| {
        let b = f
            .buttons
            .iter()
            .find(|b| b.label == label)
            .expect("journal section");
        assert!(b.rect.h >= 48);
        let (x, y) = b.rect.center();
        f.hit(g, x, y, false).unwrap()
    };
    f.draw(&mut g, &mut c, &art, 7);
    let first_line = |c: &Canvas| {
        c.pixels
            .chunks_exact(c.w as usize)
            .skip(135)
            .take(36)
            .flat_map(|row| row[100..660].iter().copied())
            .collect::<Vec<_>>()
    };
    let initial = first_line(&c);
    let saved = jump(&f, &g, "Saved history");
    assert_eq!(f.key(&mut g, KeyCode::Digit1), Some(saved.clone()));
    assert!(matches!(g.act(saved, 8), Effect::None));
    let split = g.page_index;
    assert!(split > 1);
    f.draw(&mut g, &mut c, &art, 9);
    assert!(f.page_count > split + 1);
    let archive = first_line(&c);
    assert!(archive != initial);
    let down = f.key(&mut g, KeyCode::PageDown).unwrap();
    assert_eq!(f.scroll(&g, 1), Some(down.clone()));
    assert!(matches!(g.act(down, 10), Effect::None));
    f.draw(&mut g, &mut c, &art, 11);
    assert_eq!(g.page_index, split + 1);
    let back = f.scroll(&g, -1).unwrap();
    assert_eq!(f.key(&mut g, KeyCode::PageUp), Some(back.clone()));
    assert!(matches!(g.act(back, 12), Effect::None));
    f.draw(&mut g, &mut c, &art, 13);
    assert_eq!(g.page_index, split);
    // On the saved side, changing live words cannot replace a note.
    *g.recent.last_mut().unwrap() = "A different encounter.".into();
    f.draw(&mut g, &mut c, &art, 13);
    assert!(first_line(&c) == archive);
    let recent = jump(&f, &g, "Recent events");
    assert!(matches!(g.act(recent, 14), Effect::None));
    f.draw(&mut g, &mut c, &art, 15);
    assert_eq!(g.page_index, 0);
    assert!(first_line(&c) != initial);
    let first = first_line(&c);
    *g.view.as_mut().unwrap().history.last_mut().unwrap() = "T:23  Private note: edited".into();
    f.draw(&mut g, &mut c, &art, 15);
    assert!(first_line(&c) == first);
    let close = f.key(&mut g, KeyCode::Escape).unwrap();
    assert!(matches!(g.act(close, 16), Effect::None));
    assert_eq!(g.page, Page::Journal);
    assert!(g.ready);
}

#[test]
fn spectators_can_read_the_journal_without_receiving_edit_targets() {
    let mut g = journal(false);
    assert!(button(&mut g, "Write private note").is_none());
    assert!(button(&mut g, "Notes & history").is_some());
    assert!(matches!(tap(&mut g, "Known places"), Effect::None));
    assert!(button(&mut g, "Docks").is_none());
}
