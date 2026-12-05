//! Temporary glyphs, never map memory. Inspired by NetHack's beam trail versus
//! moving missile presentation, implemented independently over disclosed anchors.
use crate::map::MapTile;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::Duration,
};
use tor_client_common::{
    compositor::{Flight, Timeline},
    ClientState, Palette,
};
use tor_protocol::{
    EffectAnchor, EffectAppearance, EffectDelivery, EffectPresentation, Observation, Position,
    StateView,
};

// Keep a short queue even for busy spectator streams. Overflow fast-forwards
// pending presentation rather than delaying the authoritative observation.
const MAX_PROJECTILE_BEATS: usize = 4;
const MAX_ANIMATIONS: usize = 64;
const STEP_MS: u64 = 60;
const TELEPORT_POINT_MS: u64 = 180;
const RAY_STEP_MS: u64 = 110;
const RAY_HOLD_MS: u64 = 250;
const MAX_DURATION_MS: u64 = 1800;

#[derive(Clone, Debug)]
struct Point {
    key: String,
    glyph: char,
    direction_neighbor: Option<String>,
}
#[derive(Clone, Debug)]
struct Animation {
    segments: Vec<Vec<Point>>,
    trail: bool,
    color: u32,
    object: Option<tor_protocol::ObjectPresentation>,
    elapsed: Duration,
    travel_ms: u64,
    steps: usize,
    gap_steps: usize,
}

#[derive(Default, Debug)]
pub struct EffectAnimations {
    active: VecDeque<Animation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct EffectGlyph {
    pub position: Position,
    pub glyph: char,
    pub color: u32,
}

impl EffectAnimations {
    pub fn clear(&mut self) {
        self.active.clear();
    }
    fn push(&mut self, flight: &Flight) {
        let Flight {
            anchors,
            delivery,
            presentation,
            segments,
            ..
        } = flight;
        self.push_disclosed(anchors, *delivery, presentation, segments);
    }

