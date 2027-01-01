use super::*;
use crate::cast;
use model::{Intent, View};

pub(super) fn verb(intent: &Intent) -> (Icon, &'static str) {
    match intent {
        Intent::Attack(_) => (Icon::Sword, "Attack"),
        Intent::Charge(_) => (Icon::Sword, "Approach"),
        Intent::Fetch(_) => (Icon::Take, "Fetch"),
        Intent::Take(_) => (Icon::Take, "Pick up"),
        Intent::Door(_, true) => (Icon::Door, "Open door"),
        Intent::Door(_, false) => (Icon::Door, "Close door"),
        Intent::Travel(_) => (Icon::Travel, "Go here"),
        Intent::Climb(Direction::Up) => (Icon::Up, "Ascend"),
        Intent::Climb(_) => (Icon::Down, "Descend"),
        Intent::ExamineTrap(_) => (Icon::Look, "Study trap"),
    }
}

fn cell_hint(g: &Game, v: &View, at: Position) -> String {
    use crate::controls::{resolve_tap, Tap};
    let (name, _, intent) = model::describe(v, at);
    let hint = if g.ready
        && g.aim.is_none()
        && v.can_act
        && v.has_control
        && v.picture_current
        && crate::controls::bow_target(v, at).is_some()
    {
        Some(if crate::controls::launch(v, Some(at)).is_ok() {
            "Shoot"
        } else {
            "Can't shoot"
        })
    } else {
        intent
            .as_ref()
            .filter(|_| g.ready && g.aim.is_none() && v.can_act && v.picture_current)
            .and_then(|i| {
                Some(match resolve_tap(v, at, i)? {
                    Tap::ChooseItem => "Choose item",
                    Tap::Send(model::Cmd::Move(_), _) if matches!(i, Intent::Door(..)) => {
                        "Walk through"
                    }
                    Tap::Send(..) => verb(i).1,
                })
            })
    };
    let subject = if let Some(note) = g.board.trap_warning(v, at) {
        format!("{note}   ·   {name}")
    } else {
        name
    };
    match hint.or_else(|| g.board.warning(at)) {
        Some(label) => format!("{subject}    •    {label}"),
        None => subject,
    }
}

/// Reserve can be negative. Never infer hunger thresholds from the number.
pub(super) fn food(v: &View) -> Option<(&'static str, i32, u32)> {
    use tor_protocol::{Hunger, NutritionView};
    let NutritionView::Required {
        reserve,
        maximum,
        hunger,
        fainting,
        ..
    } = v.hud.personal.nutrition?
    else {
        return None;
    };
    let stage = match hunger {
        _ if fainting => "Fainting",
        Hunger::Empty => "Starving",
        Hunger::Weak => "Weak",
        Hunger::Hungry => "Hungry",
        Hunger::Nourished => "Nourished",
    };
    Some((stage, reserve, maximum))
}

fn low_food(v: &View) -> Option<&'static str> {
    use tor_protocol::{Hunger, NutritionView};
    if let Some(warning) = v.hud.hunger_warning {
        return Some(warning.label());
    }
    match v.hud.personal.nutrition {
        Some(NutritionView::Required {
            hunger: Hunger::Weak | Hunger::Hungry,
            ..
        }) => food(v).map(|(stage, ..)| stage),
        _ => None,
    }
}

/// The prompt follows the same selected work as Resume and Stop.
pub(super) fn activity(v: &View, touch: bool) -> Option<String> {
    use model::PersonalAction::*;
    let text = match v.hud.personal.action.as_ref()? {
        Recovering if touch => "Choose Recover to finish your last action.".into(),
        Recovering => "Choose Recover or press Space to finish your last action.".into(),
        action @ (Paused(_) | Preparing(_)) if v.hud.personal.sequence.is_some() => {
            let seq = v.hud.personal.sequence.as_ref()?;
            let verb = if matches!(action, Paused(_)) {
                "Paused"
            } else {
                "Attacking"
            };
            let progress = format!(
                "{verb} · {} of {} strikes · Next in {}",
                seq.completed,
                seq.total,
                details::moments(seq.next_strike_remaining)
            );
            return Some(if v.can_cancel {
                format!(
                    "{progress} · Stopping costs {}",
                    details::moments(seq.cancel_recovery_remaining)
                )
            } else {
                progress
            });
        }
        Paused(what) => format!("Paused   ·   {}", capital(what)),
        Suspended => "Action paused".into(),
        Preparing(what) => return Some(format!("{}…", capital(what))),
        Queued => return Some("Waiting for your turn…".into()),
    };
    if v.can_resume {
        Some(format!("{text}   ·   Choose Resume"))
    } else if v.can_cancel {
        Some(format!("{text}   ·   Choose Stop to cancel"))
    } else {
        Some(text)
    }
}

