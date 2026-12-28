//! On a fast journey several ordered actions can precede the picture that
//! contains them. Move only by disclosed steps. The picture catches up by
//! changing coordinate systems, never by playing a second copy of a step.
use super::*;

/// Last endpoint already visited on screen, relative to the retained picture.
/// One pair per visible body suffices even for a very long journey.
#[derive(Clone, Copy, Default)]
pub(super) struct Lead {
    offset: Offset,
    through: u64,
}

fn add((x, y): Offset, (u, v): Offset) -> Offset {
    (x.saturating_add(u), y.saturating_add(v))
}
fn sub((x, y): Offset, (u, v): Offset) -> Offset {
    (x.saturating_sub(u), y.saturating_sub(v))
}

// A multi-cell creature gets one movement cue. Match the public reference
// cell (lowest then nearest) even when the head was enumerated first.
fn reference(v: &View, id: Id) -> Option<&Actor> {
    v.actors.iter().filter(|a| a.id == id).min_by_key(|a| {
        let p = a.position;
        (
            p.z,
            u64::from(p.x.unsigned_abs())
                + u64::from(p.y.unsigned_abs())
                + u64::from(p.z.unsigned_abs()),
        )
    })
}

#[derive(Default)]
struct Route {
    // Total displacement of just the new legs, in presentation cells.
    distance: Offset,
    legs: Vec<(Offset, u64)>,
    through: u64,
    // The first disclosed square and observer offset for a body entering
    // sight between pictures. The hidden approach has no walk animation.
    entrance: Option<(Position, Offset)>,
    broken: bool,
}

impl Route {
    fn extend(&mut self, span: &ActorSpan, dir: Offset) {
        let duration = span
            .end
            .tick()
            .unwrap_or_else(|| span.start.saturating_add(100))
            .saturating_sub(span.start)
            .saturating_mul(2)
            .clamp(170, 240);
        self.legs.push((dir, duration));
        self.distance = add(self.distance, dir);
        self.through = self.through.max(span.frame);
    }
}

impl Playback {
    pub(super) fn walk(&self, id: Id, t: u64) -> Option<Walk> {
        self.walks
            .get(&id)?
            .iter()
            .copied()
            .find(|a| a.time.active(t))
    }

    /// Difference from the body's pictured cell to the feet we draw. The
    /// camera takes the inverse of this exact value, including odd zooms.
    pub(in crate::board) fn displacement(&self, id: Id, t: u64, size: i32) -> Offset {
        let mut cells = self.leads.get(&id).map_or((0, 0), |lead| lead.offset);
        let mut remainder = (0, 0);
        if let Some(leg) = self.walk(id, t) {
            cells = sub(cells, leg.ahead);
            let left = leg.time.remaining(t, size);
            remainder = (leg.dir.0 * left, leg.dir.1 * left);
        }
        let pixels = |n: i32| n.saturating_mul(size).clamp(-10_000_000, 10_000_000);
        sub((pixels(cells.0), pixels(cells.1)), remainder)
    }

    pub(in crate::board) fn camera(&self, now: u64, size: i32) -> Offset {
        let t = self.time(now);
        if let Some((window, (dx, dy))) = self.camera {
            let left = window.remaining(t, size);
            return (dx * left, dy * left);
        }
        self.follow.map_or((0, 0), |id| {
            let (dx, dy) = self.displacement(id, t, size);
            (-dx, -dy)
        })
    }

    /// Use the exact stride just painted for the light on newly disclosed
    /// scenery. A slow present cannot turn the corner before the feet do.
    pub(in crate::board) fn reveal_time(&self, until: u64, now: u64) -> u64 {
        let duration = self.camera.map(|(time, _)| time.end).or_else(|| {
            self.walks
                .get(&self.follow?)?
                .last()
                .map(|leg| leg.time.end)
        });
        let Some(duration) = duration else { return now };
        let left = duration.saturating_sub(self.presented);
        until.saturating_sub(super::super::REVEAL_MS * left / duration)
    }

    pub(in crate::board) fn ahead_of_picture(&self) -> bool {
        self.follow.is_some_and(|id| self.leads.contains_key(&id))
    }

    pub(in crate::board) fn map_camera(&self, size: i32) -> Offset {
        self.camera(self.last, size)
    }

    pub(in crate::board) fn map_offset(&self, id: Id, size: i32) -> Offset {
        self.displacement(id, self.presented, size)
    }