    /// Add a disclosed flight. The shared timeline supplies these fields in play.
    pub fn push_disclosed(
        &mut self,
        anchors: &[EffectAnchor],
        delivery: EffectDelivery,
        presentation: &EffectPresentation,
        segments: &[Vec<Position>],
    ) {
        let appearance = &presentation.form;
        // Area previews are not fake traveling projectiles. The teleport
        // styles opt in only to an independently disclosed, anchored point.
        let teleport_point = delivery == EffectDelivery::Area
            && matches!(
                (appearance, presentation.style.as_deref()),
                (EffectAppearance::Flash, Some("teleport.departure"))
                    | (EffectAppearance::Halo, Some("teleport.arrival"))
            )
            && matches!((anchors, segments), ([anchor], [segment])
                if segment.as_slice() == [anchor.position]);
        if *appearance == EffectAppearance::StatusIndicator
            || (delivery == EffectDelivery::Area && !teleport_point)
        {
            return;
        }
        let keys: BTreeMap<_, _> = anchors
            .iter()
            .map(|a| (a.position, a.key.as_str()))
            .collect();
        let mut paths = Vec::new();
        for segment in segments {
            // Missing anchors break, rather than bridge, an unrenderable path.
            let mut path = Vec::new();
            for (i, position) in segment.iter().enumerate() {
                if let Some(key) = keys.get(position) {
                    let neighbor = if i > 0 {
                        segment.get(i - 1)
                    } else {
                        segment.get(i + 1)
                    };
                    let glyph = match appearance {
                        EffectAppearance::Bolt => {
                            neighbor.map_or('*', |p| direction(*position, *p))
                        }
                        EffectAppearance::Missile => '*', // item identity is not disclosed by this contract
                        EffectAppearance::Halo => 'o',
                        EffectAppearance::Cloud => '#',
                        _ => '*',
                    };
                    path.push(Point {
                        key: (*key).to_owned(),
                        glyph,
                        direction_neighbor: (*appearance == EffectAppearance::Bolt)
                            .then(|| neighbor.and_then(|p| keys.get(p)).map(|k| (*k).to_owned()))
                            .flatten(),
                    });
                } else if !path.is_empty() {
                    paths.push(std::mem::take(&mut path));
                }
            }
            if !path.is_empty() {
                paths.push(path);
            }
        }
        if paths.is_empty() {
            return;
        }
        if self.active.len() == MAX_ANIMATIONS {
            self.active.pop_front();
        }
        let gap_steps = usize::from(delivery == EffectDelivery::Projectile);
        let steps = paths.iter().map(Vec::len).sum::<usize>() + gap_steps * (paths.len() - 1);
        let trail = delivery == EffectDelivery::Ray;
        let step_ms = if teleport_point {
            TELEPORT_POINT_MS
        } else if trail {
            RAY_STEP_MS
        } else {
            STEP_MS
        };
        self.active.push_back(Animation {
            segments: paths,
            trail,
            color: visual_color(presentation.visual),
            object: presentation.object.clone(),
            elapsed: Duration::ZERO,
            travel_ms: step_ms.saturating_mul(steps as u64).min(MAX_DURATION_MS),
            steps,
            gap_steps,
        });
    }
    /// Cosmetic time only; never sleeps, delays input, or advances simulation.
    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let was_active = !self.active.is_empty();
        for animation in &mut self.active {
            animation.elapsed = animation.elapsed.saturating_add(elapsed);
        }
        self.active.retain(|a| {
            let hold_ms = if a.trail { RAY_HOLD_MS } else { 0 };
            a.elapsed.as_millis() < u128::from((a.travel_ms + hold_ms).min(MAX_DURATION_MS))
        });
        was_active
    }
    pub fn glyphs(&self, observation: &Observation) -> Vec<EffectGlyph> {
        self.glyphs_with_palette(observation, &tor_client_common::Palette::default())
    }
    pub fn glyphs_with_palette(
        &self,
        observation: &Observation,
        palette: &tor_client_common::Palette,
    ) -> Vec<EffectGlyph> {
        if self.active.is_empty() {
            return Vec::new();
        }
        // Cell identity, not old coordinates, anchors effects across observer movement.
        // No remembered or now-hidden cell may receive a transient glyph.
        // A physical cell may have multiple portal images. Do not choose one
        // arbitrarily, even when its duplicate happens to share coordinates.
        let mut cells = BTreeMap::new();
        for cell in &observation.visible_cells {
            cells
                .entry(cell.key.as_str())
                .and_modify(|position| *position = None)
                .or_insert(Some(cell.position));
        }
        let mut glyphs = Vec::new();
        for a in &self.active {
            // During the hold, keep the final visible segment on the map.
            let step = (a.elapsed.as_millis() * a.steps as u128 / u128::from(a.travel_ms))
                .min(a.steps as u128 - 1) as usize;
            let mut offset = 0;
            for path in &a.segments {
                let end = offset + path.len();
                if step < end {
                    let index = step.saturating_sub(offset);
                    let range = if a.trail {
                        0..index + 1
                    } else {
                        index..index + 1
                    };
                    for point in &path[range] {
                        if let Some(Some(position)) = cells.get(point.key.as_str()) {
                            glyphs.push(EffectGlyph {
                                position: *position,
                                glyph: if matches!(point.glyph, '-' | '|' | '/' | '\\') {
                                    point
                                        .direction_neighbor
                                        .as_deref()
                                        .and_then(|key| cells.get(key).copied().flatten())
                                        .filter(|p| {
                                            p.x.abs_diff(position.x) <= 1
                                                && p.y.abs_diff(position.y) <= 1
                                                && p.z == position.z
                                        })
                                        .map_or('*', |p| direction(*position, p))
                                } else {
                                    a.object
                                        .as_ref()
                                        .and_then(|object| {
                                            tor_client_common::presentation::resolve(
                                                palette,
                                                object.asset.as_deref(),
                                            )
                                        })
                                        .map_or(point.glyph, |entry| entry.ascii.glyph)
                                },
                                color: a.color,
                            });
                        }
                    }
                    break; // segment boundaries clear the old trail
                }
                offset = end + a.gap_steps;
                if step < offset {
                    break; // no glyph traverses an undisclosed gap
                }
            }
        }
        glyphs
    }
}

/// In-progress visual beats hold the picture they started in, not the newest
/// observation or map memory. Commands still use the live client state.
#[derive(Default, Debug)]
pub struct Playback {
    projectiles: VecDeque<ProjectileBeat>,
    independent: EffectAnimations,
}

