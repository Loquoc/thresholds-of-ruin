//! The message area: everything that happened since the player last acted,
//! composed from narrated lines, and a bounded log of earlier turns.
//!
//! Messages stay until the player's next command, so nothing is shown for
//! only a frame. Routine lines the map or status line already show (moving,
//! waiting, readiness, hit points) are left out.
mod projectile;
pub(crate) use projectile::is_projectile_ability;
use projectile::{Message, ProjectileContext};
use std::collections::{BTreeMap, VecDeque};
use tor_client_common::narration::{BasicAttack, Line, Topic};
use tor_protocol::{AbilityOutcome, ControlHint, Event, Observation, UserMessageStyle};

/// This client's own key for each control a server message names, in the
/// same quoted form the help screen uses. The server never supplies a key.
pub fn control_key(control: ControlHint) -> String {
    match control {
        ControlHint::Move => "a direction key (hjklyubn)".into(),
        ControlHint::Equip => "'w', 'W' or 'P'".into(),
        ControlHint::Look => "';'".into(),
        control => {
            let key = match control {
                ControlHint::Wait | ControlHint::Rest => '.',
                ControlHint::Search => 's',
                ControlHint::PickUp => ',',
                ControlHint::Inventory => 'i',
                ControlHint::Drink => 'q',
                ControlHint::Read => 'r',
                ControlHint::Zap => 'z',
                ControlHint::Throw => 't',
                ControlHint::Travel => '_',
                ControlHint::OpenDoor => 'o',
                ControlHint::Save => 'S',
                ControlHint::Help => '?',
                ControlHint::Move | ControlHint::Equip | ControlHint::Look => unreachable!(),
            };
            format!("'{key}'")
        }
    }
}

/// A server message as one message-area sentence: tutorials and hints are
/// marked, and any other style is shown as plain text.
pub fn user_message(
    style: UserMessageStyle,
    segments: &[tor_protocol::UserMessageSegment],
) -> String {
    let text = tor_client_common::narration::user_message_text(segments, &control_key);
    match style {
        UserMessageStyle::Tutorial => format!("Tutorial: {text}"),
        UserMessageStyle::Hint => format!("Hint: {text}"),
        UserMessageStyle::Narration => text,
    }
}

/// Characters per message row.
pub const WIDTH: usize = 72;
/// Message rows shown at once.
pub const ROWS: usize = 3;
/// Earlier turns kept for the message log.
pub const LOG_LIMIT: usize = 400;
/// An actor out of sight this long is announced again when it returns.
pub const SIGHTING_TICKS: u64 = 1000;
const MORE: &str = "--More--";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Messages {
    /// Sentences since the player's last command, with repeat counts.
    turn: Vec<Message>,
    pending_shots: usize,
    /// Rows of this turn already paged past.
    seen: usize,
    log: VecDeque<String>,
    /// Latest visible observation or event-time sighting boundary for each actor.
    sightings: BTreeMap<tor_protocol::ActorTarget, u64>,
}

impl Messages {
    /// The player acted: this turn's messages move to the log.
    pub fn begin_turn(&mut self) {
        self.release_projectiles(u64::MAX, true, |_| false);
        let text = self.text();
        if !text.is_empty() {
            self.log.push_back(text);
            while self.log.len() > LOG_LIMIT {
                self.log.pop_front();
            }
        }
        self.turn.clear();
        self.seen = 0;
    }

    /// Forget sightings, as after a timeline change.
    pub fn reset_sightings(&mut self) {
        self.sightings.clear();
    }

    /// Add one sentence; an immediate repeat is counted rather than repeated.
    pub fn push(&mut self, sentence: impl Into<String>) {
        let sentence = sentence.into();
        if sentence.trim().is_empty() {
            return;
        }
        match self.turn.last_mut() {
            Some(Message::Text(last, count)) if *last == sentence => *count += 1,
            _ => self.turn.push(Message::Text(sentence, 1)),
        }
    }

    /// Compose ordered event-time lines without consulting a stale visual view.
    pub fn absorb_outcome(
        &mut self,
        lines: &[Line],
        tick: u64,
        status: Option<&tor_protocol::OutcomeStatusFacts>,
    ) {
        self.absorb_outcome_with_underfoot(lines, tick, status, None);
    }

    pub fn absorb_outcome_with_underfoot(
        &mut self,
        lines: &[Line],
        tick: u64,
        status: Option<&tor_protocol::OutcomeStatusFacts>,
        underfoot: Option<&tor_protocol::OutcomeUnderfoot>,
    ) {
        self.absorb_outcome_inner(lines, tick, status, underfoot, None);
    }

