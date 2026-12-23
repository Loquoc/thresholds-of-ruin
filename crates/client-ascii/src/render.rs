//! Fixed logical canvas, scaled by the native window without changing game state.
//!
//! Layout, as in NetHack: message and prompt lines across the top, the map
//! across the full width, three status rows at the bottom. Everything else
//! (inventory, creature details, help, logs) opens on demand over the map.
use crate::map::{self, Kind};
use crate::{history_lines, App};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use tor_protocol::{AccessRole, Observation};

pub use crate::map::{MapTile, MEMORY_COLOR};

pub const WIDTH: usize = 1200;
pub const HEIGHT: usize = 800;
const BG: u32 = 0x0c1118;
const PANEL: u32 = 0x131d27;
const BORDER: u32 = 0x263747;
const TEXT: u32 = 0xd9e3e9;
const MUTED: u32 = 0x869ba9;
const ACCENT: u32 = 0x67d8bd;
const GOLD: u32 = 0xedc579;
const DANGER: u32 = 0xef958c;

/// The key hint under the status lines.
const HINT: &str = "? help  # commands  hjklyubn move/run  , pickup  @ auto  O filters  s search  r read  z zap  Z abilities  ^X stats  ^P messages  S save/close";

/// Visible transient glyphs on the map; the frame report uses the same path.
pub fn effect_glyphs<'a>(
    app: &App,
    view: &'a Observation,
) -> impl Iterator<Item = crate::effects::EffectGlyph> + 'a {
    app.playback
        .glyphs(view, &app.palette)
        .into_iter()
        .filter(move |effect| {
            map::BAND.contains(&(effect.position.z - view.position.z))
                && map::cell_center(view, effect.position).is_some()
        })
}

/// The map as drawn: one tile per column, current and remembered.
pub fn map_tiles(
    state: &tor_client_common::ClientState,
    palette: &tor_client_common::Palette,
) -> Vec<MapTile> {
    let current: std::collections::BTreeSet<_> = state
        .state()
        .observation
        .visible_cells
        .iter()
        .map(|c| (c.position.x, c.position.y, c.position.z))
        .collect();
    let current_appearances = map::appearance_cells(&state.state().observation);
    let cells = prepare_appearances(state.map_memory(), &current_appearances);
    map::appearance_tiles(&state.state().observation, &cells, palette, &|position| {
        current.contains(&(position.x, position.y, position.z))
    })
}

/// Use exactly the same displayed map for rendering and frame diagnostics.
pub fn presented_map<'a>(
    app: &'a App,
    state: &'a tor_client_common::ClientState,
) -> (&'a Observation, std::borrow::Cow<'a, [MapTile]>) {
    use std::borrow::Cow;
    match app.playback.current() {
        Some(beat) => (beat.observation(), Cow::Borrowed(beat.tiles())),
        None => (
            &state.state().observation,
            Cow::Owned(map_tiles(state, &app.palette)),
        ),
    }
}

fn prepare_appearances<'a>(
    memory: impl Iterator<Item = tor_client_common::MapCell<'a>>,
    current: &'a [tor_protocol::RememberedMapCell],
) -> Vec<map::PositionedAppearance<'a>> {
    let mut cells: std::collections::BTreeMap<_, _> = memory
        .map(|cell| {
            (
                cell.position,
                map::PositionedAppearance {
                    position: cell.position,
                    appearance: &cell.cell.appearance,
                },
            )
        })
        .collect();
    for cell in current {
        cells.insert(
            cell.position,
            map::PositionedAppearance {
                position: cell.position,
                appearance: cell,
            },
        );
    }
    cells.into_values().collect()
}

/// The known cell under a pixel, current or remembered.
pub fn known_cell_at(
    state: &tor_client_common::ClientState,
    x: usize,
    y: usize,
) -> Option<tor_protocol::Position> {
    let (dx, dy) = map::column_at(x, y)?;
    let feet = state.state().observation.position;
    let position = tor_protocol::Position {
        x: feet.x.checked_add(dx)?,
        y: feet.y.checked_add(dy)?,
        z: feet.z,
    };
    state.map_cell(position).map(|c| c.position)
}

/// The known cell a column selects, current or remembered.
pub fn known_column(
    state: &tor_client_common::ClientState,
    x: i32,
    y: i32,
) -> Option<tor_protocol::Position> {
    let position = tor_protocol::Position {
        x,
        y,
        z: state.state().observation.position.z,
    };
    state.map_cell(position).map(|c| c.position)
}

/// Hit testing shares the exact layout used to draw cells.
pub fn cell_at(o: &Observation, x: usize, y: usize) -> Option<tor_protocol::Position> {
    map::cell_at(o, x, y)
}

pub fn cell_center(o: &Observation, position: tor_protocol::Position) -> Option<(usize, usize)> {
    map::cell_center(o, position)
}

/// Fixed [`WIDTH`] by [`HEIGHT`] logical framebuffer, in row-major packed RGB.
/// The native shell scales these pixels to the window; game/map coordinates must
/// not be rescaled independently of the corresponding input hit testing.
pub struct Canvas {
    /// One `0x00RRGGBB` value per logical pixel. [`Default`] allocates the full canvas.
    pub pixels: Vec<u32>,
}
impl Default for Canvas {
    fn default() -> Self {
        Self {
            pixels: vec![BG; WIDTH * HEIGHT],
        }
    }
}