#[derive(Debug)]
pub struct ProjectileBeat {
    frame: u64,
    picture: Arc<StateView>,
    tiles: Vec<MapTile>,
    animation: EffectAnimations,
}

impl ProjectileBeat {
    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn observation(&self) -> &Observation {
        &self.picture.observation
    }

    pub fn tiles(&self) -> &[MapTile] {
        &self.tiles
    }
}

impl Playback {
    pub fn clear(&mut self) {
        self.projectiles.clear();
        self.independent.clear();
    }

    /// Return to the live map if there was anything to skip.
    pub fn skip_projectiles(&mut self) -> bool {
        let pending = !self.projectiles.is_empty();
        self.projectiles.clear();
        pending
    }

    pub fn contains_frame(&self, frame: u64) -> bool {
        self.projectiles.iter().any(|beat| beat.frame == frame)
    }

    pub fn current(&self) -> Option<&ProjectileBeat> {
        self.projectiles.front()
    }

    /// Never keep an old camera on screen when live input has moved to
    /// another origin (including a same-coordinate cell on another level).
    pub fn align_to(&mut self, live: &Observation) {
        fn key_at_origin(view: &Observation) -> Option<&str> {
            view.visible_cells
                .iter()
                .find(|cell| cell.position == view.position)
                .map(|cell| cell.key.as_str())
        }

        fn plane_key(view: &Observation) -> Option<&str> {
            view.plane.as_ref().map(|view| view.plane.key.as_str())
        }

        if let Some(beat) = self.current() {
            let pinned = beat.observation();
            if pinned.position != live.position
                || pinned.self_target != live.self_target
                || pinned.level_name != live.level_name
                || plane_key(pinned) != plane_key(live)
                || key_at_origin(pinned) != key_at_origin(live)
            {
                self.skip_projectiles();
            }
        }
    }

    /// The outcome arrives before its result picture. Bind flights to the
    /// map that was observed at their timeline frame, once, not per repaint.
    pub fn record(&mut self, timeline: &Timeline, state: &ClientState, palette: &Palette) {
        let mut animation = EffectAnimations::default();
        for flight in timeline.flights() {
            if flight.delivery == EffectDelivery::Projectile {
                animation.push(flight);
            } else {
                self.independent.push(flight);
            }
        }
        if animation.active.is_empty() {
            return;
        }
        let [frame] = timeline.frames() else {
            debug_assert!(false, "one timeline update per captured picture");
            return;
        };
        if self.projectiles.len() == MAX_PROJECTILE_BEATS {
            self.skip_projectiles();
        }
        self.projectiles.push_back(ProjectileBeat {
            frame: frame.sequence,
            picture: state.picture(),
            tiles: crate::render::map_tiles(state, palette),
            animation,
        });
    }

    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let mut dirty = self.independent.advance(elapsed);
        if let Some(beat) = self.projectiles.front_mut() {
            dirty |= beat.animation.advance(elapsed);
            if beat.animation.active.is_empty() {
                self.projectiles.pop_front();
            }
        }
        dirty
    }

    pub fn glyphs(&self, observation: &Observation, palette: &Palette) -> Vec<EffectGlyph> {
        let mut glyphs = self.independent.glyphs_with_palette(observation, palette);
        if let Some(beat) = self.current() {
            glyphs.extend(beat.animation.glyphs_with_palette(observation, palette));
        }
        glyphs
    }
}

fn direction(a: Position, b: Position) -> char {
    let dx = i64::from(a.x) - i64::from(b.x);
    let dy = i64::from(a.y) - i64::from(b.y);
    match (dx.signum(), dy.signum()) {
        (0, 0) => '*',
        (0, _) => '|',
        (_, 0) => '-',
        (x, y) if x == y => '\\',
        _ => '/',
    }
}
fn visual_color(visual: tor_protocol::EffectVisual) -> u32 {
    use tor_protocol::EffectVisual;
    match visual {
        EffectVisual::Flame => 0xff8b38,
        EffectVisual::Frost => 0x8ae9ff,
        EffectVisual::Sparks => 0xffed71,
        EffectVisual::Vapor => 0xaacccc,
        EffectVisual::Radiance => 0xffefbb,
        EffectVisual::Neutral => 0xe7e7ff,
    }
}
