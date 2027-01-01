//! Pixel-space accents. Each one is attached to a sampled sprite, never a
//! stand-in for an unobserved actor.
use super::*;
use crate::{
    art::Tile,
    canvas::{Rect, GOLD, INK, LIGHT, ROSE, SEA},
    cast, icons,
};

pub(in crate::board) struct Figure {
    pub tile: Tile,
    pub feet: Offset,
    pub lift: i32,
    pub flash: u32,
    pub falling: bool,
    gesture: Option<(Gesture, u8)>,
    swing: cast::Swing,
    recovery: Option<u8>,
}
impl Playback {
    fn act(&self, id: Id, t: u64) -> Option<Act> {
        let now = self
            .actions
            .get(&id)
            .and_then(|acts| acts.iter().rev().copied().find(|a| a.time.active(t)));
        now.or_else(|| {
            self.prepared
                .get(&id)
                .copied()
                .filter(|_| {
                    self.actions
                        .get(&id)
                        .is_none_or(|track| track.iter().all(|a| t >= a.time.end))
                })
                .map(|gesture| Act {
                    gesture,
                    time: Window::at(0, 1),
                    contact: 0,
                    ordinal: None,
                    preparing: true,
                })
        })
    }
    // A later reaction supersedes the previous one at contact. Do not
    // expose the older label again when the new effect finishes first.
    fn reaction(&self, id: Id, t: u64) -> Option<&Reaction> {
        self.responses
            .get(&id)?
            .iter()
            .filter(|r| r.time.start <= t)
            .max_by_key(|r| r.time.start)
            .filter(|r| r.time.active(t))
    }
    fn active_reactions(&self, t: u64) -> impl Iterator<Item = (Id, &Reaction)> {
        self.responses
            .keys()
            .filter_map(move |&id| self.reaction(id, t).map(|r| (id, r)))
    }
    pub(in crate::board) fn sample(&self, v: &View) -> Sample {
        let t = self.presented;
        let mut s = Sample {
            pose: "idle",
            phase: 0,
            impact: self
                .active_reactions(t)
                .any(|(_, r)| matches!(r.kind, Response::Hurt | Response::Fallen)),
            effect: self
                .bursts
                .iter()
                .any(|(when, _)| (*when..*when + effects::DURATION).contains(&t)),
        };
        if let Some(hero) = v.actors.iter().find(|a| a.is_self) {
            if let Some(act) = self.act(hero.id, t) {
                s.pose = match act.gesture.motion {
                    Motion::Melee => "melee",
                    Motion::Bow => "bow",
                    Motion::Toss => "toss",
                    Motion::Brace => "brace",
                    Motion::Cast => "cast",
                    Motion::Reach => "reach",
                };
                s.phase = act.phase(t);
            } else if let Some(walk) = self.walk(hero.id, t) {
                s.pose = "walk";
                s.phase = walk.side + walk.time.phase(t, 4);
            }
        }
        s
    }

