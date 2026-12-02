//! Fixed-seed observation of actual Rogue placement receipts.
//! Opt-in offline workload. Never expose private placements through the game server.
use super::*;
use tor_simulation::floor_activation::{CarriedLootDecision, PlacementDecision, PopulationEntity};

const ARROW: &str = "rogue.generated_arrow";
const FLOOR_COUNT: u32 = 15;

impl Engine {
    /// Sample one new game's actual population on floors one through fifteen.
    pub fn survey_rogue_loot(scenario: &Scenario, seed: u64) -> Vec<serde_json::Value> {
        let package = scenario.package.as_ref().unwrap();
        let mut scenario = scenario.clone();
        scenario.seed = seed;
        let mut engine = Engine::memory(scenario).unwrap();
        let mut result = Vec::with_capacity(FLOOR_COUNT as usize);
        for depth in 1..=FLOOR_COUNT {
            let (position, traps) = package.survey_rogue_floor(depth, seed).unwrap();
            if depth != 1 {
                let actor = ActorId(1);
                engine.enable_wizard().unwrap();
                engine
                    .command(
                        "surveyor",
                        "rogue-loot",
                        actor,
                        &format!("floor-{depth}"),
                        &engine.branch().clone(),
                        Command::Wizard {
                            display_basis: None,
                            expected_boundary: engine.causal_boundary(actor).unwrap(),
                            operation: WizardOperation::Teleport { actor, position },
                        },
                    )
                    .unwrap();
            }
            let [record]: [tor_simulation::floor_activation::FloorActivationRecord; 1] = engine
                .game
                .activations_since(depth as usize - 1)
                .unwrap()
                .try_into()
                .expect("exactly one new actual population receipt");
            assert_eq!(record.scope, format!("dungeon/{depth}"));
            let mut placed: BTreeMap<&str, usize> = BTreeMap::new();
            let mut skipped: BTreeMap<&str, usize> = BTreeMap::new();
            let mut treasure = 0;
            let mut carried = 0;
            for stage in &record.decisions {
                for attempt in stage.result.attempts() {
                    match attempt {
                        PlacementDecision::Placed {
                            content,
                            entity: PopulationEntity::Item { quantity, .. },
                            ..
                        } if stage.id == "rogue.items" => {
                            if content == ARROW {
                                assert!((8..=15).contains(quantity), "seed {seed}, floor {depth}");
                            }
                            *placed.entry(content).or_default() += 1;
                        }
                        PlacementDecision::Skipped { content, .. } if stage.id == "rogue.items" => {
                            *skipped.entry(content).or_default() += 1;
                        }
                        PlacementDecision::Placed {
                            content,
                            entity: PopulationEntity::Item { .. },
                            ..
                        } if stage.id == "rogue.treasure_room" && content == ARROW => treasure += 1,
                        PlacementDecision::Placed {
                            entity:
                                PopulationEntity::Actor {
                                    carried_loot: Some(CarriedLootDecision::Carried { content, .. }),
                                    ..
                                },
                            ..
                        } if content == ARROW => carried += 1,
                        _ => (),
                    }
                }
            }
            result.push(serde_json::json!({
            "seed": seed, "depth": depth, "ordinary": placed, "ordinary_failed": skipped,
            "treasure_arrow_stacks": treasure, "carried_arrow_stacks": carried, "arrow_traps": traps
        }));
        }
        result
    }
}
