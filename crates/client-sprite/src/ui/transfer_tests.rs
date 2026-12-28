//! Exercise the same rendered buttons, keyboard and action translation as a player.
use super::*;
use model::{request_from, Cmd};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::{
    Action as Sent, Command, GroundItemView, ItemClass, ItemTarget, ItemView, Request,
};

fn id(n: u8) -> ItemTarget {
    ItemTarget::from_digest([n; 32])
}

fn pile(n: u8, quantity: u64) -> ItemView {
    ItemView {
        id: id(n),
        name: format!("token {n}"),
        appearance: format!("token {n}"),
        identity: ItemClass::Misc.unknown_identity(),
        class: ItemClass::Misc,
        quantity,
        identified: false,
        knowledge: Default::default(),
        description: String::new(),
        corpse: None,
        asset: None,
        known_currency: None,
        known_supply: None,
    }
}

struct Picker {
    game: Game,
    frame: Frame,
    canvas: Canvas,
    title: Picture,
    state: ClientState,
}

impl Picker {
    fn new(count: u8) -> Self {
        let mut o = test_support::observation();
        o.inventory.push(pile(201, 17));
        o.ground_items = (1..=count + 1)
            .map(|n| GroundItemView {
                item: pile(n, if n == 1 { 10 } else { 1 }),
                position: if n <= count {
                    o.position
                } else {
                    Position { x: 4, ..o.position }
                },
                reachable: n <= count,
                presentation: None,
                supply_reachable: false,
            })
            .collect();
        let state = ClientState::from_snapshot(
            serde_json::from_value(serde_json::json!({
                "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
                "context":{"stream":"test","epoch":"0"},
                "actor":o.actor,"branch":"play","cursor":{"sequence":"0","tick":"0"},
                "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
                "state":{"snapshot":"pick","wizard_game":false,"revision":"0","observation":o}
            }))
            .unwrap(),
        )
        .unwrap();
        let mut game = Game {
            touch: true,
            ..Game::default()
        };
        game.receive(Box::new(model::view(&state, &Palette::default())), 0);
        game.ready = true;
        game.open(Page::Loot);
        let mut picker = Self {
            game,
            frame: Frame::default(),
            canvas: Canvas::new(960, 580),
            title: Picture::title(),
            state,
        };
        picker.draw();
        picker
    }
    fn draw(&mut self) {
        self.frame.focus = None;
        self.frame
            .draw(&mut self.game, &mut self.canvas, &self.title, 100);
        for b in &self.frame.buttons {
            let (x, y) = b.rect.center();
            assert!(b.rect.h >= 44 && x > 0 && y > 0 && x < self.canvas.w && y < self.canvas.h);
            assert_eq!(
                self.frame.hit(&self.game, x, y, false),
                Some(b.action.clone()),
                "{}",
                b.label
            );
        }
    }
    fn button(&self, label: &str) -> Action {
        self.frame
            .buttons
            .iter()
            .find(|b| b.label == label)
            .unwrap_or_else(|| panic!("Missing {label} on {:?}", self.game.page))
            .action
            .clone()
    }
    fn open(&mut self, label: &str) {
        assert!(
            matches!(self.game.act(self.button(label), 1), Effect::None),
            "Selecting {label} spent time"
        );
        self.draw();
    }
    fn key(&mut self, key: KeyCode) {
        let action = self.frame.key(&mut self.game, key).unwrap();
        assert!(matches!(self.game.act(action, 1), Effect::None));
        self.draw();
    }
    fn submit(&mut self, action: Action) -> Sent {
        let Effect::Send(input) = self.game.act(action.clone(), 2) else {
            panic!("missing transfer")
        };
        assert!(matches!(self.game.act(action, 3), Effect::None));
        let Request::Command {
            command: Command::Act { action },
            ..
        } = request_from(&self.state, &input.shown, input.command).unwrap()
        else {
            panic!("expected one game action")
        };
        action
    }
}

#[test]
fn stack_editor_accepts_keyboard_and_pad_and_leaves_direct_pickup_alone() {
    let mut picker = Picker::new(1);
    picker.game.open(Page::Field);
    let feet = picker.game.view.as_ref().unwrap().feet;
    let Effect::Send(sent) = picker.game.act(Action::Cell(feet, false), 2) else {
        panic!("ordinary tap did not pick up")
    };
    assert!(matches!(sent.command, Cmd::Take(item) if item == id(1)));
    let mut picker = Picker::new(1);
    picker.open("Choose how many");
    picker.key(KeyCode::Digit0);
    picker.key(KeyCode::Enter);
    picker.key(KeyCode::Backspace);
    picker.key(KeyCode::Digit2);
    picker.key(KeyCode::Digit3);
    picker.key(KeyCode::NumpadEnter);
    picker.key(KeyCode::Backspace);
    let send = picker
        .frame
        .key(&mut picker.game, KeyCode::NumpadEnter)
        .unwrap();
    assert_eq!(
        picker.submit(send),
        Sent::Take {
            item: id(1),
            quantity: Some(2)
        }
    );
    let mut picker = Picker::new(1);
    picker.game.open(Page::Item(id(201)));
    picker.draw();
    picker.open("Drop");
    picker.open("4");
    assert_eq!(
        picker.submit(picker.button("Drop 4")),
        Sent::Drop {
            item: id(201),
            quantity: Some(4)
        }
    );
}

#[test]
fn chosen_quantities_keep_their_order_across_pages_and_cancel_is_free() {
    let mut picker = Picker::new(11);
    picker.open("Choose items and amounts");
    picker.open("Select all");
    picker.key(KeyCode::Escape);
    picker.open("Choose items and amounts");
    assert!(picker
        .frame
        .buttons
        .iter()
        .all(|b| !b.label.starts_with("Pick up ")));
    picker.open("Token 2");
    picker.open("Token 1   × 10");
    picker.open("3");
    picker.open("Select 3");
    picker.open("Next");
    let n = picker
        .frame
        .buttons
        .iter()
        .find_map(|b| b.label.strip_prefix("Token ")?.parse::<u8>().ok())
        .unwrap();
    picker.open(&format!("Token {n}"));
    let Sent::TakeBatch { selection } = picker.submit(picker.button("Pick up 3 stacks")) else {
        panic!("expected a single pickup batch")
    };
    assert_eq!(
        selection
            .rows()
            .iter()
            .map(|r| (r.item, r.quantity))
            .collect::<Vec<_>>(),
        [(id(2), None), (id(1), Some(3)), (id(n), None)]
    );
}

#[test]
fn a_new_view_discards_the_selection_instead_of_rebinding_it() {
    let mut picker = Picker::new(2);
    picker.open("Choose items and amounts");
    picker.open("Select all");
    let confirm = picker.button("Pick up 2 stacks");
    let mut fresh = picker.game.view.clone().unwrap();
    fresh.shown.revision += 1;
    picker.game.receive(fresh, 3);
    assert_eq!(picker.game.page, Page::Field);
    assert!(matches!(picker.game.act(confirm, 4), Effect::None));
}