    pub(in crate::board) fn figure(&self, a: &Actor, size: i32, idle: u8) -> Figure {
        let t = self.presented;
        let mut feet = (0, 0);
        let mut pose_offset = (0, 0);
        let mut lift = 0;
        let mut flash = 0;
        let mut gesture = None;
        let walk = self.walk(a.id, t);
        if !a.is_self {
            feet = self.displacement(a.id, t, size);
        }
        let mut tile = if let Some(act) = self.act(a.id, t) {
            let p = act.phase(t);
            let g = act.gesture;
            let (dx, dy) = g.dir;
            let stride = match g.motion {
                Motion::Melee => [-1, -3, -2, 6, 8, 5, 2, 0],
                Motion::Bow => [0, -1, -2, 0, 2, 1, 0, 0],
                Motion::Cast | Motion::Toss => [0, -1, -1, 2, 3, 2, 1, 0],
                Motion::Brace => [0, -1, 0, 1, 1, 1, 0, 0],
                Motion::Reach => [0, 1, 3, 4, 4, 3, 1, 0],
            }[p as usize]
                * size
                / 32;
            pose_offset.0 += dx * stride;
            pose_offset.1 += dy * stride;
            if g.motion == Motion::Reach {
                lift = -[0, 1, 2, 3, 3, 1, 0, 0][p as usize] * size / 32;
            }
            gesture = Some((g, p));
            cast::action(a, g.motion, p, dx, dy)
        } else if let Some(w) = walk {
            let phase = w.side + w.time.phase(t, 4);
            lift = [0, 1, 2, 1][(phase % 4) as usize] * size / 40;
            cast::walking(a, phase, w.dir.0, w.dir.1)
        } else if let Some(&(dx, dy)) = self.headings.get(&a.id) {
            cast::resting(a, idle, dx, dy)
        } else {
            cast::actor(a, idle)
        };
        let mut falling = false;
        if let Some(reaction) = self.reaction(a.id, t) {
            let p = reaction.time.phase(t, 6) as usize;
            match reaction.kind {
                Response::Fallen => {
                    let phase = reaction.time.phase(t, 10);
                    tile = cast::falling(a, phase);
                    let rise = if a.airborne { size / 7 } else { 0 };
                    lift = rise * i32::from(cast::FALL_SETTLED.saturating_sub(phase))
                        / i32::from(cast::FALL_SETTLED);
                    flash = [160, 100, 45, 0, 0, 0][p];
                    gesture = None;
                    feet = (0, 0);
                    pose_offset = (0, 0);
                    falling = true;
                }
                Response::Hurt => {
                    let n = [2, 4, 3, 2, 1, 0][p] * size / 32;
                    pose_offset.0 += n * reaction.dir.0;
                    pose_offset.1 += n * reaction.dir.1;
                    lift += n / 2;
                    flash = [190, 165, 95, 50, 15, 0][p];
                }
                Response::Miss => {
                    let n = [1, 3, 4, 3, 2, 0][p] * size / 32;
                    pose_offset.0 -= n * reaction.dir.1;
                    pose_offset.1 += n * reaction.dir.0;
                }
            }
        }
        // Keep disclosed displacement separate from cosmetic motion.
        // Planted art bends without moving its base; sliding art moves
        // without a whole-body hop. Falling already supplies its own lift.
        let support = a.model.motion_support();
        if support != model::MotionSupport::Planted {
            feet.0 += pose_offset.0;
            feet.1 += pose_offset.1;
        }
        if support != model::MotionSupport::Free && !falling {
            lift = 0;
        }
        Figure {
            tile,
            feet,
            lift,
            flash,
            falling,
            gesture,
            swing: cast::swing(a),
            recovery: self
                .recovery
                .filter(|w| a.is_self && !falling && w.active(t))
                .map(|w| w.phase(t, 16)),
        }
    }
    pub(in crate::board) fn doorway(&self, at: Position, open: bool) -> Tile {
        use crate::terrain::door;
        if self.door != Some(at) {
            return door(open);
        }
        let step = Window::at(50, 160).phase(self.presented, 6);
        let turn = if open { step } else { 5 - step };
        if turn == 0 || turn == 5 {
            return door(turn == 5);
        }
        // At the hinge the planks move very little. At the latch the arc
        // exposes the threshold, first slowly and then almost edge-on.
        let width = [19, 18, 16, 12, 8, 5][turn as usize];
        let mut tile = door(true);
        let leaf = door(false);
        for x in 0..width {
            let column = 6 + x * 19 / width;
            let lean = x * i32::from(turn) / (width + 1);
            for y in 6..30 {
                let pixel = leaf.0[(y * 32 + column) as usize];
                if pixel != 0 {
                    tile.put(6 + x, y + lean, pixel);
                }
            }
        }
        tile
    }
    /// A retained dead player must not settle before the delayed hit lands.
    pub(in crate::board) fn death_pending(&self, id: Id) -> bool {
        self.responses.get(&id).is_some_and(|track| {
            track
                .iter()
                .any(|r| r.kind == Response::Fallen && self.presented < r.time.start)
        })
    }

