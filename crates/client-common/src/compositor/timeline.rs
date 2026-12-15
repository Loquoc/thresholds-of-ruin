//! A tick-domain record of what an observer was shown during one beat.
//!
//! Every position keeps the observation frame of the update that disclosed it
//! (`frame` is that update's stream sequence): the observer may move during a
//! beat, and only a renderer that resolves cell keys can map frames together.
//! Nothing here infers undisclosed timing. Another actor's activity ends where
//! its next disclosed activity starts; the observer's own work ends at the
//! recovery its status facts report.
use tor_protocol::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpanKind {
    /// Another actor's step between disclosed cells.
    Step {
        from: Option<Position>,
        to: Option<Position>,
    },
    /// The observer's own step; its body is at the origin of `frame`.
    OwnStep {
        direction: Direction,
    },
    /// The observer's own timed ability or item work.
    OwnWork,
    WindUp {
        posture: ActivityPosture,
    },
    FollowThrough {
        after: ActivityFollowThrough,
    },
    ItemHandling {
        work: ItemWorkKind,
        name: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanEnd {
    /// The observer's own disclosed recovery end.
    Exact(u64),
    /// Where the same actor's next disclosed activity started.
    Inferred(u64),
    /// Not yet known; a renderer caps it, never the timeline.
    Open,
}

impl SpanEnd {
    pub fn tick(self) -> Option<u64> {
        match self {
            Self::Exact(tick) | Self::Inferred(tick) => Some(tick),
            Self::Open => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeMark {
    pub tick: u64,
    /// The disclosed zero-based ordinal, never a future total.
    pub ordinal: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorSpan {
    pub actor: ActorTarget,
    pub kind: SpanKind,
    pub start: u64,
    pub end: SpanEnd,
    pub strikes: Vec<StrikeMark>,
    pub frame: u64,
}

/// One disclosed effect: its visible segments, never joined across a gap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flight {
    pub caster: Option<ActorTarget>,
    pub ability: Option<ContentRef>,
    /// The disclosed release time, which may precede the commit boundary.
    pub tick: u64,
    /// Timeline tick of the outcome carrying the flight. Untimed reaction
    /// facts are associated at this boundary, not at the release time.
    pub outcome_tick: u64,
    pub delivery: EffectDelivery,
    pub segments: Vec<Vec<Position>>,
    pub anchors: Vec<EffectAnchor>,
    pub presentation: EffectPresentation,
    pub frame: u64,
}

/// The disclosed identity used to associate a flight and a result without
/// comparing narration or geometry. Concealed sources do not produce a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlightSource {
    pub caster: ActorTarget,
    pub ability: String,
    pub outcome_tick: u64,
}

impl FlightSource {
    pub fn matches(&self, caster: Option<ActorTarget>, ability: &ContentRef, tick: u64) -> bool {
        caster == Some(self.caster) && ability.id == self.ability && tick == self.outcome_tick
    }
}

impl Flight {
    pub fn source(&self) -> Option<FlightSource> {
        Some(FlightSource {
            caster: self.caster?,
            ability: self.ability.as_ref()?.id.clone(),
            outcome_tick: self.outcome_tick,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionKind {
    Hit,
    Unaffected,
    Miss,
    Death,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub target: ActorTarget,
    pub tick: u64,
    pub kind: ReactionKind,
    /// A same-tick flight from the same disclosed caster, if any.
    pub flight: Option<usize>,
    pub frame: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub sequence: u64,
    pub tick: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timeline {
    spans: Vec<ActorSpan>,
    flights: Vec<Flight>,
    reactions: Vec<Reaction>,
    frames: Vec<Frame>,
    observer: Option<ActorTarget>,
}

impl Timeline {
    pub fn spans(&self) -> &[ActorSpan] {
        &self.spans
    }
    pub fn flights(&self) -> &[Flight] {
        &self.flights
    }
    pub fn reactions(&self) -> &[Reaction] {
        &self.reactions
    }
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty() && self.flights.is_empty() && self.reactions.is_empty()
    }

    fn open(&mut self, actor: ActorTarget, start: u64, kind: SpanKind, frame: u64, own: bool) {
        for span in self
            .spans
            .iter_mut()
            .rev()
            .filter(|span| span.actor == actor)
        {
            if span.start <= start {
                // A later disclosed start bounds every earlier span, including
                // own spans whose reported recovery has not yet been reached.
                match span.end {
                    SpanEnd::Open => span.end = SpanEnd::Inferred(start),
                    SpanEnd::Exact(end) | SpanEnd::Inferred(end) if end > start => {
                        span.end = if own {
                            SpanEnd::Exact(start)
                        } else {
                            SpanEnd::Inferred(start)
                        }
                    }
                    _ => {}
                }
            }
        }
        self.spans.push(ActorSpan {
            actor,
            kind,
            start,
            end: SpanEnd::Open,
            strikes: Vec::new(),
            frame,
        });
    }

    fn close(&mut self, actor: ActorTarget, tick: u64) {
        for span in self.spans.iter_mut().filter(|span| span.actor == actor) {
            if span.end == SpanEnd::Open && span.start <= tick {
                span.end = SpanEnd::Inferred(tick);
            }
        }
    }

    /// Record one validated, applied stream update.
    pub fn push(&mut self, update: &StreamUpdate) {
        let tick = update.cursor.tick;
        let frame = update.cursor.sequence;
        self.frames.push(Frame {
            sequence: frame,
            tick,
        });
        let UpdateBody::Outcome { facts, event, .. } = &update.body else {
            return;
        };
        // When no other actor is due before our recovery finishes, the server
        // advances `update.cursor.tick` straight to our ready tick (with
        // `recovery_remaining == 0`), while `event.tick` retains the tick when
        // our action actually began. Opening the span at `own_start` preserves
        // the step's true duration `[event.tick, cursor.tick + recovery]`.
        let own_start = event.as_ref().map_or(tick, |entry| entry.tick).min(tick);
        let observer = facts.self_target;
        self.observer = Some(observer);
        for fact in &facts.facts {
            match fact {
                OutcomeFact::Activity {
                    actor,
                    started_at,
                    activity,
                } => {
                    let kind = match activity {
                        ActivityKind::Move { from, to } => SpanKind::Step {
                            from: *from,
                            to: *to,
                        },
                        ActivityKind::WindUp { posture } => SpanKind::WindUp { posture: *posture },
                        ActivityKind::FollowThrough { after } => {
                            SpanKind::FollowThrough { after: *after }
                        }
                        ActivityKind::ItemHandling { work, name } => SpanKind::ItemHandling {
                            work: *work,
                            name: name.clone(),
                        },
                    };
                    self.open(*actor, *started_at, kind, frame, false);
                }
                OutcomeFact::OwnAction { event, .. } => {
                    let kind = match event {
                        Event::Moved { direction } => SpanKind::OwnStep {
                            direction: *direction,
                        },
                        Event::AbilityStarted { .. } | Event::ItemStarted { .. } => {
                            SpanKind::OwnWork
                        }
                        _ => continue,
                    };
                    self.open(observer, own_start, kind, frame, true);
                }
                OutcomeFact::Combat { event, .. } => self.combat(event, tick, frame),
                _ => {}
            }
        }
        // The observer's latest span ends at its reported recovery once no
        // preparation remains; before that, its end is still unknown.
        if let Some(status) = &facts.status {
            if let Some(span) = self
                .spans
                .iter_mut()
                .rev()
                .find(|span| span.actor == observer)
            {
                if !matches!(span.end, SpanEnd::Exact(end) if end <= tick)
                    && status.preparation_remaining.is_none()
                    && span.start <= tick
                {
                    span.end = SpanEnd::Exact(tick.saturating_add(status.recovery_remaining));
                }
            }
        }
    }

    fn combat(&mut self, event: &CombatEventView, tick: u64, frame: u64) {
        let flight =
            |flights: &[Flight], caster: Option<ActorTarget>, ability: Option<&ContentRef>| {
                caster.and_then(|caster| {
                    flights.iter().rposition(|flight| {
                        flight.caster == Some(caster)
                            && flight.outcome_tick == tick
                            && match (flight.ability.as_ref(), ability) {
                                (Some(flight), Some(result)) => flight.id == result.id,
                                _ => true,
                            }
                    })
                })
            };
        match event {
            CombatEventView::Effect {
                caster,
                ability,
                tick: effect_tick,
                delivery,
                segments,
                anchors,
                presentation,
                ..
            } => self.flights.push(Flight {
                caster: *caster,
                ability: ability.clone(),
                tick: *effect_tick,
                outcome_tick: tick,
                delivery: *delivery,
                segments: segments.clone(),
                anchors: anchors.clone(),
                presentation: presentation.clone(),
                frame,
            }),
            CombatEventView::Ability {
                caster,
                target,
                outcome,
                strike,
                ability,
                ..
            } => {
                if let Some(caster) = caster {
                    if let Some(span) = self
                        .spans
                        .iter_mut()
                        .rev()
                        .find(|span| span.actor == *caster && span.start <= tick)
                    {
                        span.strikes.push(StrikeMark {
                            tick,
                            ordinal: *strike,
                        });
                    }
                }
                if let Some(target) = target {
                    let linked = flight(&self.flights, *caster, Some(ability));
                    self.react(*target, tick, outcome_kind(*outcome), linked, frame);
                }
            }
            CombatEventView::UnseenAbility {
                caster,
                target,
                outcome,
                ..
            } => {
                let linked = flight(&self.flights, *caster, None);
                self.react(*target, tick, outcome_kind(*outcome), linked, frame);
            }
            CombatEventView::AnonymousAbility {
                caster,
                target: Some(target),
                outcome,
                ..
            } => {
                let linked = flight(&self.flights, *caster, None);
                self.react(*target, tick, outcome_kind(*outcome), linked, frame);
            }
            CombatEventView::Died { actor, .. } => {
                self.close(*actor, tick);
                self.react(*actor, tick, ReactionKind::Death, None, frame);
            }
            _ => {}
        }
    }

    fn react(
        &mut self,
        target: ActorTarget,
        tick: u64,
        kind: ReactionKind,
        flight: Option<usize>,
        frame: u64,
    ) {
        self.reactions.push(Reaction {
            target,
            tick,
            kind,
            flight,
            frame,
        });
    }
}

fn outcome_kind(outcome: AbilityOutcome) -> ReactionKind {
    match outcome {
        AbilityOutcome::Applied => ReactionKind::Hit,
        AbilityOutcome::Unaffected => ReactionKind::Unaffected,
        AbilityOutcome::Miss => ReactionKind::Miss,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::{
        Action, ActorId, Audience, Author, BranchId, Direction, EntryId, HistoryContent,
        HistoryEntry, OutcomeFacts, OutcomeStatusFacts, StreamContext, StreamCursor,
    };

    #[test]
    fn unavailable_follow_up_adds_neither_a_strike_nor_a_target_reaction() {
        let mut timeline = Timeline::default();
        let caster = ActorTarget::from_digest([1; 32]);
        let target = ActorTarget::from_digest([2; 32]);
        timeline.open(caster, 0, SpanKind::OwnWork, 1, true);
        timeline.combat(
            &CombatEventView::Ability {
                caster: Some(caster),
                target: Some(target),
                ability: crate::test_support::content("basic_melee"),
                outcome: AbilityOutcome::Applied,
                strike: Some(0),
                prose: None,
            },
            10,
            1,
        );
        let prefix = timeline.clone();
        assert_eq!(prefix.spans()[0].strikes.len(), 1);
        assert_eq!(prefix.reactions().len(), 1);
        timeline.combat(
            &CombatEventView::StrikeUnavailable {
                caster,
                strike: 1,
                reason: None,
            },
            20,
            2,
        );
        assert_eq!(timeline, prefix);
    }

    #[test]
    fn solo_own_step_preserves_duration_when_cursor_advances_to_ready_tick() {
        let mut timeline = Timeline::default();
        let observer = ActorTarget::from_digest([7; 32]);
        let branch = BranchId("branch".into());
        let cursor = StreamCursor {
            sequence: 4,
            tick: 125,
        };
        let update = StreamUpdate {
            context: StreamContext {
                stream: tor_protocol::StreamId("stream".into()),
                epoch: 1,
            },
            actor: ActorId(1),
            branch: branch.clone(),
            cursor,
            body: UpdateBody::Outcome {
                visual_changed: true,
                facts: OutcomeFacts {
                    self_target: observer,
                    actor_names: Vec::new(),
                    facts: vec![OutcomeFact::OwnAction {
                        event: Event::Moved {
                            direction: Direction::East,
                        },
                        name: None,
                        basic_attack: false,
                        underfoot: None,
                    }],
                    status: Some(OutcomeStatusFacts {
                        hp: 20,
                        max_hp: 20,
                        dead: false,
                        victory: false,
                        terminal: false,
                        preparation_remaining: None,
                        preparation_active: false,
                        recovery_remaining: 0,
                        sequence: None,
                    }),
                },
                event: Some(Box::new(HistoryEntry {
                    id: EntryId("entry-1".into()),
                    branch,
                    tick: 0,
                    actor: ActorId(1),
                    audience: Audience::Actor,
                    author: Author::Backend {
                        component: "scheduler".into(),
                    },
                    content: HistoryContent::Action {
                        action: Action::Move {
                            direction: Direction::East,
                        },
                        event: Box::new(Event::Moved {
                            direction: Direction::East,
                        }),
                    },
                    narration: Vec::new(),
                })),
            },
        };
        timeline.push(&update);
        assert_eq!(timeline.spans().len(), 1);
        let span = &timeline.spans()[0];
        assert_eq!(span.start, 0);
        assert_eq!(span.end, SpanEnd::Exact(125));
    }
}
