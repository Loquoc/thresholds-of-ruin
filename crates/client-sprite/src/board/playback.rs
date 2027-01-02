//! Present one batch from the shared action compositor at a time. Positions
//! always belong to the current disclosure. Locomotion interpolates *back*
//! from those positions, and never submits an action or advances the game.
use super::{effects, Lens};
use crate::{canvas::Canvas, cast::Motion};
use std::collections::{BTreeMap, BTreeSet};
use tor_client_3d_model::{self as model, Actor, Cmd, Happening, View};
use tor_client_common::compositor::{ActorSpan, SpanKind};
use tor_protocol::{ActorTarget as Id, Position};
mod combat;
mod ground;
mod paint;
mod travel;
use combat::Gesture;
use ground::{GroundOrigin, GroundTransfers};

type Offset = (i32, i32);

fn delta(from: Position, to: Position) -> Offset {
    (to.x.saturating_sub(from.x), to.y.saturating_sub(from.y))
}
fn facing((dx, dy): Offset) -> Offset {
    (dx.signum(), dy.signum())
}
fn direction(d: tor_protocol::Direction) -> Offset {
    let (x, y, _) = model::offset(d);
    (x, y)
}
fn adjacent((x, y): Offset) -> bool {
    x.unsigned_abs() <= 1 && y.unsigned_abs() <= 1 && (x, y) != (0, 0)
}
fn body(v: &View, id: Id) -> Option<&Actor> {
    v.actors.iter().find(|a| a.id == id)
}

#[derive(Clone, Copy, Debug)]
struct Window {
    start: u64,
    end: u64,
}
impl Window {
    fn at(start: u64, length: u64) -> Self {
        Self {
            start,
            end: start + length,
        }
    }
    fn active(self, t: u64) -> bool {
        (self.start..self.end).contains(&t)
    }
    fn phase(self, t: u64, n: u64) -> u8 {
        ((t.saturating_sub(self.start) * n / (self.end - self.start).max(1)).min(n - 1)) as u8
    }
    fn remaining(self, t: u64, size: i32) -> i32 {
        let length = (self.end - self.start).max(1) as i32;
        let k = self.end.saturating_sub(t).min(length as u64) as i32;
        // Constant speed keeps consecutive legs moving across the cell
        // boundary. Camera and bodies use the same sub-tile sample.
        (i64::from(size) * i64::from(k) / i64::from(length)) as i32
    }
}

#[derive(Clone, Copy, Debug)]
struct Walk {
    time: Window,
    dir: Offset,
    side: u8,
    // The movement still to come after this step of a visible multi-step run.
    ahead: Offset,
}

