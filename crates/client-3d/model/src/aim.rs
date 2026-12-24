//! Aiming ray stepping, server-disclosed range bands, and sticky projectile
//! weapon/ammunition memory.
//!
//! Range classification uses only `ProjectileRangeView` disclosed by the server
//! (`short_cells`, `long_cells`) and Chebyshev distance, matching the simulation's
//! flight-aim check and `tor-client-ascii` (teal = short, gold = long, red = out/blocked).
use crate::View;
use std::collections::HashMap;
use tor_protocol::{ItemTarget, Position, ProjectileRangeView};

/// Color-coded range band for a hovered/targeted cell during aiming.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeBand {
    /// Within `short_cells` and unobstructed along the disclosed floor line (teal).
    Short,
    /// Beyond `short_cells` up to `long_cells` and unobstructed (gold).
    Long,
    /// Zero offset, beyond `long_cells`, or obstructed by a disclosed solid cell (red).
    OutOfRange,
}

impl RangeBand {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Short => "Short range",
            Self::Long => "Long range",
            Self::OutOfRange => "Out of range",
        }
    }
}

/// One cell along the 3D aiming ray from the character's feet toward the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimRayCell {
    pub position: Position,
    pub band: RangeBand,
    pub blocked: bool,
}

/// Chebyshev distance matching `ProjectileRangeView`'s physical-cell contract.
pub fn chebyshev_distance(a: Position, b: Position) -> u32 {
    let dx = (i64::from(a.x) - i64::from(b.x)).unsigned_abs();
    let dy = (i64::from(a.y) - i64::from(b.y)).unsigned_abs();
    let dz = (i64::from(a.z) - i64::from(b.z)).unsigned_abs();
    dx.max(dy).max(dz).min(u64::from(u32::MAX)) as u32
}

/// Classify a distance against a server-disclosed `ProjectileRangeView`.
/// When no range is disclosed (e.g. a wand or directional ray), any nonzero
/// unobstructed distance returns `RangeBand::Short`.
pub fn classify_range(
    distance: u32,
    range: Option<ProjectileRangeView>,
    blocked: bool,
) -> RangeBand {
    if distance == 0 || blocked {
        return RangeBand::OutOfRange;
    }
    let Some(range) = range else {
        return RangeBand::Short;
    };
    if distance <= range.short_cells {
        RangeBand::Short
    } else if distance <= range.long_cells {
        RangeBand::Long
    } else {
        RangeBand::OutOfRange
    }
}

/// Step a 3D grid line from `view.feet` to `target` (excluding `view.feet`),
/// annotating each cell with its disclosed range band and wall obstruction state.
pub fn aim_ray_cells(
    view: &View,
    target: Position,
    range: Option<ProjectileRangeView>,
) -> Vec<AimRayCell> {
    let start = view.feet;
    let dx = i64::from(target.x) - i64::from(start.x);
    let dy = i64::from(target.y) - i64::from(start.y);
    let dz = i64::from(target.z) - i64::from(start.z);
    let steps = dx.abs().max(dy.abs()).max(dz.abs());
    if steps == 0 {
        return Vec::new();
    }
    // Bound ray length defensively to prevent giant allocations on extreme offsets.
    let bounded = steps.min(64);
    let mut cells = Vec::with_capacity(bounded as usize);
    let mut obstructed = false;

    for step in 1..=bounded {
        let t = step as f64 / steps as f64;
        let pos = Position {
            x: start.x + (dx as f64 * t).round() as i32,
            y: start.y + (dy as f64 * t).round() as i32,
            z: start.z + (dz as f64 * t).round() as i32,
        };
        let is_solid = view
            .visible
            .iter()
            .find(|cell| cell.position == pos)
            .is_some_and(|cell| cell.wall || cell.door.as_ref().is_some_and(|door| !door.open));
        let blocked = obstructed || is_solid;
        let dist = chebyshev_distance(start, pos);
        let band = classify_range(dist, range, blocked);
        cells.push(AimRayCell {
            position: pos,
            band,
            blocked,
        });
        if is_solid {
            obstructed = true;
        }
    }
    cells
}

/// Session-local sticky weapon + ammunition memory per projectile ability id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickyLoadout {
    pub source: Option<ItemTarget>,
    pub ammo: Option<ItemTarget>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectileMemory {
    by_ability: HashMap<String, StickyLoadout>,
}

impl ProjectileMemory {
    pub fn reset(&mut self) {
        self.by_ability.clear();
    }

    pub fn get(&self, ability: &str) -> StickyLoadout {
        self.by_ability.get(ability).cloned().unwrap_or_default()
    }

    pub fn remember_source(&mut self, ability: &str, source: ItemTarget) {
        self.by_ability
            .entry(ability.to_owned())
            .or_default()
            .source = Some(source);
    }

    pub fn remember_ammo(&mut self, ability: &str, ammo: ItemTarget) {
        self.by_ability.entry(ability.to_owned()).or_default().ammo = Some(ammo);
    }
}