    fn absorb_outcome_inner(
        &mut self,
        lines: &[Line],
        tick: u64,
        status: Option<&tor_protocol::OutcomeStatusFacts>,
        underfoot: Option<&tor_protocol::OutcomeUnderfoot>,
        mut projectiles: Option<ProjectileContext<'_>>,
    ) {
        let bear_trap_triggered = lines.iter().any(|line| {
            matches!(&line.topic, Topic::Combat(tor_protocol::CombatEventView::Condition { condition })
                if condition.id == "rogue.bear_trap")
        });
        for line in lines {
            if projectiles
                .as_mut()
                .is_some_and(|context| context.compose(self, line))
            {
                continue;
            }
            match &line.topic {
                Topic::Own(Event::AbilityStarted { ability, .. })
                | Topic::Combat(tor_protocol::CombatEventView::Ability { ability, .. })
                    if ability.id == "rogue.search" =>
                {
                    continue
                }
                Topic::TrapDiscovered(Some(tor_protocol::TrapFamily::BearTrap))
                    if bear_trap_triggered =>
                {
                    continue
                }
                Topic::Combat(tor_protocol::CombatEventView::Condition { condition })
                    if condition.id == "rogue.bear_trap" =>
                {
                    self.push("A bear trap snaps shut on your leg.");
                    continue;
                }
                _ => {}
            }
            match &line.basic_attack {
                Some(BasicAttack::Preparing) => continue,
                Some(BasicAttack::Resolved {
                    target,
                    outcome: AbilityOutcome::Applied,
                }) => {
                    self.push(format!("You hit {target}."));
                    continue;
                }
                Some(BasicAttack::Resolved {
                    target,
                    outcome: AbilityOutcome::Miss,
                }) => {
                    self.push(format!("You miss {target}."));
                    continue;
                }
                _ => {}
            }
            match &line.topic {
                // Movement is shown by the demanded map and underfoot narration.
                // A routine move must not itself stop a directional run.
                Topic::Own(Event::Moved { .. }) => {
                    if let Some(contents) = underfoot {
                        self.here_outcome(contents);
                    }
                }
                Topic::Own(Event::Waited) | Topic::Pacing => {}
                Topic::LostSight(actor) => {
                    // Outcomes describe visibility transitions, not every visible tick.
                    // Measure the next absence from departure, keeping it silent.
                    self.sightings.insert(*actor, tick);
                }
                Topic::Status => {
                    if let Some(status) = status {
                        if status.victory {
                            self.push(if status.terminal {
                                "Victory! This run has ended."
                            } else {
                                "Victory! You may continue exploring."
                            });
                        } else if status.dead {
                            self.push("This run has ended.");
                        }
                    }
                }
                Topic::Finished => self.finish(&line.text),
                Topic::UserMessage { style, segments } => self.push(user_message(*style, segments)),
                Topic::Noticed(actor) => {
                    let returning = self
                        .sightings
                        .get(actor)
                        .is_some_and(|seen| tick.saturating_sub(*seen) < SIGHTING_TICKS);
                    if !returning {
                        self.push(&line.text);
                    }
                    self.sightings.insert(*actor, tick);
                }
                _ => self.push(&line.text),
            }
        }
    }

    /// Compose one observation's narrated lines into this turn.
    pub fn absorb(&mut self, lines: &[Line], view: &Observation) {
        for line in lines {
            match &line.basic_attack {
                Some(BasicAttack::Preparing) => continue,
                Some(BasicAttack::Resolved {
                    target,
                    outcome: AbilityOutcome::Applied,
                }) => {
                    self.push(format!("You hit {target}."));
                    continue;
                }
                Some(BasicAttack::Resolved {
                    target,
                    outcome: AbilityOutcome::Miss,
                }) => {
                    self.push(format!("You miss {target}."));
                    continue;
                }
                // An unchanged primary does not reveal whether other effects
                // landed. Preserve its neutral narration and all special work.
                Some(BasicAttack::Resolved {
                    outcome: AbilityOutcome::Unaffected,
                    ..
                })
                | None => {}
            }
            match &line.topic {
                Topic::Own(Event::Moved { .. }) => self.here(view),
                Topic::Own(Event::Waited) => {}
                Topic::Own(_)
                | Topic::Door
                | Topic::Discovery
                | Topic::DoorDiscovered
                | Topic::TrapDiscovered(_)
                | Topic::Motion => self.push(&line.text),
                Topic::Finished => self.finish(&line.text),
                Topic::Noticed(actor) => {
                    let returning = self
                        .sightings
                        .get(actor)
                        .is_some_and(|seen| view.tick.saturating_sub(*seen) < SIGHTING_TICKS);
                    if !returning {
                        self.push(&line.text);
                    }
                }
                Topic::LostSight(_) | Topic::Pacing => {}
                Topic::Combat(_) | Topic::PublicPlan | Topic::WorkChanged | Topic::Activity(_) => {
                    self.push(&line.text)
                }
                Topic::UserMessage { style, segments } => self.push(user_message(*style, segments)),
                Topic::Status => {
                    if let Some(combat) = view.combat.as_ref() {
                        if combat.victory {
                            self.push(if combat.terminal {
                                "Victory! This run has ended."
                            } else {
                                "Victory! You may continue exploring."
                            });
                        } else if combat.dead {
                            self.push("This run has ended.");
                        }
                    }
                }
            }
        }
        for actor in &view.visible_actors {
            if actor.id != view.self_target {
                self.sightings.insert(actor.id, view.tick);
            }
        }
    }