    pub(in crate::board) fn corpse_replacement_slot(
        &self,
        item: tor_protocol::ItemTarget,
    ) -> Option<usize> {
        self.fallen.iter().find_map(|(id, fallen)| {
            let corpse = fallen.corpse.filter(|corpse| corpse.id == item)?;
            self.responses
                .get(id)?
                .iter()
                .any(|r| {
                    r.kind == Response::Fallen
                        && r.time.phase(self.presented, 10) < cast::FALL_SETTLED
                })
                .then_some(corpse.slot)
        })
    }

    pub(in crate::board) fn draw_departed(&self, c: &mut Canvas, lens: Lens) {
        let t = self.presented;
        let size = lens.size;
        for (id, fallen) in &self.fallen {
            let a = &fallen.actor;
            let Some(response) = self
                .responses
                .get(id)
                .and_then(|track| track.iter().find(|r| r.kind == Response::Fallen))
            else {
                continue;
            };
            if t >= response.time.end {
                continue;
            }
            let (x, y) = lens.pixel(a.position);
            let phase = response.time.phase(t, 10);
            if fallen.corpse.is_some() && phase >= cast::FALL_SETTLED {
                // At settlement the actual pile owns its ordinary draw order.
                // Continuing to overpaint the slot would change the overlap
                // with neighbouring items when playback finally expires.
                continue;
            }
            let mut tile = cast::falling(a, phase);
            if fallen.corpse.is_none() && phase > cast::FALL_SETTLED {
                // Settle first, then fade only when no matching corpse
                // item supplies the settled artwork.
                for (i, pixel) in tile.0.iter_mut().enumerate() {
                    let n = i as u32;
                    let noise = n.wrapping_mul(0x9e3779b9).rotate_left(7) % 7;
                    if noise < u32::from(phase - cast::FALL_SETTLED) * 2 {
                        *pixel = 0;
                    }
                }
            }
            let lift = if a.airborne {
                size / 7 * i32::from(cast::FALL_SETTLED.saturating_sub(phase))
                    / i32::from(cast::FALL_SETTLED)
            } else {
                0
            };
            let top = y - size / 2 - size / 12 - lift;
            let mut r = Rect::new(x - size / 2, top, size, size);
            let mut color = LIGHT;
            let mut tint = if response.time.active(t) {
                [155, 110, 70, 30, 0, 0, 0, 0, 0, 0][phase as usize]
            } else {
                0
            };
            if let Some(corpse) = fallen.corpse {
                // The actual item is smaller than a living figure. Ease
                // towards its common ground anchor rather than popping
                // from a full-size fall to a miniature at the handoff.
                let progress = i32::from(phase.min(cast::FALL_SETTLED));
                let total = i32::from(cast::FALL_SETTLED);
                let end_x = crate::board::pile_x(x, size, corpse.slot).unwrap_or(x);
                let center_x = x + (end_x - x) * progress / total;
                let end = crate::board::corpse_rect(end_x, y, size);
                let initial_floor = top + size * cast::FALL_FLOOR_ROW / 32;
                let end_floor = end.y + end.h * cast::FALL_FLOOR_ROW / 32;
                let width = size + (end.w - size) * progress / total;
                let floor = initial_floor + (end_floor - initial_floor) * progress / total;
                r = Rect::new(
                    center_x - width / 2,
                    floor - width * cast::FALL_FLOOR_ROW / 32,
                    width,
                    width,
                );
                if phase >= 4 {
                    color = INK;
                    tint = (60 * progress / total) as u32;
                }
            }
            c.paint(&tile, r, color, tint);
        }
    }
    pub(in crate::board) fn draw_effects(&self, c: &mut Canvas, lens: Lens, v: &View) {
        let t = self.presented;
        for (when, b) in &self.bursts {
            if let Some(age) = t.checked_sub(*when) {
                effects::draw(c, lens, &b.paths, b.form, b.visual, b.object, age);
            }
        }
        if let Some(prop) = self.prop.filter(|p| p.time.active(t)) {
            use tor_protocol::ItemWorkKind::*;
            let (cx, cy) = lens.pixel(v.feet);
            let size = lens.size;
            let (dx, dy) = self.camera(self.last, size);
            // The retained picture can lag the walking body. Props target
            // the same presented hero anchor as the figure, not old feet.
            let (cx, cy) = (cx - dx, cy - dy);
            let kind = prop.usage;
            let tick = prop.time.phase(t, 10) as i32;
            let p = if matches!(kind, Use::Drop) {
                9 - tick
            } else {
                tick
            };
            let (x, y, width, color) = match (kind, prop.ground) {
                (Use::Take, Some(origin)) => {
                    let (gx, gy) = lens.pixel(origin.at);
                    let gx = crate::board::pile_x(gx, size, origin.slot).unwrap_or(gx);
                    let end_x = cx + prop.side * size / 24;
                    let end_y = cy - size * 3 / 4;
                    (
                        gx + (end_x - gx) * p / 9,
                        gy + (end_y - gy) * p / 9,
                        size * (16 - p) / 24,
                        GOLD,
                    )
                }
                (Use::Take | Use::Drop, _) => (
                    cx + prop.side * (10 - p) * size / 24,
                    cy - size * p / 12,
                    size * (14 - p) / 24,
                    GOLD,
                ),
                (Use::Handle(work), _) => {
                    let raise = 5 - (p - 5).abs();
                    let high = match work {
                        Drink | Eat => 10,
                        Ignite | Extinguish | Zap => 17,
                        _ => 6,
                    };
                    let color = match work {
                        Ignite => 0xff963a,
                        Read | Zap => SEA,
                        _ => GOLD,
                    };
                    (
                        cx + size * (11 - raise) / 32,
                        cy - size * high * raise / 160,
                        size * 13 / 32,
                        color,
                    )
                }
            };
            c.ellipse(x, y, width / 2 + 2, width / 2 + 2, color, 70);
            c.tile(
                &icons::finished(prop.model, prop.surface),
                Rect::new(x - width / 2, y - width / 2, width, width),
            );
            c.diamond(x + prop.side * width / 2, y - width / 3, 3, LIGHT);
        }
        for (id, r) in self.active_reactions(t) {
            let size = lens.size;
            let (x, y) = lens.pixel(r.at);
            // The target's pictured cell may be several steps ahead of
            // its sprite. Match the body's translation, including pushes.
            let (x, y) = if self.follow == Some(id) {
                let (dx, dy) = self.camera(self.last, size);
                (x - dx, y - dy)
            } else {
                let (dx, dy) = self.displacement(id, t, size);
                (x + dx, y + dy)
            };
            let p = r.time.phase(t, 10) as i32;
            if r.kind == Response::Miss {
                let y = y - size * (13 + p) / 24;
                c.centered(x + 1, y + 2, "Miss", 19, INK, 112);
                c.centered(x, y, "Miss", 19, LIGHT, 112);
            } else {
                let radius = size * (5 + p) / 28;
                for (i, (dx, dy)) in [(9, -3), (-9, 3), (-4, -9), (4, 8), (-8, -6), (7, 7)]
                    .into_iter()
                    .enumerate()
                {
                    let n = if r.kind == Response::Fallen {
                        size * p / 19
                    } else {
                        0
                    };
                    let px = x + radius * dx / 10;
                    let py = y + radius * dy / 10 - size / 9 - n;
                    c.diamond(
                        px,
                        py,
                        ((10 - p) * size / 150).max(1),
                        if i % 2 == 0 { ROSE } else { LIGHT },
                    );
                }
            }
        }
    }
}
impl Figure {
    pub(in crate::board) fn settle_dead(&mut self, a: &Actor) {
        self.tile = cast::falling(a, cast::FALL_SETTLED);
        self.feet = (0, 0);
        self.lift = 0;
        self.flash = 0;
        self.falling = true;
        self.gesture = None;
        self.recovery = None;
    }