impl Canvas {
    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        for py in y..y.saturating_add(h).min(HEIGHT) {
            for px in x..x.saturating_add(w).min(WIDTH) {
                self.pixels[py * WIDTH + px] = color;
            }
        }
    }
    fn outline(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        self.rect(x, y, w, 2, color);
        self.rect(x, y + h - 2, w, 2, color);
        self.rect(x, y, 2, h, color);
        self.rect(x + w - 2, y, 2, h, color);
    }
    fn text(&mut self, x: usize, y: usize, text: &str, color: u32, scale: usize, limit: usize) {
        let clipped = text.chars().count() > limit;
        for (i, ch) in text.chars().take(limit).enumerate() {
            let ch = if clipped && i + 1 == limit { '~' } else { ch };
            let ch = if matches!(ch, '—' | '–') { '-' } else { ch };
            let glyph = BASIC_FONTS
                .get(ch)
                .or_else(|| BASIC_FONTS.get('?'))
                .unwrap_or([0; 8]);
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) != 0 {
                        self.rect(
                            x + i * 8 * scale + col * scale,
                            y + row * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
        }
    }
    fn panel(&mut self, x: usize, y: usize, w: usize, h: usize) {
        self.rect(x, y, w, h, BORDER);
        self.rect(x + 1, y + 1, w - 2, h - 2, PANEL);
    }
    /// A titled screen over the main view.
    fn screen(&mut self, title: &str, keys: &str) {
        self.panel(48, 76, 1104, 644);
        self.text(72, 96, title, ACCENT, 2, 65);
        self.text(72, 124, keys, MUTED, 1, 128);
    }

    pub fn draw(&mut self, app: &App) {
        self.pixels.fill(BG);
        self.draw_messages(app);
        if let Some(state) = &app.state {
            self.draw_map(app, state);
        } else {
            self.text(40, 100, "Connecting...", MUTED, 2, 40);
        }
        self.draw_status(app);
        self.draw_screens(app);
        self.draw_rogue_quit_prompt(app);
        if app.close_prompt.visible() {
            use crate::ClosePrompt;
            self.panel(240, 300, 720, 152);
            let (title, help) = if app.close_prompt == ClosePrompt::Saving {
                ("Saving...", "Waiting for the server to confirm the save.")
            } else if app.close_prompt == ClosePrompt::Closing {
                ("Closing...", "")
            } else if app.close_prompt == ClosePrompt::ConfirmWithoutSave {
                (
                    "Close without saving? [y/N]",
                    "The server is not connected. N, Enter, or Esc keeps the window open.",
                )
            } else if app.role == AccessRole::Spectator {
                (
                    "Close spectator view? [y/N]",
                    "Y: close    N, Enter, Esc: keep open",
                )
            } else {
                (
                    "Save and close? [y/N]",
                    "Y: save and close    N, Enter, Esc: keep open",
                )
            };
            self.text(264, 322, title, ACCENT, 2, 40);
            self.text(264, 351, help, TEXT, 1, 82);
            if let ClosePrompt::Failed(reason) = &app.close_prompt {
                for (row, line) in crate::wrap(&format!("Save failed: {reason}"), 82)
                    .iter()
                    .take(3)
                    .enumerate()
                {
                    self.text(264, 374 + row * 14, line, GOLD, 1, 82);
                }
            }
        }
    }

    fn draw_rogue_quit_prompt(&mut self, app: &App) {
        use crate::RogueQuitPrompt;
        let (title, help) = match &app.rogue_quit_prompt {
            RogueQuitPrompt::Confirm { .. } => (
                "Abandon this run? [y/N]",
                "Y: permanently end the run   N, Enter, Esc: keep playing",
            ),
            RogueQuitPrompt::Saving => (
                "Saving the end of this run...",
                "Waiting for the server to confirm the quit.",
            ),
            RogueQuitPrompt::Retry(_) => (
                "Quit not confirmed",
                if app.connected {
                    "Y: retry this same quit   Window close: open the separate close prompt"
                } else {
                    "Disconnected. The quit has not been confirmed. Close and reconnect to check."
                },
            ),
            RogueQuitPrompt::Hidden | RogueQuitPrompt::Finished => return,
        };
        self.panel(240, 300, 720, 152);
        self.text(264, 322, title, ACCENT, 2, 40);
        self.text(264, 351, help, TEXT, 1, 82);
        if let RogueQuitPrompt::Retry(reason) = &app.rogue_quit_prompt {
            for (row, line) in crate::wrap(reason, 82).iter().take(3).enumerate() {
                self.text(264, 374 + row * 14, line, GOLD, 1, 82);
            }
        }
    }

    /// Messages, then any prompt or refusal on the next row, as NetHack
    /// shows prompts on its message line.
    fn draw_messages(&mut self, app: &App) {
        let paging = app.role != AccessRole::Spectator;
        let rows = app.messages.shown(paging);
        for (i, row) in rows.iter().enumerate() {
            self.text(24, 6 + i * 20, row, TEXT, 2, crate::messages::WIDTH);
        }
        if let Some(prompt) = app.projectile_prompt() {
            let row = rows.len().min(crate::messages::ROWS);
            self.text(24, 6 + row * 20, &prompt, GOLD, 2, crate::messages::WIDTH);
            if let Some(notice) = app.quiver_notice() {
                self.text(24, 26 + row * 20, notice, TEXT, 2, crate::messages::WIDTH);
            } else if let Some(terms) = app
                .weapon_confirmation
                .as_ref()
                .and_then(|preview| preview.terms())
            {
                let mut costs = Vec::new();
                if let Some(cost) = &terms.cost {
                    tor_client_common::combat_diagnostics::cost_lines(&mut costs, cost);
                }
                let timing = format!(
                    "Aim: {} ticks. Recover: {} ticks.",
                    terms.preparation, terms.recovery
                );
                let detail = if costs.is_empty() {
                    timing
                } else {
                    format!("{timing} {}", costs.join(" "))
                };
                self.text(24, 26 + row * 20, &detail, MUTED, 1, 140);
            }
            return;
        }
        // A bare acknowledgement says nothing the player needs.
        if !app.busy && !app.status.is_empty() && app.status != "Done." && !app.messages.more() {
            self.text(
                24,
                6 + rows.len().min(crate::messages::ROWS) * 20,
                &app.status,
                GOLD,
                2,
                crate::messages::WIDTH,
            );
        }
    }

    fn draw_map(&mut self, app: &App, state: &tor_client_common::ClientState) {
        let (o, tiles) = presented_map(app, state);
        let cursor = app
            .projectile_cursor()
            .map(|(position, band)| {
                use crate::model::AimBand;
                let color = match band {
                    AimBand::Short => ACCENT,
                    AimBand::Long => GOLD,
                    AimBand::Origin | AimBand::Outside | AimBand::Hidden => DANGER,
                };
                (position, color)
            })
            .or_else(|| {
                app.travel_cursor
                    .or(app.look_cursor)
                    .map(|position| (position, GOLD))
            });
        let target = app
            .attack_targets
            .get(app.selected)
            .map(|actor| (actor.position.x, actor.position.y));
        // Another plane's echo fills only columns this plane leaves empty.
        let occupied: std::collections::BTreeSet<_> = tiles
            .iter()
            .map(|tile| (tile.position.x, tile.position.y))
            .collect();
        for echo in map::echo_tiles(o, &occupied) {
            let x = echo.center.0 - map::STEP / 2;
            let y = echo.center.1 - map::STEP / 2;
            self.rect(x, y, map::STEP - 1, map::STEP - 1, 0x10141a);
            self.text(x + 1, y + 1, &echo.glyph.to_string(), echo.color, 2, 1);
        }
        for tile in tiles.iter() {
            let column = (tile.position.x, tile.position.y);
            let selected = cursor
                .filter(|(c, _)| (c.x, c.y) == column)
                .map(|(_, color)| color);
            let x = tile.center.0 - tile.step / 2;
            let y = tile.center.1 - tile.step / 2;
            self.rect(
                x,
                y,
                tile.step - 1,
                tile.step - 1,
                if let Some(color) = selected {
                    color
                } else if tile.remembered {
                    0x151a20
                } else if tile.kind == Kind::Player {
                    0x203f41
                } else {
                    0x182430
                },
            );
            self.text(
                x + 1,
                y + 1,
                &tile.glyph.to_string(),
                if selected.is_some() { BG } else { tile.color },
                2,
                1,
            );
            if target == Some(column) && tile.kind == Kind::Creature {
                self.outline(x, y, tile.step, tile.step, DANGER);
            }
        }
        // Temporary glyphs overlay the freshly rebuilt map, never its memory.
        for effect in effect_glyphs(app, o) {
            if let Some((cx, cy)) = map::cell_center(o, effect.position) {
                let x = cx - map::STEP / 2;
                let y = cy - map::STEP / 2;
                self.rect(x, y, map::STEP - 1, map::STEP - 1, 0x182430);
                self.text(x + 1, y + 1, &effect.glyph.to_string(), effect.color, 2, 1);
            }
        }
        // A cursor over an unknown column is still shown.
        if let Some((position, color)) = cursor {
            if let Some((cx, cy)) = map::cell_center(o, position) {
                self.outline(
                    cx - map::STEP / 2,
                    cy - map::STEP / 2,
                    map::STEP,
                    map::STEP,
                    color,
                );
            }
        }
    }

    /// Three status rows, an optional objective, and the key hint.
    fn draw_status(&mut self, app: &App) {
        if let Some(state) = &app.state {
            // Preserve readable 16-pixel glyphs. Lower-priority whole fields
            // yield to health, warnings, gold and resources rather than shrinking.
            let scale = 2;
            let columns = (WIDTH.saturating_sub(48)) / (8 * scale);
            use tor_client_common::status::{hunger_warning, HungerWarning};
            let warning = hunger_warning(&state.state().observation);
            for (row, line) in crate::status_lines_at_width(app, state, columns)
                .iter()
                .enumerate()
            {
                let y = 696 + row * 20;
                self.text(24, y, line, TEXT, scale, columns);
                if let Some(warning) = warning.filter(|_| row != 0) {
                    let label = warning.label();
                    let at = line.match_indices(label).find_map(|(at, _)| {
                        (line[..at]
                            .chars()
                            .next_back()
                            .is_none_or(char::is_whitespace)
                            && line[at + label.len()..]
                                .chars()
                                .next()
                                .is_none_or(char::is_whitespace))
                        .then(|| line[..at].chars().count())
                    });
                    if let Some(column) = at {
                        let color = match warning {
                            HungerWarning::Starving => GOLD,
                            HungerWarning::Fainting => DANGER,
                        };
                        self.text(
                            24 + column * 8 * scale,
                            y,
                            label,
                            color,
                            scale,
                            columns - column,
                        );
                    }
                }
            }
        }
        let hint = if app.role == AccessRole::Spectator {
            "READ-ONLY   ? help   # commands   ^P messages   F2 history   F5 places   S close"
                .into()
        } else {
            app.intention_hint().unwrap_or_else(|| HINT.into())
        };
        let objective = app.state.as_ref().and_then(crate::objective_line);
        if let Some(goal) = objective {
            self.text(24, 756, &goal, ACCENT, 1, 146);
            self.text(24, 767, &hint, MUTED, 1, 146);
        } else {
            self.text(24, 760, &hint, MUTED, 1, 146);
        }
        self.text(
            24,
            778,
            &crate::control_label(app),
            if app.busy { GOLD } else { ACCENT },
            1,
            60,
        );
    }

    /// Draw open screens and prompts over the map, in stacking order: later
    /// overlays draw over earlier ones.
    fn draw_screens(&mut self, app: &App) {
        if app.command_line.is_some() {
            return self.draw_command_line(app);
        }
        if app.charts_open {
            return self.draw_charts(app);
        }
        self.draw_end_summary(app);
        self.draw_wizard_editor(app);
        self.draw_note_editor(app);
        self.draw_door_prompt(app);
        self.draw_zap_prompt(app);
        self.draw_item_picker(app);
        self.draw_inventory(app);
        self.draw_message_log(app);
        self.draw_discoveries(app);
        self.draw_help(app);
        self.draw_auto_pickup(app);
        self.draw_stats(app);
        self.draw_ability_choices(app);
        self.draw_hold_choices(app);
        self.draw_advancement(app);
        self.draw_supplies(app);
        self.draw_projectile_menu(app);
        self.draw_weapon_preview(app);
        self.draw_weapon_choices(app);
        self.draw_places(app);
        self.draw_history(app);
        self.draw_identification(app);
    }

    /// The extended-command picker; it hides every other overlay.
    fn draw_command_line(&mut self, app: &App) {
        if let Some(line) = &app.command_line {
            self.screen(
                "EXTENDED COMMANDS",
                "Type to filter   UP/DOWN selects   ENTER chooses   ESC cancels",
            );
            let rows = app.command_rows();
            let start = app.command_selected.saturating_sub(19);
            for (index, row) in rows.iter().skip(start).take(20).enumerate() {
                self.text(
                    72,
                    152 + index * 24,
                    row,
                    if start + index == app.command_selected {
                        GOLD
                    } else {
                        TEXT
                    },
                    1,
                    105,
                );
            }
            if rows.is_empty() {
                self.text(72, 152, "No supported command matches.", MUTED, 2, 65);
            }
            self.text(72, 662, &format!("# {line}"), GOLD, 2, 65);
        }
    }

    /// Read-only detection charts; they hide every other overlay.
    fn draw_charts(&mut self, app: &App) {
        if app.charts_open {
            self.screen(
                "DETECTION CHARTS — READ ONLY",
                "UP/DOWN choose or scroll   ENTER load   TAB catalog   PgUp/PgDn rows   ESC closes",
            );
            let rows = app.chart_viewport_lines();
            let row_step = 528 / rows;
            for (i, line) in app
                .chart_lines()
                .iter()
                .skip(app.chart_scroll)
                .take(rows)
                .enumerate()
            {
                self.text(72, 156 + i * row_step, line, TEXT, 1, 96);
            }
        }
    }

    /// The death or victory summary until it is dismissed.
    fn draw_end_summary(&mut self, app: &App) {
        if let Some(state) = &app.state {
            let combat = state.state().observation.combat.as_ref();
            if let Some(combat) = combat.filter(|c| c.terminal && !app.end_dismissed) {
                if app.rogue_quit_prompt.visible() {
                    return;
                }
                if let Some((title, lines)) = app.rogue_detail_visible() {
                    self.panel(138, 150, 924, 490);
                    self.text(166, 178, title, ACCENT, 2, 66);
                    for (row, line) in lines.iter().enumerate() {
                        self.text(166, 229 + row * 18, line, TEXT, 1, 100);
                    }
                    self.text(
                        166,
                        608,
                        "Tab: switch report   Up/Down: scroll   PgUp/PgDn: pages   Enter: close",
                        MUTED,
                        1,
                        100,
                    );
                    return;
                }
                self.panel(220, 250, 760, 200);
                self.text(
                    252,
                    276,
                    if app.rogue_quit_prompt == crate::RogueQuitPrompt::Finished {
                        "RUN ABANDONED"
                    } else if combat.dead {
                        "YOU DIED"
                    } else if app.rogue_scoring_available {
                        "RUN ENDED"
                    } else {
                        "VICTORY"
                    },
                    if combat.dead { DANGER } else { GOLD },
                    3,
                    20,
                );
                if app.rogue_scoring_available {
                    for (row, line) in app.rogue_summary_lines().iter().enumerate() {
                        self.text(252, 320 + row * 18, line, TEXT, 1, 84);
                    }
                } else {
                    for (i, line) in crate::end_summary(state).iter().enumerate() {
                        self.text(252, 320 + i * 22, line, TEXT, 2, 44);
                    }
                }
                self.text(
                    252,
                    424,
                    if app.rogue_summary_available() {
                        "Tab: inventory and kills   Enter: close   S: save and close"
                    } else {
                        "Enter closes this   ^P messages   F2 history   S saves/closes"
                    },
                    MUTED,
                    1,
                    80,
                );
            }
        }
    }

    fn draw_wizard_editor(&mut self, app: &App) {
        if let Some(draft) = &app.wizard_command {
            self.panel(60, 180, 1080, 424);
            self.text(84, 206, "WIZARD COMMAND", ACCENT, 2, 60);
            self.text(84, 240, "ENTER send   ESC cancel", MUTED, 1, 80);
            self.text(
                84,
                260,
                "creature inspect <actor>   arena pause|resume|step",
                MUTED,
                1,
                80,
            );
            let lines = crate::wrap(draft, 64);
            let start = lines.len().saturating_sub(10);
            for (i, line) in lines.iter().skip(start).enumerate() {
                self.text(84, 290 + i * 26, line, TEXT, 2, 64);
            }
        }
    }

    fn draw_note_editor(&mut self, app: &App) {
        if let Some(draft) = &app.note {
            self.panel(60, 180, 1080, 424);
            self.text(
                84,
                206,
                &format!(
                    "{} / {:?}",
                    if draft.report {
                        "PLAY TEST REPORT"
                    } else {
                        "NEW NOTE"
                    },
                    draft.audience
                ),
                ACCENT,
                2,
                60,
            );
            self.text(
                84,
                240,
                "Arrows edit   Shift+Enter new line   Tab audience   Enter save   Esc cancel",
                MUTED,
                1,
                80,
            );
            for (i, line) in draft.editor.visible_lines().enumerate() {
                self.text(
                    84,
                    274 + i * 26,
                    line,
                    TEXT,
                    2,
                    crate::note_editor::EDITOR_COLUMNS,
                );
            }
            let (row, column) = draft.editor.caret();
            self.rect(
                84 + column * 16,
                274 + (row - draft.editor.first_row()) * 26 + 18,
                14,
                2,
                ACCENT,
            );
        }
    }

    fn draw_door_prompt(&mut self, app: &App) {
        if let Some(open) = app.door_direction {
            self.panel(160, 176, 880, 160);
            self.text(
                188,
                204,
                if open {
                    "OPEN IN WHICH DIRECTION?"
                } else {
                    "CLOSE IN WHICH DIRECTION?"
                },
                ACCENT,
                2,
                50,
            );
            self.text(188, 250, "hjklyubn or arrow keys", TEXT, 2, 50);
            self.text(188, 292, "Esc cancels without taking a turn", MUTED, 1, 80);
        }
    }

    fn draw_zap_prompt(&mut self, app: &App) {
        if app.zap_item().is_some() {
            self.panel(160, 176, 880, 160);
            self.text(188, 204, "ZAP IN WHICH DIRECTION?", ACCENT, 2, 50);
            self.text(188, 250, "hjklyubn, arrows, or < >", TEXT, 2, 50);
            self.text(188, 292, "Esc cancels without taking a turn", MUTED, 1, 80);
        }
    }

    fn draw_item_picker(&mut self, app: &App) {
        if !app.pickup.is_empty() {
            self.panel(160, 150, 880, 480);
            let title = match app.item_operation {
                Some(operation) => format!("WHAT DO YOU WANT TO {}?", operation.verb()),
                None if app.applying => "WHAT LIGHT DO YOU WANT TO APPLY?".into(),
                None if app.dropping => "WHAT DO YOU WANT TO DROP?".into(),
                None => "WHAT DO YOU WANT TO PICK UP?".into(),
            };
            self.text(188, 176, &title.to_uppercase(), ACCENT, 2, 50);
            self.text(
                188,
                208,
                &if app.item_operation.is_some() || app.applying {
                    "letter or UP/DOWN + ENTER chooses   ESC cancels".to_owned()
                } else {
                    format!(
                        "SPACE marks  TAB marks all  ENTER confirms  ESC cancels  Count: {}",
                        if app.quantity.is_empty() {
                            "all"
                        } else {
                            &app.quantity
                        }
                    )
                },
                MUTED,
                1,
                100,
            );
            let (page, range) = app.item_picker_page();
            let count = app.transfer_mark_count();
            let caption = if count == 0 {
                format!("{page}   </> pages")
            } else {
                format!("{page}   </> pages   {count} marked")
            };
            self.text(188, 224, &caption, MUTED, 1, 100);
            for (i, row) in app
                .item_rows()
                .iter()
                .enumerate()
                .skip(range.start)
                .take(range.len())
            {
                self.text(
                    188,
                    244 + (i - range.start) * 32,
                    row,
                    if i == app.selected { GOLD } else { TEXT },
                    2,
                    50,
                );
            }
        }
    }

    fn draw_inventory(&mut self, app: &App) {
        if !app.inventory_open {
            return;
        }
        if let Some(lines) = app.inventory_detail_lines() {
            self.screen(
                "ITEM DETAILS",
                "UP/DOWN scroll   PGUP/PGDN page   ENTER or ESC returns",
            );
            for (index, line) in lines.iter().enumerate() {
                self.text(
                    72,
                    156 + index * 22,
                    line,
                    TEXT,
                    2,
                    crate::item_pages::DETAIL_WIDTH,
                );
            }
            return;
        }
        let (page, highlighted, entries) = app.inventory_list();
        self.screen(
            "INVENTORY",
            &format!(
                "{page}   </> pages   UP/DOWN select   ENTER details   ESC closes   {}",
                app.secondary_weapon_hint()
            ),
        );
        if entries.is_empty() {
            self.text(72, 156, "You are not carrying anything.", TEXT, 2, 60);
        }
        for (index, entry) in entries.iter().enumerate() {
            let y = 156 + index * 22;
            if highlighted == Some(index) {
                self.text(56, y, ">", GOLD, 2, 1);
            }
            self.text(
                72,
                y,
                &entry.long(),
                if entry.equipped.is_some() {
                    ACCENT
                } else {
                    TEXT
                },
                2,
                64,
            );
            // Preserve equipped/name styling while the glyph shares its asset
            // colour with the map.
            self.text(136, y, &entry.glyph.to_string(), entry.color, 2, 1);
        }
    }

    fn draw_message_log(&mut self, app: &App) {
        if let Some(scroll) = app.message_log {
            self.screen(
                "MESSAGES",
                "UP/DOWN scroll   PGUP/PGDN page   ESC closes   (newest at the bottom)",
            );
            let rows = app.messages.history_rows(crate::messages::WIDTH);
            let end = rows.len().saturating_sub(scroll);
            let start = end.saturating_sub(crate::MESSAGE_LOG_ROWS);
            if rows.is_empty() {
                self.text(72, 156, "No messages yet.", MUTED, 2, 60);
            }
            for (i, row) in rows[start..end].iter().enumerate() {
                self.text(72, 152 + i * 22, row, TEXT, 2, crate::messages::WIDTH);
            }
        }
    }

    fn draw_discoveries(&mut self, app: &App) {
        if let Some(rows) = &app.discovery_rows {
            self.screen("DISCOVERIES", "UP/DOWN scroll   ESC closes");
            if rows.is_empty() {
                self.text(72, 152, "No item appearances identified yet.", TEXT, 2, 66);
            }
            for (i, row) in rows
                .iter()
                .skip(app.discovery_scroll)
                .take(crate::DISCOVERY_ROWS)
                .enumerate()
            {
                self.text(72, 152 + i * 22, row, TEXT, 2, 66);
            }
        }
    }

    fn draw_auto_pickup(&mut self, app: &App) {
        let Some(menu) = &app.pickup_options else {
            return;
        };
        self.screen(
            if app.auto_pickup_on {
                "AUTO-PICKUP   /   ON"
            } else {
                "AUTO-PICKUP   /   OFF"
            },
            "UP/DOWN select    SPACE toggle    TAB all/no classes    ENTER apply    ESC cancel",
        );
        for (index, (label, checked)) in menu.rows().enumerate() {
            let focus = index == menu.selected;
            let line = format!(
                "{} [{}]  {label}",
                if focus { ">" } else { " " },
                if checked { "x" } else { " " }
            );
            self.text(
                72,
                158 + index * 29,
                &line,
                if focus { GOLD } else { TEXT },
                2,
                66,
            );
        }
        let message = if menu.draft.categories.is_empty() && !menu.draft.recover_own {
            "ENTER turns auto-pickup off. Previous filters are kept."
        } else {
            "ENTER enables these filters. Use @ during play to pause."
        };
        self.text(72, 620, message, ACCENT, 2, 66);
        self.text(
            72,
            658,
            "Changing settings is free. Picking up items takes time.",
            MUTED,
            2,
            66,
        );
    }

    fn draw_help(&mut self, app: &App) {
        if let Some(page) = app.help_page {
            self.screen(page.title(), "LEFT / RIGHT change page    ESC or ? closes");
            if let Some(label) = app.paused_action_label() {
                self.text(72, 138, &label, GOLD, 1, 128);
            }
            for (i, line) in page.rows().iter().enumerate() {
                self.text(72, 150 + i * 26, line, TEXT, 2, 66);
            }
        }
    }

    fn draw_stats(&mut self, app: &App) {
        if app.stats_open {
            self.screen(
                app.stats_title(),
                "UP/DOWN scroll   PGUP/PGDN page   ESC or CTRL-X closes",
            );
            let rows = app.stats_rows();
            let start = app
                .stats_scroll
                .min(rows.len().saturating_sub(crate::STATS_ROWS));
            for (i, row) in rows.iter().skip(start).take(crate::STATS_ROWS).enumerate() {
                self.text(72, 152 + i * 22, row, TEXT, 2, crate::STATS_WIDTH);
            }
        }
    }

    fn draw_ability_choices(&mut self, app: &App) {
        if !app.ability_choices.is_empty() {
            self.screen(
                "ABILITIES",
                if app.weapon_selection_available() {
                    "UP/DOWN selects   TAB weapon   ENTER selects/uses   ESC cancels"
                } else {
                    "UP/DOWN selects   ENTER selects/uses   ESC cancels"
                },
            );
            for (i, ability) in app.ability_choices.iter().enumerate() {
                self.text(
                    72,
                    156 + i * 26,
                    &format!(
                        "{} {}",
                        if i == app.selected { ">" } else { " " },
                        tor_client_common::abilities::ability_label(ability)
                    ),
                    if i == app.selected { GOLD } else { TEXT },
                    2,
                    65,
                );
            }
        }
    }

    fn draw_hold_choices(&mut self, app: &App) {
        if !app.hold_choices.is_empty() {
            self.screen(
                "ESCAPE A HOLD",
                "UP/DOWN selects   ENTER escapes   ESC or F11 cancels",
            );
            let start = app.selected.saturating_sub(crate::STATS_ROWS - 1);
            for (index, choice) in app
                .hold_choices
                .iter()
                .enumerate()
                .skip(start)
                .take(crate::STATS_ROWS)
            {
                self.text(
                    72,
                    156 + (index - start) * 22,
                    &format!(
                        "{} {}. {}",
                        if index == app.selected { ">" } else { " " },
                        index + 1,
                        choice.label
                    ),
                    if index == app.selected { GOLD } else { TEXT },
                    2,
                    crate::STATS_WIDTH,
                );
            }
        }
    }

    fn draw_advancement(&mut self, app: &App) {
        if app.advancement_open {
            self.screen(
                "ADVANCEMENT",
                "UP/DOWN scroll   PGUP/PGDN previous/next   ESC closes",
            );
            for (i, row) in app
                .advancement_rows()
                .iter()
                .skip(app.advancement_scroll)
                .take(crate::ADVANCEMENT_ROWS)
                .enumerate()
            {
                self.text(72, 152 + i * 22, row, TEXT, 2, crate::STATS_WIDTH);
            }
            for (i, row) in tor_client_common::advancement::HELP.lines().enumerate() {
                self.text(72, 518 + i * 19, row, MUTED, 1, 105);
            }
            let tail: String = app
                .advancement_command
                .chars()
                .rev()
                .take(63)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            self.text(72, 668, &format!("> {tail}"), GOLD, 2, 65);
        }
    }

    fn draw_supplies(&mut self, app: &App) {
        if app.supply_selection.is_some() {
            self.screen(
                "SUPPLIES",
                "UP/DOWN selects   SPACE toggles exact items   ENTER uses   ESC cancels",
            );
            let rows = app.supply_rows();
            let start = app.selected.saturating_sub(12);
            for (index, row) in rows.iter().skip(start).take(15).enumerate() {
                self.text(72, 152 + index * 26, row, TEXT, 2, 70);
            }
        }
    }

    fn draw_projectile_menu(&mut self, app: &App) {
        if let Some(menu) = app
            .projectile_selection
            .as_ref()
            .filter(|menu| menu.delivery().is_none())
        {
            self.screen(
                &menu.title(),
                "UP/DOWN selects   ENTER chooses   LEFT/RIGHT pages   ESC cancels",
            );
            let rows = app.projectile_rows();
            let start = app.selected.saturating_sub(12);
            for (index, row) in rows.iter().skip(start).take(18).enumerate() {
                self.text(72, 152 + index * 26, row, TEXT, 2, 70);
            }
        }
    }

    fn draw_weapon_preview(&mut self, app: &App) {
        if app.weapon_confirmation.is_some() && app.projectile_prompt().is_none() {
            self.screen(
                "EXACT WEAPON ACTION PREVIEW",
                "ENTER commits after reply   ESC cancels",
            );
            let mut line = 0;
            for row in app.weapon_preview_rows() {
                for chunk in row.chars().collect::<Vec<_>>().chunks(65) {
                    self.text(
                        72,
                        152 + line * 24,
                        &chunk.iter().collect::<String>(),
                        TEXT,
                        2,
                        65,
                    );
                    line += 1;
                }
            }
        }
    }

    fn draw_weapon_choices(&mut self, app: &App) {
        if app.weapon_selection.is_some() {
            self.screen(
                "WEAPON FOR THIS ACTION",
                "UP/DOWN selects   ENTER chooses   ESC keeps previous choice",
            );
            let rows = app.weapon_rows();
            let start = app.selected.saturating_sub(12);
            for (index, row) in rows.iter().skip(start).take(15).enumerate() {
                self.text(72, 152 + index * 26, row, TEXT, 2, 70);
            }
        }
    }

    fn draw_places(&mut self, app: &App) {
        if app.places_open {
            self.screen(
                "REMEMBERED PLACES",
                "UP/DOWN select   ENTER rename   ESC close. Names are personal mnemonics.",
            );
            if let Some(state) = &app.state {
                let observation = &state.state().observation;
                let start = app.place_selected.saturating_sub(12);
                for (i, place) in observation.places.iter().enumerate().skip(start).take(15) {
                    let visible = observation
                        .visible_cells
                        .iter()
                        .any(|c| c.key == place.key && !c.wall);
                    self.text(
                        72,
                        156 + (i - start) * 26,
                        &format!(
                            "{} {} ({})",
                            if i == app.place_selected { ">" } else { " " },
                            place.name,
                            if visible { "in sight" } else { "remembered" }
                        ),
                        if i == app.place_selected { GOLD } else { TEXT },
                        2,
                        66,
                    );
                }
                if observation.places.is_empty() {
                    self.text(72, 156, "No places discovered yet.", TEXT, 2, 66);
                }
            }
            if let Some(name) = &app.place_name {
                self.text(
                    72,
                    625,
                    "New name (ENTER saves, ESC cancels):",
                    ACCENT,
                    2,
                    66,
                );
                for (i, line) in crate::wrap(name, 66).iter().take(2).enumerate() {
                    self.text(72, 655 + i * 26, line, TEXT, 2, 66);
                }
            }
        }
    }

    fn draw_history(&mut self, app: &App) {
        if let Some(page) = &app.history_page {
            self.screen(
                "HISTORY",
                "UP/DOWN scroll  PGUP older page  PGDN live view  ESC close",
            );
            for (i, line) in history_lines(&page.entries)
                .iter()
                .skip(app.history_scroll)
                .take(crate::HISTORY_ROWS)
                .enumerate()
            {
                self.text(72, 152 + i * 24, line, TEXT, 2, 66);
            }
            if page.entries.is_empty() {
                self.text(72, 156, "No history entries yet.", MUTED, 2, 60);
            }
        }
    }

    fn draw_identification(&mut self, app: &App) {
        if let Some(choice) = app.identification_choice() {
            self.screen(
                &format!(
                    "IDENTIFY: {}",
                    choice
                        .classes
                        .iter()
                        .map(|class| format!("{class:?}"))
                        .collect::<Vec<_>>()
                        .join(" / ")
                )
                .to_uppercase(),
                "letter or UP/DOWN + ENTER chooses   ESC aborts the paid choice",
            );
            let rows = app.identification_rows();
            if let Some(message) = app.identification_empty_message() {
                self.text(72, 156, &message, TEXT, 2, 65);
            }
            let start = app
                .identification_selected
                .saturating_sub(crate::STATS_ROWS - 1);
            for (index, row) in rows.iter().enumerate().skip(start).take(crate::STATS_ROWS) {
                self.text(
                    72,
                    156 + (index - start) * 22,
                    row,
                    if index == app.identification_selected {
                        GOLD
                    } else {
                        TEXT
                    },
                    2,
                    crate::STATS_WIDTH,
                );
            }
        }
    }
}

