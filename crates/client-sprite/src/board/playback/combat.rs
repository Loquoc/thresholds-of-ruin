//! The server supplies outcomes and tempo. An intention is only a pose hint
//! for an otherwise untyped OwnWork, never evidence that it happened.
use super::*;
use tor_client_3d_model::{
    projectile_presentation::{self, ReleaseMotion},
    AbilityTarget, ProjectileStep,
};
use tor_protocol::{
    AbilityOutcome, ActivityFollowThrough, ActivityPosture, EffectAppearance, EffectDelivery,
    ItemWorkKind,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Gesture {
    pub(super) motion: Motion,
    pub(super) dir: Offset,
}
impl Gesture {
    fn new(motion: Motion, dir: Offset) -> Self {
        Self {
            motion,
            dir: facing(dir),
        }
    }
    pub(super) fn hint(v: &View, cmd: &Cmd) -> Option<Self> {
        use Motion::*;
        let target = |id| body(v, id).map_or((0, 0), |a| delta(v.feet, a.position));
        Some(match cmd {
            Cmd::Attack(id) => Self::new(Melee, target(*id)),
            Cmd::Move(d) => Self::new(Melee, direction(*d)),
            Cmd::Projectile(ProjectileStep::FireCell([x, y, _])) => Self::new(Bow, (*x, *y)),
            Cmd::Projectile(ProjectileStep::Fire(d)) => Self::new(Bow, direction(*d)),
            Cmd::Zap(_, d) => Self::new(Cast, direction(*d)),
            Cmd::ZapCell(_, [x, y, _]) => Self::new(Cast, (*x, *y)),
            Cmd::ZapSelf(_) => Self::new(Cast, (0, 0)),
            Cmd::Ability(id, aim) | Cmd::AbilityWithSupplies(id, aim, _) => {
                let motion = if v
                    .abilities
                    .iter()
                    .any(|a| &a.id == id && model::is_search_ability(a))
                {
                    Reach
                } else {
                    Cast
                };
                Self::new(
                    motion,
                    match aim {
                        AbilityTarget::Actor(id) => target(*id),
                        AbilityTarget::Cell([x, y, _]) => (*x, *y),
                        AbilityTarget::Direction(d) => direction(*d),
                    },
                )
            }
            Cmd::Take(id) => Self::new(
                Reach,
                v.items
                    .iter()
                    .find(|i| i.id == *id)
                    .map_or((0, 0), |i| delta(v.feet, i.position)),
            ),
            Cmd::Drop(_) | Cmd::Use(..) | Cmd::Door(..) | Cmd::ExamineTrap(_) | Cmd::Escape(_) => {
                Self::new(Reach, (0, 0))
            }
            _ => return None,
        })
    }
    fn physical_release(v: &View, id: Id, event: &Happening) -> Option<Self> {
        let release = projectile_presentation::release_for(event)?;
        if release.actor != id {
            return None;
        }
        let actor = body(v, id)?;
        let occupied = v
            .actors
            .iter()
            .filter(|a| a.id == id)
            .map(|a| (a.id, a.position))
            .collect();
        if !release.still_matches(model::body_anchor(actor, &occupied), &actor.wearing) {
            return None;
        }
        let motion = match release.motion {
            ReleaseMotion::Launcher { .. } => Motion::Bow,
            ReleaseMotion::Toss => Motion::Toss,
            ReleaseMotion::Brace => Motion::Brace,
        };
        let dir = release
            .direction
            .map_or((0, 0), |[dx, dy]| (dx.signum() as i32, dy.signum() as i32));
        Some(Self::new(motion, dir))
    }

    fn released(v: &View, id: Id) -> Option<Self> {
        v.events
            .iter()
            .find_map(|event| Self::physical_release(v, id, event))
    }

    fn projectile_reported(v: &View, id: Id) -> bool {
        v.events.iter().any(|event| {
            projectile_presentation::reported_projectile(event)
                && match event {
                    Happening::Ability { caster, .. } | Happening::Effect { caster, .. } => {
                        *caster == Some(id)
                    }
                    _ => false,
                }
        })
    }

    pub(super) fn for_actor(v: &View, id: Id) -> Option<Self> {
        let a = body(v, id)?;
        let mut cue = None;
        for event in &v.events {
            if projectile_presentation::reported_projectile(event) {
                if let Some(release) = Self::physical_release(v, id, event) {
                    return Some(release);
                }
                continue;
            }
            match event {
                Happening::Effect {
                    caster: Some(caster),
                    delivery,
                    segments,
                    ..
                } if *caster == id && !segments.is_empty() => {
                    // Face only a direction actually disclosed at this end.
                    let motion = if *delivery == EffectDelivery::Projectile {
                        Motion::Bow
                    } else {
                        Motion::Cast
                    };
                    let dir = segments
                        .iter()
                        .flatten()
                        .map(|p| delta(a.position, *p))
                        .find(|&d| adjacent(d))
                        .unwrap_or_default();
                    return Some(Self::new(motion, dir));
                }
                Happening::Ability {
                    caster: Some(caster),
                    target,
                    id: ability,
                    ..
                } if *caster == id => {
                    let dir = target
                        .and_then(|t| body(v, t))
                        .map_or((0, 0), |b| delta(a.position, b.position));
                    cue = Some(Self::new(
                        if ability == "basic_melee" {
                            Motion::Melee
                        } else {
                            Motion::Cast
                        },
                        dir,
                    ));
                }
                _ => {}
            }
        }
        cue
    }
}

impl Playback {
    fn gesture(&self, v: &View, id: Id, kind: Option<&SpanKind>) -> Gesture {
        if matches!(
            kind,
            None | Some(
                SpanKind::OwnWork
                    | SpanKind::WindUp {
                        posture: ActivityPosture::Ranged
                    }
                    | SpanKind::FollowThrough { .. }
            )
        ) {
            if let Some(release) = Gesture::released(v, id) {
                return release;
            }
        }
        let prior = self.prepared.get(&id).copied();
        let own = body(v, id).is_some_and(|a| a.is_self);
        let hint = self.hint.filter(|_| own);
        let reported = Gesture::for_actor(v, id);
        let inferred = hint
            .or(prior)
            .or(reported)
            .unwrap_or(Gesture::new(Motion::Cast, (0, 0)));
        let dir = reported
            .filter(|g| g.dir != (0, 0))
            .map_or(inferred.dir, |g| g.dir);
        let confirmed = v.work.iter().find_map(|work| match *work {
            model::WorkCue::Ability {
                basic: true,
                target,
            } => Some(Gesture::new(
                Motion::Melee,
                body(v, target).map_or(inferred.dir, |a| delta(v.feet, a.position)),
            )),
            model::WorkCue::Handling(kind, _) => Some(Gesture::new(
                if kind == ItemWorkKind::Zap {
                    Motion::Cast
                } else {
                    Motion::Reach
                },
                inferred.dir,
            )),
            _ => None,
        });
        if own {
            if let Some(confirmed) = confirmed {
                return confirmed;
            }
        }
        let motion = match kind {
            Some(SpanKind::WindUp { posture }) => match posture {
                ActivityPosture::Melee => Motion::Melee,
                ActivityPosture::Ranged => Motion::Bow,
                ActivityPosture::Casting => Motion::Cast,
                ActivityPosture::Other => Motion::Reach,
            },
            Some(SpanKind::ItemHandling { work, .. }) => {
                if *work == ItemWorkKind::Zap {
                    Motion::Cast
                } else {
                    Motion::Reach
                }
            }
            Some(SpanKind::FollowThrough {
                after: ActivityFollowThrough::Strike,
            }) if prior.is_none() && reported.is_none() => Motion::Melee,
            _ => inferred.motion,
        };
        Gesture::new(motion, dir)
    }

    fn pose(&mut self, id: Id, act: Act) {
        if act.gesture.dir != (0, 0) {
            self.headings.insert(id, act.gesture.dir);
        }
        self.keep(act.time.end);
        self.actions.entry(id).or_default().push(act);
        if act.preparing {
            self.prepared.insert(id, act.gesture);
        } else {
            self.prepared.remove(&id);
        }
    }
    fn strike_time(&self, id: Id, ordinal: Option<u16>) -> Option<u64> {
        let track = self.actions.get(&id)?;
        let act = ordinal
            .and_then(|n| track.iter().rev().find(|a| a.ordinal == Some(n)))
            .or_else(|| track.last())?;
        Some(act.contact)
    }
    pub(super) fn combat(&mut self, old: &View, v: &View, spans: &[(&ActorSpan, Option<usize>)]) {
        let base = spans.iter().map(|(s, _)| s.start).min().unwrap_or_default();
        for &(span, earlier) in spans {
            let id = span.actor;
            match &span.kind {
                SpanKind::Step { .. } | SpanKind::OwnStep { .. } => continue,
                SpanKind::FollowThrough { .. } if self.actions.contains_key(&id) => continue,
                _ => {}
            }
            if matches!(
                span.kind,
                SpanKind::OwnWork
                    | SpanKind::WindUp {
                        posture: ActivityPosture::Ranged
                    }
                    | SpanKind::FollowThrough { .. }
            ) && Gesture::projectile_reported(v, id)
                && Gesture::for_actor(v, id).is_none()
            {
                self.prepared.remove(&id);
                continue;
            }
            let gesture = self.gesture(v, id, Some(&span.kind));
            let ready = self.prepared.contains_key(&id);
            let start = span.start.saturating_sub(base).saturating_mul(2).min(230);
            let length = span.end.tick().map_or(300, |end| {
                end.saturating_sub(span.start)
                    .saturating_mul(3)
                    .clamp(240, 380)
            });
            let strikes = &span.strikes[earlier.unwrap_or(0)..];
            let wind = if ready { 45 } else { length * 2 / 5 };
            let preparing = strikes.is_empty()
                && span.end.tick().is_none()
                && matches!(span.kind, SpanKind::OwnWork | SpanKind::WindUp { .. })
                && Gesture::for_actor(v, id).is_none();
            if strikes.is_empty() {
                let total = if preparing {
                    wind
                } else {
                    wind + length * 3 / 5
                };
                self.pose(
                    id,
                    Act {
                        time: Window::at(start, total),
                        contact: start + wind,
                        ordinal: None,
                        gesture,
                        preparing,
                    },
                );
            } else {
                // Markers on a revised span are cumulative. Play each newly
                // disclosed blow once. Separate simultaneous blows enough for
                // a follow-through without making a flurry last many seconds.
                let mut next = start;
                for (i, mark) in strikes.iter().enumerate() {
                    let wind = if i != 0 || ready {
                        45
                    } else {
                        mark.tick
                            .saturating_sub(span.start)
                            .saturating_mul(3)
                            .clamp(85, length - 100)
                    };
                    let due = mark
                        .tick
                        .saturating_sub(strikes[0].tick)
                        .saturating_mul(2)
                        .min(580);
                    let begin = next.max(start + due).min(start + 760);
                    let contact = begin + wind;
                    self.pose(
                        id,
                        Act {
                            time: Window::at(begin, wind + length * 3 / 5),
                            contact,
                            ordinal: mark.ordinal,
                            gesture,
                            preparing: false,
                        },
                    );
                    next = contact + 75;
                }
            }
        }
        for e in &v.events {
            let caster = match e {
                Happening::Ability { caster, .. } | Happening::Effect { caster, .. } => *caster,
                _ => None,
            };
            if let Some(id) =
                caster.filter(|id| body(v, *id).is_some() && !self.actions.contains_key(id))
            {
                if Gesture::for_actor(v, id).is_none() {
                    if Gesture::projectile_reported(v, id) {
                        self.prepared.remove(&id);
                    }
                    continue;
                }
                let gesture = self.gesture(v, id, None);
                let contact = if self.prepared.contains_key(&id) {
                    45
                } else {
                    115
                };
                self.pose(
                    id,
                    Act {
                        time: Window::at(0, contact + 170),
                        contact,
                        ordinal: None,
                        gesture,
                        preparing: false,
                    },
                );
            }
        }
        self.transfers(old, v);
        self.effects_and_reactions(old, v);
    }

    fn transfers(&mut self, old: &View, v: &View) {
        let hero = v.actors.iter().find(|a| a.is_self);
        // The observer's own presented arrival owns a following reach.
        // Other creatures may still be walking; their tracks cannot delay it.
        let arrival = hero
            .and_then(|hero| self.walks.get(&hero.id))
            .and_then(|walks| walks.last())
            .map_or(0, |walk| walk.time.end);
        let reach = Window::at(arrival, 260);
        // The same contact clock owns both the reaching body and floor icon.
        let contact = hero
            .and_then(|hero| self.strike_time(hero.id, None))
            .unwrap_or(reach.start + 100)
            .max(if arrival > 0 { reach.start + 100 } else { 0 });
        self.ground.begin(old, v, contact);
        let Some(hero) = hero else {
            self.ground.finish();
            return;
        };
        // Pick up and Drop can be instant actions with no work span.
        for cue in &v.work {
            if !self.ground.is_new(*cue) {
                continue;
            }
            let mut dir = (0, 0);
            let mut shape = None;
            let mut ground_origin = None;
            match *cue {
                model::WorkCue::Took {
                    item,
                    result,
                    sequence,
                    ..
                } => {
                    if let Some((ground, origin)) =
                        self.ground.pickup_source(old, v, item, sequence)
                    {
                        let (dx, dy) = self.displacement(hero.id, contact, 1);
                        let (x, y) = delta(v.feet, origin.at);
                        dir = (x.saturating_sub(dx), y.saturating_sub(dy));
                        shape = Some((ground.model, ground.surface, Use::Take));
                        ground_origin = Some(origin);
                    } else if let Some(carried) = v.inventory.iter().find(|i| i.id == result) {
                        shape = Some((carried.model, carried.surface, Use::Take));
                    }
                }
                model::WorkCue::Dropped { item: id, .. } => {
                    shape = old
                        .inventory
                        .iter()
                        .find(|i| i.id == id)
                        .map(|i| (i.model, i.surface, Use::Drop));
                }
                model::WorkCue::Handling(work, id) => {
                    shape = old
                        .inventory
                        .iter()
                        .chain(&v.inventory)
                        .find(|i| i.id == id)
                        .map(|i| (i.model, i.surface, Use::Handle(work)));
                }
                model::WorkCue::Door(id) => {
                    if let Some(door) = v
                        .visible
                        .iter()
                        .find(|c| c.door.as_ref().is_some_and(|d| d.id == id))
                    {
                        dir = delta(v.feet, door.position);
                        self.door = Some(door.position);
                    }
                }
                model::WorkCue::Ability { .. } => continue,
            }
            if !self.actions.contains_key(&hero.id) {
                self.pose(
                    hero.id,
                    Act {
                        time: reach,
                        contact,
                        ordinal: None,
                        gesture: Gesture::new(Motion::Reach, dir),
                        preparing: false,
                    },
                );
            }
            // Transfers can combine several items. One representative piece
            // is enough for the hand gesture. Inventory is always authoritative.
            if let Some((model, surface, usage)) = shape.filter(|_| self.prop.is_none()) {
                let time = if matches!(usage, Use::Take) {
                    Window::at(contact, 175)
                } else {
                    Window::at(arrival + 35, 240)
                };
                self.prop = Some(Prop {
                    time,
                    model,
                    surface,
                    usage,
                    side: if dir.0 < 0 { -1 } else { 1 },
                    ground: ground_origin,
                });
                self.keep(time.end);
            }
        }
    }

    fn effects_and_reactions(&mut self, old: &View, v: &View) {
        let mut flights = Vec::new();
        for e in &v.events {
            if let Happening::Effect {
                caster,
                ability,
                segments,
                presentation,
                object_model,
                ..
            } = e
            {
                if segments.is_empty() {
                    continue;
                }
                let release = caster
                    .filter(|id| {
                        !projectile_presentation::reported_projectile(e)
                            || Gesture::physical_release(v, *id, e).is_some()
                    })
                    .and_then(|id| self.strike_time(id, None))
                    .unwrap_or(0);
                let flight = matches!(
                    presentation.form,
                    EffectAppearance::Missile | EffectAppearance::Bolt
                );
                if let Some(id) = caster.filter(|_| flight) {
                    flights.push((
                        id,
                        ability.as_ref(),
                        release,
                        segments,
                        effects::Flight::new(segments),
                    ));
                }
                self.bursts.push((
                    release,
                    effects::Burst {
                        paths: segments.clone(),
                        form: presentation.form,
                        visual: presentation.visual,
                        object: *object_model,
                    },
                ));
                self.keep(release + effects::DURATION);
            }
        }
        let deaths: BTreeSet<_> = v
            .events
            .iter()
            .filter_map(|e| {
                if let Happening::Died(id) = e {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();
        // A corpse can replace the target in the very picture that carries
        // the killing shot. Keep a defeated body only on a cell we still see.
        let mut positions: BTreeMap<_, _> = v.actors.iter().map(|a| (a.id, a.position)).collect();
        for &id in &deaths {
            if body(v, id).is_some() {
                continue;
            }
            let Some(previous) = body(old, id) else {
                continue;
            };
            let Some(cell) = old.visible.iter().find(|c| c.position == previous.position) else {
                continue;
            };
            let Some(here) = v.visible.iter().find(|c| c.key == cell.key && c.lit) else {
                continue;
            };
            if v.actors.iter().any(|a| a.position == here.position) {
                continue;
            }
            let mut copy = previous.clone();
            copy.position = here.position;
            // Only newly disclosed, uniquely matching physical appearance
            // evidence can bind a corpse item to this departed actor.
            // Existing piles and missing/ambiguous seeds stay independent.
            let corpse = copy.appearance_seed.and_then(|seed| {
                let mut candidates = v
                    .items
                    .iter()
                    .filter(|item| item.position == here.position)
                    .enumerate()
                    .filter(|(_, item)| {
                        item.model == model::ItemModel::Corpse
                            && copy.model != model::CreatureModel::Placeholder
                            && item.corpse_model == copy.model
                            && item.corpse_seed == Some(seed)
                            && item.corpse_gender == copy.gender
                            && !old.items.iter().any(|before| before.id == item.id)
                    });
                let (slot, found) = candidates.next()?;
                // A corpse beyond the displayed pile slots has no visible
                // settled icon to hand off to. Do not invent one.
                (candidates.next().is_none() && slot < crate::board::PILE_OFFSETS.len())
                    .then_some(CorpsePlacement { id: found.id, slot })
            });
            self.fallen.insert(
                id,
                Departed {
                    actor: copy,
                    corpse,
                },
            );
            positions.insert(id, here.position);
        }
        // A single corpse cannot represent more than one departed body.
        let mut claim_counts = BTreeMap::new();
        for id in self
            .fallen
            .values()
            .filter_map(|fallen| fallen.corpse.map(|corpse| corpse.id))
        {
            *claim_counts.entry(id).or_insert(0usize) += 1;
        }
        for fallen in self.fallen.values_mut() {
            if fallen
                .corpse
                .is_some_and(|corpse| claim_counts[&corpse.id] != 1)
            {
                fallen.corpse = None;
            }
        }
        let mut targets = BTreeMap::new();
        for e in &v.events {
            if let Happening::Ability {
                caster,
                target: Some(id),
                id: ability,
                outcome,
                strike,
                ..
            } = e
            {
                let source = caster.and_then(|c| body(v, c));
                let at = flights
                    .iter()
                    .rev()
                    .find_map(|(actor, skill, release, path, flight)| {
                        if Some(*actor) != *caster || skill.is_some_and(|a| &a.id != ability) {
                            return None;
                        }
                        let p = *positions.get(id)?;
                        flight.arrival(path, p).map(|delay| release + delay)
                    })
                    .or_else(|| caster.and_then(|c| self.strike_time(c, *strike)))
                    .unwrap_or(0);
                let Some(&target) = positions.get(id) else {
                    targets.insert(*id, (at, (0, 0)));
                    continue;
                };
                let dir = source.map_or((0, 0), |a| facing(delta(a.position, target)));
                // Unaffected does not say why. At full health a bandage can
                // have no effect, and no resistance has been disclosed.
                if *outcome != AbilityOutcome::Miss {
                    targets.insert(*id, (at, dir));
                    continue;
                }
                self.responses.entry(*id).or_default().push(Reaction {
                    time: Window::at(at, 245),
                    at: target,
                    kind: Response::Miss,
                    dir,
                });
                self.keep(at + 245);
            }
        }
        let mut harmed: BTreeSet<_> = model::observed_harm(old, v).into_iter().collect();

        for e in &v.events {
            if let Happening::Hurt(id) = e {
                harmed.insert(*id);
            }
        }
        match comparable_health(old, v) {
            Some((_, before, now)) if before == now => {}
            Some((id, before, now))
                if !deaths.contains(&id) && (now < before || !harmed.contains(&id)) =>
            {
                let cue = targets.get(&id).map_or(0, |&(at, _)| at);
                self.health = Some(HealthPulse {
                    previous: before,
                    cue,
                    shown: None,
                });
                if now > before {
                    let pulse = Window::at(cue, 320);
                    // A passive change should never hold up the player's next action.
                    self.end = self.end.max(pulse.end);
                    self.recovery = Some(pulse);
                }
            }
            _ => self.health = None,
        }
        // Applied does not mean injured. Require a disclosed reaction or an
        // actual change of condition before showing a damage flash.
        for id in harmed.union(&deaths).copied() {
            let died = deaths.contains(&id);
            let Some(&pos) = positions.get(&id) else {
                continue;
            };
            let (at, dir) = targets.get(&id).copied().unwrap_or_default();
            let time = Window::at(at, if died { 320 } else { 200 });
            self.responses.entry(id).or_default().push(Reaction {
                time,
                at: pos,
                dir,
                kind: if died {
                    Response::Fallen
                } else {
                    Response::Hurt
                },
            });
            self.keep(time.end);
        }
    }
}

/// A new health pool, body or run breaks health comparisons.
fn comparable_health(old: &View, v: &View) -> Option<(Id, u64, u64)> {
    let ((before, max), (now, limit)) = old.hp.zip(v.hp)?;
    if max != limit
        || old.context != v.context
        || old.branch != v.branch
        || old.shown.actor != v.shown.actor
        || old.hud.dead
        || v.hud.dead
    {
        return None;
    }
    let hero = v.actors.iter().find(|a| a.is_self)?;
    let prior = body(old, hero.id)?;
    (prior.is_self && prior.model == hero.model).then_some((hero.id, before, now))
}
