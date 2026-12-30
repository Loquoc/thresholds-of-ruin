//! Everything that happened between two prompts, as one passage.
use std::collections::BTreeSet;

use tor_client_common::items::with_last_known_charges;
use tor_protocol::*;

use super::{
    chronicle::{Beat, Figure, Who},
    prose::{self, capitalize, sentence},
    scene::direction_name,
    verbs::Goal,
};

/// What a turn did, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// An answer, question or refusal, said as is.
    Said(String),
    /// A description of the scene, set apart from the narration.
    Description(String),
    Episode(Box<Episode>),
    /// Things that happened outside any goal of the player's.
    Beats(Vec<Beat>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommittedTransfer {
    pub quantity: u64,
    pub name: String,
    pub last_known_charges: Option<u16>,
}

/// One goal's attempt and what happened during it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Episode {
    pub goal: Goal,
    /// How its object was named when it began: "the copper token", "three
    /// arrows", "east".
    pub object: String,
    /// Things taken or dropped: how many, and their singular name, so alike
    /// things are counted together ("the 17 arrows").
    pub counted: Option<(u64, String)>,
    /// Exact result of this command, separate from the attempted object.
    pub committed_transfer: Option<CommittedTransfer>,
    /// Whether the character set off on a journey for it.
    pub approached: bool,
    pub beats: Vec<Beat>,
    pub end: End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    /// Other actors must act; narrate observed effects without finishing this goal.
    Waiting,
    /// This exact action remains queued after the server yielded input.
    Pending,
    /// Processing was refused, without completing or cancelling queued work.
    Deferred,
    /// The journey ended before arriving.
    Stopped(TravelPhase, Option<TravelObstruction>),
    /// Arrived, but a figure came into view, so the rest waits.
    Wary,
    /// What the goal was for is no longer there or within reach.
    Gone,
    /// The game refused; the text says why.
    Refused(String),
    /// Control was lost or the state replaced.
    Lost,
}

impl Record {
    pub fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        if !text.is_empty() {
            self.entries.push(Entry::Said(text));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.iter().all(|e| match e {
            Entry::Beats(beats) => beats.is_empty(),
            _ => false,
        })
    }
}

/// Builds sentences and decides how to refer to figures: "a ruin scout" when
/// first noticed, "the ruin scout" after, "it" in the very next sentence
/// when no other figure has been mentioned.
#[derive(Default)]
struct Teller {
    sentences: Vec<String>,
    /// Paragraphs already closed by a line told on its own.
    closed: Vec<String>,
    named: BTreeSet<ActorTarget>,
    last: Option<ActorTarget>,
    next_last: Option<ActorTarget>,
    dead: BTreeSet<ActorTarget>,
}

impl Teller {
    fn the(&mut self, f: &Figure) -> String {
        self.refer(f, false)
    }

    fn a(&mut self, f: &Figure) -> String {
        self.refer(f, true)
    }

    fn refer(&mut self, f: &Figure, introduce: bool) -> String {
        let text = if self.last == Some(f.id) && self.named.len() == 1 {
            "it".to_owned()
        } else if introduce && !self.named.contains(&f.id) {
            prose::indefinite(&f.name)
        } else {
            prose::definite(&f.name)
        };
        self.named.insert(f.id);
        self.next_last = Some(f.id);
        text
    }

    fn who(&mut self, who: &Who) -> String {
        match who {
            Who::Me => "you".into(),
            Who::Figure(f) => self.the(f),
            Who::Unseen => "something".into(),
        }
    }

    fn say(&mut self, text: impl AsRef<str>) {
        self.record_sentence(text.as_ref(), false);
    }

    /// Text can repeat even when the committed combat occurrences are distinct.
    fn say_occurrence(&mut self, text: &str) {
        self.record_sentence(text, true);
    }

    fn record_sentence(&mut self, text: &str, preserve_repeat: bool) {
        let text = sentence(text);
        // Ambient sentences such as "Time passes." can still be compacted.
        if !text.is_empty() && (preserve_repeat || self.sentences.last() != Some(&text)) {
            self.sentences.push(text);
        }
        self.last = self.next_last.take();
    }

    /// A line told verbatim on its own, after what was said before it.
    fn alone(&mut self, text: String) {
        self.close();
        self.closed.push(text);
        self.last = None;
        self.next_last = None;
    }

    fn close(&mut self) {
        if !self.sentences.is_empty() {
            let paragraph = prose::paragraph(&std::mem::take(&mut self.sentences));
            self.closed.push(paragraph);
        }
    }

    fn take(&mut self) -> Option<String> {
        self.last = None;
        self.close();
        (!self.closed.is_empty()).then(|| std::mem::take(&mut self.closed).join("\n"))
    }
}

/// Whether a beat is told on its own, rather than through the goal it
/// belongs to.
fn told(beat: &Beat) -> bool {
    !matches!(
        beat,
        Beat::Stepped(_)
            | Beat::Crumbled { .. }
            | Beat::Took { .. }
            | Beat::Dropped { .. }
            | Beat::SetDoor { .. }
            | Beat::Waited
            | Beat::ItemBegan(_)
            | Beat::Journey { .. }
            | Beat::Hp { .. }
            | Beat::Spotted { .. }
            | Beat::Resync
    )
}

