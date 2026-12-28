//! Drawing and hit testing use the same button rectangles in logical pixels.
use crate::{
    art::Tile,
    board::Lens,
    canvas::*,
    controls::Aim,
    game::*,
    icons::{self, Icon},
};
use tor_client_3d_model as model;
use tor_protocol::{Direction, Position};
use winit::keyboard::KeyCode;

mod bestiary;
#[cfg(test)]
mod bestiary_tests;
mod chart;
#[cfg(test)]
mod cursor_tests;
mod details;
mod editor;
mod ending;
mod field;
mod glance;
mod hints;
mod map;
mod panels;
#[cfg(test)]
mod shortcut_tests;
mod shortcuts;
mod transfer;
#[cfg(test)]
mod transfer_tests;

#[derive(Clone)]
pub struct Button {
    pub rect: Rect,
    pub label: String,
    pub action: Action,
}
// A map page or palette can finish loading between presentation and
// the first input. It changes artwork without replacing the live targets.
#[derive(PartialEq, Eq)]
struct BoardControls {
    page: Page,
    shown: tor_protocol::ReplyContext,
    picture: u64,
    feet: Position,
}

impl BoardControls {
    fn for_game(g: &Game) -> Option<Self> {
        let v = g.view.as_deref()?;
        (matches!(g.page, Page::Field | Page::Map)
            && g.ready
            && g.aim.is_none()
            && g.rest.is_none()
            && v.picture_current
            && v.has_control
            && v.can_act)
            .then(|| Self {
                page: g.page,
                shown: v.shown.clone(),
                picture: v.picture_sequence,
                feet: v.feet,
            })
    }
}

#[derive(Default)]
pub struct Frame {
    board_controls: Option<BoardControls>,
    picture_number: u64,
    pub buttons: Vec<Button>,
    /// Text hit zones store byte offsets only. They are never labelled buttons.
    pub carets: Vec<(Rect, usize)>,
    /// Opaque noninteractive areas such as the aiming instructions.
    pub blocked: Vec<Rect>,
    notice: Option<Rect>,
    pub highlighted: Option<Position>,
    /// Expose which guidance was painted to the native probe, without its contents.
    pub guidance: Option<&'static str>,
    pub(crate) glance: Option<(&'static str, Rect)>,
    pub(crate) hold_since: u64,
    // Only a press that began on the board can become a long look.
    inspect_at: Option<Position>,
    pub(crate) health_change: Option<String>,
    pub lens: Option<(Rect, Lens)>,
    pub page_count: usize,
    pub focus: Option<usize>,
    restoring: Option<Button>,
    pub mouse: Option<(i32, i32)>,
    pub pressed: Option<(i32, i32)>,
}
impl Frame {
    // Only used on a current, successfully presented frame. Never
    // resurrect a gesture after a local command, resize or suspension.
    pub(crate) fn keeps_board_controls(&self, g: &Game) -> bool {
        self.picture_number != g.picture_number
            && self.board_controls.is_some()
            && self.board_controls == BoardControls::for_game(g)
    }

    pub fn on_board(&self, p: (i32, i32)) -> bool {
        self.lens.is_some_and(|(area, _)| area.has(p))
            && !self.buttons.iter().any(|b| b.rect.has(p))
            && !self.blocked.iter().any(|r| r.has(p))
    }
    pub fn hit(&self, g: &Game, x: i32, y: i32, inspect: bool) -> Option<Action> {
        if self.notice.is_some_and(|r| r.has((x, y))) {
            return (!inspect && g.waiting.is_none()).then_some(Action::Dismiss);
        }
        if let Some(b) = self.buttons.iter().rev().find(|b| b.rect.has((x, y))) {
            if let Action::Cell(at, _) = b.action {
                if g.page == Page::Field
                    && (at != g.cursor.unwrap_or(g.view.as_ref()?.feet) || !self.field_visible(at))
                {
                    return None;
                }
            }
            return (!inspect).then(|| b.action.clone());
        }
        if g.page == Page::Writing && !inspect {
            let (_, index) = self.carets.iter().find(|(r, _)| r.has((x, y)))?;
            return Some(Action::Editing(Edit::At(*index)));
        }
        let (area, lens) = self.lens?;
        if !self.on_board((x, y)) {
            return None;
        }
        let xy = lens.xy(x, y);
        let v = g.view.as_deref()?;
        let at = if g.page == Page::Map {
            let at = g.board.map_target(v, xy)?;
            lens.on_map(area, at).then_some(at)?
        } else {
            g.board.at(v, xy)?
        };
        // Map memory can add targets in previously blank space. A press
        // there must wait until the new floor is on screen.
        if self.picture_number != g.picture_number && !v.visible.iter().any(|c| c.position == at) {
            return None;
        }
        Some(Action::Cell(at, inspect || g.page == Page::Map))
    }
    pub(crate) fn touch_down(&mut self, g: &Game, x: i32, y: i32, now: u64) -> Option<Action> {
        self.hold_since = now;
        let pressed = self.hit(g, x, y, false);
        // Choose and Self are also Cell actions, but holding either button
        // cannot inspect the floor underneath.
        self.inspect_at = match pressed {
            Some(Action::Cell(at, false)) if g.page == Page::Field && self.on_board((x, y)) => {
                Some(at)
            }
            _ => None,
        };
        pressed
    }
    // A tap is committed on release, when a long press can be distinguished
    // from a short tap and a drag can be ruled out.
    pub(crate) fn release(
        &self,
        g: &Game,
        at: (i32, i32),
        pressed: Option<Action>,
        inspect: bool,
    ) -> Option<Action> {
        // A caption, notice or button may have gone away between press
        // and release. Never pass this gesture to the tile underneath.
        let original = pressed?;
        if self.hit(g, at.0, at.1, false)? != original {
            return None;
        }
        if inspect {
            self.hit(g, at.0, at.1, true)
        } else {
            Some(original)
        }
    }

    pub(crate) fn refresh_focus(&mut self) {
        if let Some(index) = self.focus.take() {
            self.restoring = self.buttons.get(index).cloned();
        }
    }

    pub(crate) fn clear_focus(&mut self) {
        self.focus = None;
        self.restoring = None;
    }