fn primary(v: &View) -> (Icon, &'static str, Action) {
    use Action::*;
    if !v.has_control {
        return (Icon::Eye, "Look", Look);
    }
    if v.can_resume {
        return (Icon::Play, "Resume", Resume);
    }
    if v.can_cancel {
        return (Icon::Stop, "Stop", Cancel);
    }
    if v.hud.personal.is_recovering() {
        return (Icon::Character, "Hero", Open(Page::Hero));
    }
    match v.holds.as_slice() {
        [] => {}
        [h] => return (Icon::Stop, "Escape", Action::Escape(h.target)),
        _ => return (Icon::Stop, "Escape…", Open(Page::Holds)),
    }
    match crate::controls::nearby_hostiles(v).as_slice() {
        [] => {}
        [a] => return (Icon::Sword, "Attack", Strike(a.position, a.id)),
        _ => return (Icon::Sword, "Attack…", Open(Page::Targets)),
    }
    if v.items.iter().any(|i| i.reachable) {
        return (Icon::Take, "Pick up", Open(Page::Loot));
    }
    if let Some(cell) = v
        .visible
        .iter()
        .find(|c| c.position == v.feet && (c.stairs_up || c.stairs_down))
    {
        return if cell.stairs_up {
            (Icon::Up, "Ascend", Step(Direction::Up))
        } else {
            (Icon::Down, "Descend", Step(Direction::Down))
        };
    }
    if let Some(cell) = v
        .visible
        .iter()
        .find(|c| c.door.as_ref().is_some_and(|d| !d.open && d.reachable))
    {
        return (Icon::Door, "Open", Door(cell.position));
    }
    if low_food(v).is_some() && v.can_act && v.inventory.iter().any(|i| i.edible) {
        return (Icon::Food, "Food", Open(Page::Food));
    }
    if let Some(a) = v.abilities.iter().find(|a| model::is_search_ability(a)) {
        return (Icon::Search, "Search", Ability(a.id.clone()));
    }
    (Icon::Character, "Hero", Open(Page::Hero))
}

/// Adjacent targets are possibilities. Reserve the accent for unfinished
/// work or an urgent need, especially at a stair that leads away from a goal.
fn urgent(action: &Action) -> bool {
    matches!(
        action,
        Action::Resume | Action::Escape(_) | Action::Open(Page::Food)
    )
}

fn filled(r: Rect, balance: u64, max: u64) -> i32 {
    ((r.w - 4) as u128 * balance.min(max) as u128 / max.max(1) as u128) as i32
}

fn bar(c: &mut Canvas, r: Rect, balance: u64, max: u64, color: u32) {
    c.fill(r, 0x060a13);
    let w = filled(r, balance, max);
    let h = r.h - 4;
    c.fill(Rect::new(r.x + 2, r.y + 2, w, h), mix(color, INK, 55));
    c.fill(Rect::new(r.x + 2, r.y + 2, w, h / 2), color);
    c.fill(Rect::new(r.x + 2, r.y + 2, w, 1), mix(color, LIGHT, 114));
}

impl Frame {
    fn weapon_controls(&mut self, g: &Game, v: &View, c: &mut Canvas, top: i32) {
        if !v.has_control || g.aim.is_some() || g.rest.is_some() {
            return;
        }
        if crate::controls::launchers(v).next().is_some() {
            let arrow = v.inventory.iter().find(|i| Some(i.id) == g.loadout.quiver);
            let r = Rect::new(14, top, 135, 50);
            let hot = self.plate(c, r, "Quiver", Action::Quiver, false);
            let art = arrow.map_or_else(
                || icons::icon(Icon::Bow),
                |a| icons::finished(a.model, a.surface),
            );
            c.tile(&art, Rect::new(r.x + 5, r.y + 6, 38, 38));
            c.line(
                r.x + 47,
                r.y + 16,
                "Quiver",
                19,
                if hot { GOLD } else { LIGHT },
                83,
            );
            let level = arrow.map_or_else(|| "Choose".into(), |a| format!("× {}", a.quantity));
            c.line(r.x + 47, r.y + 35, &level, 16, SEA, 83);
        }
        if let Some(other) = v
            .inventory
            .iter()
            .find(|i| Some(i.id) == g.loadout.secondary && i.equipped.is_none())
        {
            let r = Rect::new(154, top, 130, 50);
            let hot = self.plate(c, r, "Swap", Action::SwapWeapons, false);
            c.tile(
                &icons::finished(other.model, other.surface),
                Rect::new(r.x + 4, r.y + 6, 38, 38),
            );
            c.line(
                r.x + 45,
                r.y + 16,
                "Swap",
                19,
                if hot { GOLD } else { LIGHT },
                78,
            );
            c.line(r.x + 45, r.y + 35, &capital(&other.name), 16, MUTED, 78);
        }
    }

    fn health(&mut self, c: &mut Canvas, hp: u64, max: u64, trail: Option<(u64, i32)>) {
        let text = format!("{hp} / {max}");
        let r = Rect::new(100, 48, 170, 14);
        c.tile(&icons::icon(Icon::Heart), Rect::new(97, 19, 27, 27));
        c.line(128, 32, &text, 20, LIGHT, 143);
        bar(c, r, hp, max, 0xda4c53);
        if let Some((before, fraction)) = trail {
            let change = i128::from(hp) - i128::from(before);
            let color = if change < 0 { 0xffac63 } else { SEA };
            let end = filled(r, hp, max);
            let edge = end + (filled(r, before, max) - end) * fraction / 256;
            let w = (edge - end).abs();
            let x = r.x + 2 + end.min(edge);
            c.fill(Rect::new(x, r.y + 2, w, r.h - 4), mix(color, INK, 55));
            c.fill(Rect::new(x, r.y + 2, w, 5), color);
            let label = format!("{change:+}");
            let width = c.measure(&label, 20);
            if c.measure(&text, 20) + 12 + width <= 143 {
                c.line(270 - width, 32, &label, 20, color, width);
                self.health_change = Some(label);
            }
        }
    }

    pub(super) fn field_visible(&self, at: Position) -> bool {
        self.lens
            .is_some_and(|(area, lens)| lens.on_map(area, at) && self.on_board(lens.pixel(at)))
    }