/// The passage for a whole turn.
pub fn compose(record: &Record) -> String {
    let mut blocks: Vec<String> = Vec::new();
    // HP comes after what happened and before any place arrived in.
    let mut hp_at: Option<usize> = None;
    let mut teller = Teller::default();
    let mut simple: Option<(&'static str, Vec<Object>)> = None;
    let flush_simple = |teller: &mut Teller, simple: &mut Option<(&'static str, Vec<Object>)>| {
        if let Some((verb, objects)) = simple.take() {
            teller.say(format!("you {verb} {}", prose::and_list(&alike(&objects))));
        }
    };
    for entry in &record.entries {
        // Plain pickups and drops in a row read as one sentence.
        if let Entry::Episode(e) = entry {
            if let Some(verb) = simple_verb(e) {
                match &mut simple {
                    Some((v, objects)) if *v == verb => objects.push(Object::of(e)),
                    _ => {
                        flush_simple(&mut teller, &mut simple);
                        simple = Some((verb, vec![Object::of(e)]));
                    }
                }
                continue;
            }
        }
        flush_simple(&mut teller, &mut simple);
        match entry {
            Entry::Said(text) => {
                blocks.extend(teller.take());
                blocks.push(text.clone());
            }
            Entry::Description(text) => {
                blocks.extend(teller.take());
                if hp_at.is_none() && !blocks.is_empty() {
                    hp_at = Some(blocks.len());
                }
                blocks.push(text.clone());
            }
            Entry::Episode(e) => {
                let e = Episode {
                    beats: settled(&e.beats),
                    ..e.as_ref().clone()
                };
                episode(&mut teller, &e);
            }
            Entry::Beats(beats) => {
                let beats = settled(beats);
                own_actions(&mut teller, &beats);
                tell(&mut teller, &beats);
            }
        }
    }
    flush_simple(&mut teller, &mut simple);
    blocks.extend(teller.take());
    if let Some(hp) = hp_status(record) {
        match hp_at {
            Some(at) => blocks.insert(at, hp),
            None => blocks.push(hp),
        }
    }
    blocks.join("\n")
}

/// What a plain pickup or drop was of.
struct Object {
    /// As named when it began: "the copper token".
    named: String,
    counted: Option<(u64, String)>,
    last_known_charges: Option<u16>,
}

impl Object {
    fn of(e: &Episode) -> Self {
        let committed = e.committed_transfer.as_ref();
        Object {
            named: e.object.clone(),
            counted: committed
                .map(|fact| (fact.quantity, fact.name.clone()))
                .or_else(|| e.counted.clone()),
            last_known_charges: committed.and_then(|fact| fact.last_known_charges),
        }
    }
}

/// Alike things counted together: three stacks of arrows are "the 17
/// arrows", two copper tokens taken one by one "the two copper tokens".
fn alike(objects: &[Object]) -> Vec<String> {
    struct Group<'a> {
        named: &'a str,
        count: u64,
        singular: Option<&'a str>,
        last_known_charges: Option<u16>,
    }
    let mut counted: Vec<Group<'_>> = Vec::new();
    for object in objects {
        let (n, name) = match &object.counted {
            Some((n, name)) => (*n, Some(name.as_str())),
            None => (1, None),
        };
        let same = |group: &&mut Group<'_>| {
            group.last_known_charges == object.last_known_charges
                && match name {
                    Some(name) => group.singular == Some(name),
                    None => group.named == object.named,
                }
        };
        if let Some(group) = counted.iter_mut().find(same) {
            group.count += n;
        } else {
            counted.push(Group {
                named: &object.named,
                count: n,
                singular: name,
                last_known_charges: object.last_known_charges,
            });
        }
    }
    counted
        .into_iter()
        .map(
            |Group {
                 named,
                 count: n,
                 singular,
                 last_known_charges,
             }| {
                let noun = match singular {
                    // Some of a stack is "two arrows"; a whole one "the two arrows".
                    Some(name) if named.starts_with("the ") => {
                        prose::ItemNoun(name).counted_definite(n)
                    }
                    Some(name) => prose::ItemNoun(name).counted(n),
                    None => match named.strip_prefix("the ") {
                        Some(name) if n > 1 => prose::ItemNoun(name).counted_definite(n),
                        _ => named.to_owned(),
                    },
                };
                with_last_known_charges(noun, last_known_charges)
            },
        )
        .collect()
}

/// Sightings told by their net effect: a figure lost from sight and seen
/// again (or glimpsed and lost) within one passage is neither news nor gone,
/// and one that flickers in and out is told once, as it ended.
fn settled(beats: &[Beat]) -> Vec<Beat> {
    // Per figure: whether it was in sight before the first sighting beat,
    // and the index of its last one.
    let mut net: std::collections::BTreeMap<ActorTarget, (bool, usize)> = Default::default();
    for (i, beat) in beats.iter().enumerate() {
        let (id, appeared) = match beat {
            Beat::Appeared { figure, .. } => (figure.id, true),
            Beat::Vanished(figure) => (figure.id, false),
            _ => continue,
        };
        net.entry(id).or_insert((!appeared, i)).1 = i;
    }
    let died: BTreeSet<ActorTarget> = beats
        .iter()
        .filter_map(|b| match b {
            Beat::Died(Who::Figure(f)) => Some(f.id),
            _ => None,
        })
        .collect();
    beats
        .iter()
        .enumerate()
        .filter(|(i, b)| match b {
            Beat::Appeared { figure, .. } | Beat::Vanished(figure) => {
                let (before, last) = net[&figure.id];
                let after = matches!(beats[last], Beat::Appeared { .. });
                died.contains(&figure.id) || (*i == last && before != after)
            }
            _ => true,
        })
        .map(|(_, b)| b.clone())
        .collect()
}