    pub fn shift(&mut self, step: i32) {
        let n = self.buttons.len() as i32;
        if n > 0 {
            self.restoring = None;
            self.mouse = None;
            self.focus = Some(self.focus.map_or(if step > 0 { 0 } else { n - 1 }, |i| {
                (i as i32 + step).rem_euclid(n)
            }) as usize)
        }
    }
    pub fn draw(&mut self, g: &mut Game, c: &mut Canvas, title: &Picture, now: u64) {
        self.board_controls = BoardControls::for_game(g);
        self.picture_number = g.picture_number;
        self.buttons.clear();
        self.carets.clear();
        self.blocked.clear();
        self.notice = None;
        self.guidance = None;
        self.glance = None;
        self.health_change = None;
        self.highlighted = None;
        self.lens = None;
        self.page_count = 1;
        match g.page {
            Page::Title => self.title(g, c, title, now),
            Page::Bestiary(p) => self.bestiary(g, c, p, now),
            Page::Opening | Page::Saving | Page::Error => {
                c.backdrop(title);
                let r = Rect::new(38, c.h / 2 - 100, (c.w * 2 / 5).max(390), 200);
                c.panel(r, GOLD, 0x101c2e);
                c.centered(r.center().0, r.y + 42, &g.title, 34, GOLD, r.w - 28);
                for (i, line) in c
                    .wrap(&g.message, 21, r.w - 36)
                    .into_iter()
                    .take(2)
                    .enumerate()
                {
                    c.centered(
                        r.center().0,
                        r.y + 82 + 24 * i as i32,
                        &line,
                        21,
                        LIGHT,
                        r.w - 36,
                    );
                }
                if g.page == Page::Error {
                    self.button(
                        c,
                        Rect::new(r.x + 20, r.y + 130, r.w - 40, 52),
                        Icon::Back,
                        if g.external {
                            "Leave game"
                        } else {
                            "Return to title"
                        },
                        if g.external {
                            Action::Leave(true)
                        } else {
                            Action::Back
                        },
                        true,
                    )
                } else {
                    for i in 0..7 {
                        let glow = ((now / 140 + i) % 7) as u32;
                        c.diamond(
                            r.center().0 + 18 * (i as i32 - 3),
                            r.y + 148,
                            4,
                            mix(0x284863, SEA, glow * 42),
                        )
                    }
                }
            }
            Page::Seed(i) => {
                c.backdrop(title);
                self.seed(g, c, i)
            }
            Page::Field => self.field(g, c, now),
            Page::Finale(_) | Page::End => {
                self.ending(g, c, now);
                return;
            }
            Page::Map => self.map(g, c),
            Page::Chart(kind) => self.chart(g, c, kind),
            Page::Writing => self.editor(g, c),
            _ => {
                if let Some(v) = g.view.as_deref() {
                    let lens = g.board.lens(v, c, g.pan, tile_size(g, c), now);
                    g.board.draw(v, c, lens, now, None, false);
                } else {
                    c.backdrop(title)
                }
                c.tint(Rect::new(0, 0, c.w, c.h), 0x020611, 146);
                self.sheet(g, c)
            }
        }
        if let Some(text) = g.banner(now) {
            let w = (c.measure(text, 21) + 72).min(c.w - 40);
            let r = Rect::new((c.w - w) / 2, c.h / 4 - 24, w, 48);
            c.panel(r, 0xaf8251, 0x241f29);
            c.centered(c.w / 2 - 15, r.y + 23, text, 21, LIGHT, w - 54);
            let icon = if g.waiting.is_some() {
                Icon::Wait
            } else {
                Icon::Close
            };
            c.tile(
                &icons::icon(icon),
                Rect::new(r.x + w - 36, r.y + 12, 24, 24),
            );
            self.blocked.push(r);
            self.notice = Some(r);
        }
        // Check keyboard confirmation after every opaque control is drawn.
        if g.page == Page::Field && self.mouse.is_some_and(|p| !self.on_board(p)) {
            self.highlighted = g.cursor;
        }
    }
    fn add(&mut self, r: Rect, label: &str, action: Action) -> bool {
        if self
            .restoring
            .as_ref()
            .is_some_and(|old| old.action == action && old.label == label)
        {
            self.focus = Some(self.buttons.len());
            self.restoring = None;
        }
        let hot = match (self.pressed, self.focus) {
            (Some(point), _) => r.has(point),
            (_, Some(index)) => index == self.buttons.len(),
            _ => self.mouse.is_some_and(|p| r.has(p)),
        };
        self.buttons.push(Button {
            rect: r,
            label: label.into(),
            action,
        });
        hot
    }
    fn plate(&mut self, c: &mut Canvas, r: Rect, label: &str, a: Action, emphasis: bool) -> bool {
        let hot = self.add(r, label, a);
        let (edge, bg) = if hot {
            (LIGHT, 0x315862)
        } else if emphasis {
            (GOLD, 0x224853)
        } else {
            (0x596a7c, 0x172536)
        };
        c.panel(r, edge, bg);
        if hot {
            c.fill(Rect::new(r.x + 6, r.y + 8, 2, r.h - 16), GOLD);
        }
        hot
    }
    fn button(&mut self, c: &mut Canvas, r: Rect, ic: Icon, label: &str, a: Action, bright: bool) {
        let active = self.plate(c, r, label, a, bright);
        let n = if r.w <= 70 { r.w.min(r.h) - 16 } else { 32 };
        let pos = if r.w <= 70 {
            r.center().0 - n / 2
        } else {
            r.x + 12
        };
        c.tile(&icons::icon(ic), Rect::new(pos, r.center().1 - n / 2, n, n));
        if r.w > 70 {
            c.line(
                pos + n + 9,
                r.center().1,
                label,
                if r.h >= 58 { 26 } else { 21 },
                if active || bright { LIGHT } else { 0xe3e7dd },
                r.w - n - 30,
            )
        }
    }
    fn paging(&mut self, g: &mut Game, c: &mut Canvas, r: Rect, count: usize) {
        self.page_count = count.max(1);
        g.page_index = g.page_index.min(self.page_count - 1);
        let i = g.page_index;
        let arrow = |x| Rect::new(x, r.y, 54, 50);
        if i > 0 {
            self.button(
                c,
                arrow(r.x),
                Icon::Up,
                "Previous",
                Action::PageBy(-1),
                false,
            )
        }
        c.centered(
            r.center().0,
            r.center().1,
            &format!("{}  /  {}", i + 1, count),
            21,
            MUTED,
            r.w - 108,
        );
        if i + 1 < count {
            self.button(
                c,
                arrow(r.x + r.w - 54),
                Icon::Down,
                "Next",
                Action::PageBy(1),
                false,
            )
        }
    }
    fn title(&mut self, g: &Game, c: &mut Canvas, art: &Picture, now: u64) {
        c.backdrop(art);
        for i in 0..35i32 {
            let t = (now / 55) as i32;
            let x = (c.w / 3 + (i * 1717) % (c.w * 2 / 3))
                + (((t + i * 17) as f32 * 0.05).sin() * 10.) as i32;
            let y = c.h - (t / (i % 4 + 1) + i * 383) % c.h;
            let pulse = (((i * 7 + t) as f32 * 0.11).sin() * 85. + 135.) as u32;
            c.tint(Rect::new(x - 2, y - 2, 6, 6), GOLD, pulse / 7);
            c.tint(Rect::new(x, y, 2, 2), LIGHT, pulse);
        }
        let x = c.w * 23 / 100;
        let w = (c.w * 40 / 100).min(610);
        let mut choices = vec![(Icon::Sword, "New adventure", Action::Open(Page::Scenarios))];
        if !g.saves.is_empty() {
            choices.insert(0, (Icon::Play, "Continue", Action::Load(0)));
            choices.push((Icon::Save, "Load adventure", Action::Open(Page::Saves)));
        }
        choices.push((Icon::Help, "How to play", Action::Open(Page::Help)));
        choices.push((
            Icon::Journal,
            "Bestiary",
            Action::Open(Page::Bestiary(Preview::default())),
        ));
        if g.saves.is_empty() {
            choices.push((Icon::Close, "Quit", Action::Leave(true)))
        }
        let n = choices.len() as i32;
        let spacing = (c.h / 11).clamp(59, 74);
        let size = (w * 13 / 100).min(c.h / 10);
        let top = (c.h - (size * 5 / 2 + spacing * n + 64)) / 2;
        c.rule(x - w / 4, top, w / 2, 0x9f794a);
        c.diamond(x, top, 9, INK);
        c.diamond(x, top, 6, GOLD);
        c.diamond(x, top, 3, SEA);
        for (s, y, fs) in [
            ("THRESHOLDS", top + size * 4 / 5, size),
            ("of  RUIN", top + size * 19 / 10, size * 5 / 4),
        ] {
            c.centered(x + 2, y + 4, s, fs, 0x372439, w);
            c.centered(x, y + 2, s, fs, 0x995937, w);
            c.centered(x, y, s, fs, LIGHT, w);
        }
        let w = (w - 48).clamp(278, 370);
        let mut y = top + size * 5 / 2 + 48;
        c.rule(x - w / 2, y - 27, w, 0xa37c53);
        for (i, (icon, label, a)) in choices.into_iter().enumerate() {
            let r = Rect::new(x - w / 2, y, w, spacing - 8);
            if let Action::Load(index) = a {
                let save = &g.saves[index];
                self.plate(c, r, label, a, true);
                let cy = r.center().1;
                c.tile(&icons::icon(icon), Rect::new(r.x + 12, cy - 16, 32, 32));
                let left = r.x + 53;
                let width = r.w - 66;
                let seed = format!("Seed {}", save.seed);
                let space = width - c.measure(label, 21) - 8;
                let size = (12..=16)
                    .rev()
                    .find(|&n| c.measure(&seed, n) <= space)
                    .unwrap_or(12);
                let seed_width = c.measure(&seed, size).min(space);
                c.line(left, cy - 10, label, 21, LIGHT, width);
                c.line(
                    left + width - seed_width,
                    cy - 10,
                    &seed,
                    size,
                    MUTED,
                    seed_width,
                );
                c.line(left, cy + 11, &save.name, 17, GOLD, width);
            } else {
                self.button(c, r, icon, label, a, i == 0);
            }
            y += spacing;
        }
        if !g.saves.is_empty() {
            self.button(
                c,
                Rect::new(c.w - 72, c.h - 72, 54, 54),
                Icon::Close,
                "Quit",
                Action::Leave(true),
                false,
            )
        }
    }
    fn seed(&mut self, g: &Game, c: &mut Canvas, i: usize) {
        let h = c.h.min(660) - 40;
        let w = (c.w * 44 / 100).clamp(410, 520);
        let r = Rect::new((c.w - w) / 7, (c.h - h) / 2, w, h);
        let (x, _) = r.center();
        c.panel(r, 0xbb9259, 0x111e2e);
        c.centered(
            x,
            r.y + 38,
            &scenario_name(&g.scenarios[i]),
            34,
            LIGHT,
            w - 36,
        );
        let desc = c.wrap(synopsis(&g.scenarios[i]), 21, w - 48);
        for (n, line) in desc.iter().take(2).enumerate() {
            c.centered(x, r.y + 75 + 22 * n as i32, line, 21, MUTED, w - 48);
        }
        if Adventurer::available(&g.scenarios[i]) {
            let width = (c.w - r.x - r.w - 52).min(395);
            let panel = Rect::new(r.x + r.w + 22, r.center().1 - 163, width, 326);
            c.panel(panel, 0xbb9259, 0x111e2e);
            c.centered(
                panel.center().0,
                panel.y + 36,
                "Choose your adventurer",
                27,
                LIGHT,
                width - 32,
            );
            for (index, (role, icon, skill)) in [
                (Adventurer::Warrior, Icon::Sword, "Discipline"),
                (Adventurer::Mage, Icon::Spell, "Spellcasting"),
            ]
            .into_iter()
            .enumerate()
            {
                let tile = Rect::new(
                    panel.x + 18,
                    panel.y + 69 + index as i32 * 110,
                    width - 36,
                    98,
                );
                let active = g.adventurer == role;
                self.plate(c, tile, role.name(), Action::SelectHero(role), active);
                c.tile(
                    &icons::icon(icon),
                    Rect::new(tile.x + 15, tile.center().1 - 24, 48, 48),
                );
                c.line(
                    tile.x + 77,
                    tile.y + 29,
                    role.name(),
                    26,
                    if active { GOLD } else { LIGHT },
                    tile.w - 127,
                );
                c.line(tile.x + 77, tile.y + 62, skill, 20, MUTED, tile.w - 110);
                if active {
                    c.diamond(tile.x + tile.w - 24, tile.y + 29, 9, GOLD);
                    c.diamond(tile.x + tile.w - 24, tile.y + 29, 4, LIGHT);
                }
            }
            c.centered(
                panel.center().0,
                panel.y + 301,
                "Both train with heavy weapons.",
                18,
                MUTED,
                width - 24,
            );
        }
        c.rule(r.x + 26, r.y + 123, w - 52, EDGE);
        c.centered(x, r.y + 149, "WORLD SEED", 17, GOLD, w - 28);
        let label = if g.seed.is_empty() { "Random" } else { &g.seed };
        c.centered(x, r.y + 183, label, 30, LIGHT, w - 28);
        let step = (h - 288) / 4;
        let stride = (w - 44) / 3;
        for key in 0..12 {
            let rect = Rect::new(
                r.x + 24 + key % 3 * stride,
                r.y + 211 + key / 3 * step,
                stride - 5,
                step - 6,
            );
            match key {
                9 => self.button(c, rect, Icon::Dice, "Roll", Action::Roll, false),
                11 => self.button(c, rect, Icon::Back, "Erase", Action::Erase, false),
                _ => {
                    let d = (key + 1) % 11;
                    let name = d.to_string();
                    self.plate(c, rect, &name, Action::Digit(d as u8), false);
                    c.centered(
                        rect.center().0,
                        rect.center().1,
                        &name,
                        26,
                        LIGHT,
                        stride - 16,
                    )
                }
            }
        }
        self.button(
            c,
            Rect::new(r.x + 24, r.y + h - 68, 118, 52),
            Icon::Back,
            "Back",
            Action::Back,
            false,
        );
        self.button(
            c,
            Rect::new(r.x + 152, r.y + h - 68, w - 176, 52),
            Icon::Play,
            "Begin adventure",
            Action::Begin,
            true,
        );
    }
    /// OS key messages can arrive in a burst. Permit local edits and
    /// a read-only cursor to advance without waiting for a paint. Buttons,
    /// attacks and movement must use a freshly presented screen.
    pub fn can_type_ahead(&self, g: &Game, key: KeyCode) -> bool {
        use KeyCode::*;
        let number = digit(key).is_some() || key == Backspace;
        let enter = self.focus.is_none() && matches!(key, Enter | NumpadEnter);
        match g.page {
            Page::Bestiary(_) => matches!(key, ArrowLeft | ArrowRight | ArrowUp | ArrowDown),
            Page::Seed(_) => number || matches!(key, KeyW | KeyM) || (enter && !g.seed.is_empty()),
            Page::Amount => number || matches!(key, Minus | Equal | NumpadAdd | NumpadSubtract),
            Page::Map => {
                key_direction(key).is_some() || (enter && g.cursor.is_some() && self.lens.is_some())
            }
            Page::Field if g.aim == Some(Aim::Inspect) => {
                key_direction(key).is_some() || (enter && g.cursor.is_some())
            }
            _ => false,
        }
    }