    /// "You begin to drink the X." then "You finish drinking the X." reads as
    /// one action once it's done. When the item was learned about on the
    /// way (it has a new name), say what it turned out to be.
    fn finish(&mut self, finished: &str) {
        let parts = |text: &str, prefix: &str| -> Option<(String, String)> {
            let rest = text.strip_prefix(prefix)?.strip_suffix('.')?;
            let (verb, name) = rest.split_once(" the ")?;
            Some((verb.to_owned(), name.to_owned()))
        };
        let Some((completion, name)) = parts(finished, "You finish ")
            .or_else(|| parts(finished, "You ").filter(|(verb, _)| verb == "zap"))
        else {
            return self.push(finished);
        };
        let mut learned = None;
        self.turn.retain(|message| {
            let Message::Text(sentence, _) = message else {
                return true;
            };
            match parts(sentence, "You begin to ") {
                Some((verb, began)) if completion.starts_with(verb.trim_end_matches('e')) => {
                    if began != name && began != "item" {
                        learned = Some(began);
                    }
                    false
                }
                _ => true,
            }
        });
        self.push(finished);
        if let Some(learned) = learned {
            self.push(format!("It was {}.", crate::item_phrase(&learned, 1)));
        }
    }

    /// This turn's sentences as one paragraph.
    /// What's underfoot after a move, as NetHack reports it.
    fn here_outcome(&mut self, contents: &tor_protocol::OutcomeUnderfoot) {
        use tor_protocol::OutcomeUnderfootFeature;
        match contents.items.as_slice() {
            [] => {}
            [item] => self.push(format!(
                "You see here {}.",
                crate::item_phrase(&item.name, item.quantity)
            )),
            _ => self.push("There are several objects here."),
        }
        match &contents.feature {
            Some(OutcomeUnderfootFeature::Object { name }) => {
                self.push(format!("You see here {}.", crate::item_phrase(name, 1)))
            }
            Some(OutcomeUnderfootFeature::StairsDown) => {
                self.push("There is a staircase down here.")
            }
            Some(OutcomeUnderfootFeature::StairsUp) => self.push("There is a staircase up here."),
            None => {}
        }
    }

    pub fn here(&mut self, view: &Observation) {
        let items: Vec<_> = view
            .ground_items
            .iter()
            .filter(|item| item.position == view.position)
            .collect();
        match items.as_slice() {
            [] => {}
            [item] => self.push(format!(
                "You see here {}.",
                crate::item_phrase(
                    tor_client_common::items::ground_name(item),
                    item.item.quantity
                )
            )),
            _ => self.push("There are several objects here."),
        }
        if let Some(cell) = view
            .visible_cells
            .iter()
            .find(|cell| cell.position == view.position)
        {
            if let Some(presentation) = &cell.object_presentation {
                self.push(format!(
                    "You see here {}.",
                    crate::item_phrase(tor_client_common::items::object_name(presentation), 1)
                ));
            } else if cell.stairs_down {
                self.push("There is a staircase down here.");
            } else if cell.stairs_up {
                self.push("There is a staircase up here.");
            }
        }
    }

    pub fn text(&self) -> String {
        self.turn
            .iter()
            .map_while(|message| match message {
                Message::Text(sentence, count) if *count > 1 => {
                    Some(format!("{sentence} (x{count})"))
                }
                Message::Text(sentence, _) => Some(sentence.clone()),
                Message::Shot(_) => None,
            })
            .collect::<Vec<_>>()
            .join("  ")
    }

    fn rows(&self) -> Vec<String> {
        // Leave room for the --More-- marker on any row.
        word_wrap(&self.text(), WIDTH - MORE.len() - 1)
    }