fn simple_verb(e: &Episode) -> Option<&'static str> {
    if e.approached
        || e.end != End::Done
        || e.beats.iter().any(told)
        || e.beats
            .iter()
            .any(|beat| matches!(beat, Beat::Crumbled { .. }))
    {
        // Destruction is not a simple transfer. Preserve its episode so the
        // committed result, rather than the requested verb, is narrated.
        return None;
    }
    transfer_verb(&e.goal)
}

fn transfer_verb(goal: &Goal) -> Option<&'static str> {
    match goal {
        Goal::Take { .. } => Some("pick up"),
        Goal::Drop { .. } => Some("drop"),
        _ => None,
    }
}

/// HP after the turn, when it changed, with a warning on falling past half
/// and a quarter of the most.
fn hp_status(record: &Record) -> Option<String> {
    let changes: Vec<(u64, u64, u64)> = record
        .entries
        .iter()
        .flat_map(|e| match e {
            Entry::Episode(e) => e.beats.as_slice(),
            Entry::Beats(beats) => beats.as_slice(),
            _ => &[],
        })
        .filter_map(|b| match b {
            Beat::Hp { from, to, max } => Some((*from, *to, *max)),
            _ => None,
        })
        .collect();
    let (first, last) = (changes.first()?, changes.last()?);
    if first.0 == last.1 {
        return None;
    }
    let (from, to, max) = (first.0, last.1, last.2);
    let below = |n: u128, d: u128| {
        u128::from(to) * d < u128::from(max) * n && u128::from(from) * d >= u128::from(max) * n
    };
    let warning = if to == 0 {
        ""
    } else if below(1, 4) {
        " - You are close to death!"
    } else if below(1, 2) {
        " - You are badly wounded."
    } else {
        ""
    };
    Some(format!("HP {to}/{max}{warning}"))
}

/// "pick it up", "open it".
fn finish(goal: &Goal, plural: bool) -> Option<String> {
    let it = if plural { "them" } else { "it" };
    Some(match goal {
        Goal::Take { .. } => format!("pick {it} up"),
        Goal::Door { open: true, .. } => format!("open {it}"),
        Goal::Door { open: false, .. } => format!("close {it}"),
        _ => return None,
    })
}

/// "picking it up".
fn purpose(goal: &Goal, plural: bool) -> Option<String> {
    let it = if plural { "them" } else { "it" };
    Some(match goal {
        Goal::Take { .. } => format!("picking {it} up"),
        Goal::Door { open: true, .. } => format!("opening {it}"),
        Goal::Door { open: false, .. } => format!("closing {it}"),
        Goal::Attack { .. } => format!("attacking {it}"),
        _ => return None,
    })
}

fn plural(object: &str) -> bool {
    let first = object
        .split_whitespace()
        .nth(usize::from(object.starts_with("the ")))
        .unwrap_or("");
    first.parse::<u64>().is_ok_and(|n| n > 1)
        || matches!(
            first,
            "two"
                | "three"
                | "four"
                | "five"
                | "six"
                | "seven"
                | "eight"
                | "nine"
                | "ten"
                | "eleven"
                | "twelve"
        )
}

/// The attempted noun is only a fallback when there is no committed fact.
fn completed_transfer_object(e: &Episode) -> String {
    let Some(fact) = &e.committed_transfer else {
        return e.object.clone();
    };
    let noun = if e.object.starts_with("the ") {
        prose::ItemNoun(&fact.name).counted_definite(fact.quantity)
    } else {
        prose::ItemNoun(&fact.name).counted(fact.quantity)
    };
    with_last_known_charges(noun, fact.last_known_charges)
}