#[derive(Clone, Copy, Debug)]
struct Act {
    time: Window,
    contact: u64,
    ordinal: Option<u16>,
    gesture: Gesture,
    preparing: bool,
}
impl Act {
    fn phase(self, t: u64) -> u8 {
        if self.preparing || t < self.contact {
            Window {
                start: self.time.start,
                end: self.contact,
            }
            .phase(t, 3)
        } else {
            3 + Window {
                start: self.contact,
                end: self.time.end,
            }
            .phase(t, 5)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Response {
    Hurt,
    Miss,
    Fallen,
}
#[derive(Clone, Copy)]
enum Use {
    Take,
    Drop,
    Handle(tor_protocol::ItemWorkKind),
}
#[derive(Clone, Copy)]
struct Prop {
    time: Window,
    model: model::ItemModel,
    surface: model::ItemSurface,
    usage: Use,
    side: i32,
    ground: Option<GroundOrigin>,
}
struct Reaction {
    time: Window,
    kind: Response,
    at: Position,
    dir: Offset,
}
// The bar shows the net change between two pictures of this hero. Start the
// short-lived trail at actual contact, even if the tablet presented it late.
struct HealthPulse {
    previous: u64,
    cue: u64,
    shown: Option<u64>,
}

#[derive(Clone, Copy)]
struct CorpsePlacement {
    id: tor_protocol::ItemTarget,
    slot: usize,
}

struct Departed {
    actor: Actor,
    corpse: Option<CorpsePlacement>,
}

#[derive(Default)]
pub(super) struct Playback {
    // A later revision of an existing compositor span may close it, or add
    // another blow. Only new blows are cues, never another copy of the step.
    generation: u64,
    seen: BTreeMap<usize, usize>,
    feet: BTreeSet<Id>,
    prepared: BTreeMap<Id, Gesture>,
    hint: Option<Gesture>,
    headings: BTreeMap<Id, Offset>,
    fallen: BTreeMap<Id, Departed>,
    camera: Option<(Window, Offset)>,
    pub(super) tracked: bool,
    stride_limit: u64,
    walk_end: u64,
    follow: Option<Id>,
    leads: BTreeMap<Id, travel::Lead>,
    walks: BTreeMap<Id, Vec<Walk>>,
    actions: BTreeMap<Id, Vec<Act>>,
    responses: BTreeMap<Id, Vec<Reaction>>,
    bursts: Vec<(u64, effects::Burst)>,
    prop: Option<Prop>,
    ground: GroundTransfers,
    recovery: Option<Window>,
    health: Option<HealthPulse>,
    door: Option<Position>,
    // Playback uses local milliseconds. Stop acquiring pictures while a
    // movement is on screen, but never accumulate a second history of views.
    began: u64,
    hold: u64,
    end: u64,
    presented: u64,
    first_frame: bool,
    last: u64,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Sample {
    pub pose: &'static str,
    pub phase: u8,
    pub impact: bool,
    pub effect: bool,
}

impl Playback {
    // On a slower tablet, leave at least a few presentations for each stride.
    // A stall before the first draw must not let the next update overtake
    // a step. Only explicit suspension can retire an unfinished walk.
    fn time(&self, now: u64) -> u64 {
        let gap = now.saturating_sub(self.last);
        if self.first_frame && gap > 350 {
            return 0;
        }
        if self.presented < self.walk_end {
            // At least four samples per leg, even under load or after a
            // delayed present. Never let wall time skip a bend in the route.
            return self.presented + gap.min(self.stride_limit);
        }
        let wall = now.saturating_sub(self.began);
        if gap > 350 || wall > self.end * 3 + 200 {
            wall
        } else {
            self.presented + gap.min(60)
        }
    }
    pub(super) fn ground_rows<'a>(&'a self, v: &'a View) -> Option<Vec<&'a model::GroundItem>> {
        self.ground.rows(v, self.presented)
    }
    pub(super) fn last_draw(&self) -> u64 {
        self.last
    }
    pub(super) fn presented(&mut self, now: u64) {
        self.presented = self.time(now);
        if let Some(change) = self.health.as_mut() {
            if self.presented >= change.cue {
                change.shown.get_or_insert(now);
            }
        }
        if self.first_frame && now.saturating_sub(self.last) > 350 {
            self.began = now;
        }
        self.first_frame = false;
        self.last = now;
    }
    pub(super) fn health_trail(&self) -> Option<(u64, i32)> {
        let pulse = self.health.as_ref()?;
        let age = self.last.saturating_sub(pulse.shown?);
        // Hold, then retreat toward the current health. No input delay.
        let remaining = 1300_u64.saturating_sub(age).min(900);
        (remaining > 0).then_some((pulse.previous, (remaining * 256 / 900) as i32))
    }

    pub(super) fn suspend(&mut self) {
        self.health = None;
        self.leads.clear();
        self.clear_motion();
    }

    fn clear_motion(&mut self) {
        self.first_frame = false;
        self.hold = 0;
        self.end = 0;
        self.camera = None;
        self.tracked = false;
        self.stride_limit = 50;
        self.walk_end = 0;
        self.walks.clear();
        self.actions.clear();
        self.responses.clear();
        self.fallen.clear();
        self.bursts.clear();
        self.prop = None;
        self.ground.finish();
        self.recovery = None;
        self.door = None;
    }
    pub(super) fn holding(&self, now: u64) -> bool {
        self.presented < self.walk_end || self.time(now) < self.hold
    }
    pub(super) fn animated(&self, now: u64) -> bool {
        self.presented < self.walk_end || self.time(now) < self.end
    }
    pub(super) fn intend(&mut self, v: &View, cmd: &Cmd) {
        self.hint = Gesture::hint(v, cmd);
    }
    pub(super) fn clear_intent(&mut self) {
        self.hint = None;
    }
    fn keep(&mut self, until: u64) {
        self.hold = self.hold.max(until);
        self.end = self.end.max(until + 30);
    }
    pub(super) fn update(&mut self, old: &View, v: &View, travel: Offset, now: u64) {
        self.began = now;
        self.presented = 0;
        self.last = now;
        self.clear_motion();
        self.feet.retain(|id| body(v, *id).is_some());
        let same_body = |id: Id| {
            body(old, id)
                .zip(body(v, id))
                .is_some_and(|(a, b)| a.model == b.model && a.is_self == b.is_self)
        };
        self.headings.retain(|id, _| same_body(*id));
        self.prepared.retain(|id, _| {
            if !same_body(*id) {
                return false;
            }
            let finishing = v.activity.spans.iter().any(|(_, s)| {
                s.actor == *id
                    && (!s.strikes.is_empty() || matches!(s.kind, SpanKind::FollowThrough { .. }))
            }) || Gesture::for_actor(v, *id).is_some();
            if finishing {
                return true;
            }
            if body(v, *id).is_some_and(|a| a.is_self) {
                return !v.hud.dead
                    && !v.hud.terminal
                    && (v.hud.attacking.is_some()
                        || v.hud.sequence.is_some()
                        || (!v.picture_current && !v.can_act));
            }
            self.generation == v.activity.generation
        });
        if self.generation != v.activity.generation {
            self.generation = v.activity.generation;
            self.seen.clear();
        }
        let mut spans = Vec::new();
        for (index, span) in &v.activity.spans {
            let earlier = self.seen.insert(*index, span.strikes.len());
            if earlier.is_none_or(|n| n < span.strikes.len()) && body(v, span.actor).is_some() {
                spans.push((span, earlier));
            }
        }
        spans.sort_by_key(|(span, _)| (span.start, span.frame));
        self.steps(old, v, travel, &spans);
        self.combat(old, v, &spans);
        self.first_frame = self.camera.is_some()
            || !self.walks.is_empty()
            || !self.responses.is_empty()
            || self.actions.values().flatten().any(|a| !a.preparing);
    }
}