    /// Whether rows remain beyond those shown.
    pub fn more(&self) -> bool {
        self.rows().len() > self.seen + ROWS
    }

    /// Show the next rows.
    pub fn page(&mut self) {
        if self.more() {
            self.seen += ROWS;
        }
    }

    /// Skip to the last rows.
    pub fn skip(&mut self) {
        self.seen = self.rows().len().saturating_sub(ROWS);
    }

    /// The rows to draw. A paging viewer sees the oldest unseen rows with a
    /// --More-- marker; one that can't page (a spectator) sees the newest.
    pub fn shown(&self, paging: bool) -> Vec<String> {
        let rows = self.rows();
        if !paging {
            return rows[rows.len().saturating_sub(ROWS)..].to_vec();
        }
        let mut shown: Vec<_> = rows.iter().skip(self.seen).take(ROWS).cloned().collect();
        if rows.len() > self.seen + ROWS {
            if let Some(last) = shown.last_mut() {
                last.push(' ');
                last.push_str(MORE);
            }
        }
        shown
    }

    /// Earlier turns, oldest first, then this turn.
    pub fn log(&self) -> impl Iterator<Item = &str> {
        self.log.iter().map(String::as_str)
    }

    /// Log and current turn as wrapped rows for the message history screen.
    pub fn history_rows(&self, width: usize) -> Vec<String> {
        let current = self.text();
        self.log
            .iter()
            .map(String::as_str)
            .chain((!current.is_empty()).then_some(current.as_str()))
            .flat_map(|turn| word_wrap(turn, width))
            .collect()
    }
}

/// Wrap at spaces; a word longer than a row is split.
pub fn word_wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        let word: String = word
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let needed = if row.is_empty() {
            word.chars().count()
        } else {
            row.chars().count() + 1 + word.chars().count()
        };
        if needed > width && !row.is_empty() {
            rows.push(std::mem::take(&mut row));
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(&word);
        while row.chars().count() > width {
            let rest: String = row.chars().skip(width).collect();
            row = row.chars().take(width).collect();
            rows.push(std::mem::replace(&mut row, rest));
        }
    }
    if !row.trim().is_empty() {
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod outcome_tests {
    use super::*;

    fn status(dead: bool, victory: bool, terminal: bool) -> tor_protocol::OutcomeStatusFacts {
        tor_protocol::OutcomeStatusFacts {
            hp: 35,
            max_hp: 37,
            dead,
            victory,
            terminal,
            sequence: None,
            preparation_remaining: Some(41),
            preparation_active: false,
            recovery_remaining: 0,
        }
    }

    #[test]
    fn outcome_status_keeps_hp_in_status_line_but_preserves_terminal_messages() {
        let line = Line {
            topic: Topic::Status,
            text: "HP 35/37 — Attack preparation: 41 ticks remaining (interrupted).".into(),
            basic_attack: None,
        };
        for (facts, expected) in [
            (status(false, false, false), ""),
            (status(true, false, true), "This run has ended."),
            (status(false, true, true), "Victory! This run has ended."),
            (
                status(false, true, false),
                "Victory! You may continue exploring.",
            ),
        ] {
            let mut messages = Messages::default();
            messages.absorb_outcome(std::slice::from_ref(&line), 7, Some(&facts));
            assert_eq!(messages.text(), expected);
            assert!(!messages.text().contains("HP "));
        }
    }

    #[test]
    fn routine_move_outcome_does_not_stop_a_directional_run() {
        let mut messages = Messages::default();
        messages.absorb_outcome(
            &[Line {
                topic: Topic::Own(Event::Moved {
                    direction: tor_protocol::Direction::East,
                }),
                text: "You move east.".into(),
                basic_attack: None,
            }],
            100,
            None,
        );
        assert!(messages.text().is_empty());
        messages.push("You see here a stone tablet.");
        assert_eq!(messages.text(), "You see here a stone tablet.");
    }

    #[test]
    fn outcome_messages_use_event_time_text_without_a_visual_view() {
        let mut messages = Messages::default();
        messages.absorb_outcome(
            &[
                Line {
                    topic: Topic::Own(Event::Moved {
                        direction: tor_protocol::Direction::North,
                    }),
                    text: "You move north.".into(),
                    basic_attack: None,
                },
                Line {
                    topic: Topic::Status,
                    text: "This run has ended.".into(),
                    basic_attack: None,
                },
            ],
            7,
            Some(&status(true, false, true)),
        );
        assert!(!messages.text().contains("You move north."));
        assert!(messages.text().contains("This run has ended."));
    }
}