fn episode(teller: &mut Teller, e: &Episode) {
    let object = &e.object;
    let them = plural(object);
    let split = e
        .beats
        .iter()
        .position(|b| matches!(b, Beat::Journey { .. }))
        .map_or(0, |i| i + 1);
    let (travel, after) = e.beats.split_at(split);
    let noted_on_the_way = travel.iter().any(told);
    match (&e.end, e.approached) {
        (End::Done, approached)
            if matches!(e.goal, Goal::Take { .. })
                && after
                    .iter()
                    .any(|beat| matches!(beat, Beat::Crumbled { .. })) =>
        {
            // Completed pickup work need not transfer an item. Its committed
            // causal beat, not the requested goal, owns the result narration.
            if approached {
                teller.say(format!("you walk over to {object}"));
                tell(teller, travel);
            }
            for beat in after {
                if matches!(beat, Beat::Crumbled { .. }) {
                    own_actions(teller, std::slice::from_ref(beat));
                }
            }
            done_beats(teller, e, after);
        }
        (End::Done, true) => {
            match &e.goal {
                Goal::Go { .. } | Goal::Visit { .. } => {
                    teller.say(match &e.goal {
                        Goal::Go { direction, .. } => {
                            // A walk that followed a bend says where it ended
                            // up heading, and what made it stop.
                            let last = direction_name(*direction);
                            let mut walk = format!("you walk {object}");
                            if last != object {
                                walk.push_str(&format!(", then {last}"));
                            }
                            let spotted = e.beats.iter().find_map(|b| match b {
                                Beat::Spotted { what, whereabouts } => Some((what, whereabouts)),
                                _ => None,
                            });
                            if let Some((what, whereabouts)) = spotted {
                                let comma = if last != object { "," } else { "" };
                                walk.push_str(&format!(
                                    "{comma} until you see {what} {whereabouts}"
                                ));
                            }
                            walk
                        }
                        Goal::Visit { back: true, .. } => {
                            format!("you make your way back to {object}")
                        }
                        _ => format!("you make your way to {object}"),
                    });
                    // When a description of a new place follows, the engine
                    // has already dropped sightings it repeats.
                    tell(teller, travel);
                }
                Goal::Attack { target } => {
                    let who = teller.the(&Figure {
                        id: *target,
                        name: object.trim_start_matches("the ").to_owned(),
                    });
                    teller.say(format!("you close in on {who}"));
                    tell(teller, travel);
                }
                goal @ (Goal::Take { .. } | Goal::Drop { .. }) => {
                    let committed = completed_transfer_object(e);
                    let verb = transfer_verb(goal).expect("transfer goal");
                    let same_object = finish(goal, them).filter(|_| committed == *object);
                    if let Some(finish) = same_object.as_deref().filter(|_| !noted_on_the_way) {
                        teller.say(format!("you walk over to {object} and {finish}"));
                    } else {
                        teller.say(format!("you walk over to {object}"));
                        tell(teller, travel);
                        let finish = same_object.unwrap_or_else(|| format!("{verb} {committed}"));
                        teller.say(format!("you {finish}"));
                    }
                }
                goal => match finish(goal, them) {
                    Some(finish) if !noted_on_the_way => {
                        teller.say(format!("you walk over to {object} and {finish}"));
                    }
                    Some(finish) => {
                        teller.say(format!("you walk over to {object}"));
                        tell(teller, travel);
                        teller.say(format!("you {finish}"));
                    }
                    None => {
                        teller.say(format!("you walk over to {object}"));
                        tell(teller, travel);
                    }
                },
            }
            done_beats(teller, e, after);
        }
        (End::Done, false) => {
            match &e.goal {
                Goal::Take { .. } | Goal::Drop { .. } => {
                    let verb = transfer_verb(&e.goal).expect("transfer goal");
                    teller.say(format!("you {verb} {}", completed_transfer_object(e)));
                }
                Goal::Door { open, .. } => teller.say(format!(
                    "you {} {object}",
                    if *open { "open" } else { "close" }
                )),
                Goal::Step {
                    direction: Direction::Up,
                } => teller.say("you go up"),
                Goal::Step {
                    direction: Direction::Down,
                } => teller.say("you go down"),
                Goal::Step { direction } => {
                    teller.say(format!("you step {}", direction_name(*direction)))
                }
                Goal::MagicItem {
                    action: Action::Identify { item: None, .. },
                } => teller.say("you leave the identification choice"),
                Goal::Wait if !after.iter().any(told) => teller.say("time passes"),
                Goal::Wait => teller.say("you wait"),
                _ => {}
            }
            done_beats(teller, e, after);
        }
        (End::Stopped(phase, obstruction), _) => {
            let intent = match &e.goal {
                Goal::Go { direction, .. } => {
                    format!("you set off {}", direction_name(*direction))
                }
                Goal::Attack { .. } => format!("you advance on {object}"),
                goal => match purpose(goal, them) {
                    Some(purpose) => format!("you head toward {object}, intent on {purpose}"),
                    None => format!("you head toward {object}"),
                },
            };
            let mut after = after.to_vec();
            match phase {
                TravelPhase::Hazard => {
                    teller.say(intent);
                    let mut stopped = false;
                    for beat in travel {
                        match beat {
                            Beat::Appeared {
                                figure,
                                whereabouts,
                            } if !stopped => {
                                stopped = true;
                                let who = teller.a(figure);
                                teller.say(format!(
                                    "{who} comes into view {whereabouts}, and you stop warily"
                                ));
                            }
                            beat => tell(teller, std::slice::from_ref(beat)),
                        }
                    }
                    // The sighting that stopped the journey can arrive just
                    // after it ended.
                    if !stopped {
                        if let Some(at) = after
                            .iter()
                            .position(|b| matches!(b, Beat::Appeared { .. }))
                        {
                            if let Beat::Appeared {
                                figure,
                                whereabouts,
                            } = after.remove(at)
                            {
                                stopped = true;
                                let who = teller.a(&figure);
                                teller.say(format!(
                                    "{who} comes into view {whereabouts}, and you stop warily"
                                ));
                            }
                        }
                    }
                    if !stopped {
                        // A blow on the way is reason enough to stop.
                        let struck = travel.iter().any(|b| {
                            matches!(
                                b,
                                Beat::AbilityResolved {
                                    target: Who::Me,
                                    ..
                                }
                            )
                        });
                        teller.say(if struck {
                            "you stop short"
                        } else {
                            "something catches your eye, and you stop warily"
                        });
                    }
                }
                TravelPhase::Blocked => {
                    let reason =
                        obstruction.map_or("the way is blocked", TravelObstruction::description);
                    teller.say(format!("{intent}, but {reason}"));
                    tell(teller, travel);
                }
                TravelPhase::DecisionRequired => {
                    teller.say(intent);
                    tell(teller, travel);
                    teller.say("you are thrown off course and stop");
                }
                TravelPhase::ControlLost => {
                    teller.say(format!(
                        "{intent}, but stop as control passes to someone else"
                    ));
                    tell(teller, travel);
                }
                TravelPhase::WorldChanged => {
                    teller.say(format!(
                        "{intent}, but the world shifts around you, and you stop"
                    ));
                    tell(teller, travel);
                }
                TravelPhase::Active => {
                    // Still under way when play went quiet.
                    teller.say(format!("{intent}, but must wait for others to act"));
                    tell(teller, travel);
                }
                _ => {
                    teller.say(format!("{intent}, but can't find a way"));
                    tell(teller, travel);
                }
            }
            tell(teller, &after);
        }
        (End::Wary, _) => {
            let appeared = e
                .beats
                .iter()
                .position(|b| matches!(b, Beat::Appeared { .. }));
            let reason = appeared.and_then(|i| match &e.beats[i] {
                Beat::Appeared {
                    figure,
                    whereabouts,
                } => Some((figure, whereabouts)),
                _ => None,
            });
            let purpose = purpose(&e.goal, them).unwrap_or_else(|| "going on".into());
            match reason {
                Some((figure, whereabouts)) => {
                    let figure = figure.clone();
                    let who = teller.a(&figure);
                    teller.say(format!(
                        "you walk over to {object}, but stop short of {purpose} as {who} comes into view {whereabouts}"
                    ));
                }
                None => teller.say(format!(
                    "you walk over to {object}, but stop short of {purpose}"
                )),
            }
            let rest: Vec<Beat> = e
                .beats
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != appeared)
                .map(|(_, b)| b.clone())
                .collect();
            tell(teller, &rest);
        }
        (End::Gone, approached) => {
            let it = if them { "they're" } else { "it's" };
            match (&e.goal, approached) {
                (Goal::Door { .. }, true) => teller.say(format!(
                    "you walk over to {object}, but can't reach it from there"
                )),
                (_, true) => teller.say(format!(
                    "you walk over to where {object} was, but {it} no longer there"
                )),
                (_, false) => teller.say(format!("{} is no longer there", capitalize(object))),
            }
            tell(teller, &e.beats);
        }
        (End::Refused(text), approached) => {
            match (&e.goal, approached) {
                (Goal::Attack { .. }, true) => teller.say(format!("you go after {object}")),
                (_, true) => teller.say(format!("you walk over to {object}")),
                _ => {}
            }
            tell(teller, &e.beats);
            teller.say(text);
        }
        (End::Waiting | End::Pending | End::Deferred, _) => {
            own_actions(teller, &e.beats);
            tell(teller, &e.beats);
            if e.end == End::Pending {
                teller.say(tor_client_common::compositor::ACTION_PENDING);
            }
        }
        (End::Lost, _) => tell(teller, &e.beats),
    }
}

