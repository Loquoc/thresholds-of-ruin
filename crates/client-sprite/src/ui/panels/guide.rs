//! Five short lessons share the field’s artwork and the ordinary page controls.
use super::*;
use model::{CreatureModel, ItemModel};

enum Art {
    Hero,
    Foe,
    Goal,
    Hud(Icon),
    Item(ItemModel),
}
use Art::*;

impl Art {
    fn draw(&self, c: &mut Canvas, r: Rect) {
        let tile = match self {
            Hero => cast::sprite(CreatureModel::Human, true, 0),
            Foe => cast::sprite(CreatureModel::Hobgoblin, false, 0),
            Goal => {
                let (x, y) = r.center();
                crate::board::goal_star(c, x, y, 23, 0);
                return;
            }
            Hud(icon) => icons::icon(*icon),
            Item(item) => icons::item(*item),
        };
        c.tile(&tile, r);
    }
}

// A heading and two descriptions, with touch first and keyboard second.
struct Tip(Art, &'static str, [&'static str; 2]);

struct Topic {
    title: &'static str,
    tips: [Tip; 4],
}

const TOPICS: &[Topic] = &[
    Topic {
        title: "First steps",
        tips: [
            Tip(Hero, "Move around", [
                "Tap nearby ground or use the pad. Tap farther away to travel.",
                "Move with arrows, WASD or the number pad.\nClick distant ground to travel.",
            ]),
            Tip(Hud(Icon::Look), "Look before you move", [
                "Hold to preview a tile. Lift for details.\nDrag to pan, pinch to zoom and tap the compass to recenter.",
                "Hover to look. Right-click for details, or use X and arrows.\nDrag to pan, scroll to zoom and press Home to recenter.",
            ]),
            Tip(Hud(Icon::Door), "Doors and secrets", [
                "Tap a nearby door to open it.\nClose it in Actions. Use Search when available.",
                "Step toward a closed door to open it.\nE shows nearby actions. R searches when available.",
            ]),
            Tip(Hud(Icon::Menu), "Menus and saving", [
                "Use the menu to save or change controls. Back closes a panel.",
                "Escape cancels or opens the menu.\nChoose with arrows and Enter. Save before leaving.",
            ]),
        ],
    },
    Topic {
        title: "Reading the map",
        tips: [
            Tip(Hud(Icon::Map), "Find your bearings", [
                "Tap the small map. The gold diamond marks you.\nTap a tile to inspect it.",
                "Press M to open the map. The gold diamond marks you.\nUse arrows and Enter to inspect a tile.",
            ]),
            Tip(Goal, "Follow your objective", [
                "A violet star marks a known goal.\nYour objective appears above the toolbar."; 2
            ]),
            Tip(Hud(Icon::Up), "Known stairs", [
                "Tap Known stairs to inspect a landing.\nStand on it to Ascend or Descend.",
                "T lists known stairs on the map.\nOn a landing, press Page Up or Page Down.",
            ]),
            Tip(Hud(Icon::Journal), "Read your journal", [
                "Tap the place name.\nRead events, revisit magical maps or write a private note.",
                "Press J to open your journal.\nRead events, revisit magical maps or write a private note.",
            ]),
        ],
    },
    Topic {
        title: "Items and equipment",
        tips: [
            Tip(Item(ItemModel::Potion), "Pick up an item", [
                "Tap an item to walk over and take it.\nDanger can interrupt the pickup.",
                "Click an item to walk over and take it.\nDanger can interrupt the pickup.",
            ]),
            Tip(Hud(Icon::Travel), "Go here or Fetch", [
                "Inspect an item. Fetch tries to take it on arrival.\nGo here plans the walk. Auto-pickup still applies."; 2
            ]),
            Tip(Hud(Icon::Pack), "Swap weapons", [
                "Select a weapon in Pack and tap Set secondary.\nTap Swap to change weapons. This takes time.",
                "Press I and select a weapon. Choose Set secondary.\nV swaps weapons. This takes time. G picks up items.",
            ]),
            Tip(Item(ItemModel::Coins), "Auto-pickup", [
                "Choose item types and Apply in the menu.\nEach pickup takes time. This setting resets when you leave."; 2
            ]),
        ],
    },
    Topic {
        title: "Combat and traps",
        tips: [
            Tip(Foe, "Fight or approach", [
                "With a melee weapon, tap a nearby enemy to attack.\nTap a distant one to take one step toward it.",
                "With a melee weapon, click a nearby enemy to attack.\nClick a distant one to take one step toward it.",
            ]),
            Tip(Hud(Icon::Spell), "Skills", [
                "Check reach and cost in Skills.\nChoose a target and supplies if asked.",
                "F shows skills, costs and range.\nChoose a target and supplies if asked. Escape cancels.",
            ]),
            Tip(Item(ItemModel::Shortbow), "Fire a bow", [
                "Wield a bow and tap an enemy to shoot.\nTap Quiver for arrows. Use Skills and Launch for free aim.",
                "With a bow in hand, click an enemy to shoot.\nQ chooses arrows. Use Skills and Launch for free aim.",
            ]),
            Tip(Hud(Icon::Use), "Break free", [
                "Open Actions.\nChoose Struggle free for a bear trap or Escape for a hold.",
                "Press E for Actions.\nChoose Struggle free for a bear trap or Escape for a hold.",
            ]),
        ],
    },
    Topic {
        title: "Between fights",
        tips: [
            Tip(Item(ItemModel::Ration), "Food and training", [
                "Tap your portrait to check hunger and training.\nIn Pack, select a meal and tap Eat.",
                "Press C for hunger and training.\nChoose a meal in your pack, then Eat.",
            ]),
            Tip(Hud(Icon::Wait), "Wait or recover", [
                "Wait spends a turn. Recover finishes your last action.\nResume interrupted work in Actions.",
                "Space waits a turn or finishes recovery when prompted.\nResume interrupted work in Actions.",
            ]),
            Tip(Hud(Icon::Heart), "Rest", [
                "When safe, choose Rest in Actions for up to five turns.\nHunger advances. Tap to stop.",
                "When safe, press E and choose Rest for up to five turns.\nHunger advances. Press a key to stop.",
            ]),
            Tip(Hud(Icon::Star), "Shortcuts", [
                "Pin up to two items or skills in the menu.\nTap a shortcut to review an item or start a skill.",
                "Set shortcuts in the menu. Press 1 or 2 above the letters.\nSome skills act immediately.",
            ]),
        ],
    },
];