    pub(super) fn field_selection(&self, g: &Game) -> Option<Position> {
        let at = match g.cursor.or(self.highlighted) {
            Some(at) => at,
            // A pointer over uncharted space is not a request to target
            // your own character. Only default to self without a pointer.
            None if self.mouse.is_some() => return None,
            None => g.view.as_ref()?.feet,
        };
        self.field_visible(at).then_some(at)
    }

    // The caption and its button move together. Base the position on the
    // world and controls, never on the current location of the pointer.
    pub(super) fn guidance_rect(
        &self,
        v: &View,
        cursor: Option<Position>,
        lens: Lens,
        normal: Rect,
        ceiling: i32,
    ) -> Option<Rect> {
        let terrain = v
            .visible
            .iter()
            .filter(|t| t.door.is_some() || t.trap.is_some() || t.stairs_up || t.stairs_down)
            .map(|t| t.position);
        let squares = std::iter::once(v.feet)
            .chain(cursor)
            .chain(v.hud.goal_position)
            .chain(v.actors.iter().map(|a| a.position))
            .chain(v.items.iter().map(|i| i.position))
            .chain(terrain);
        let tiles = squares.map(|p| {
            let (x, y) = lens.pixel(p);
            Rect::new(x - lens.size / 2, y - lens.size / 2, lens.size, lens.size)
        });
        let obstacles = self
            .buttons
            .iter()
            .map(|b| b.rect)
            .chain(self.blocked.iter().copied())
            .chain(tiles);
        // Each pass clears at least one obstacle. Moving just past its edge
        // preserves room between the camp marker and the supplies below it.
        let mut r = normal;
        while r.y >= ceiling {
            let top = obstacles
                .clone()
                .filter(|b| {
                    r.x < b.x + b.w && b.x < r.x + r.w && r.y < b.y + b.h && b.y < r.y + r.h
                })
                .map(|b| b.y)
                .min();
            let Some(top) = top else { return Some(r) };
            r.y = top - r.h - 5;
        }
        None
    }