    pub fn key(&mut self, g: &mut Game, k: KeyCode) -> Option<Action> {
        use Action::*;
        use KeyCode::*;
        // After a world change no other row may inherit the old selection.
        // A finger can temporarily preview a different tile from the
        // keyboard cursor. Do not confirm either target during that press.
        if (self.restoring.is_some() || (g.page == Page::Field && self.pressed.is_some()))
            && matches!(k, Enter | NumpadEnter | Space)
        {
            return None;
        }
        if k == BrowserBack && g.page == Page::Title {
            return Some(Leave(true));
        }
        if k == KeyCode::Escape || k == BrowserBack {
            return Some(Back);
        }
        if let Page::Bestiary(preview) = g.page {
            if let Some(action) = self.bestiary_key(preview, k) {
                return Some(action);
            }
        }
        if g.page == Page::Writing {
            let editor = g.editor.as_ref()?;
            return Some(Editing(match k {
                Enter | NumpadEnter => Edit::Save,
                Backspace => Edit::Backspace,
                Delete => Edit::Delete,
                ArrowLeft => Edit::Left,
                ArrowRight => Edit::Right,
                Home => Edit::At(0),
                End => Edit::At(editor.text.len()),
                _ => return None,
            }));
        }
        if g.page == Page::Amount {
            if let Some(d) = digit(k) {
                return Some(Transfer(AmountEdit::Digit(d)));
            }
            match k {
                Backspace => return Some(Transfer(AmountEdit::Erase)),
                Minus | NumpadSubtract => return Some(Transfer(AmountEdit::Less)),
                Equal | NumpadAdd => return Some(Transfer(AmountEdit::More)),
                KeyA => return Some(Transfer(AmountEdit::All)),
                Enter | NumpadEnter | Space if self.focus.is_none() => {
                    return Some(Transfer(AmountEdit::Apply))
                }
                _ => (),
            }
        }
        if g.page == Page::Gather {
            if k == KeyA {
                return Some(Transfer(if g.pickup.rows.is_empty() {
                    AmountEdit::All
                } else {
                    AmountEdit::Clear
                }));
            }
            if matches!(k, Enter | NumpadEnter) && self.focus.is_none() && !g.pickup.rows.is_empty()
            {
                return Some(Transfer(AmountEdit::Apply));
            }
        }
        if matches!(g.page, Page::Finale(_) | Page::End) && k == KeyJ {
            return Some(Action::Open(Page::Journal));
        }
        if g.page == Page::Field && g.finished() && matches!(k, Enter | NumpadEnter | Space) {
            return Some(Cell(self.field_selection(g)?, true));
        }
        if g.page == Page::Map {
            if let Some(d) = key_direction(k) {
                self.focus = None;
                self.mouse = None;
                return Some(Step(d));
            }
            if matches!(k, Enter | NumpadEnter | Space) && self.focus.is_none() {
                let at = g.cursor.unwrap_or(g.view.as_ref()?.feet);
                let (area, lens) = self.lens?;
                return lens.on_map(area, at).then_some(Cell(at, true));
            }
            match k {
                KeyJ => return Some(Action::Open(Page::Journal)),
                KeyT if g.board.stairs().next().is_some() => {
                    return Some(Action::Open(Page::Stairs))
                }
                Minus | NumpadSubtract => return Some(Zoom(-1)),
                Equal | NumpadAdd => return Some(Zoom(1)),
                Home => return Some(Center),
                _ => {}
            }
        }
        if g.page == Page::Field {
            if let Some(d) = key_direction(k) {
                if g.aim.is_some() {
                    self.mouse = None;
                }
                return Some(Step(d));
            }
            match k {
                Minus | NumpadSubtract => return Some(Zoom(-1)),
                Equal | NumpadAdd => return Some(Zoom(1)),
                Home => return Some(Center),
                _ => {}
            }
            if let Some(aim) = &g.aim {
                if matches!(k, Enter | NumpadEnter | Space) {
                    return Some(Cell(self.field_selection(g)?, *aim == Aim::Inspect));
                }
                return None;
            }
            return match k {
                Digit1 | Digit2 => {
                    let slot = if k == Digit1 { Slot::One } else { Slot::Two };
                    g.shortcut_action(slot).map(|_| Shortcut(slot))
                }
                KeyI => Some(Action::Open(Page::Pack)),
                KeyC => Some(Action::Open(Page::Hero)),
                KeyM => Some(Action::Open(Page::Map)),
                KeyJ => Some(Action::Open(Page::Journal)),
                KeyG => Some(Action::Open(Page::Loot)),
                KeyX => Some(Look),
                KeyQ => Some(Quiver),
                KeyV => Some(SwapWeapons),
                KeyF => Some(Action::Open(Page::Skills)),
                KeyE | Enter => Some(Action::Open(Page::Actions)),
                KeyR => g
                    .view
                    .as_ref()?
                    .abilities
                    .iter()
                    .find(|a| model::is_search_ability(a))
                    .map(|a| Ability(a.id.clone())),
                Numpad5 | Space | Period => Some(Wait),
                PageUp => Some(Step(Direction::Up)),
                PageDown => Some(Step(Direction::Down)),
                Slash | F1 => Some(Action::Open(Page::Help)),
                _ => None,
            };
        }
        if let Page::Seed(i) = g.page {
            if Adventurer::available(&g.scenarios[i]) {
                match k {
                    KeyW => return Some(SelectHero(Adventurer::Warrior)),
                    KeyM => return Some(SelectHero(Adventurer::Mage)),
                    _ => {}
                }
            }
            if let Some(d) = digit(k) {
                return Some(Digit(d));
            }
            if k == Backspace {
                return Some(Erase);
            }
            if matches!(k, Enter | NumpadEnter) && self.focus.is_none() {
                return Some(Begin);
            }
        }
        if matches!(k, PageUp | PageDown) {
            return self.scroll(g, if k == PageUp { -1 } else { 1 });
        }
        if let Some(n) = digit(k) {
            return self
                .buttons
                .get(if n == 0 { 9 } else { n as usize - 1 })
                .map(|b| b.action.clone());
        }
        match k {
            Tab | ArrowDown | ArrowRight => {
                self.shift(1);
                None
            }
            ArrowUp | ArrowLeft => {
                self.shift(-1);
                None
            }
            Enter | NumpadEnter | Space if g.page == Page::Growth && self.focus.is_none() => {
                self.shift(1);
                None
            }
            Enter | NumpadEnter | Space => self
                .buttons
                .get(self.focus.unwrap_or(0))
                .map(|b| b.action.clone()),
            Backspace => Some(Back),
            KeyI if g.page == Page::Pack => Some(Back),
            KeyM if g.page == Page::Map => Some(Back),
            KeyJ if g.page == Page::Journal => Some(Back),
            _ => None,
        }
    }
    pub fn scroll(&self, g: &Game, step: i32) -> Option<Action> {
        if matches!(g.page, Page::Field | Page::Map) {
            return Some(Action::Zoom(-step));
        }
        ((step > 0 && g.page_index + 1 < self.page_count) || (step < 0 && g.page_index > 0))
            .then_some(Action::PageBy(step))
    }
}

fn digit(k: KeyCode) -> Option<u8> {
    use KeyCode::*;
    [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ]
    .iter()
    .position(|key| *key == k)
    .or_else(|| {
        [
            Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8,
            Numpad9,
        ]
        .iter()
        .position(|key| *key == k)
    })
    .map(|n| n as u8)
}

fn key_direction(k: KeyCode) -> Option<Direction> {
    use KeyCode::*;
    Some(match k {
        ArrowUp | KeyW | KeyK | Numpad8 => Direction::North,
        ArrowRight | KeyD | KeyL | Numpad6 => Direction::East,
        ArrowLeft | KeyA | KeyH | Numpad4 => Direction::West,
        ArrowDown | KeyS | Numpad2 => Direction::South,
        KeyY | Numpad7 => Direction::NorthWest,
        KeyU | Numpad9 => Direction::NorthEast,
        KeyB | Numpad1 => Direction::SouthWest,
        KeyN | Numpad3 => Direction::SouthEast,
        _ => return None,
    })
}
fn tile_size(g: &Game, c: &Canvas) -> i32 {
    let base = if g.touch || c.h >= 760 { 3 } else { 2 };
    [32, 40, 48, 64, 80, 96, 112][(base + g.zoom).clamp(0, 6) as usize]
}

/// Preserve the board's aspect and use density-independent targets on a
/// tablet. Bound the software surface on high-DPI displays.
pub fn dimensions(width: u32, height: u32, scale: f64, touch: bool) -> (i32, i32) {
    let (w, h) = (width as f64, height as f64);
    let min_scale = if touch { 1.15 } else { 1. };
    let factor = scale
        .max(min_scale)
        .max(w / 1680.)
        .max(h / 1000.)
        .min((w / 960.).min(h / 580.))
        .max(0.01);
    (
        (w / factor).round().clamp(960., 2048.) as i32,
        (h / factor).round().clamp(580., 1400.) as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};
    #[test]
    fn the_aim_cancel_button_fits_its_label_in_touch_layout() {
        let mut g = Game {
            touch: true,
            ..Game::default()
        };
        g.receive(Box::new(view()), 0);
        g.aim = Some(Aim::Shot);
        let mut f = Frame::default();
        let mut c = Canvas::new(1024, 640);
        f.draw(&mut g, &mut c, &Picture::title(), 230);
        let cancel = f.buttons.iter().find(|b| b.label == "Cancel").unwrap();
        assert!(
            cancel.rect.w - 62 >= c.measure("Cancel", 21),
            "Cancel is truncated"
        );
        assert!(cancel.rect.x + cancel.rect.w <= c.w);
    }
    #[test]
    fn the_two_class_adventures_offer_warrior_and_mage() {
        let mut g = Game {
            scenarios: vec![
                "sunken-wilds".into(),
                "rogue-exploration".into(),
                "rogue".into(),
            ],
            ..Game::default()
        };
        let mut c = Canvas::new(960, 580);
        let mut f = Frame::default();
        let art = Picture::title();
        for i in 0..3 {
            g.act(Action::Scenario(i), 0);
            f.draw(&mut g, &mut c, &art, 0);
            let roles: Vec<_> = f
                .buttons
                .iter()
                .filter(|b| matches!(b.label.as_str(), "Mage" | "Warrior"))
                .collect();
            assert_eq!(roles.len(), if i == 2 { 0 } else { 2 });
            for role in roles {
                assert!(role.rect.x >= 0 && role.rect.x + role.rect.w <= c.w);
                assert!(role.rect.y >= 0 && role.rect.y + role.rect.h <= c.h);
                assert_eq!(
                    f.hit(&g, role.rect.center().0, role.rect.center().1, false),
                    Some(role.action.clone())
                );
            }
        }
    }

    #[test]
    fn a_short_rest_is_a_deliberate_choice_and_has_an_immediate_stop_button() {
        for touch in [true, false] {
            let mut g = Game {
                ready: true,
                touch,
                ..Game::default()
            };
            let mut v = view();
            v.actors.retain(|a| a.is_self);
            v.feet = cell(0, 0).position;
            v.visible = vec![cell(0, 0)];
            v.hp = Some((4, 6));
            g.receive(Box::new(v), 0);
            g.open(Page::Actions);
            let mut f = Frame::default();
            let mut c = Canvas::new(960, 580);
            let art = Picture::title();
            f.draw(&mut g, &mut c, &art, 10);
            let start = f
                .buttons
                .iter()
                .find(|b| b.label == "Rest up to 5 turns")
                .expect("short rest")
                .action
                .clone();
            let Effect::Send(input) = g.act(start, 11) else {
                panic!("first rest turn")
            };
            assert!(matches!(input.command, tor_client_3d_model::Cmd::Wait));
            assert!(!g.ready);
            f.draw(&mut g, &mut c, &art, 20);
            let stop = f
                .buttons
                .iter()
                .find(|b| b.label == "Stop resting")
                .expect("cancel");
            assert!(stop.rect.h >= 48);
            let (x, y) = stop.rect.center();
            assert!(matches!(
                g.act(f.hit(&g, x, y, false).unwrap(), 22),
                Effect::None
            ));
            f.draw(&mut g, &mut c, &art, 24);
            assert!(!f.buttons.iter().any(|b| b.label == "Stop resting"));
            assert!(!g.ready);
        }
    }

    #[test]
    fn system_back_quits_only_at_the_title_and_escape_remains_cancel() {
        let mut g = Game::default();
        let mut f = Frame::default();
        let cancel = f.key(&mut g, KeyCode::Escape).unwrap();
        assert!(matches!(g.act(cancel, 0), Effect::None));
        assert_eq!(g.page, Page::Title);
        for page in [Page::Help, Page::Opening, Page::Saving] {
            g.open(page);
            let back = f.key(&mut g, KeyCode::BrowserBack).unwrap();
            assert!(matches!(g.act(back, 1), Effect::None));
        }
        g.open(Page::Title);
        let quit = f.key(&mut g, KeyCode::BrowserBack).unwrap();
        assert!(matches!(g.act(quit, 2), Effect::Leave(true)));

        g.open(Page::Opening);
        g.receive(Box::new(view()), 3);
        let menu = f.key(&mut g, KeyCode::BrowserBack).unwrap();
        assert!(matches!(g.act(menu, 4), Effect::None));
        assert_eq!(g.page, Page::Pause);
    }

    #[test]
    fn aiming_never_confirms_a_tile_hidden_under_a_control() {
        let mut g = Game::default();
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(1, 0)];
        g.receive(Box::new(v), 0);
        g.aim = Some(Aim::Device(
            tor_protocol::ItemTarget::from_digest([6; 32]),
            tor_protocol::DeviceActivation::DirectionOrSelf,
        ));
        let mut f = Frame::default();
        let mut c = Canvas::new(1024, 640);
        let art = Picture::title();
        f.draw(&mut g, &mut c, &art, 250);
        let cancel = f
            .buttons
            .iter()
            .find(|b| b.label == "Cancel")
            .unwrap()
            .rect
            .center();
        let (x, y) = f.lens.unwrap().1.pixel(cell(1, 0).position);
        g.pan = (cancel.0 - x, cancel.1 - y);
        f.mouse = Some(cancel);
        f.draw(&mut g, &mut c, &art, 260);
        assert!(!f.on_board(cancel));
        assert_eq!(f.key(&mut g, KeyCode::Enter), None);
        assert_eq!(f.key(&mut g, KeyCode::Space), None);
        assert_eq!(f.highlighted, None);
        assert!(g.aim.is_some());
    }