    pub(super) fn steps(
        &mut self,
        old: &View,
        v: &View,
        travel: Offset,
        spans: &[(&ActorSpan, Option<usize>)],
    ) {
        // Raw coordinates can shift even for stationary bodies. Separate
        // that translation from the distance walked by the observer.
        let shift = add(travel, delta(v.feet, old.feet));
        let previous = std::mem::take(&mut self.leads);
        self.follow = v.actors.iter().find(|a| a.is_self).map(|a| a.id);
        let lead = |id: &Id| previous.get(id).copied().unwrap_or_default();
        let mut observer = self.follow.as_ref().map_or((0, 0), |id| lead(id).offset);
        let mut runs = BTreeMap::<Id, Route>::new();
        for id in previous.keys() {
            runs.entry(*id).or_default();
        }
        let mut starts: Vec<_> = spans
            .iter()
            .filter_map(|&(s, earlier)| earlier.is_none().then_some(s))
            .collect();
        // Actor coordinates belong to the observer at the time of that
        // outcome. Several actions can share a tick. Sequence resolves ties.
        starts.sort_by_key(|s| s.frame);
        for span in starts {
            let id = span.actor;
            match span.kind {
                SpanKind::OwnStep { direction: d } if self.follow == Some(id) => {
                    let dir = direction(d);
                    if adjacent(dir) {
                        runs.entry(id).or_default().extend(span, dir);
                        observer = add(observer, dir);
                    }
                }
                SpanKind::Step { from, to } => {
                    let run = runs.entry(id).or_default();
                    let Some(to) = to else {
                        run.broken = true;
                        continue;
                    };
                    let Some(from) = from else {
                        // Start afresh at the visible end of an entrance.
                        *run = Route {
                            entrance: Some((to, observer)),
                            ..Route::default()
                        };
                        continue;
                    };
                    let dir = delta(from, to);
                    let before = reference(old, id).filter(|_| run.entrance.is_none());
                    let connected = if let Some(start) = before {
                        let origin = add(lead(&id).offset, run.distance);
                        let relative = delta(start.position, from);
                        from.z == start.position.z
                            && (add(relative, observer) == origin
                                || relative == origin
                                || add(relative, shift) == origin)
                    } else {
                        // Folding can omit the first picture of a new body.
                        // A fully disclosed step supplies its own start.
                        let (at, offset) = *run.entrance.get_or_insert((from, observer));
                        from.z == at.z
                            && add(delta(at, from), observer) == add(offset, run.distance)
                    };
                    if !adjacent(dir) || from.z != to.z || !connected {
                        run.broken = true;
                        continue;
                    }
                    run.extend(span, dir);
                }
                _ => {}
            }
        }
        let mut camera_gap = self
            .follow
            .map_or(travel, |id| sub(travel, lead(&id).offset));
        for (id, run) in runs {
            let Some(after) = reference(v, id) else {
                continue;
            };
            let before = reference(old, id);
            if run.broken
                || before.is_some_and(|b| {
                    b.model != after.model
                        || b.is_self != after.is_self
                        || b.position.z != after.position.z
                })
            {
                continue;
            }
            let prior = lead(&id);
            let Some((start, base)) = run
                .entrance
                .or_else(|| before.map(|b| (b.position, prior.offset)))
            else {
                continue;
            };
            let pictured = if after.is_self {
                travel
            } else {
                add(delta(start, after.position), shift)
            };
            let through = prior.through.max(run.through);
            let offset = sub(add(base, run.distance), pictured);
            // Without a previous body, only a picture confirming the last
            // disclosed endpoint can anchor the walk.
            if run.entrance.is_some()
                && (after.is_self || start.z != after.position.z || offset != (0, 0))
            {
                continue;
            }
            if offset != (0, 0) {
                // A complete picture wins over a conflicting path. In
                // particular, don't glide across a teleport or a missing leg.
                if through <= v.picture_sequence
                    || (v.picture_current && v.picture_sequence != old.picture_sequence)
                {
                    continue;
                }
                self.leads.insert(id, Lead { offset, through });
            }
            if after.is_self {
                self.tracked = true;
                camera_gap = (0, 0);
            }
            if run.legs.is_empty() {
                continue;
            }
            self.prepared.remove(&id);
            let mut ahead = run.distance;
            let mut next = 0;
            let budget = if run.legs.len() > 1 {
                (640 / run.legs.len() as u64).max(100)
            } else {
                240
            };
            for (dir, duration) in run.legs {
                ahead = sub(ahead, dir);
                let time = Window::at(next, duration.min(budget));
                self.stride_limit = self.stride_limit.min((time.end - time.start) / 4);
                self.walk_end = self.walk_end.max(time.end);
                let side = if self.feet.insert(id) {
                    0
                } else {
                    self.feet.remove(&id);
                    4
                };
                self.headings.insert(id, dir);
                self.walks.entry(id).or_default().push(Walk {
                    time,
                    dir,
                    side,
                    ahead,
                });
                next = time.end;
            }
            self.keep(next);
        }
        if adjacent(camera_gap) {
            // One disclosed shift without a movement action, e.g. a push.
            self.tracked = true;
            let time = Window::at(0, 150);
            self.camera = Some((time, camera_gap));
            self.stride_limit = self.stride_limit.min(time.end / 4);
            self.walk_end = self.walk_end.max(time.end);
            self.keep(time.end);
        }
    }
}