    pub(super) fn field(&mut self, g: &mut Game, c: &mut Canvas, now: u64) {
        let v = g.view.as_deref().expect("the field opens on a picture");
        let mut lens = g.board.lens(v, c, g.field_pan(), tile_size(g, c), now);
        if let Some(at) = g.cursor {
            // Keep the whole tile clear of pools, notices, the zoom strip,
            // two lines of guidance and the pad. Leave mouse hover stationary.
            let top = g.banner(now).map_or(145, |_| 145.max(c.h / 4 + 24));
            let bottom = if g.touch && v.has_control { 201 } else { 164 };
            let inset = Rect::new(0, top, c.w - 72, c.h - top - bottom).inset(lens.size / 2 + 6);
            if inset.w > 0 && inset.h > 0 {
                let (x, y) = lens.pixel(at);
                let dx = x.clamp(inset.x, inset.x + inset.w - 1) - x;
                let dy = y.clamp(inset.y, inset.y + inset.h - 1) - y;
                g.cursor_pan.0 += dx;
                g.cursor_pan.1 += dy;
                lens.x += dx;
                lens.y += dy;
            }
        }
        let screen = Rect::new(0, 0, c.w, c.h);
        self.lens = Some((screen, lens));
        // The floor can scroll several squares under the last click. Let
        // the pickup and objective appear until the player actually points
        // again. Presses still hit-test their own coordinates.
        if !g.ready && g.aim.is_none() {
            self.mouse = None;
        }
        let held = self
            .pressed
            .filter(|_| now.saturating_sub(self.hold_since) >= 90)
            .and_then(|(x, y)| g.board.at(v, lens.xy(x, y)))
            .filter(|at| Some(*at) == self.inspect_at);
        let hovered = self.mouse.and_then(|(x, y)| g.board.at(v, lens.xy(x, y)));
        // A deliberate press takes precedence for its duration only. A
        // passing mouse does not take over a keyboard or pad selection.
        let target = held.or(g.cursor).or(hovered);
        self.highlighted = target;
        let fetching = g.fetch.as_ref().and_then(|plan| plan.target(v));
        let mark = fetching.map(|i| i.position).or(target);
        g.board.draw(v, c, lens, now, mark, g.aim.is_some());
        if g.finished() {
            self.review_controls(g, c);
            return;
        }
        for i in 0..50 {
            let t = (50 - i) as u32 * 2;
            c.tint(Rect::new(0, i, c.w, 1), INK, t);
            c.tint(Rect::new(0, c.h - i - 1, c.w, 1), INK, t);
        }

        let stats = Rect::new(14, 14, 270, 87);
        let over = self.add(stats, "Character", Action::Open(Page::Hero));
        c.panel(stats, if over { LIGHT } else { 0x947756 }, 0x111d2b);
        let portrait = Rect::new(21, 22, 70, 70);
        c.panel(portrait, 0x65776d, 0x19333c);
        if let Some(a) = v.actors.iter().find(|a| a.is_self) {
            c.tile(&cast::actor(a, (now / 460) as u8), portrait.inset(3))
        } else {
            c.tile(&icons::icon(Icon::Skull), portrait.inset(9))
        }
        if let Some((hp, max)) = v.hp {
            self.health(c, hp, max, g.board.health_trail());
        } else {
            c.line(101, 43, "Adventurer", 24, LIGHT, 168)
        }
        let warning = low_food(v)
            .map(|name| (Icon::Food, name, ROSE))
            .or_else(|| {
                v.hud
                    .personal
                    .active_condition()
                    .map(|name| (Icon::Eye, name, GOLD))
            });
        if let Some((icon, label, color)) = warning {
            c.tile(&icons::icon(icon), Rect::new(98, 65, 25, 25));
            c.line(127, 77, label, 19, color, 143);
        } else {
            c.tile(&icons::icon(Icon::Coin), Rect::new(98, 65, 25, 25));
            c.line(127, 78, &format!("{}", v.hud.gold), 19, GOLD, 58);
            let label = if !v.has_control {
                "Watching"
            } else if fetching.is_some() {
                "Fetching"
            } else if v.hud.travelling {
                "Travelling"
            } else if v.hud.dead {
                "Fallen"
            } else if v.hud.victorious && v.hud.terminal {
                "Victory"
            } else if !g.ready {
                "Acting…"
            } else if v.hud.personal.is_recovering() {
                "Recovery"
            } else if v.can_resume {
                "Paused"
            } else if v.actors.iter().any(|a| a.hostile) {
                "Danger"
            } else {
                "Exploring"
            };
            c.line(
                185,
                78,
                label,
                18,
                if label == "Danger" { ROSE } else { MUTED },
                89,
            )
        }
        let n = v.hud.resources.len().min(3) as i32;
        if n > 0 {
            let width = 270 / n;
            for (i, pool) in v.hud.resources.iter().take(3).enumerate() {
                let x = 14 + width * i as i32;
                let color = [0x36b8a1, 0xc698f9, 0x55adf3][i];
                let available = pool.balance.saturating_sub(pool.reserved);
                let r = Rect::new(x, 106, width - 2, 39);
                c.panel(r, 0x354358, 0x101b2d);
                c.centered(
                    r.center().0,
                    121,
                    &format!("{} {available}", pool.name),
                    16,
                    LIGHT,
                    width - 9,
                );
                bar(
                    c,
                    Rect::new(x + 6, 132, width - 14, 8),
                    available.into(),
                    pool.maximum.into(),
                    color,
                );
                self.add(r, &pool.name, Action::Open(Page::Hero));
            }
        }
        self.weapon_controls(g, v, c, if n > 0 { 150 } else { 106 });
        let label = if v.hud.victorious && v.hud.terminal {
            "Victory"
        } else if v.hud.dead {
            "Fallen"
        } else {
            v.hud
                .level_name
                .as_deref()
                .or(v.hud.place_name.as_deref())
                .unwrap_or(&g.title)
        };
        let sight = !v.echoes.is_empty();
        let width = (c.measure(label, 24) + 90).clamp(206, (c.w - 600).min(460));
        let r = Rect::new((c.w - width) / 2, 17, width, if sight { 70 } else { 47 });
        let hot = self.add(r, "Journal", Action::Open(Page::Journal));
        c.panel(r, if hot { GOLD } else { 0x736044 }, 0x121b29);
        for x in [r.x + 17, r.x + r.w - 17] {
            c.diamond(x, r.center().1, 4, GOLD)
        }
        c.centered(c.w / 2, r.y + 23, label, 24, LIGHT, width - 51);
        if sight {
            c.centered(
                c.w / 2,
                r.y + 49,
                "Beyond the veil",
                18,
                0xa5cfed,
                width - 36,
            );
        }
        let mini = Rect::new(c.w - 254, 14, 174, 112);
        g.board.overview(v, c, mini, 8);
        self.add(mini, "Map", Action::Open(Page::Map));
        self.button(
            c,
            Rect::new(c.w - 68, 14, 54, 54),
            Icon::Menu,
            "Menu",
            Action::Open(Page::Pause),
            false,
        );
        self.button(
            c,
            Rect::new(c.w - 68, 74, 54, 53),
            Icon::Journal,
            "Journal",
            Action::Open(Page::Journal),
            false,
        );
        for (i, (icon, a, label)) in [
            (Icon::Plus, Action::Zoom(1), "Zoom in"),
            (Icon::Minus, Action::Zoom(-1), "Zoom out"),
            (Icon::Compass, Action::Center, "Recenter"),
        ]
        .into_iter()
        .enumerate()
        {
            if i < 2 || g.field_pan() != (0, 0) {
                self.button(
                    c,
                    Rect::new(c.w - 68, 146 + i as i32 * 56, 54, 50),
                    icon,
                    label,
                    a,
                    false,
                )
            }
        }
        if let Some(rest) = &g.rest {
            let bar = Rect::new(c.w / 2 - 186, c.h - 90, 372, 70);
            self.blocked.push(bar);
            c.panel(bar, GOLD, 0x142937);
            c.centered(bar.x + 90, bar.y + 24, "Resting", 23, LIGHT, 148);
            for i in 0..5 {
                c.diamond(
                    bar.x + 48 + i * 21,
                    bar.y + 48,
                    6,
                    if i < i32::from(rest.turn) {
                        GOLD
                    } else {
                        0x486171
                    },
                );
            }
            self.button(
                c,
                Rect::new(bar.x + 173, bar.y + 8, 190, 54),
                Icon::Stop,
                "Stop resting",
                Action::StopRest,
                true,
            );
            return;
        }
        if g.touch && v.has_control {
            self.pad(c, g);
        }
        let mut choices = vec![
            (Icon::Pack, "Pack", Action::Open(Page::Pack)),
            (Icon::Spell, "Skills", Action::Open(Page::Skills)),
            (Icon::Look, "Look", Action::Look),
            (Icon::Map, "Map", Action::Open(Page::Map)),
        ];
        if v.has_control {
            let wait = if v.hud.personal.is_recovering() {
                "Recover"
            } else {
                "Wait"
            };
            choices.push((Icon::Wait, wait, Action::Wait));
            // A changing number of slots would put Attack under a repeat Wait tap.
            choices.push(primary(v));
            choices.push((Icon::Use, "Actions", Action::Open(Page::Actions)));
        }
        let count = choices.len() as i32;
        let stride = if g.touch {
            ((c.w - 245) / count).min(87)
        } else {
            84
        };
        let start = if g.touch {
            c.w - 15 - count * stride
        } else {
            (c.w - count * stride) / 2
        };
        let assigned = v.has_control
            && Slot::BOTH
                .into_iter()
                .any(|slot| g.shortcuts.slots[slot as usize].is_some());
        let shortcut_hint = if assigned {
            self.shortcut_controls(g, v, c, start)
        } else {
            None
        };
        let received = g
            .received_item
            .filter(|_| now < g.narration_until && g.aim.is_none() && g.cursor.is_none())
            .and_then(|id| v.inventory.iter().find(|item| item.id == id));
        if let Some(aim) = &g.aim {
            use tor_protocol::AbilityTargetKind as Kind;
            let prompt = match aim {
                Aim::Inspect => "Choose a tile to inspect",
                Aim::BreakAway => "Step away from the fight",
                Aim::Ability(_, Kind::SelfStep) => "Choose a direction",
                Aim::Ability(_, Kind::SelfOrAlly) => "Target yourself or an ally",
                Aim::Ability(_, Kind::Actor) => "Target another creature",
                Aim::Device(..) => "Aim your device",
                Aim::Shot => "Choose where to fire",
                Aim::Ability(..) => "Choose a target",
            };
            // Keep aim controls clear of disabled shortcuts after a skill tap.
            let center = if assigned && g.touch {
                start + count * stride / 2
            } else {
                c.w / 2
            };
            let r = Rect::new(center - 229, c.h - 85, 458, 64);
            self.blocked.push(r);
            c.panel(r, GOLD, 0x142937);
            if let Some(range) = g
                .shot
                .as_ref()
                .and_then(|s| s.range)
                .filter(|_| *aim == Aim::Shot)
            {
                c.centered(r.x + 157, r.center().1 - 11, prompt, 23, LIGHT, 300);
                let text = format!(
                    "Short range {}   ·   Maximum {}",
                    range.short_cells, range.long_cells
                );
                c.centered(r.x + 157, r.center().1 + 12, &text, 18, MUTED, 300);
            } else {
                c.centered(r.x + 157, r.center().1, prompt, 24, LIGHT, 300);
            }
            self.button(
                c,
                Rect::new(r.x + 310, r.y + 6, 142, 52),
                Icon::Back,
                "Cancel",
                Action::Back,
                false,
            );
        } else {
            for (i, (ic, name, a)) in choices.into_iter().enumerate() {
                let r = Rect::new(start + i as i32 * stride, c.h - 93, stride - 5, 76);
                let accent = urgent(&a) || (ic == Icon::Pack && received.is_some());
                let hot = self.plate(c, r, name, a, accent);
                let size = if hot { 40 } else { 36 };
                c.tile(
                    &icons::icon(ic),
                    Rect::new(r.center().0 - size / 2, r.y + 7, size, size),
                );
                c.centered(
                    r.center().0,
                    r.y + 57,
                    name,
                    19,
                    if hot || accent { LIGHT } else { 0xe3e7dd },
                    r.w - 10,
                );
            }
        }
        let preparing = matches!(
            v.hud.personal.action,
            Some(model::PersonalAction::Preparing(_))
        );
        let current = if g.aim.is_none() && (g.ready || preparing) {
            activity(v, g.touch)
        } else {
            None
        };
        let step = v
            .hud
            .sequence
            .as_deref()
            .filter(|_| v.picture_current && v.hud.personal.sequence.is_some())
            .or_else(|| v.hud.attacking.filter(|_| v.hud.personal.action.is_none()));
        let over_control =
            g.cursor.is_none() && held.is_none() && self.mouse.is_some_and(|p| !self.on_board(p));
        let hint = target.filter(|_| !over_control).map(|p| cell_hint(g, v, p));
        let goal = fetching.map(|i| format!("Going to pick up {}", i.name));
        let target_hint = hint
            .as_deref()
            .filter(|t| !t.is_empty())
            .map(|s| ("target", s));
        let picked_up = received.map(|i| format!("In pack   ·   {}", capital(&i.name)));
        let message = if g.aim.is_some() {
            target_hint
        } else {
            shortcut_hint
                .as_deref()
                .map(|s| ("shortcut", s))
                .or_else(|| goal.as_deref().map(|s| ("fetch", s)))
                .or_else(|| current.as_deref().map(|s| ("activity", s)))
                .or(target_hint)
                .or_else(|| picked_up.as_deref().map(|s| ("pickup", s)))
                .or_else(|| step.map(|s| ("step", s)))
                .or_else(|| {
                    g.recent
                        .last()
                        .filter(|_| now < g.narration_until)
                        .map(|s| ("recent", s.as_str()))
                })
                .or_else(|| v.hud.goal.as_deref().map(|s| ("goal", s)))
        };
        if let Some((kind, msg)) = message {
            if kind == "target"
                && g.ready
                && v.picture_current
                && g.banner(now).is_none()
                && target.is_some_and(|at| self.glance(g, c, at, msg, now, held.is_some()))
            {
                self.guidance = Some(kind);
                return;
            }
            let text = hints::for_player(msg, g.touch);
            let msg = text.as_ref();
            let max = if g.touch { c.w - 460 } else { c.w - 180 };
            let art = received.filter(|_| kind == "pickup");
            let inset = if art.is_some() { 38 } else { 0 };
            let lines = c.wrap(msg, 20, max - 30 - inset);
            let height = if lines.len() > 1 { 60 } else { 37 };
            let width = (c.measure(msg, 20) + 30 + inset).min(max);
            let r = Rect::new((c.w - width) / 2, c.h - 104 - height, width, height);
            let ceiling = g.banner(now).map_or(72, |_| c.h / 4 + 30);
            let r = match self.guidance_rect(v, g.cursor, lens, r, ceiling) {
                Some(position) => position,
                // A crowded field can always use the fixed journal button.
                None if kind == "goal" => return,
                None => r,
            };
            self.guidance = Some(kind);
            c.tint(r, INK, 213);
            if let Some(item) = art {
                c.tile(
                    &icons::finished(item.model, item.surface),
                    Rect::new(r.x + 5, r.center().1 - 16, 32, 32),
                );
            }
            let center = (c.w + inset) / 2;
            if let Some(first) = lines.first() {
                c.centered(center, r.y + 18, first, 20, LIGHT, width - 14 - inset);
            }
            if let Some(second) = lines.get(1) {
                let rest = if lines.len() > 2 {
                    format!("{second}…")
                } else {
                    second.clone()
                };
                c.centered(center, r.y + 41, &rest, 20, LIGHT, width - 14 - inset);
            }
            if g.aim.is_some() || kind == "target" {
                self.blocked.push(r);
            } else if art.is_some() {
                self.add(r, "View pickup", Action::Open(Page::Pack));
            } else if current.is_some() {
                self.add(r, "Review action", Action::Open(Page::Actions));
            } else {
                self.add(r, "Read journal", Action::Open(Page::Journal));
            }
        }
    }
    fn pad(&mut self, c: &mut Canvas, g: &Game) {
        let size = if c.h >= 680 { 62 } else { 56 };
        let top = c.h - size * 3 - 15;
        for y in -1..=1 {
            for x in -1..=1 {
                let r = Rect::new(
                    16 + (x + 1) * size,
                    top + (y + 1) * size,
                    size - 3,
                    size - 3,
                );
                if let Some(d) = model::direction(x, y) {
                    let hot = self.plate(c, r, "Step", Action::Step(d), false);
                    let (cx, cy) = r.center();
                    let color = if hot { GOLD } else { 0xb8d7d9 };
                    for i in -8i32..=8 {
                        let dist = if x == 0 || y == 0 {
                            8 - i.abs()
                        } else {
                            5 - i.abs()
                        };
                        let px = cx + x * dist - y * i;
                        let py = cy + y * dist + x * i;
                        c.fill(Rect::new(px - 2, py - 2, 4, 4), color);
                    }
                } else if let Some(aim) = &g.aim {
                    if let Some(v) = g.view.as_ref() {
                        let at = g.cursor.unwrap_or(v.feet);
                        // The top figure may be ineligible while a valid
                        // target is visible at another height on this tile.
                        let available = *aim == Aim::Inspect
                            || g.aim_targets(at).map_or_else(
                                || crate::controls::aim_at(v, aim, at).is_some(),
                                |choices| !choices.is_empty(),
                            );
                        if !available {
                            self.blocked.push(r);
                            c.panel(r, EDGE, INK);
                            c.diamond(r.center().0, r.center().1, 4, EDGE);
                            continue;
                        }
                        self.button(
                            c,
                            r,
                            if g.cursor.is_some() {
                                Icon::Look
                            } else {
                                Icon::Character
                            },
                            if g.cursor.is_some() { "Choose" } else { "Self" },
                            Action::Cell(at, false),
                            false,
                        )
                    }
                } else {
                    let label = if g
                        .view
                        .as_ref()
                        .is_some_and(|v| v.hud.personal.is_recovering())
                    {
                        "Recover"
                    } else {
                        "Wait"
                    };
                    self.button(c, r, Icon::Wait, label, Action::Wait, false)
                }
            }
        }
    }
}
pub(super) fn history_text(line: &str) -> &str {
    line.strip_prefix("T:")
        .and_then(|s| s.split_once("  "))
        .map_or(line, |(_, text)| text)
}

