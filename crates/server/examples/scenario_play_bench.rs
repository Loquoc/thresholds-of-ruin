//! AI turn cost in a shipped scenario. A seeded player wanders while every
//! creature takes its ordinary turns. Unlike the generated active-mob case,
//! creatures here walk, so most turns see from somewhere new.
//!
//! Prints one JSON row: timings in milliseconds, counts, and a digest of every
//! AI turn's order and time and of each loaded actor's state when a seed ends.
//! Two builds that play identically print the same digest.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use tor_protocol::ActorId;
use tor_server::journal::{Action, Command, Direction};
use tor_server::{scenario_package, Engine};

/// Measure with the allocator the `tor-server` binary uses.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const PLAYER: ActorId = ActorId(1);
const DIRECTIONS: [Direction; 4] = [
    Direction::East,
    Direction::North,
    Direction::West,
    Direction::South,
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [package, seeds, steps] = arguments.as_slice() else {
        return Err("usage: scenario_play_bench PACKAGE SEEDS STEPS".into());
    };
    let (seeds, steps): (u64, u64) = (seeds.parse()?, steps.parse()?);
    let (mut ai, mut player, mut cycles) = (vec![], vec![], vec![]);
    let (mut refused, mut ended) = (0, 0);
    let mut digest = Sha256::new();
    for seed in 1..=seeds {
        let scenario = scenario_package::load(std::path::Path::new(package), seed, None, false)?;
        let mut engine = Engine::memory(scenario)?;
        let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut heading = 0;
        for step in 0..steps {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            if random.is_multiple_of(6) {
                heading = (random >> 8) as usize % DIRECTIONS.len();
            }
            let cycle = Instant::now();
            let mut acted = false;
            // Keep the heading, turning at obstacles; wait when boxed in.
            for turn in 0..=DIRECTIONS.len() {
                let direction = (heading + turn) % DIRECTIONS.len();
                let action = if turn == DIRECTIONS.len() {
                    Action::Wait
                } else {
                    Action::Move {
                        direction: DIRECTIONS[direction],
                    }
                };
                let Ok(expected_boundary) = engine.causal_boundary(PLAYER) else {
                    break;
                };
                let branch = engine.branch().clone();
                let started = Instant::now();
                let outcome = engine.command(
                    "play",
                    "play",
                    PLAYER,
                    &format!("{step}-{turn}"),
                    &branch,
                    Command::Act {
                        expected_boundary,
                        action,
                    },
                );
                if outcome.is_ok() {
                    player.push(started.elapsed());
                    heading = direction;
                    acted = true;
                    break;
                }
                refused += 1;
            }
            if !acted {
                // The player died, or owes an answer this driver never gives.
                ended += 1;
                break;
            }
            while let Some(actor) = engine.next_actor().filter(|id| engine.is_ai(*id)) {
                let started = Instant::now();
                let outcome = engine.advance_ai(actor)?;
                ai.push(started.elapsed());
                digest.update(actor.0.to_le_bytes());
                digest.update(serde_json::to_vec(&outcome.entry.tick)?);
            }
            cycles.push(cycle.elapsed());
        }
        let mut handles = BTreeMap::new();
        for actor in engine.actors() {
            let mut state = serde_json::to_value(engine.state(actor)?)?;
            number_handles(&mut state, &mut handles);
            digest.update(serde_json::to_vec(&state)?);
        }
    }
    let digest: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    println!(
        "{}",
        json!({
            "workload": "scenario-play-v1", "package": package, "seeds": seeds, "steps": steps,
            "ai": summary(ai), "player": summary(player), "cycle": summary(cycles),
            "refused": refused, "ended_early": ended,
            "play_sha256": digest,
        })
    );
    Ok(())
}

/// Each run salts the handles it shows clients. Replace every handle by the
/// order it first appears in, which two identical runs share.
fn number_handles(value: &mut Value, handles: &mut BTreeMap<String, usize>) {
    match value {
        Value::String(text) => {
            let digits = text.split_once('_').map_or(text.as_str(), |(_, rest)| rest);
            if matches!(digits.len(), 40 | 64) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                let next = handles.len();
                let number = *handles.entry(text.clone()).or_insert(next);
                *value = json!(number);
            }
        }
        Value::Array(values) => {
            for value in values {
                number_handles(value, handles);
            }
        }
        Value::Object(fields) => {
            for value in fields.values_mut() {
                number_handles(value, handles);
            }
        }
        _ => {}
    }
}

fn summary(mut samples: Vec<Duration>) -> Value {
    samples.sort();
    let milliseconds = |sample: Duration| sample.as_secs_f64() * 1000.0;
    let at = |percent: usize| {
        samples
            .get((samples.len() * percent / 100).min(samples.len().saturating_sub(1)))
            .map(|sample| milliseconds(*sample))
    };
    json!({
        "n": samples.len(), "p50": at(50), "p95": at(95), "max": at(100),
        "total": milliseconds(samples.iter().sum()),
    })
}