    #[test]
    fn a_menu_refresh_keeps_the_chosen_action_or_waits_for_a_new_choice() {
        let mut g = Game {
            page: Page::Actions,
            ..Game::default()
        };
        let mut f = Frame::default();
        let r = Rect::new(0, 0, 100, 50);
        let climb = Action::Step(Direction::Up);
        let skills = Action::Open(Page::Skills);
        f.add(r, "Ascend", climb.clone());
        f.add(r, "Skills", skills.clone());
        f.shift(1);
        f.shift(1);
        assert_eq!(f.key(&mut g, KeyCode::Enter), Some(skills.clone()));
        f.refresh_focus();
        f.buttons.clear();
        assert!(!f.add(r, "Ascend", climb.clone()));
        assert!(!f.add(r, "Wait", Action::Wait));
        assert!(f.add(r, "Skills", skills.clone()));
        assert_eq!(f.key(&mut g, KeyCode::Enter), Some(skills));
        f.refresh_focus();
        f.buttons.clear();
        assert!(!f.add(r, "Ascend", climb.clone()));
        assert!(!f.add(r, "Skills", Action::Wait));
        assert_eq!(f.key(&mut g, KeyCode::Enter), None);
        assert_eq!(f.key(&mut g, KeyCode::Space), None);
        f.shift(1);
        assert_eq!(f.key(&mut g, KeyCode::Enter), Some(climb));
        f.refresh_focus();
        assert!(f.restoring.is_some());
        f.clear_focus();
        assert!(f.focus.is_none() && f.restoring.is_none());
    }