#[cfg(test)]
mod surface_tests {
    use super::*;
    use crate::tests::{cell, view};

    #[test]
    fn flanking_creatures_need_a_choice_but_two_body_cells_do_not() {
        let mut v = view();
        let mut east = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
        v.actors.retain(|a| a.is_self);
        east.hostile = true;
        east.position = v.feet;
        east.position.x += 1;
        let mut head = east.clone();
        head.position.z += 1;
        v.actors.extend([head, east.clone()]);
        assert_eq!(primary(&v).1, "Attack");
        let mut west = east;
        west.id = tor_protocol::ActorTarget::from_digest([29; 32]);
        west.position.x -= 2;
        v.actors.push(west);
        assert!(
            matches!(primary(&v).2, Action::Open(_)),
            "the context slot must not spend a turn on an arbitrary opponent"
        );
        v.actors.reverse();
        assert_eq!(primary(&v).1, "Attack…");
    }

    #[test]
    fn the_context_slot_falls_back_to_hero_and_only_urgent_work_is_accented() {
        let mut v = view();
        v.visible = vec![cell(0, 0)];
        assert_eq!(primary(&v).2, Action::Open(Page::Hero));
        v.visible[0].stairs_up = true;
        let stairs = primary(&v).2;
        assert_eq!(stairs, Action::Step(Direction::Up));
        assert!(!urgent(&stairs));
        v.hud.personal.action = Some(model::PersonalAction::Recovering);
        assert_eq!(primary(&v).2, Action::Open(Page::Hero));
        v.can_resume = true;
        assert!(urgent(&primary(&v).2));
        assert!(urgent(&Action::Open(Page::Food)));
    }