fn bounds(c: &Canvas) -> Rect {
    let w = (c.w - 60).min(866);
    let h = (c.h - 40).min(614);
    Rect::new((c.w - w) / 2, (c.h - h) / 2, w, h)
}

impl Frame {
    pub(super) fn guide(&mut self, g: &mut Game, c: &mut Canvas) {
        let r = bounds(c);
        let x = r.x + 26;
        let text = x + 86;
        let width = r.w - 140;
        g.page_index = g.page_index.min(TOPICS.len() - 1);
        let topic = &TOPICS[g.page_index];
        c.panel(r, 0xaf8e56, 0x101b2b);
        c.tile(&icons::icon(Icon::Help), Rect::new(x + 5, r.y + 14, 54, 54));
        c.text(text, r.y + 23, "How to play", 18, SEA);
        c.line(text, r.y + 52, topic.title, 32, LIGHT, r.w - 290);
        c.rule(x, r.y + 82, r.w - 52, 0x705d48);

        let stride = (r.h - 168) / 4;
        for (i, Tip(art, label, [touch, keyboard])) in topic.tips.iter().enumerate() {
            let y = r.y + 86 + i as i32 * stride;
            if i > 0 {
                c.fill(Rect::new(text, y, width, 1), 0x263649);
            }
            let middle = y + stride / 2;
            art.draw(c, Rect::new(x, middle - 32, 64, 64));
            let body = if g.touch { touch } else { keyboard };
            let lines = c.wrap(body, 21, width);
            let top = middle - if lines.len() > 1 { 26 } else { 14 };
            c.line(text, top, label, 24, GOLD, width);
            for (line, content) in lines.iter().enumerate() {
                c.text(text, top + 26 + line as i32 * 24, content, 21, LIGHT);
            }
        }
        c.rule(x, r.y + r.h - 78, r.w - 52, 0x705d48);
        let hint = if g.touch {
            "Swipe or tap the arrows to turn pages"
        } else {
            "Page Up and Page Down turn pages"
        };
        c.line(x, r.y + r.h - 39, hint, 19, MUTED, r.w - 360);
        self.paging(
            g,
            c,
            Rect::new(r.x + r.w - 302, r.y + r.h - 64, 276, 50),
            TOPICS.len(),
        );
        self.button(
            c,
            Rect::new(r.x + r.w - 164, r.y + 15, 138, 52),
            Icon::Back,
            "Back",
            Action::Back,
            false,
        );
    }
}

#[test]
fn all_instructions_fit_without_clipping_or_truncating_either_input_layout() {
    let c = Canvas::new(960, 580);
    let r = bounds(&c);
    let width = r.w - 140;
    for topic in TOPICS {
        assert!(c.measure(topic.title, 32) <= r.w - 290, "{}", topic.title);
        for Tip(_, label, variants) in &topic.tips {
            assert!(c.measure(label, 24) <= width, "{label}");
            for text in variants {
                let lines = c.wrap(text, 21, width);
                assert!((1..=2).contains(&lines.len()), "{text}");
                assert!(lines.iter().all(|s| c.measure(s, 21) <= width), "{text}");
            }
        }
    }
}