    #[test]
    fn pressing_a_notice_does_not_walk_or_fire_through_it() {
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(1, 0)];
        g.receive(Box::new(v), 0);
        let mut f = Frame::default();
        let mut c = Canvas::new(1024, 640);
        let art = Picture::title();
        f.draw(&mut g, &mut c, &art, 10);
        let (x, y) = f.lens.unwrap().1.pixel(cell(1, 0).position);
        let at = (c.w / 2, c.h / 4);
        g.pan = (at.0 - x, at.1 - y);
        f.draw(&mut g, &mut c, &art, 11);
        assert!(matches!(
            f.hit(&g, at.0, at.1, false),
            Some(Action::Cell(..))
        ));
        g.tell("The way is blocked.", 20);
        f.mouse = Some(at);
        f.draw(&mut g, &mut c, &art, 22);
        assert!(!f.on_board(at));
        assert!(f.hit(&g, at.0, at.1, true).is_none());
        let clear = f.hit(&g, at.0, at.1, false).expect("tap to dismiss");
        assert!(matches!(g.act(clear, 23), Effect::None));
        assert!(g.notice.is_none() && g.ready);
        f.draw(&mut g, &mut c, &art, 25);
        assert!(f.on_board(at));

        // Begin another gesture on the notice. Holding until it expires
        // must not activate the newly revealed floor or inspect it.
        g.tell("The way is blocked.", 26);
        f.draw(&mut g, &mut c, &art, 27);
        let pressed = f.hit(&g, at.0, at.1, false);
        assert_eq!(pressed, Some(Action::Dismiss));
        assert_eq!(f.release(&g, at, pressed.clone(), false), pressed);
        f.draw(&mut g, &mut c, &art, 10_000);
        let ground = f.hit(&g, at.0, at.1, false);
        assert!(matches!(ground, Some(Action::Cell(_, false))));
        assert_eq!(f.release(&g, at, pressed.clone(), false), None);
        assert_eq!(f.release(&g, at, pressed, true), None);
        assert_eq!(f.release(&g, at, None, false), None);
        assert_eq!(f.release(&g, at, ground.clone(), false), ground);
        assert!(matches!(
            f.release(&g, at, ground.clone(), true),
            Some(Action::Cell(_, true))
        ));
        g.tell("The way is blocked.", 10_002);
        f.draw(&mut g, &mut c, &art, 10_003);
        assert_eq!(f.release(&g, at, ground, false), None);
    }

    #[test]
    fn key_confirmation_matches_the_painted_mouse_target() {
        let mut g = Game::default();
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(1, 0)];
        g.receive(Box::new(v), 0);
        g.aim = Some(Aim::Device(
            tor_protocol::ItemTarget::from_digest([6; 32]),
            tor_protocol::DeviceActivation::DirectionOrSelf,
        ));
        let mut f = Frame::default();
        let mut c = Canvas::new(1024, 640);
        let at = cell(1, 0).position;
        f.mouse = Some(
            g.board
                .lens(
                    g.view.as_deref().unwrap(),
                    &c,
                    g.pan,
                    tile_size(&g, &c),
                    230,
                )
                .pixel(at),
        );
        f.draw(&mut g, &mut c, &Picture::title(), 230);
        assert_eq!(f.key(&mut g, KeyCode::Enter), Some(Action::Cell(at, false)));

        let lens = f.lens.unwrap().1;
        let feet = g.view.as_deref().unwrap().feet;
        let blank = lens.pixel(cell(3, 0).position);
        let title = Picture::title();
        f.mouse = Some(blank);
        f.draw(&mut g, &mut c, &title, 240);
        assert_eq!(f.hit(&g, blank.0, blank.1, false), None);
        assert_eq!(f.key(&mut g, KeyCode::Enter), None);
        assert_eq!(f.key(&mut g, KeyCode::Space), None);
        // Self is still available by pointing at the hero, or when there is
        // no pointer and the player accepts the keyboard's starting square.
        for pointer in [Some(lens.pixel(feet)), None] {
            f.mouse = pointer;
            f.draw(&mut g, &mut c, &title, 250);
            assert_eq!(
                f.key(&mut g, KeyCode::Enter),
                Some(Action::Cell(feet, false))
            );
        }
    }
    #[test]
    fn holding_a_button_or_tapping_aim_instructions_never_fires() {
        let mut g = Game {
            touch: true,
            ..Game::default()
        };
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = (0..12).map(|i| cell(0, i)).collect();
        g.receive(Box::new(v), 0);
        g.aim = Some(Aim::Inspect);
        let mut f = Frame::default();
        let mut c = Canvas::new(1024, 640);
        f.draw(&mut g, &mut c, &Picture::title(), 230);
        let (x, y) = f
            .buttons
            .iter()
            .find(|b| matches!(b.action, Action::Cell(..)))
            .unwrap()
            .rect
            .center();
        assert_eq!(f.hit(&g, x, y, true), None);
        let (x, y) = f
            .buttons
            .iter()
            .find(|b| b.label == "Cancel")
            .unwrap()
            .rect
            .center();
        assert_eq!(f.hit(&g, x, y, false), Some(Action::Back));
        assert!(f.hit(&g, 512, 380, false).is_some());
        assert_eq!(f.hit(&g, 512, 588, false), None);
    }
    #[test]
    fn keyboard_map_travel_is_a_preview_until_confirmed() {
        let mut g = Game::default();
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(1, 0), cell(2, 0)];
        v.actors.retain(|a| a.is_self);
        g.receive(Box::new(v), 0);
        g.ready = true;
        let mut f = Frame::default();
        let mut c = Canvas::new(1024, 640);
        let art = Picture::title();
        for key in [
            KeyCode::KeyM,
            KeyCode::ArrowRight,
            KeyCode::ArrowRight,
            KeyCode::Enter,
        ] {
            f.draw(&mut g, &mut c, &art, 230);
            let action = f.key(&mut g, key).expect("keyboard map control");
            assert!(matches!(g.act(action, 300), crate::game::Effect::None));
        }
        assert_eq!(g.page, Page::Inspect(cell(2, 0).position));
        f.draw(&mut g, &mut c, &art, 340);
        let action = f
            .buttons
            .iter()
            .find(|b| b.label == "Go here")
            .unwrap()
            .action
            .clone();
        let crate::game::Effect::Send(sent) = g.act(action, 360) else {
            panic!()
        };
        assert!(matches!(sent.command, tor_client_3d_model::Cmd::Travel(_)));
    }
    #[test]
    fn rapid_keys_only_edit_local_fields_or_a_read_only_cursor() {
        use KeyCode::*;
        let mut g = Game::default();
        g.receive(Box::new(view()), 0);
        let mut f = Frame::default();
        for page in [
            Page::Pack,
            Page::Field,
            Page::Supplies,
            Page::Identify,
            Page::Actions,
        ] {
            g.open(page);
            for key in [Digit2, KeyW, Space, Enter, ArrowRight] {
                assert!(!f.can_type_ahead(&g, key));
            }
        }
        g.scenarios.push("rogue".into());
        g.open(Page::Seed(0));
        for key in [Digit2, Numpad3, Numpad4, Backspace] {
            assert!(f.can_type_ahead(&g, key));
            let a = f.key(&mut g, key).unwrap();
            assert!(matches!(g.act(a, 0), Effect::None));
        }
        assert_eq!(g.seed, "23");
        assert!(f.can_type_ahead(&g, Enter));
        g.open(Page::Amount);
        assert!(f.can_type_ahead(&g, Numpad4));
        assert!(!f.can_type_ahead(&g, Enter));
        g.open(Page::Map);
        assert!(f.can_type_ahead(&g, ArrowRight));
        assert!(!f.can_type_ahead(&g, Enter));
        g.open(Page::Field);
        g.aim = Some(Aim::Shot);
        assert!(!f.can_type_ahead(&g, ArrowRight));
        g.aim = Some(Aim::Inspect);
        assert!(f.can_type_ahead(&g, ArrowRight));
    }

    #[test]
    fn looking_with_the_pad_accepts_the_highlighted_tile() {
        let mut g = Game {
            touch: true,
            ready: true,
            ..Game::default()
        };
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(0, 1)];
        g.receive(Box::new(v), 0);
        g.act(Action::Look, 0);
        g.cursor = Some(cell(0, 1).position);
        let mut frame = Frame::default();
        let mut c = Canvas::new(1024, 640);
        frame.draw(&mut g, &mut c, &Picture::title(), 200);
        assert!(frame
            .buttons
            .iter()
            .any(|b| b.action == Action::Cell(cell(0, 1).position, false)));
    }
    #[test]
    fn touching_a_button_highlights_it_without_selecting_a_cell_underneath() {
        let mut g = Game {
            touch: true,
            ..Game::default()
        };
        g.receive(Box::new(view()), 0);
        let mut f = Frame::default();
        let art = Picture::title();
        let mut c = Canvas::new(1050, 640);
        f.draw(&mut g, &mut c, &art, 100);
        let before = c.pixels.clone();
        let pack = f.buttons.iter().find(|b| b.label == "Pack").unwrap().rect;
        f.pressed = Some(pack.center());
        f.draw(&mut g, &mut c, &art, 100);
        assert_eq!(g.page, Page::Field);
        assert!(c.pixels != before);
        let (x, y) = pack.center();
        assert_eq!(f.hit(&g, x, y, false), Some(Action::Open(Page::Pack)));
        assert_eq!(f.hit(&g, x, y, true), None);
    }
    #[test]
    fn touch_targets_stay_in_bounds_and_panels_consume_background_taps() {
        let mut g = Game {
            touch: true,
            scenarios: vec!["rogue".into(); 11],
            ..Game::default()
        };
        let mut frame = Frame::default();
        let pic = Picture::title();
        let mut c = Canvas::new(1, 1);
        for (w, h, scale) in [
            (1280, 800, 1.5),
            (1920, 1200, 2.),
            (800, 480, 1.),
            (1366, 768, 1.25),
        ] {
            let (w, h) = dimensions(w, h, scale, true);
            c.size(w, h);
            let mut v = view();
            v.feet = cell(0, 0).position;
            v.visible = vec![cell(0, 0), cell(1, 0)];
            g.receive(Box::new(v), 10);
            for page in [
                Page::Title,
                Page::Scenarios,
                Page::Seed(0),
                Page::Pack,
                Page::Field,
                Page::Pause,
                Page::Help,
                Page::Map,
                Page::Hero,
            ] {
                g.open(page);
                frame.draw(&mut g, &mut c, &pic, 300);
                for b in &frame.buttons {
                    let r = b.rect;
                    assert!(
                        r.x >= 0 && r.x + r.w <= w && r.y >= 0 && r.y + r.h <= h,
                        "{page:?} {}: {r:?}",
                        b.label
                    );
                    if page != Page::Field || b.label != "Read journal" {
                        assert!(r.h >= 38 && r.w >= 44, "{page:?} {}: {r:?}", b.label)
                    }
                    let (x, y) = r.center();
                    assert_eq!(
                        frame.hit(&g, x, y, false),
                        Some(b.action.clone()),
                        "{page:?} {}",
                        b.label
                    )
                }
                if page != Page::Field && page != Page::Map {
                    assert_eq!(frame.hit(&g, 2, 2, false), None)
                }
            }
        }
    }
    fn field_at_rest() -> (Game, Frame, Canvas, Picture) {
        let mut view = view();
        view.feet = cell(0, 0).position;
        view.visible = vec![cell(0, 0), cell(1, 0)];
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(view), 0);
        let mut f = Frame::default();
        let mut c = Canvas::new(1100, 680);
        let title = Picture::title();
        f.draw(&mut g, &mut c, &title, 50);
        (g, f, c, title)
    }

    #[test]
    fn a_background_map_page_keeps_the_presented_controls_until_repaint() {
        let (mut g, mut f, mut c, title) = field_at_rest();
        let (x, y) = f
            .buttons
            .iter()
            .find(|b| b.label == "Map")
            .unwrap()
            .rect
            .center();
        let pressed = f.touch_down(&g, x, y, 55);
        let visible = cell(1, 0).position;
        let remembered = cell(2, 0).position;
        let (_, lens) = f.lens.unwrap();
        let blank = lens.pixel(remembered);
        assert_eq!(f.hit(&g, blank.0, blank.1, false), None);
        let mut update = g.view.clone().unwrap();
        update.memory.push(
            serde_json::from_value(serde_json::json!({
                "key":"newly-loaded", "position":remembered
            }))
            .unwrap(),
        );
        g.receive(update, 60);
        assert!(f.keeps_board_controls(&g));
        assert_eq!(
            f.release(&g, (x, y), pressed, false),
            Some(Action::Open(Page::Map))
        );
        assert_eq!(f.key(&mut g, KeyCode::KeyC), Some(Action::Open(Page::Hero)));
        assert_eq!(
            f.key(&mut g, KeyCode::ArrowRight),
            Some(Action::Step(Direction::East))
        );
        let (u, v) = lens.pixel(visible);
        assert_eq!(f.hit(&g, u, v, false), Some(Action::Cell(visible, false)));
        assert_eq!(
            f.hit(&g, blank.0, blank.1, false),
            None,
            "unpainted map memory"
        );
        f.draw(&mut g, &mut c, &title, 68);
        let (u, v) = f.lens.unwrap().1.pixel(remembered);
        assert_eq!(
            f.hit(&g, u, v, false),
            Some(Action::Cell(remembered, false))
        );
    }

    #[test]
    fn map_refresh_keeps_the_original_tile_and_never_transfers_a_press() {
        for zoom in [0, 1] {
            let (mut g, mut f, mut c, title) = field_at_rest();
            g.open(Page::Map);
            g.map_camera.zoom_by(zoom);
            f.draw(&mut g, &mut c, &title, 100);
            let (_, lens) = f.lens.unwrap();
            let hero = g.view.as_deref().unwrap().feet;
            let xy = lens.pixel(hero);
            let pressed = f.touch_down(&g, xy.0, xy.1, 101);
            assert_eq!(pressed, Some(Action::Cell(hero, true)));

            // Loading more memory expands the fitted map, while a zoomed
            // map stays anchored on the hero.
            let mut update = g.view.clone().unwrap();
            let memory = cell(4, 0).position;
            update.memory.push(
                serde_json::from_value(serde_json::json!({
                    "key":"beyond", "position":memory
                }))
                .unwrap(),
            );
            g.receive(update, 105);
            assert!(f.keeps_board_controls(&g));
            let (x, y) = lens.pixel(memory);
            assert_eq!(f.hit(&g, x, y, false), None, "unpainted map memory");
            f.draw(&mut g, &mut c, &title, 111);
            let stationary = f.lens.unwrap().1.pixel(hero) == xy;
            assert_eq!(stationary, zoom != 0);
            assert_eq!(
                f.release(&g, xy, pressed, false),
                stationary.then_some(Action::Cell(hero, true))
            );
        }
    }

    #[test]
    fn an_unpresented_change_of_turn_or_controls_still_cancels_a_press() {
        let (mut g, f, _, _) = field_at_rest();
        let first = g.view.clone().unwrap();
        g.receive(first.clone(), 1);
        assert!(f.keeps_board_controls(&g));
        for edit in [
            (|v: &mut model::View| v.shown.cursor.sequence += 1) as fn(&mut model::View),
            |v| v.shown.input.readiness_revision += 1,
            |v| v.shown.input.stream.epoch += 1,
            |v| v.shown.actor = tor_protocol::ActorId(99),
            |v| v.picture_sequence += 1,
            |v| v.feet.x += 1,
            |v| v.has_control = false,
            |v| v.picture_current = false,
            |v| v.can_act = false,
        ] {
            g.view = Some(first.clone());
            edit(g.view.as_deref_mut().unwrap());
            assert!(!f.keeps_board_controls(&g));
        }
        g.view = Some(first);
        g.ready = false;
        assert!(!f.keeps_board_controls(&g));
        g.ready = true;
        g.aim = Some(Aim::Shot);
        assert!(!f.keeps_board_controls(&g));
        g.open(Page::Hero);
        assert!(!f.keeps_board_controls(&g));
    }

    #[test]
    fn keyboard_mouse_and_touch_share_the_same_step_and_menu() {
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(1, 0)];
        let mut g = Game {
            touch: true,
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        let mut frame = Frame::default();
        let mut c = Canvas::new(1100, 680);
        frame.draw(&mut g, &mut c, &Picture::title(), 130);
        let expected = Action::Step(Direction::East);
        assert_eq!(
            frame.key(&mut g, KeyCode::ArrowRight),
            Some(expected.clone())
        );
        let (x, y) = frame
            .buttons
            .iter()
            .find(|b| b.action == expected)
            .unwrap()
            .rect
            .center();
        assert_eq!(frame.hit(&g, x, y, false), Some(expected));
        let (_, lens) = frame.lens.unwrap();
        let (x, y) = lens.pixel(cell(1, 0).position);
        assert_eq!(
            frame.hit(&g, x, y, true),
            Some(Action::Cell(cell(1, 0).position, true))
        );
        assert_eq!(
            frame.key(&mut g, KeyCode::KeyI),
            Some(Action::Open(Page::Pack))
        );
        let (x, y) = frame
            .buttons
            .iter()
            .find(|b| b.label == "Pack")
            .unwrap()
            .rect
            .center();
        assert_eq!(frame.hit(&g, x, y, false), Some(Action::Open(Page::Pack)))
    }
}