    #[test]
    fn health_gain_and_loss_have_distinct_temporary_trails_in_the_bar() {
        let mut current = view();
        current.visible = vec![cell(0, 0)];
        current.hp = Some((10, 20));
        let draw = |before: &View, ms| {
            let mut game = Game::default();
            let mut c = Canvas::new(960, 580);
            let mut f = Frame::default();
            game.receive(Box::new(before.clone()), 0);
            game.receive(Box::new(current.clone()), 10);
            f.field(&mut game, &mut c, 10);
            f.field(&mut game, &mut c, ms);
            c.pixels[53 * 960 + 102..53 * 960 + 268].to_vec()
        };
        let base = draw(&current, 100);
        let mut prior = current.clone();
        prior.hp = Some((16, 20));
        let harm = draw(&prior, 100);
        assert_ne!(harm[106], base[106], "the missing part should briefly glow");
        assert_eq!(harm[35], base[35]);
        assert_eq!(harm[157], base[157]);
        assert_eq!(draw(&prior, 1650), base);
        prior.hp = Some((4, 20));
        let gain = draw(&prior, 100);
        assert_ne!(gain[54], base[54]);
        assert_eq!(gain[106], base[106]);
        assert_eq!(gain[12], base[12]);
        assert_ne!(gain[54], harm[106]);
        for change in 0..5 {
            let mut unrelated = prior.clone();
            match change {
                0 => unrelated.hp = Some((4, 8)),
                1 => unrelated.branch.0.push_str("other"),
                2 => unrelated.context.epoch += 1,
                3 => unrelated.hp = None,
                _ => unrelated
                    .actors
                    .iter_mut()
                    .filter(|a| a.is_self)
                    .for_each(|a| a.model = model::CreatureModel::Dragon),
            }
            assert_eq!(draw(&unrelated, 100), base);
        }
    }