/// Shared letterboxed rectangle for both software pixels and mouse hit testing.
pub struct AspectViewport {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

impl AspectViewport {
    pub fn fit(width: usize, height: usize) -> Option<Self> {
        // Compare ratios without overflowing window pixel dimensions.
        let (w, h) = (width as u128, height as u128);
        let (logical_w, logical_h) = (WIDTH as u128, HEIGHT as u128);
        let (scaled_width, scaled_height) = if w * logical_h <= h * logical_w {
            (width, (w * logical_h / logical_w) as usize)
        } else {
            ((h * logical_w / logical_h) as usize, height)
        };
        (scaled_width > 0 && scaled_height > 0).then_some(Self {
            x: (width - scaled_width) / 2,
            y: (height - scaled_height) / 2,
            width: scaled_width,
            height: scaled_height,
        })
    }

    pub fn logical(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let x = x - self.x as f64;
        let y = y - self.y as f64;
        (x >= 0.0 && y >= 0.0 && x < self.width as f64 && y < self.height as f64).then(|| {
            (
                (x * WIDTH as f64 / self.width as f64) as usize,
                (y * HEIGHT as f64 / self.height as f64) as usize,
            )
        })
    }

    pub fn copy_to(&self, source: &[u32], target: &mut [u32], stride: usize) {
        if self.x == 0
            && self.y == 0
            && self.width == WIDTH
            && self.height == HEIGHT
            && target.len() == source.len()
        {
            target.copy_from_slice(source);
            return;
        }
        target.fill(0);
        for y in 0..self.height {
            let start = (self.y + y) * stride + self.x;
            let source_start = y * HEIGHT / self.height * WIDTH;
            for (x, pixel) in target[start..start + self.width].iter_mut().enumerate() {
                *pixel = source[source_start + x * WIDTH / self.width];
            }
        }
    }
}

/// Convert native mouse pixels through the same fit used for rendering.
pub fn logical_mouse(x: f32, y: f32, width: usize, height: usize) -> Option<(usize, usize)> {
    AspectViewport::fit(width, height)?.logical(f64::from(x), f64::from(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_shares_one_aspect_fit_between_pixels_and_clicks() {
        let view = AspectViewport::fit(800, 800).unwrap();
        assert_eq!(
            (view.x, view.y, view.width, view.height),
            (0, 133, 800, 533)
        );
        assert_eq!(view.logical(0.0, 132.0), None);
        assert_eq!(view.logical(0.0, 133.0), Some((0, 0)));
        assert_eq!(view.logical(799.0, 665.0), Some((1198, 798)));
        assert_eq!(view.logical(100.0, 666.0), None);
        let source = (0..(WIDTH * HEIGHT) as u32).collect::<Vec<_>>();
        let mut target = vec![u32::MAX; 800 * 800];
        view.copy_to(&source, &mut target, 800);
        assert_eq!(target[132 * 800 + 111], 0);
        let (x, y) = view.logical(111.0, 456.0).unwrap();
        assert_eq!(target[456 * 800 + 111], source[y * WIDTH + x]);
    }
}
#[cfg(test)]
mod borrowed_map_tests {
    use super::*;
    use tor_client_common::{MapCell, RememberedCell};
    use tor_protocol::{ItemClass, MapItemAppearance, Position, RememberedMapCell};

    fn position(x: i32, z: i32) -> Position {
        Position { x, y: 0, z }
    }
    fn cell(x: i32, z: i32) -> RememberedMapCell {
        RememberedMapCell {
            object_presentation: None,
            key: format!("cell-{x}-{z}"),
            position: position(x, z),
            wall: false,
            material: "retained stone description".into(),
            asset: None,
            place_hint: false,
            stairs_up: false,
            stairs_down: false,
            door: None,
            trap: None,
            ground_items: vec![],
        }
    }
    fn record(appearance: RememberedMapCell) -> RememberedCell {
        RememberedCell {
            appearance,
            last_seen_tick: Some(1),
            last_seen_revision: Some(1),
        }
    }
    fn pile(class: ItemClass) -> MapItemAppearance {
        MapItemAppearance {
            knowledge: Default::default(),
            last_known_charges: None,
            presentation: None,
            class,
            name: "remembered object".into(),
            description: "long retained description".into(),
            appearance: "remembered object".into(),
            identified: false,
            quantity: 1,
            asset: None,
        }
    }

    #[test]
    fn retained_map_occurrences_borrow_original_payload_storage() {
        let mut appearance = cell(90, 7);
        appearance.ground_items.push(pile(ItemClass::Potion));
        appearance.ground_items[0].presentation = Some(tor_protocol::ObjectPresentation {
            name: "retained false stairs".into(),
            asset: None,
            kind: tor_protocol::ObjectPresentationKind::Stairs,
        });
        appearance.stairs_down = true;
        appearance.ground_items[0].name = "object".into();
        appearance.ground_items[0].appearance = "object".into();
        appearance.ground_items[0].description.clear();
        appearance.object_presentation = Some(tor_protocol::ObjectPresentation {
            name: "retained false potion".into(),
            asset: None,
            kind: tor_protocol::ObjectPresentationKind::Item {
                class: ItemClass::Potion,
            },
        });
        let saved = record(appearance);
        let prepared = prepare_appearances(
            [
                MapCell {
                    position: position(2, 0),
                    cell: &saved,
                },
                MapCell {
                    position: position(4, 1),
                    cell: &saved,
                },
            ]
            .into_iter(),
            &[],
        );
        assert_eq!(
            prepared.iter().map(|row| row.position).collect::<Vec<_>>(),
            [position(2, 0), position(4, 1)]
        );
        for row in &prepared {
            assert!(std::ptr::eq(row.appearance, &saved.appearance));
            assert_eq!(row.material.as_ptr(), saved.material.as_ptr());
            assert_eq!(row.ground_items.as_ptr(), saved.ground_items.as_ptr());
            assert_eq!(
                row.object_presentation.as_ref().unwrap().name.as_ptr(),
                saved.object_presentation.as_ref().unwrap().name.as_ptr()
            );
            assert_eq!(
                row.ground_items[0]
                    .presentation
                    .as_ref()
                    .unwrap()
                    .name
                    .as_ptr(),
                saved.ground_items[0]
                    .presentation
                    .as_ref()
                    .unwrap()
                    .name
                    .as_ptr()
            );
        }
    }

    #[test]
    fn positioned_merge_preserves_materialized_tiles_heights_order_and_current_overlays() {
        let mut o = tor_client_common::test_support::observation();
        o.visible_actors.clear();
        let mut lower = cell(90, 7);
        lower.ground_items.push(pile(ItemClass::Potion));
        let mut stairs = cell(91, 7);
        stairs.stairs_up = true;
        let mut wall = cell(92, 7);
        wall.wall = true;
        let saved = [
            record(lower),
            record(stairs),
            record(wall),
            record(cell(93, 7)),
        ];
        let memory = [
            MapCell {
                position: position(0, 0),
                cell: &saved[2],
            },
            MapCell {
                position: position(1, -1),
                cell: &saved[0],
            },
            MapCell {
                position: position(2, 0),
                cell: &saved[1],
            },
            MapCell {
                position: position(3, 0),
                cell: &saved[2],
            },
            MapCell {
                position: position(3, 1),
                cell: &saved[3],
            },
            MapCell {
                position: position(4, 1),
                cell: &saved[1],
            },
        ];
        let mut current_item = cell(1, 0);
        current_item.ground_items.push(pile(ItemClass::Wand));
        let current = vec![cell(0, 0), current_item];
        let prepared = prepare_appearances(memory.into_iter(), &current);
        assert!(
            !prepared[0].wall,
            "current disclosure replaces the stale wall at the same occurrence"
        );
        // Independent old materialized merge; each retained occurrence gets its own position.
        let mut old: std::collections::BTreeMap<_, _> = memory
            .into_iter()
            .map(|row| (row.position, row.appearance()))
            .collect();
        for row in &current {
            old.insert(row.position, row.clone());
        }
        let old_materialized: Vec<_> = old.into_values().collect();
        let old: Vec<_> = old_materialized
            .iter()
            .map(|row| map::PositionedAppearance {
                position: row.position,
                appearance: row,
            })
            .collect();
        let is_current = |p| current.iter().any(|row| row.position == p);
        let expected = map::appearance_tiles(&o, &old, &Default::default(), &is_current);
        let actual = map::appearance_tiles(&o, &prepared, &Default::default(), &is_current);
        assert_eq!(actual, expected);
        assert_eq!(
            actual
                .iter()
                .map(|row| (row.position, row.kind, row.glyph, row.remembered))
                .collect::<Vec<_>>(),
            [
                (position(0, 0), Kind::Player, '@', false),
                (position(1, 0), Kind::Item, '!', false),
                (position(2, 0), Kind::StairsUp, '<', true),
                (position(3, 0), Kind::LowWall, '#', true),
                (position(4, 1), Kind::Floor, '.', true),
            ]
        );
        // Current disclosed piles precede even lower retained planes, then creatures win.
        o.ground_items.push(tor_protocol::GroundItemView {
            presentation: None,
            item: tor_protocol::ItemView {
                id: tor_protocol::ItemTarget::from_digest([44; 32]),
                name: "wand".into(),
                class: ItemClass::Wand,
                appearance: "wand".into(),
                identified: false,
                identity: "item.wand.unknown".parse().unwrap(),
                knowledge: Default::default(),
                quantity: 1,
                description: String::new(),
                corpse: None,
                asset: None,
                known_currency: None,
                known_supply: None,
            },
            position: position(1, 0),
            reachable: false,
            supply_reachable: false,
        });
        let overlaid = map::appearance_tiles(&o, &prepared, &Default::default(), &is_current);
        assert_eq!(overlaid[1].glyph, '/');
        o.visible_actors.push(tor_protocol::ActorView {
            airborne: false,
            id: tor_protocol::ActorTarget::from_digest([45; 32]),
            name: "disclosed creature".into(),
            description: String::new(),
            asset: None,
            gender: None,
            appearance_seed: None,
            worn: Vec::new(),
            position: position(1, 0),
        });
        let occupied = map::appearance_tiles(&o, &prepared, &Default::default(), &is_current);
        assert_eq!(occupied[1].kind, Kind::Creature);
        assert_eq!(
            occupied,
            map::appearance_tiles(&o, &old, &Default::default(), &is_current)
        );
    }
}