    pub fn accent(&self, c: &mut Canvas, x: i32, y: i32, size: i32) {
        if let Some(phase) = self.recovery {
            // Three staggered mint glints rise past the shoulders. Use the
            // sampled body position so regeneration also follows a moving hero.
            let unit = (size / 30).max(1);
            for (dx, delay, height) in [(-13, 0, 0), (13, 2, 3), (3, 5, 16)] {
                let t = i32::from(phase) - delay;
                if !(0..=10).contains(&t) {
                    continue;
                }
                let u = x + size * dx / 32;
                let v = y - size * (height + t * 2 - 4) / 32;
                let arm = (3 - (t - 4).abs() / 2).max(1) * unit;
                c.ellipse(u, v, arm + unit, arm + unit, 0x46d995, 72);
                c.fill(Rect::new(u - arm, v, arm * 2 + unit, unit), 0x7af6ae);
                c.fill(Rect::new(u, v - arm, unit, arm * 2 + unit), 0x7af6ae);
                c.fill(Rect::new(u, v, unit, unit), 0xf2ffd4);
            }
        }
        let Some((g, p)) = self.gesture else { return };
        let (dx, dy) = g.dir;
        match g.motion {
            Motion::Melee if (3..=5).contains(&p) && g.dir != (0, 0) => {
                use cast::Swing;
                if self.swing != Swing::Crescent {
                    let r = if dx != 0 && dy != 0 {
                        size * 3 / 10
                    } else {
                        size * 2 / 5
                    };
                    let (cx, cy) = (x + dx * r, y + dy * r);
                    let n = (size / 28).max(1);
                    match self.swing {
                        Swing::Claw => {
                            for offset in [-4, 0, 4] {
                                for j in 0..8 {
                                    let t = (j - 5 + 2 * (i32::from(p) - 3)) * size / 32;
                                    let spread = offset * size / 32;
                                    let (u, v) = (
                                        cx + dx * t - dy * (spread + t / 2),
                                        cy + dy * t + dx * (spread + t / 2),
                                    );
                                    c.diamond(u, v, n + 1, 0xac5834);
                                    c.diamond(u, v, n, LIGHT);
                                }
                            }
                        }
                        Swing::Bite => {
                            for side in [-1, 1] {
                                let width = if p == 4 { size / 14 } else { size / 6 };
                                let (u, v) = (cx - side * dy * width, cy + side * dx * width);
                                c.diamond(u, v, 2 * n, GOLD);
                                c.diamond(u, v, n, LIGHT);
                            }
                        }
                        Swing::Blunt => {
                            c.ellipse(cx, cy, 4 * n, 4 * n, GOLD, 100);
                            c.diamond(cx, cy, if p == 4 { 3 * n } else { n }, LIGHT);
                        }
                        Swing::Crescent => unreachable!(),
                    }
                    return;
                }
                // Tapered crescent swept across the leading edge of the weapon.
                let reach = if dx != 0 && dy != 0 {
                    size * 7 / 10
                } else {
                    size
                };
                let head = match p {
                    3 => 0,
                    4 => 5,
                    _ => 10,
                };
                for k in 0..=14 {
                    let s = k + head - 12;
                    let radius = reach * (184 - s * s / 2) / 320;
                    let skew = reach * s / 26;
                    let u = x + radius * dx - skew * dy;
                    let v = y + radius * dy + skew * dx;
                    let r = (size * (k + 3) / 310).max(1);
                    c.diamond(u, v, r + 1, GOLD);
                    if k > 4 {
                        c.diamond(u, v, r, LIGHT);
                    }
                }
            }
            Motion::Cast if p > 0 && p < 6 => {
                let reach = size / 3;
                let y = if g.dir == (0, 0) { y - size / 3 } else { y };
                let r = (size * (4 - (3 - i32::from(p)).abs()) / 28).max(2);
                c.ellipse(x + dx * reach, y + dy * reach, r * 2, r * 2, SEA, 104);
                c.diamond(x + dx * reach, y + dy * reach, r, LIGHT);
            }
            _ => {}
        }
    }
}