    #[test]
    fn only_the_confirmed_stack_lights_the_pack_and_opens_it_without_a_turn() {
        use model::WorkCue;
        use tor_client_common::test_support;
        let mut g = Game {
            touch: true,
            ready: true,
            ..Game::default()
        };
        let mut v = crate::tests::observed_view(test_support::portable_light_observation(false));
        let result = v.inventory[0].id;
        let original = tor_protocol::ItemTarget::from_digest([81; 32]);
        g.receive(Box::new(v.clone()), 100);
        v.narration.push("You pick up the torch.".into());
        v.work.push(WorkCue::Took {
            item: original,
            result,
            quantity: 1,
            sequence: v.picture_sequence + 1,
        });
        g.receive(Box::new(v.clone()), 101);
        v.narration.clear();
        v.work.clear();
        g.receive(Box::new(v.clone()), 102);
        let draw = |g: &mut Game, time| {
            let mut c = Canvas::new(960, 580);
            let mut f = Frame::default();
            f.field(g, &mut c, time);
            f
        };
        let f = draw(&mut g, 600);
        assert_eq!(f.guidance, Some("pickup"));
        let card = f.buttons.iter().find(|b| b.label == "View pickup").unwrap();
        assert_eq!(card.action, Action::Open(Page::Pack));
        assert!(g.ready);
        v.inventory.clear();
        g.receive(Box::new(v), 610);
        assert_ne!(draw(&mut g, 620).guidance, Some("pickup"));
    }

    #[test]
    fn a_late_picture_does_not_restart_a_message_or_transfer_it_to_another_adventure() {
        let mut g = Game::default();
        let mut v = view();
        v.narration = vec!["You move east.".into()];
        g.receive(Box::new(v.clone()), 25);
        let expiry = g.narration_until;
        assert!(expiry > 25);
        v.narration.clear();
        g.receive(Box::new(v.clone()), expiry - 1);
        assert_eq!(g.narration_until, expiry);
        v.context.epoch += 1;
        g.receive(Box::new(v), expiry);
        assert_eq!(g.narration_until, 0);
        assert!(g.recent.is_empty());
    }

    #[test]
    fn tablet_pad_offers_bind_wounds_on_self_and_allies_but_blocks_a_hostile() {
        use crate::tests::skills::{aid_with_relation, choose_aid};
        let mut c = Canvas::new(960, 600);
        for allied in [false, true] {
            let mut g = choose_aid(aid_with_relation(allied, !allied));
            g.touch = true;
            let mut own = Frame::default();
            own.pad(&mut c, &g);
            let center = own
                .buttons
                .iter()
                .find(|b| b.label == "Self")
                .unwrap()
                .rect
                .center();
            g.act(Action::Step(Direction::East), 2);
            assert_eq!(g.cursor, Some(cell(1, 0).position));
            let mut other = Frame::default();
            other.pad(&mut c, &g);
            assert_eq!(other.buttons.iter().any(|b| b.label == "Choose"), allied);
            assert_eq!(other.blocked.iter().any(|r| r.has(center)), !allied);
        }
    }