/// The watched character's own actions, as seen between turns: by a
/// spectator, or after reconnecting.
fn own_actions(teller: &mut Teller, beats: &[Beat]) {
    for beat in beats {
        match beat {
            Beat::Stepped(direction) => {
                teller.say(format!("you move {}", direction_name(*direction)))
            }
            Beat::Crumbled { quantity } => {
                if *quantity == 1 {
                    teller.say("the item crumbles as you try to pick it up")
                } else {
                    teller.say(format!(
                        "{quantity} items crumble as you try to pick them up"
                    ))
                }
            }
            Beat::Took {
                name,
                quantity,
                last_known_charges,
                ..
            } => teller.say(format!(
                "you pick up {}",
                with_last_known_charges(
                    prose::ItemNoun(name).counted(*quantity),
                    *last_known_charges
                )
            )),
            Beat::Dropped {
                name,
                quantity,
                last_known_charges,
                ..
            } => teller.say(format!(
                "you drop {}",
                with_last_known_charges(
                    prose::ItemNoun(name).counted(*quantity),
                    *last_known_charges
                )
            )),
            Beat::SetDoor { name, open } => teller.say(format!(
                "you {} the {name}",
                if *open { "open" } else { "close" }
            )),
            Beat::Waited => teller.say("time passes"),
            Beat::ItemBegan(text) => teller.say(text.trim_end_matches('.')),
            _ => {}
        }
    }
}

/// The beats after a goal's action; an attack with no blow yet still says
/// what was done.
fn done_beats(teller: &mut Teller, e: &Episode, after: &[Beat]) {
    if matches!(e.goal, Goal::UseItem { .. }) {
        for beat in after {
            if let Beat::ItemBegan(text) = beat {
                teller.say(text.trim_end_matches('.'));
            }
        }
    }
    if matches!(e.goal, Goal::Attack { .. })
        && !after.iter().any(|b| {
            matches!(
                b,
                Beat::AbilityResolved { .. } | Beat::AbilityBegan(_) | Beat::Interrupted
            )
        })
    {
        teller.say(format!("you attack {}", e.object));
    }
    tell(teller, after);
}

