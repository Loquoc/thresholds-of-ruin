//! The Sunken Wilds through the engine: its factions meet and its scripts
//! react to what their creatures do.
use crate::support::{self, play, CHARACTER};
use serde_json::Value;
use std::path::Path;
use tempfile::tempdir;
use tor_server::journal::{Action, Direction, Position, WizardOperation};
use tor_server::Engine;

/// Every journaled script message, in order, as plain text.
fn messages(archive: &Value) -> Vec<String> {
    let mut reports: Vec<&Value> = archive.get("initial_hooks").into_iter().collect();
    for record in archive["records"].as_array().unwrap() {
        reports.extend(record.get("hooks"));
    }
    reports
        .into_iter()
        .flat_map(|report| report["messages"].as_array().unwrap())
        .map(|message| {
            message["segments"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|segment| segment.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .collect()
}

/// Every script failure the run reported.
fn failures(archive: &Value) -> Vec<Value> {
    archive["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|record| record.get("hooks"))
        .chain(archive.get("initial_hooks"))
        .flat_map(|report| report["failures"].as_array().cloned().unwrap_or_default())
        .collect()
}

const HUNT: &str = "Hooves drum across the meadow. Something is hunting the herd.";
const RALLY: &str = "A war-horn brays. The raiders are gathering into one band.";

fn said(engine: &mut Engine, path: &Path) -> Vec<String> {
    engine.flush().unwrap();
    messages(&support::read(path))
}

#[test]
fn the_meadow_raiders_hunt_the_herd_and_rally_into_one_band() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("wilds.json");
    let mut engine = Engine::open(&path, support::load("sunken-wilds", 1)).unwrap();
    // From the camp's start, nine steps east cross into the meadow.
    for _ in 0..9 {
        play(
            &mut engine,
            Action::Move {
                direction: Direction::East,
            },
        )
        .unwrap();
    }
    let mut turns = 0;
    while !(said(&mut engine, &path).iter().any(|m| m == HUNT)
        && said(&mut engine, &path).iter().any(|m| m == RALLY))
    {
        assert!(turns < 200, "{:?}", said(&mut engine, &path));
        assert!(engine.alive(CHARACTER));
        for _ in 0..10 {
            play(&mut engine, Action::Wait).unwrap();
        }
        turns += 10;
    }
    let messages = said(&mut engine, &path);
    assert!(
        messages[0].starts_with("Pale roots hang from the vault"),
        "{messages:?}"
    );
    // Narration is rationed: each commotion at most once per 1500 ticks.
    assert!(messages.iter().filter(|m| *m == HUNT).count() <= 1 + turns / 15);
    assert_eq!(failures(&support::read(&path)), Vec::<Value>::new());
}

const WOKE: &str = "The heap of gold shifts. The dragon's eyes open.";
const SLEPT: &str = "The heap of gold shifts. The dragon sighs in its sleep.";

/// Teleport beside the heartstone, wait, take it, then wait up to `turns`
/// more. Returns the narration, whether the character was hurt before and
/// after the theft, and the run's script failures.
fn steal_the_heartstone(seed: u64, turns: usize) -> (Vec<String>, bool, bool, Vec<Value>) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("wilds.json");
    let mut engine = Engine::open(&path, support::load("sunken-wilds", seed)).unwrap();
    engine.enable_wizard().unwrap();
    // Beside the heartstone, four steps from the dragon on its hoard.
    let operation = WizardOperation::Teleport {
        actor: CHARACTER,
        position: Position {
            region: 10,
            x: 14,
            y: 8,
            z: 0,
        },
    };
    support::wizard(
        &mut engine,
        CHARACTER,
        &serde_json::to_string(&operation).unwrap(),
    )
    .unwrap();
    let health = |engine: &Engine| {
        engine
            .state(CHARACTER)
            .unwrap()
            .observation
            .combat
            .unwrap()
            .hp
    };
    let before = health(&engine);
    for _ in 0..5 {
        play(&mut engine, Action::Wait).unwrap();
    }
    let hurt_before = health(&engine) != before;
    play(
        &mut engine,
        Action::Move {
            direction: Direction::South,
        },
    )
    .unwrap();
    let heartstone = engine
        .observation(CHARACTER)
        .unwrap()
        .ground_items
        .iter()
        .find(|ground| ground.item.name == "heartstone" && ground.reachable)
        .expect("the heartstone lies underfoot")
        .item
        .id;
    support::run_ai_turns(&mut engine);
    support::act_disclosed(
        &mut engine,
        CHARACTER,
        tor_protocol::Action::Take {
            item: heartstone,
            quantity: None,
        },
    )
    .unwrap();
    let mut hurt_after = false;
    for _ in 0..turns {
        if !engine.alive(CHARACTER) || health(&engine) != before {
            hurt_after = true;
            break;
        }
        // The AI turns before the wait can kill the character.
        if play(&mut engine, Action::Wait).is_err() {
            assert!(!engine.alive(CHARACTER), "seed {seed}");
            hurt_after = true;
            break;
        }
    }
    let messages = said(&mut engine, &path);
    (
        messages,
        hurt_before,
        hurt_after,
        failures(&support::read(&path)),
    )
}

#[test]
fn a_clumsy_thief_wakes_the_dragon_and_a_quiet_one_does_not() {
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 1..=6 {
        let (messages, hurt_before, hurt_after, failures) = steal_the_heartstone(seed, 12);
        // The roost's deep monsters leave a delver alone until the theft.
        assert!(!hurt_before, "seed {seed}");
        // Every effect applied: the dragon saw the thief it was set on.
        assert_eq!(failures, Vec::<Value>::new(), "seed {seed}");
        let woke = messages.iter().any(|m| m == WOKE);
        assert_ne!(
            woke,
            messages.iter().any(|m| m == SLEPT),
            "seed {seed}: {messages:?}"
        );
        // A woken dragon reaches its thief; a dozing one leaves it be.
        assert_eq!(hurt_after, woke, "seed {seed}");
        outcomes.insert(woke);
        if outcomes.len() == 2 {
            return;
        }
    }
    panic!("seeds 1-6 gave only {outcomes:?}");
}