    #[test]
    fn open_door_caption_distinguishes_walking_through_from_closing() {
        let g = Game {
            ready: true,
            ..Game::default()
        };
        let mut v = view();
        v.actors.clear();
        v.feet = cell(0, 0).position;
        let mut door = cell(1, 0);
        door.door = Some(tor_protocol::DoorView {
            id: tor_protocol::DoorTarget::from_digest([37; 32]),
            name: "gate".into(),
            description: String::new(),
            open: true,
            reachable: true,
            approaches: vec![],
            asset: None,
        });
        let at = door.position;
        v.visible = vec![door];
        assert!(matches!(
            crate::controls::tap(&v, at),
            Some(model::Cmd::Move(Direction::East))
        ));
        assert!(cell_hint(&g, &v, at).contains("Walk through"));
        v.feet = at;
        assert!(matches!(
            crate::controls::tap(&v, at),
            Some(model::Cmd::Door(_, false))
        ));
        assert!(cell_hint(&g, &v, at).contains("Close door"));
        v.has_control = false;
        assert!(!cell_hint(&g, &v, at).contains("Close door"));
    }

    fn ground_torch(at: Position) -> model::GroundItem {
        model::GroundItem {
            id: tor_protocol::ItemTarget::from_digest([11; 32]),
            position: at,
            name: "torch".into(),
            description: String::new(),
            model: model::ItemModel::Torch,
            surface: Default::default(),
            corpse_model: model::CreatureModel::Placeholder,
            corpse_seed: None,
            corpse_gender: None,
            class: tor_protocol::ItemClass::Tool,
            quantity: 1,
            reachable: false,
        }
    }

    #[test]
    fn guidance_avoids_covering_a_creature_or_tappable_loot() {
        let title = Picture::title();
        for (touch, height) in [(true, 728), (false, 632)] {
            for creature in [false, true] {
                let mut v = view();
                let mut enemy = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
                v.feet = cell(0, 0).position;
                v.visible = vec![cell(0, 0), cell(2, 4)];
                let at = v.visible[1].position;
                v.actors.clear();
                // The camp star partly overlaps the next row up. At this
                // width and height the resource bars occupy two more rows.
                v.hud.goal_position = Some(cell(1, 2).position);
                v.visible.push(cell(1, 2));
                v.hud.resources = vec![
                    model::ResourcePool {
                        name: "Mana".into(),
                        maximum: 4,
                        ..Default::default()
                    };
                    3
                ];
                v.items.clear();
                v.hud.goal = Some(
                    "Take the heartstone from the Ember Roost and carry it back to the camp."
                        .into(),
                );
                if creature {
                    enemy.position = at;
                    v.actors.push(enemy);
                } else {
                    v.items.push(ground_torch(at));
                }
                let mut g = Game {
                    ready: true,
                    touch,
                    ..Game::default()
                };
                g.receive(Box::new(v), 0);
                let mut c = Canvas::new(1120, height);
                let mut f = Frame::default();
                f.draw(&mut g, &mut c, &title, 10_000);
                assert_eq!(f.guidance, Some("goal"));
                let lens = f.lens.unwrap().1;
                let (x, y) = lens.pixel(at);
                assert_eq!(f.hit(&g, x, y, false), Some(Action::Cell(at, false)));
                let journal = f
                    .buttons
                    .iter()
                    .find(|b| b.label == "Read journal")
                    .unwrap()
                    .rect;
                assert!(!journal.inset(-lens.size / 2).has((x, y)));
                let (x, y) = journal.center();
                assert_eq!(f.hit(&g, x, y, false), Some(Action::Open(Page::Journal)));
            }
        }
    }

    #[test]
    fn an_item_hint_changes_with_the_pile_and_disclosed_danger() {
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        let mut v = view();
        v.actors.clear();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0), cell(1, 0)];
        let at = v.visible[1].position;
        let mut torch = ground_torch(at);
        v.items.push(torch.clone());
        assert!(cell_hint(&g, &v, at).contains("Fetch"));
        torch.id = tor_protocol::ItemTarget::from_digest([12; 32]);
        v.items.push(torch);
        assert!(cell_hint(&g, &v, at).contains("Choose item"));
        v.visible[1].trap = Some(tor_protocol::TrapView {
            id: tor_protocol::TrapTarget::from_digest([37; 32]),
            family: None,
            reachable: true,
        });
        g.board.update(None, &v, 0);
        let warning = cell_hint(&g, &v, at);
        assert!(warning.contains("Trap here"));
        assert!(!warning.contains("Fetch") && !warning.contains("Choose item"));
        v.items.clear();
        assert!(cell_hint(&g, &v, at).contains("Study trap"));
        v.visible.clear();
        v.memory.push(
            serde_json::from_value(serde_json::json!({
                "position": at, "key": "past", "trap":{"family":null}
            }))
            .unwrap(),
        );
        g.board.update(None, &v, 1);
        let remembered = cell_hint(&g, &v, at);
        assert!(remembered.contains("Remembered trap"));
        assert!(!remembered.contains("Go here") && !remembered.contains("Study trap"));
    }

    #[test]
    fn hover_does_not_promise_the_same_walk_off_a_ledge_or_under_stone() {
        let mut c = Canvas::new(960, 600);
        let mut caption = |z: i32| {
            let mut v = view();
            v.actors.clear();
            v.feet = cell(0, 0).position;
            let target = cell(1, 0);
            let at = target.position;
            let mut extra = target.clone();
            extra.key = "level".into();
            extra.position.z = z;
            extra.wall = z == 1;
            v.visible = vec![target, extra];
            let mut g = Game {
                ready: true,
                ..Game::default()
            };
            g.receive(Box::new(v), 0);
            g.cursor = Some(at);
            Frame::default().field(&mut g, &mut c, 1000);
            // Only the caption strip. The different floor pictures above it
            // must not make a misleading verb look like a passing test.
            c.pixels[440 * 960..498 * 960].to_vec()
        };
        let level = caption(2);
        assert!(level != caption(-1), "a drop is not a walking target");
        assert!(level != caption(1), "a low ceiling blocks the way");
    }
}
