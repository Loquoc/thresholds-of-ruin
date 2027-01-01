//! A north-up projection onto the observer's floor. Artwork is cached for
//! one disclosed view. Memory is drawn without live creatures or handles.
use crate::{
    art::Tile,
    canvas::*,
    cast,
    icons::{self, Icon},
    terrain,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use tor_client_3d_model::{self as model, Cmd, SceneFrame, View};
use tor_protocol::{Injury, Position};
mod echoes;
mod effects;
mod map;
pub use map::MapCamera;
pub(crate) use map::STAIR_DOWN;
mod playback;
pub use playback::Sample;
#[cfg(test)]
mod motion_tests;
mod relief;
pub(crate) use relief::Relief;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lens {
    pub x: i32,
    pub y: i32,
    pub size: i32,
}
impl Lens {
    pub fn pixel(self, p: Position) -> (i32, i32) {
        let scale = |n: i32| n.saturating_mul(self.size).clamp(-10_000_000, 10_000_000);
        (self.x + scale(p.x), self.y + scale(p.y))
    }
    pub fn xy(self, x: i32, y: i32) -> (i32, i32) {
        (
            (x - self.x + self.size / 2).div_euclid(self.size),
            (y - self.y + self.size / 2).div_euclid(self.size),
        )
    }
}
#[derive(Clone, Copy)]
struct Column {
    at: Position,
    wall: bool,
    seen: bool,
    lit: bool,
    door: Option<bool>,
    up: bool,
    down: bool,
    trap: bool,
    source: usize,
    shape: u8,
    relief: Relief,
    shade_from: u32,
    shade_until: u64,
}

const REVEAL_MS: u64 = 150;

impl Column {
    fn shade(self) -> u32 {
        if !self.seen {
            150
        } else if !self.lit {
            75
        } else {
            0
        }
    }

    fn shade_at(self, now: u64) -> u32 {
        let remaining = self.shade_until.saturating_sub(now).min(REVEAL_MS) as u32;
        let duration = REVEAL_MS as u32;
        (self.shade() * (duration - remaining) + self.shade_from * remaining) / duration
    }

    // Retain only the amount of light. Geometry, units and interaction
    // targets always come from the new disclosure.
    fn reveal(&mut self, old: Option<&Self>, moving: bool, now: u64) {
        if let Some(prev) = old.filter(|p| p.shade() == self.shade()) {
            // A fresh stride has its own clock. Carrying an expired
            // deadline across pictures would replay the previous fade.
            if prev.shade_until > now {
                self.shade_until = prev.shade_until;
                self.shade_from = prev.shade_from;
            }
        } else if moving && (self.seen || old.is_some()) {
            let light = old.map_or(240, |p| p.shade_at(now));
            self.shade_from = if self.seen { light } else { light.max(95) };
            self.shade_until = now.saturating_add(REVEAL_MS);
        }
    }
}

pub(crate) const GOAL: u32 = 0xe6a6ff;

/// A four-point star stays distinct from player and danger diamonds even
/// without color. Its dark backing separates it from bright terrain.
pub(crate) fn goal_star(c: &mut Canvas, x: i32, y: i32, radius: i32, shade: u32) {
    c.diamond(x, y, radius + 1, INK);
    for dy in -radius..=radius {
        let width = (radius - dy.abs()).pow(2) / radius;
        c.fill(
            Rect::new(x - width, y + dy, 2 * width + 1, 1),
            mix(GOAL, INK, shade),
        );
    }
    if radius >= 4 {
        c.diamond(x, y, radius / 4, mix(LIGHT, INK, shade));
    }
}

/// The first three observed items reserve display slots even while a
/// presentation temporarily replaces one of them.
const PILE_OFFSETS: [i32; 3] = [0, -1, 1];

fn pile_x(x: i32, size: i32, slot: usize) -> Option<i32> {
    PILE_OFFSETS.get(slot).map(|offset| x + offset * size / 7)
}

/// A known corpse rests on the same floor row as its fall presentation.
fn corpse_rect(x: i32, y: i32, size: i32) -> Rect {
    let w = size * 2 / 3;
    Rect::new(
        x - w / 2,
        y + size / 3 - w * cast::FALL_FLOOR_ROW / 32,
        w,
        w,
    )
}

// Keep the threat symbol separate from the figure's clothing. The red rim
// identifies an enemy even when the centre changes with injury.
fn threat_badge(c: &mut Canvas, r: Rect, injury: Option<Injury>) {
    let radius = (r.w / 8).clamp(4, 7);
    let x = r.x + r.w - radius - 2;
    let y = r.y + radius;
    let core = match injury {
        Some(Injury::NearDeath) => LIGHT,
        Some(Injury::BadlyWounded) => 0xffb552,
        _ => 0xb22e49,
    };
    c.diamond(x, y, radius + 1, INK);
    c.diamond(x, y, radius, ROSE);
    c.diamond(x, y, radius - 2, core);
    c.fill(Rect::new(x - 1, y - radius + 2, 2, 1), LIGHT);
}

// A corner marker remains legible over a creature or pile. Keep it opposite
// the loot and hostility indicators and anchor it to the terrain, not a body.
fn trap_badge(c: &mut Canvas, r: Rect, shade: u32) {
    let radius = (r.w / 6).clamp(5, 11);
    let x = r.x + radius + 2;
    let y = r.y + r.h - radius - 3;
    c.diamond(x, y, radius + 1, INK);
    c.diamond(x, y, radius, mix(ROSE, INK, shade));
    let width = if radius < 8 { 2 } else { 3 };
    let left = x - width / 2;
    c.fill(Rect::new(left, y - radius + 2, width, radius - 1), INK);
    c.fill(Rect::new(left, y + 2, width, width), INK);
}

// The explorer covers the stair tile. Keep this corner free of the trap
// badge below it, even at minimum zoom.
fn stair_badge(c: &mut Canvas, r: Rect, up: bool, shade: u32) {
    let radius = (r.w / 6).clamp(6, 11);
    let (x, y) = (r.x + radius + 2, r.y + radius + 2);
    let color = if up { SEA } else { STAIR_DOWN };
    c.diamond(x, y, radius + 1, INK);
    c.diamond(x, y, radius, mix(color, INK, shade));
    let dir = if up { 1 } else { -1 };
    let arrow = radius / 2;
    for offset in 0..=arrow {
        c.fill(
            Rect::new(x - offset, y + dir * (offset - arrow), 2 * offset + 1, 1),
            INK,
        );
    }
    c.fill(
        Rect::new(x - 1, if up { y } else { y - arrow }, 3, arrow + 1),
        INK,
    );
}

#[derive(Default)]
pub struct Board {
    columns: BTreeMap<(i32, i32), Column>,
    exits: BTreeMap<tor_protocol::ActorTarget, u64>,
    cache: HashMap<(i32, i32), [Option<Rc<Tile>>; 4]>,
    frame: SceneFrame,
    origin: Option<Position>,
    lighting_until: u64,
    playback: playback::Playback,
}
impl Board {
    pub fn update(&mut self, old: Option<&View>, v: &View, now: u64) {
        let mut change = self.frame.observe(&v.visible, &v.context, &v.branch);
        // A remote host can commit a whole bend between pictures. If the
        // two sight windows are disjoint, try the last aligned chart against
        // the *new live* landmarks. Rebase both origins as one operation.
        if change.discontinuous {
            if let Some(previous) = old.filter(|p| {
                !p.memory.is_empty()
                    && p.shown.actor == v.shown.actor
                    && p.context == v.context
                    && p.branch == v.branch
                    && (self.playback.ahead_of_picture() || !p.picture_current)
                    && {
                        // Memory cannot overrule a conflict in live sight,
                        // even if adding it would make a key ambiguous.
                        let seen: BTreeSet<_> = p.visible.iter().map(|cell| &cell.key).collect();
                        v.visible.iter().all(|cell| !seen.contains(&cell.key))
                    }
            }) {
                let mut chart = SceneFrame::default();
                chart.observe_landmarks(
                    previous.terrain().map(|t| (t.key, t.position)),
                    &previous.context,
                    &previous.branch,
                );
                let joined = chart.observe(&v.visible, &v.context, &v.branch);
                if !joined.discontinuous {
                    self.frame = chart;
                    self.origin = Some(previous.feet);
                    change = joined;
                }
            }
        }
        let world = Position {
            x: v.feet.x.saturating_add(change.offset.x),
            y: v.feet.y.saturating_add(change.offset.y),
            z: v.feet.z.saturating_add(change.offset.z),
        };
        let mut alignment = None;
        match (self.origin, old) {
            (Some(before), Some(previous))
                if !change.discontinuous
                    && previous.shown.actor == v.shown.actor
                    && before.z == world.z =>
            {
                let travel = (
                    world.x.saturating_sub(before.x),
                    world.y.saturating_sub(before.y),
                );
                self.playback.update(previous, v, travel, now);
                let moving = travel != (0, 0);
                if !moving || self.playback.tracked {
                    let dx = travel
                        .0
                        .saturating_add(previous.feet.x.saturating_sub(v.feet.x));
                    let dy = travel
                        .1
                        .saturating_add(previous.feet.y.saturating_sub(v.feet.y));
                    alignment = Some((dx, dy, moving));
                }
            }
            _ => self.playback = playback::Playback::default(),
        }
        self.origin = Some(world);
        let prior = std::mem::take(&mut self.columns);
        self.lighting_until = 0;
        self.cache.clear();
        let mut support = HashMap::new();
        let mut upper = HashMap::new();
        let mut lower = HashMap::new();
        for (i, t) in v.terrain().enumerate() {
            let xy = (t.position.x, t.position.y);
            match t.position.z.checked_sub(v.feet.z) {
                Some(1) => {
                    upper.entry(xy).or_insert((t.wall, t.door));
                }
                Some(-1) => {
                    lower.entry(xy).or_insert(t.wall);
                }
                _ => {}
            }
            if t.seen && t.wall {
                support.insert(t.position, i);
            }
            // A solid directly underfoot is a surface, never a new obstruction.
            if t.position.z != v.feet.z {
                continue;
            }
            self.columns
                .entry((t.position.x, t.position.y))
                .or_insert(Column {
                    at: t.position,
                    wall: t.wall,
                    seen: t.seen,
                    lit: t.lit,
                    door: t.door,
                    up: t.stairs_up,
                    down: t.stairs_down,
                    source: i,
                    trap: t.trap.is_some(),
                    shape: 0,
                    relief: Relief::Level,
                    shade_from: 0,
                    shade_until: 0,
                });
        }
        let walls: BTreeSet<_> = self
            .columns
            .iter()
            .filter_map(|(p, c)| c.wall.then_some(*p))
            .collect();
        for (&(x, y), cell) in &mut self.columns {
            if let Some((dx, dy, moving)) = alignment {
                let pos = (x.saturating_add(dx), y.saturating_add(dy));
                cell.reveal(prior.get(&pos), moving, now);
                self.lighting_until = self.lighting_until.max(cell.shade_until);
            }
            if cell.door.is_none() && !cell.up && !cell.down {
                cell.relief = Relief::between(
                    cell.wall,
                    upper.get(&(x, y)).copied(),
                    lower.get(&(x, y)).copied(),
                );
            }
            for (dx, dy, bit) in [(0, -1, 1), (1, 0, 2), (0, 1, 4), (-1, 0, 8)] {
                if walls.contains(&(x.saturating_add(dx), y.saturating_add(dy))) {
                    cell.shape |= bit
                }
            }
            if cell.seen && !cell.wall {
                if let Some(i) = support.get(&Position {
                    z: cell.at.z.saturating_sub(1),
                    ..cell.at
                }) {
                    cell.source = *i;
                }
            }
        }
    }
    pub(crate) fn tile_preview(&self, v: &View, at: Position) -> Option<Tile> {
        let c = self.columns.get(&(at.x, at.y))?;
        if c.at != at || !c.seen || !c.lit {
            return None;
        }
        Some(terrain::ground(
            v,
            v.visible.get(c.source)?,
            c.wall,
            c.shape,
            0,
        ))
    }
    pub(crate) fn appearance<'a>(
        &self,
        v: &'a View,
        at: Position,
    ) -> Option<terrain::Appearance<'a>> {
        let column = self.columns.get(&(at.x, at.y))?;
        if !column.seen || !column.lit || column.at != at {
            return None;
        }
        terrain::appearance(v, v.visible.get(column.source)?, column.wall)
    }
    pub(crate) fn trap_warning(&self, v: &View, at: Position) -> Option<&'static str> {
        let col = self.columns.get(&(at.x, at.y)).filter(|c| c.trap)?;
        // Exposed traps are already described by their own name. Restore
        // the warning when a door, loot or another body takes precedence.
        if col.seen
            && col.at == at
            && col.door.is_none()
            && !v.actors.iter().any(|a| !a.is_self && a.position == at)
            && !v.items.iter().any(|i| i.position == at)
        {
            return None;
        }
        Some(if !col.seen {
            "Remembered trap"
        } else if at.z > col.at.z {
            "Trap below"
        } else if at.z < col.at.z {
            "Trap above"
        } else {
            "Trap here"
        })
    }
    fn goal(&self, v: &View) -> Option<(Position, u32)> {
        let at = v.hud.goal_position?;
        let cell = self.columns.get(&(at.x, at.y)).filter(|c| c.at == at)?;
        Some((at, if cell.seen { 0 } else { 80 }))
    }

    pub(crate) fn warning(&self, at: Position) -> Option<&'static str> {
        self.columns
            .get(&(at.x, at.y))
            .filter(|c| c.at == at)?
            .relief
            .note()
    }
    /// Remove bodies that have left sight while the retained picture
    /// lags behind their movement. This is only the sprite projection,
    /// shared by the field, the map and inspection.
    pub(crate) fn apply_exits(&mut self, old: Option<&View>, v: &mut View) {
        use tor_client_common::compositor::SpanKind;
        if v.picture_current {
            self.exits.clear();
            return;
        }
        let mut pending = std::mem::take(&mut self.exits);
        if old.is_none_or(|p| {
            p.context != v.context || p.branch != v.branch || p.shown.actor != v.shown.actor
        }) {
            pending.clear();
        }
        for (_, span) in &v.activity.spans {
            if matches!(span.kind, SpanKind::Step { to: None, .. }) {
                let last = pending.entry(span.actor).or_default();
                *last = (*last).max(span.frame);
            }
        }
        if pending.is_empty() {
            return;
        }
        // Bound the filter by bodies still in the retained observation.
        v.actors.retain(|a| {
            let last = pending.get(&a.id).copied().unwrap_or_default();
            if a.is_self || last <= v.picture_sequence {
                return true;
            }
            self.exits.insert(a.id, last);
            false
        });
    }
    pub fn at(&self, v: &View, xy: (i32, i32)) -> Option<Position> {
        let on_cell = |p: Position| (p.x, p.y) == xy;
        // Draw paints each body once per column. Pick the top sprite, then
        // prefer its cell closest to the walking surface. A second row for a
        // head should not hide loot at the feet or another body drawn later.
        let mut seen = BTreeSet::new();
        let mut top = None;
        for actor in v
            .actors
            .iter()
            .filter(|a| !a.is_self && on_cell(a.position))
        {
            if seen.insert(actor.id) {
                top = Some(actor.id);
            }
        }
        top.and_then(|id| {
            v.actors
                .iter()
                .filter(|a| a.id == id && on_cell(a.position))
                .map(|a| a.position)
                .min_by_key(|p| (p.z.abs_diff(v.feet.z), p.z))
        })
        .or_else(|| {
            v.items
                .iter()
                .map(|i| i.position)
                .filter(|p| on_cell(*p))
                .min_by_key(|p| v.feet.z.abs_diff(p.z))
        })
        .or_else(|| self.columns.get(&xy).map(|c| c.at))
    }
    pub fn lens(&self, v: &View, c: &Canvas, pan: (i32, i32), size: i32, now: u64) -> Lens {
        let (dx, dy) = self.playback.camera(now, size);
        Lens {
            x: c.w / 2 + pan.0 - v.feet.x * size + dx,
            y: c.h / 2 + pan.1 - v.feet.y * size + dy,
            size,
        }
    }
    /// Visual feet remain at the camera's focus while the world moves.
    pub(crate) fn hero_pixel(&self, v: &View, lens: Lens, now: u64) -> (i32, i32) {
        let (x, y) = lens.pixel(v.feet);
        let (dx, dy) = self.playback.camera(now, lens.size);
        (x - dx, y - dy)
    }
    pub fn intend(&mut self, v: &View, cmd: &Cmd) {
        self.playback.intend(v, cmd);
    }
    pub fn clear_intent(&mut self) {
        self.playback.clear_intent();
    }
    pub fn suspend(&mut self) {
        self.playback.suspend();
        self.lighting_until = 0;
        for col in self.columns.values_mut() {
            col.shade_until = 0;
        }
    }
    pub fn presenting(&self, now: u64) -> bool {
        self.playback.holding(now)
    }
    /// Previous health and the remaining bar highlight, in 256ths.
    pub(crate) fn health_trail(&self) -> Option<(u64, i32)> {
        self.playback.health_trail()
    }
    pub fn sample(&self, v: &View) -> Sample {
        self.playback.sample(v)
    }
    pub fn animated(&self, now: u64) -> bool {
        self.playback.animated(now)
            || now < self.lighting_until.saturating_add(24) && self.lighting_until > 0
    }

    pub fn draw(
        &mut self,
        v: &View,
        c: &mut Canvas,
        lens: Lens,
        now: u64,
        highlight: Option<Position>,
        aim: bool,
    ) {
        let size = lens.size;
        let half = size / 2;
        self.playback.presented(now);
        let light_time = self.playback.reveal_time(self.lighting_until, now);
        let ahead = self.playback.ahead_of_picture();
        let beat = (now / 460) as u8;
        c.pixels.fill(0x080d19);
        // Screen-fixed speckling in the void conveys no geography.
        for n in 0..(c.w * c.h / 560) {
            let h = (n as u32).wrapping_mul(2654435761).rotate_left(7);
            let x = (h % c.w as u32) as i32;
            let y = (h.wrapping_mul(1580030173) % c.h as u32) as i32;
            c.fill(Rect::new(x, y, 2, 2), 0x111a29);
        }
        let bounds = Rect::new(0, 0, c.w, c.h).inset(-size);
        let (left, top) = lens.xy(-size, -size);
        let (right, bottom) = lens.xy(c.w + size, c.h + size);
        let center = self.hero_pixel(v, lens, now);
        let mut warnings = Vec::new();
        let mut landing = None;
        // A long pan must not retain the entire world at all four phases.
        self.cache
            .retain(|&(x, y), _| (left..=right).contains(&x) && (top..=bottom).contains(&y));
        for y in top..=bottom {
            for x in left..=right {
                let Some(&col) = self.columns.get(&(x, y)) else {
                    continue;
                };
                let (cx, cy) = lens.pixel(col.at);
                let r = Rect::new(cx - half, cy - half, size, size);
                let phase = if col.seen { beat & 3 } else { 0 };
                let variants = self.cache.entry((x, y)).or_default();
                let index = usize::from(phase);
                if variants[index].is_none() {
                    let tile = if col.seen {
                        terrain::ground(v, &v.visible[col.source], col.wall, col.shape, phase)
                    } else {
                        terrain::remembered(col.wall, col.shape)
                    };
                    // Static materials share the same pixels across all phases.
                    let previous = variants
                        .iter()
                        .flatten()
                        .find(|t| t.as_ref() == &tile)
                        .cloned();
                    variants[index] = Some(previous.unwrap_or_else(|| Rc::new(tile)));
                }
                let tile = variants[index].as_ref().unwrap();
                let shade = col.shade_at(light_time);
                c.paint(tile, r, INK, shade);
                // When a remote picture lags, let the focal light move
                // over the dim chart too. No live texture, creature, item
                // or interaction is inferred from a remembered square.
                if col.seen && col.lit || ahead && !col.seen {
                    c.light(r, center);
                }
                col.relief.draw(c, r, shade);
                if col.trap {
                    warnings.push((r, shade));
                }
                if col.seen && col.at == v.feet && (col.up || col.down) {
                    landing = Some((r, col.up, shade));
                }
                if let Some(open) = col.door {
                    c.paint(&self.playback.doorway(col.at, open), r, INK, shade)
                } else if col.up || col.down {
                    c.paint(&terrain::stairs(col.up), r, INK, shade)
                } else if col.trap {
                    c.paint(&icons::icon(Icon::Skull), r.inset(size / 6), INK, shade)
                } else if let Some(&model) = v.object_models.get(&col.at) {
                    c.paint(&icons::item(model), r.inset(size / 8), INK, shade);
                }
            }
        }
        if !aim && v.picture_current && !v.echoes.is_empty() {
            echoes::draw(self, v, c, lens, beat);
        }
        let mut piles = BTreeMap::new();
        let ground = self.playback.ground_rows(v);
        for item in v
            .items
            .iter()
            .filter(|_| ground.is_none())
            .chain(ground.iter().flatten().copied())
        {
            let (x, y) = lens.pixel(item.position);
            if !bounds.has((x, y)) {
                continue;
            }
            let count = piles.entry(item.position).or_insert(0);
            let slot = *count;
            *count += 1;
            if self.playback.corpse_replacement_slot(item.id).is_some() {
                continue;
            }
            if let Some(px) = pile_x(x, size, slot) {
                c.ellipse(px, y + size / 5, size / 4, size / 11, INK, 148);
                let tile = if item.model == model::ItemModel::Corpse
                    && item.corpse_model != model::CreatureModel::Placeholder
                {
                    cast::corpse(item.corpse_model, item.corpse_seed, item.corpse_gender)
                } else {
                    icons::finished(item.model, item.surface)
                };
                let w = size * 2 / 3;
                if item.model == model::ItemModel::Corpse {
                    if item.corpse_model == model::CreatureModel::Placeholder {
                        c.paint(&tile, Rect::new(px - w / 2, y, w, w / 2), INK, 110)
                    } else {
                        c.paint(&tile, corpse_rect(px, y, size), INK, 60)
                    }
                } else {
                    c.tile(&tile, Rect::new(px - w / 2, y - w / 2, w, w))
                }
            }
        }
        for effect in &v.public_effects {
            effects::draw(
                c,
                lens,
                &effect.segments,
                effect.presentation.form,
                effect.presentation.visual,
                None,
                now % effects::DURATION,
            );
        }
        let mut rendered = BTreeSet::new();
        for a in v
            .actors
            .iter()
            .filter(|a| a.is_self)
            .chain(v.actors.iter().filter(|a| !a.is_self))
        {
            let (mut x, mut y) = lens.pixel(a.position);
            if !rendered.insert((x, y, a.id)) {
                continue;
            }
            if a.is_self {
                let (dx, dy) = self.playback.camera(now, size);
                x -= dx;
                y -= dy;
            }
            let phase = beat.wrapping_add((x / size + y / size) as u8);
            let mut figure = self.playback.figure(a, size, phase);
            if a.is_self && v.hud.dead && !figure.falling && !self.playback.death_pending(a.id) {
                figure.settle_dead(a);
            }
            x += figure.feet.0;
            y += figure.feet.1;
            if !bounds.has((x, y)) {
                continue;
            }
            let base = y + size * 5 / 14;
            c.ellipse(x, base, half - 3, size / 9, INK, 150);
            if a.is_self {
                c.ellipse(x, base, half - 3, size / 9, GOLD, 215);
                c.ellipse(x, base, half - 6, size / 9 - 2, INK, 214);
            }
            let lift = figure.lift
                + if a.airborne && !figure.falling {
                    size / 7 + (phase as i32 & 1) * 2
                } else {
                    0
                };
            let r = Rect::new(x - half, y - half - size / 12 - lift, size, size);
            c.paint(&figure.tile, r, 0xffefe1, figure.flash);
            figure.accent(c, x, y - size / 12 - lift, size);
            if a.hostile && !figure.falling {
                // Keep the badge inside its actual hit tile. An airborne
                // creature may float over the edge of the row above it.
                threat_badge(c, Rect::new(x - half, y - half, size, size), a.injury);
            }
            let (cell_x, cell_y) = lens.xy(x, y);
            if piles.contains_key(&Position {
                x: cell_x,
                y: cell_y,
                z: a.position.z,
            }) {
                c.ellipse(x + size / 3, base, 9, 9, INK, 218);
                c.tile(
                    &icons::icon(Icon::Take),
                    Rect::new(x + size / 3 - 9, base - 9, 18, 18),
                )
            }
        }
        if let Some(at) = highlight {
            let (x, y) = lens.pixel(at);
            if bounds.has((x, y)) {
                let color = if aim { ROSE } else { GOLD };
                c.tint(Rect::new(x - half, y - half, size, size), color, 27);
                for dx in [-1, 1] {
                    for dy in [-1, 1] {
                        let px = x + (half - 2) * dx;
                        let py = y + (half - 2) * dy;
                        c.fill(
                            Rect::new(px - if dx > 0 { size / 4 } else { 0 }, py, size / 4 + 2, 2),
                            color,
                        );
                        c.fill(
                            Rect::new(px, py - if dy > 0 { size / 4 } else { 0 }, 2, size / 4 + 2),
                            color,
                        );
                    }
                }
            }
        }
        self.playback.draw_departed(c, lens);
        self.playback.draw_effects(c, lens, v);
        if let Some((at, shade)) = self.goal(v) {
            // Keep all four corners free for stairs, threats, loot and traps.
            let (x, y) = lens.pixel(at);
            let radius = (size / 7).clamp(5, 11);
            goal_star(c, x, y - half + radius / 2 + 1, radius, shade);
        }
        if let Some((r, up, shade)) = landing {
            stair_badge(c, r, up, shade);
        }
        for (r, shade) in warnings {
            trap_badge(c, r, shade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};
    #[test]
    fn select_the_last_drawn_body_at_the_nearest_disclosed_height() {
        let mut v = view();
        let board = Board::default();
        let mut feet = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
        feet.position = v.feet;
        feet.position.x += 1;
        let mut head = feet.clone();
        head.position.z += 1;
        let mut bird = head.clone();
        bird.id = tor_protocol::ActorTarget::from_digest([213; 32]);
        bird.position.z += 1;
        let xy = (feet.position.x, feet.position.y);
        for (bodies, expected) in [
            (vec![feet.clone(), head.clone()], feet.position),
            (vec![head.clone(), feet.clone()], feet.position),
            (
                vec![feet.clone(), bird.clone(), head.clone()],
                bird.position,
            ),
            (
                vec![bird.clone(), feet.clone(), head.clone()],
                feet.position,
            ),
            (vec![bird.clone()], bird.position),
        ] {
            v.actors = bodies;
            assert_eq!(board.at(&v, xy), Some(expected));
        }
    }

    #[test]
    fn a_hostile_keeps_the_rose_rim_as_the_injury_colour_changes() {
        for size in [32, 64, 96] {
            let lens = Lens { x: 56, y: 90, size };
            let mut v = view();
            v.visible = vec![cell(0, 0), cell(1, 0)];
            let (x, y) = lens.pixel(v.visible[1].position);
            let top = y - size / 2 - size / 12;
            for (hostile, injury, core) in [
                (false, None, 0),
                (true, None, 0xb22e49),
                (true, Some(Injury::BadlyWounded), 0xffb552),
                (true, Some(Injury::NearDeath), LIGHT),
            ] {
                let guest = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
                guest.hostile = hostile;
                guest.injury = injury;
                let mut board = Board::default();
                board.update(None, &v, 0);
                let mut c = Canvas::new(260, 180);
                board.draw(&v, &mut c, lens, 0, None, false);
                let badge = c
                    .pixels
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &color)| {
                        let px = i as i32 % c.w;
                        let py = i as i32 / c.w;
                        ((x..x + size / 2).contains(&px) && (top..top + size / 3).contains(&py))
                            .then_some(color)
                    })
                    .collect::<Vec<_>>();
                let rim = badge.iter().filter(|&&color| color == ROSE).count();
                // Even its highest red pixel is inside the square it selects.
                assert!(c.pixels.iter().enumerate().all(|(i, &color)| color != ROSE
                    || lens.xy(i as i32 % c.w, i as i32 / c.w) == (1, 0)));
                if hostile {
                    assert!(rim >= if size == 32 { 24 } else { 40 });
                    assert!(badge.contains(&core));
                } else {
                    assert_eq!(rim, 0);
                }
            }
        }
    }

    #[test]
    fn a_goal_star_follows_the_disclosed_cell_on_the_field_and_both_maps() {
        use tor_protocol::{GoalView, UserMessageSegment};
        let mut o = tor_client_common::test_support::observation();
        o.visible_actors.clear();
        let mut at = cell(1, 0);
        at.stairs_up = true;
        let mut c = Canvas::new(320, 180);
        let area = Rect::new(0, 0, c.w, c.h);
        for hidden in [true, false] {
            o.visible_cells = vec![cell(0, 0), at.clone()];
            o.combat.as_mut().unwrap().goal = Some(GoalView {
                segments: vec![UserMessageSegment::Text("Find the landing.".into())],
                cell: Some(if hidden {
                    "unknown".into()
                } else {
                    at.key.clone()
                }),
            });
            let v = crate::tests::observed_view(o.clone());
            let mut b = Board::default();
            b.update(None, &v, 1);
            let check = |c: &Canvas, lens: Lens| {
                let (x, y) = lens.pixel(at.position);
                let radius = lens.size / 2;
                let marked = c.pixels.iter().enumerate().any(|(i, color)| {
                    let px = i as i32 % c.w;
                    let py = i as i32 / c.w;
                    *color == 0xe6a6ff
                        && (x - radius..x + radius).contains(&px)
                        && (y - radius..y + radius).contains(&py)
                });
                assert_eq!(marked, !hidden, "tile size {}", lens.size);
            };
            for size in [32, 64, 112] {
                let lens = Lens { x: 72, y: 90, size };
                b.draw(&v, &mut c, lens, 1, Some(at.position), false);
                check(&c, lens);
            }
            let full = b.explored(&v, &mut c, area, &MapCamera::default());
            check(&c, full);
            let small = b.overview(&v, &mut c, area, 8);
            check(&c, small);
        }
    }

    #[test]
    fn a_remembered_goal_is_dim_and_a_departed_floor_has_no_marker() {
        let mut v = view();
        let target = cell(-2, 1);
        v.hud.goal_position = Some(target.position);
        v.memory = vec![serde_json::from_value(serde_json::json!({
            "key":target.key,"position":target.position
        }))
        .unwrap()];
        let mut board = Board::default();
        board.update(None, &v, 1);
        let mut c = Canvas::new(240, 200);
        let lens = Lens {
            x: 180,
            y: 60,
            size: 48,
        };
        board.draw(&v, &mut c, lens, 1, None, false);
        assert!(c.pixels.contains(&mix(GOAL, INK, 80)));
        assert!(!c.pixels.contains(&GOAL));
        v.feet.z += 1;
        board.update(None, &v, 2);
        board.draw(&v, &mut c, lens, 2, None, false);
        assert!(!c.pixels.contains(&mix(GOAL, INK, 80)));
    }

    #[test]
    fn stair_badge_follows_only_the_disclosed_landing_and_preserves_dim_light() {
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0)];
        let mut b = Board::default();
        let mut c = Canvas::new(128, 128);
        for size in [32, 48, 64, 112] {
            let lens = Lens { x: 64, y: 64, size };
            let radius = (size / 6).clamp(6, 11);
            let center = 64 - size / 2 + radius + 2;
            for up in [true, false] {
                for lit in [true, false] {
                    let landing = &mut v.visible[0];
                    landing.stairs_up = up;
                    landing.stairs_down = !up;
                    landing.lit = lit;
                    b.update(None, &v, 0);
                    b.draw(&v, &mut c, lens, 1000, Some(v.feet), false);
                    let color = mix(
                        if up { SEA } else { STAIR_DOWN },
                        INK,
                        if lit { 0 } else { 75 },
                    );
                    // Compare the arrowhead and stem, not only the badge color.
                    let dir = if up { 1 } else { -1 };
                    let edge = (center - 2) as usize;
                    let head = (center - dir) as usize * 128 + edge;
                    let tail = (center + dir) as usize * 128 + edge;
                    assert_eq!(c.pixels[head], INK);
                    assert_eq!(c.pixels[tail], color);
                    b.columns.get_mut(&(0, 0)).unwrap().seen = false;
                    b.draw(&v, &mut c, lens, 1000, None, false);
                    assert_ne!(c.pixels[tail], color);
                }
            }
        }
    }

    #[test]
    fn trap_warning_survives_loot_bodies_stairs_and_selection() {
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(0, 0)];
        v.actors.retain(|a| a.is_self);
        v.items.push(model::GroundItem {
            id: tor_protocol::ItemTarget::from_digest([7; 32]),
            position: v.feet,
            name: "torch".into(),
            description: String::new(),
            model: model::ItemModel::Torch,
            surface: Default::default(),
            corpse_model: model::CreatureModel::Placeholder,
            corpse_seed: None,
            corpse_gender: None,
            class: tor_protocol::ItemClass::Tool,
            quantity: 1,
            reachable: true,
        });
        let mut b = Board::default();
        let mut c = Canvas::new(96, 96);
        for stairs in [false, true] {
            for size in [32, 48, 64] {
                for known in [false, true] {
                    v.visible[0].trap = known.then(|| tor_protocol::TrapView {
                        id: tor_protocol::TrapTarget::from_digest([47; 32]),
                        family: None,
                        reachable: true,
                    });
                    v.visible[0].stairs_up = stairs;
                    b.update(None, &v, 0);
                    let lens = Lens { x: 48, y: 48, size };
                    b.draw(&v, &mut c, lens, 1000, Some(v.feet), false);
                    let mut alert = 0;
                    for y in 48..48 + size / 2 {
                        for x in 48 - size / 2..48 {
                            alert += usize::from(c.pixels[(y * 96 + x) as usize] == ROSE);
                        }
                    }
                    assert_eq!(alert >= 8, known, "size {size}, stairs {stairs}");
                }
            }
        }
    }

    #[test]
    fn map_distinguishes_current_and_remembered_landmarks() {
        let mut v = view();
        v.feet = cell(0, 0).position;
        v.visible = vec![cell(1, 0)];
        v.actors.clear();
        let mut b = Board::default();
        b.update(None, &v, 0);
        let mut c = Canvas::new(192, 128);
        for kind in ["wall", "stairs", "door", "trap"] {
            let mut draw = |seen| {
                let col = b.columns.get_mut(&(1, 0)).unwrap();
                col.wall = kind == "wall";
                col.up = kind == "stairs";
                col.door = (kind == "door").then_some(false);
                col.trap = kind == "trap";
                col.seen = seen;
                col.lit = seen;
                let lens = b.overview(&v, &mut c, Rect::new(0, 0, 192, 128), 24);
                let (x, y) = lens.pixel(v.visible[0].position);
                let start = ((y - 10) * c.w + x - 10) as usize;
                c.pixels[start..start + 20].to_vec()
            };
            let present = draw(true);
            let remembered = draw(false);
            assert_ne!(present, remembered, "{kind} should fade out of sight");
            assert!(remembered.iter().any(|&pixel| pixel != INK));
        }
    }

    #[test]
    fn holes_and_low_ceilings_look_different_from_level_ground() {
        let draw = |height: i32, solid: bool| {
            let mut v = view();
            v.feet = cell(0, 0).position;
            let mut extra = cell(1, 0);
            extra.position.z = height;
            extra.wall = solid;
            v.visible = vec![cell(0, 0), cell(1, 0), extra];
            v.memory.clear();
            v.items.clear();
            v.actors.clear();
            let mut board = Board::default();
            board.update(None, &v, 0);
            let mut c = Canvas::new(64, 64);
            board.draw(
                &v,
                &mut c,
                Lens {
                    x: -32,
                    y: 32,
                    size: 64,
                },
                460,
                None,
                false,
            );
            c.pixels
        };
        let floor = draw(2, false);
        let hole = draw(-1, false);
        let overhead = draw(1, true);
        assert!(floor != hole && floor != overhead && hole != overhead);
        assert!(floor == draw(1, false));
    }
    #[test]
    fn translation_zoom_and_negative_cell_edges_hit_the_painted_tile() {
        for size in [32, 48, 64, 80, 96] {
            let lens = Lens {
                x: 521,
                y: 298,
                size,
            };
            let (x, y) = lens.pixel(cell(-2, 3).position);
            assert_eq!(lens.xy(x - size / 2, y), (-2, 3));
            assert_eq!(lens.xy(x - size / 2 - 1, y), (-3, 3));
            assert_eq!(lens.xy(x, y + size / 2), (-2, 4));
        }
    }
    #[test]
    fn supporting_floor_is_used_without_hiding_the_open_space_and_memory_clears() {
        let mut v = view();
        v.feet = cell(0, 0).position;
        let mut floor = cell(3, 4);
        floor.position.z = -1;
        floor.wall = true;
        v.visible = vec![floor, cell(3, 4)];
        let mut b = Board::default();
        b.update(None, &v, 1);
        let c = b.columns[&(3, 4)];
        assert_eq!(c.source, 0);
        assert!(!c.wall);
        v.visible.clear();
        b.update(None, &v, 2);
        assert!(b.at(&v, (3, 4)).is_none());
    }
}