/// Tell beats in order, joining those that belong together.
fn tell(teller: &mut Teller, beats: &[Beat]) {
    let mut i = 0;
    while i < beats.len() {
        match &beats[i] {
            // Readying a plain attack is news only when the blow itself
            // waits; a technique's preparation is always told.
            Beat::AbilityBegan(text)
                if text.starts_with("You ready")
                    && beats[i + 1..].iter().any(|b| {
                        matches!(
                            b,
                            Beat::AbilityResolved {
                                attacker: Who::Me,
                                ..
                            }
                        )
                    }) => {}
            Beat::ItemFinished(text)
            | Beat::AbilityBegan(text)
            | Beat::Escaped(text)
            | Beat::BatchTransferred(text)
            | Beat::PlaneReturned(text)
            | Beat::EscapeHold(text) => teller.say(text.trim_end_matches('.')),
            Beat::CombatDescription(text) => teller.say_occurrence(text.trim_end_matches('.')),
            Beat::AbilityResolved {
                ability,
                attacker,
                target,
                outcome,
                strike,
                basic,
                variant,
            } => {
                let a = teller.who(attacker);
                let t = if target == attacker && *attacker == Who::Me {
                    "yourself".to_owned()
                } else {
                    teller.who(target)
                };
                let ordinal = strike
                    .filter(|ordinal| *ordinal > 0)
                    .map(|ordinal| format!(" (strike {})", u32::from(ordinal) + 1))
                    .unwrap_or_default();
                // The primary marker cannot summarize riders, damage strength
                // or weapon provenance; keep those unsupported claims out.
                let blow = super::rhetoric::tell(&super::rhetoric::Blow {
                    attacker: &a,
                    target: &t,
                    by_me: *attacker == Who::Me,
                    at_me: *target == Who::Me,
                    ability: &ability.name,
                    basic: *basic,
                    outcome: *outcome,
                    variant: *variant,
                    ordinal: &ordinal,
                });
                teller.say(blow);
            }
            Beat::Injured { figure, level } => {
                let who = teller.the(figure);
                teller.say(match level {
                    Injury::Healthy => format!("{who} looks healthy again"),
                    Injury::Wounded => format!("{who} is wounded"),
                    Injury::BadlyWounded => format!("{who} is badly hurt"),
                    Injury::NearDeath => format!("{who} staggers, near death"),
                });
            }
            Beat::SequenceStatus(text) => teller.say(text.trim_end_matches('.')),
            Beat::Discovery(text) | Beat::PublicPlan(text) => teller.say(text),
            Beat::ExecutionRefused(text) => teller.say(text),
            Beat::Condition(name) => teller.say(format!("you are affected by {name}")),
            Beat::Interrupted => teller.say("your attack is interrupted"),
            Beat::Died(Who::Me) => teller.say("you die. This run has ended"),
            Beat::Starved => teller.say("you starve to death. This run has ended"),
            Beat::Died(Who::Figure(f)) => {
                teller.dead.insert(f.id);
                let who = teller.the(f);
                teller.say(format!("{who} falls dead"));
            }
            Beat::Died(Who::Unseen) => {}
            Beat::Appeared {
                figure,
                whereabouts,
            } => {
                let who = teller.a(figure);
                teller.say(format!("you notice {who} {whereabouts}"));
            }
            Beat::Vanished(figure) => {
                if !teller.dead.contains(&figure.id) {
                    let who = teller.the(figure);
                    teller.say(format!("{who} is no longer in sight"));
                }
            }
            Beat::DoorChanged {
                name,
                whereabouts,
                open,
            } => teller.say(format!(
                "the {name} {whereabouts} swings {}",
                if *open { "open" } else { "shut" }
            )),
            Beat::Displaced => teller.say("you are moved against your will"),
            Beat::Impacted => teller.say("you slam into something solid"),
            Beat::Victory { terminal: true } => teller.say("you have done it! This run has ended."),
            Beat::Victory { terminal: false } => {
                teller.say("you have achieved your goal, and may keep exploring")
            }
            Beat::Goal(text) => teller.alone(format!("Your goal: {text}")),
            Beat::Told(text) => teller.alone(text.clone()),
            Beat::UserMessage { style, text } => teller.alone(match style {
                UserMessageStyle::Tutorial => format!("Tutorial: {text}"),
                UserMessageStyle::Hint => format!("Hint: {text}"),
                UserMessageStyle::Narration => text.clone(),
            }),
            Beat::Control(true) => teller.say("you are in control"),
            Beat::Control(false) => teller.say("you are now only watching"),
            Beat::Stepped(_)
            | Beat::Crumbled { .. }
            | Beat::Took { .. }
            | Beat::Dropped { .. }
            | Beat::SetDoor { .. }
            | Beat::Waited
            | Beat::ItemBegan(_)
            | Beat::Journey { .. }
            | Beat::Hp { .. }
            | Beat::Spotted { .. }
            | Beat::Resync => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scout() -> Figure {
        Figure {
            id: tor_protocol::ActorTarget::from_digest([2; 32]),
            name: "ruin scout".into(),
        }
    }

    #[test]
    fn mixed_charge_knowledge_groups_only_matching_items_and_inflects_the_noun() {
        let object = |last_known_charges| Object {
            named: "the staff of light".into(),
            counted: Some((1, "staff of light".into())),
            last_known_charges,
        };
        assert_eq!(
            alike(&[
                object(Some(0)),
                object(None),
                object(Some(0)),
                object(Some(3))
            ]),
            [
                "the two staves of light [last known charges: 0]",
                "the staff of light",
                "the staff of light [last known charges: 3]",
            ],
        );
    }

    fn episode(goal: Goal, object: &str, approached: bool, beats: Vec<Beat>, end: End) -> Entry {
        Entry::Episode(Box::new(Episode {
            goal,
            object: object.into(),
            counted: None,
            committed_transfer: None,
            approached,
            beats,
            end,
        }))
    }

    fn told(entries: Vec<Entry>) -> String {
        compose(&Record { entries })
    }

    const TOKEN: Goal = Goal::Take {
        item: tor_protocol::ItemTarget::from_digest([1; 32]),
        quantity: None,
    };

    #[test]
    fn approached_pickup_preserves_any_new_committed_description() {
        let pickup = |name: &str, count, charges| {
            told(vec![Entry::Episode(Box::new(Episode {
                goal: TOKEN,
                object: "the oak wand".into(),
                counted: Some((1, "oak wand".into())),
                committed_transfer: Some(CommittedTransfer {
                    quantity: count,
                    name: name.into(),
                    last_known_charges: charges,
                }),
                approached: true,
                beats: Vec::new(),
                end: End::Done,
            }))])
        };
        assert_eq!(
            pickup("oak wand", 1, None),
            "You walk over to the oak wand and pick it up."
        );
        assert_eq!(
            pickup("oak wand", 1, Some(0)),
            "You walk over to the oak wand. You pick up the oak wand [last known charges: 0]."
        );
        assert_eq!(
            pickup("ash wand", 2, None),
            "You walk over to the oak wand. You pick up the two ash wands."
        );
    }

    #[test]
    fn completed_take_narrates_committed_crumble_instead_of_transfer() {
        for approached in [false, true] {
            for quantity in [1, 3] {
                let text = told(vec![episode(
                    TOKEN,
                    "the ward page",
                    approached,
                    vec![Beat::Crumbled { quantity }],
                    End::Done,
                )]);
                let result = if quantity == 1 {
                    "The item crumbles as you try to pick it up."
                } else {
                    "3 items crumble as you try to pick them up."
                };
                assert_eq!(
                    text,
                    if approached {
                        format!("You walk over to the ward page. {result}")
                    } else {
                        result.to_owned()
                    }
                );
                assert!(!text.contains("You pick up"));
            }
        }
    }

    #[test]
    fn crumble_splits_plain_pickup_coalescing_without_counting_as_a_transfer() {
        let text = told(vec![
            episode(TOKEN, "the copper token", false, vec![], End::Done),
            episode(
                TOKEN,
                "the ward page",
                false,
                vec![Beat::Crumbled { quantity: 1 }],
                End::Done,
            ),
            episode(TOKEN, "the silver token", false, vec![], End::Done),
        ]);
        assert_eq!(text, "You pick up the copper token. The item crumbles as you try to pick it up. You pick up the silver token.");
    }

    #[test]
    fn a_blocked_journey_keeps_its_purpose() {
        let journey = vec![
            Beat::Stepped(Direction::East),
            Beat::Journey {
                phase: TravelPhase::Blocked,
                obstruction: None,
            },
        ];
        assert_eq!(
            told(vec![episode(
                TOKEN,
                "the copper token",
                true,
                journey,
                End::Stopped(TravelPhase::Blocked, None)
            )]),
            "You head toward the copper token, intent on picking it up, but the way is blocked."
        );
    }

    #[test]
    fn something_gone_on_arrival_is_said_plainly() {
        assert_eq!(
            told(vec![episode(
                TOKEN,
                "the copper token",
                true,
                vec![],
                End::Gone
            )]),
            "You walk over to where the copper token was, but it's no longer there."
        );
    }

    #[test]
    fn waiting_with_nothing_happening_lets_time_pass() {
        assert_eq!(
            told(vec![episode(
                Goal::Wait,
                "it",
                false,
                vec![Beat::Waited],
                End::Done
            )]),
            "Time passes."
        );
        let blow = Beat::AbilityResolved {
            strike: None,
            ability: tor_client_common::test_support::content("basic_melee"),
            basic: true,
            variant: 0,
            attacker: Who::Figure(scout()),
            target: Who::Me,
            outcome: AbilityOutcome::Miss,
        };
        assert_eq!(
            told(vec![episode(
                Goal::Wait,
                "it",
                false,
                vec![Beat::Waited, blow],
                End::Done
            )]),
            "You wait. The ruin scout lunges at you, but misses."
        );
    }

    #[test]
    fn wide_scalar_health_warnings_preserve_exact_values_without_overflow() {
        let max = u64::MAX;
        let to = max / 4;
        assert_eq!(
            told(vec![Entry::Beats(vec![Beat::Hp { from: max, to, max }])]),
            format!("HP {to}/{max} - You are close to death!")
        );
        let to = max / 2;
        assert_eq!(
            told(vec![Entry::Beats(vec![Beat::Hp { from: max, to, max }])]),
            format!("HP {to}/{max} - You are badly wounded.")
        );
    }

    #[test]
    fn blows_by_unseen_attackers_name_no_one() {
        let beats = vec![
            Beat::AbilityResolved {
                strike: None,
                ability: tor_client_common::test_support::content("basic_melee"),
                basic: true,
                variant: 0,
                attacker: Who::Unseen,
                target: Who::Me,
                outcome: AbilityOutcome::Unaffected,
            },
            Beat::Hp {
                from: 50,
                to: 50,
                max: 50,
            },
        ];
        assert_eq!(told(vec![Entry::Beats(beats)]), "Something attacks you.");
    }

    #[test]
    fn a_figure_mentioned_again_is_it_unless_another_was_named() {
        let guardian = Figure {
            id: tor_protocol::ActorTarget::from_digest([3; 32]),
            name: "stone guardian".into(),
        };
        let beats = vec![
            Beat::Appeared {
                figure: scout(),
                whereabouts: "to the east".into(),
            },
            Beat::AbilityResolved {
                strike: None,
                ability: tor_client_common::test_support::content("basic_melee"),
                basic: true,
                variant: 0,
                attacker: Who::Figure(scout()),
                target: Who::Me,
                outcome: AbilityOutcome::Applied,
            },
            Beat::Appeared {
                figure: guardian.clone(),
                whereabouts: "to the north".into(),
            },
            Beat::AbilityResolved {
                strike: None,
                ability: tor_client_common::test_support::content("basic_melee"),
                basic: true,
                variant: 0,
                attacker: Who::Figure(guardian),
                target: Who::Me,
                outcome: AbilityOutcome::Miss,
            },
            Beat::Hp {
                from: 50,
                to: 47,
                max: 50,
            },
        ];
        assert_eq!(
            told(vec![Entry::Beats(beats)]),
            "You notice a ruin scout to the east. It strikes you. You notice a stone guardian to the north. The stone guardian lunges at you, but misses.\nHP 47/50"
        );
    }

    #[test]
    fn answers_and_descriptions_are_set_apart() {
        assert_eq!(
            told(vec![
                episode(TOKEN, "the copper token", false, vec![], End::Done),
                Entry::Description("A small room.".into()),
                Entry::Said("You are carrying a copper token.".into()),
            ]),
            "You pick up the copper token.\nA small room.\nYou are carrying a copper token."
        );
    }

    #[test]
    fn a_death_and_a_door_opened_elsewhere_are_told() {
        let beats = vec![
            Beat::DoorChanged {
                name: "oak door".into(),
                whereabouts: "to the west".into(),
                open: true,
            },
            Beat::Died(Who::Figure(scout())),
            Beat::Vanished(scout()),
        ];
        assert_eq!(
            told(vec![Entry::Beats(beats)]),
            "The oak door to the west swings open. The ruin scout falls dead."
        );
    }

    #[test]
    fn starving_to_death_is_told_as_starvation() {
        assert_eq!(
            told(vec![Entry::Beats(vec![Beat::Starved])]),
            "You starve to death. This run has ended."
        );
    }

    #[test]
    fn a_journey_stopped_by_a_blow_says_so() {
        // Regression: "Something catches your eye" when what stopped the
        // journey was being struck.
        let journey = vec![
            Beat::Stepped(Direction::East),
            Beat::AbilityResolved {
                strike: None,
                ability: tor_client_common::test_support::content("basic_melee"),
                basic: true,
                variant: 0,
                attacker: Who::Figure(scout()),
                target: Who::Me,
                outcome: AbilityOutcome::Applied,
            },
            Beat::Journey {
                phase: TravelPhase::Hazard,
                obstruction: None,
            },
        ];
        assert_eq!(
            told(vec![episode(
                Goal::Go {
                    direction: Direction::East,
                    destination: "far".into(),
                },
                "east",
                true,
                journey,
                End::Stopped(TravelPhase::Hazard, None)
            )]),
            "You set off east. The ruin scout strikes you. You stop short."
        );
    }

    #[test]
    fn a_figure_flickering_in_and_out_of_sight_is_told_once() {
        // Regression: "The ember wisp is no longer in sight. You notice it to
        // the west. It is no longer in sight."
        let gone = Beat::Vanished(scout());
        let back = Beat::Appeared {
            figure: scout(),
            whereabouts: "to the west".into(),
        };
        assert_eq!(
            told(vec![Entry::Beats(vec![
                gone.clone(),
                back.clone(),
                gone.clone()
            ])]),
            "The ruin scout is no longer in sight."
        );
        assert_eq!(
            told(vec![Entry::Beats(vec![
                back.clone(),
                gone.clone(),
                back.clone()
            ])]),
            "You notice a ruin scout to the west."
        );
        assert_eq!(told(vec![Entry::Beats(vec![gone, back])]), "");
    }
    #[test]
    fn distinct_combat_occurrences_survive_one_passage_with_identical_prose() {
        let line = "The aquator strikes at you, but misses.";
        let repeated = Beat::CombatDescription(line.into());
        let passage = told(vec![Entry::Beats(vec![
            Beat::Waited,
            Beat::Waited,
            repeated.clone(),
            repeated,
        ])]);
        assert_eq!(
            passage,
            "Time passes. The aquator strikes at you, but misses. The aquator strikes at you, but misses."
        );
    }

    #[test]
    fn unaffected_primary_keeps_neutral_narration_with_visible_or_concealed_riders() {
        for (ability, displaced) in [
            ("dislocating_strike", true),
            ("dislocating_strike", false),
            ("basic_melee", false),
            ("basic_melee", true),
            ("rattling_blow", false),
        ] {
            let mut beats = vec![Beat::AbilityResolved {
                strike: None,
                ability: tor_client_common::test_support::content(ability),
                basic: ability == "basic_melee",
                variant: 0,
                attacker: Who::Unseen,
                target: Who::Me,
                outcome: AbilityOutcome::Unaffected,
            }];
            if displaced {
                beats.push(Beat::Displaced);
            }
            let mut expected = if ability == "basic_melee" {
                "Something attacks you.".to_owned()
            } else {
                format!(
                    "Something uses {} on you.",
                    tor_client_common::test_support::content(ability).name
                )
            };
            if displaced {
                expected.push_str(" You are moved against your will.");
            }
            assert_eq!(told(vec![Entry::Beats(beats)]), expected);
        }
    }
}
