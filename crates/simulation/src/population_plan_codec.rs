//! Compact pooled serialization for [`PopulationPlan`].
//!
//! Population profiles repeat the same monster and item definitions across
//! dozens of depth bands and stages. Pooling unique [`PreparedActor`] and
//! [`ItemRecipe`] entries in deterministic first-reference order eliminates that
//! duplication while failing closed on duplicate, unreferenced, or out-of-range
//! pool entries.
use super::*;
use serde::{Deserializer, Serializer};

const MAX_POOLED_ACTORS: usize = 4096;
const MAX_POOLED_ITEM_SPECS: usize = 4096;

#[derive(Serialize)]
struct PooledPlanRef<'a> {
    protagonist: ActorId,
    actors: Vec<&'a PreparedActor>,
    item_specs: Vec<&'a ItemRecipe>,
    carried_item_pools: BTreeMap<&'a str, PooledCarriedItemPoolRef<'a>>,
    profiles: BTreeMap<&'a str, PooledProfileRef<'a>>,
}

#[derive(Serialize)]
struct PooledCarriedItemPoolRef<'a> {
    version: u32,
    choices: Vec<PooledItemChoiceRef<'a>>,
}

#[derive(Serialize)]
struct PooledProfileRef<'a> {
    version: u32,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    naturally_resting: &'a [String],
    stages: Vec<PooledStageRef<'a>>,
}

#[derive(Serialize)]
struct PooledStageRef<'a> {
    id: &'a str,
    version: u32,
    count: [u16; 2],
    population: PooledContentRef<'a>,
}

#[derive(Serialize)]
struct PooledDepthBandRef<T> {
    depth: DepthInterval,
    choices: Vec<T>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PooledContentRef<'a> {
    RoomCluster {
        chance: CarryChance,
        item_count: [u16; 2],
        actor_count: [u16; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guards_above_loot: Option<u16>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aggressive_guards: bool,
        actor_depth_offset: u32,
        item_bands: Vec<PooledDepthBandRef<PooledItemChoiceRef<'a>>>,
        actor_bands: Vec<PooledDepthBandRef<PooledActorChoiceRef<'a>>>,
        avoid_protagonist_sight: bool,
    },
    RoomItems {
        bands: Vec<PooledDepthBandRef<PooledItemChoiceRef<'a>>>,
        chance: CarryChance,
    },
    Items {
        bands: Vec<PooledDepthBandRef<PooledItemChoiceRef<'a>>>,
    },
    ChanceItems {
        bands: Vec<PooledDepthBandRef<PooledItemChoiceRef<'a>>>,
        chance: CarryChance,
    },
    FoodDrought {
        bands: Vec<PooledDepthBandRef<PooledItemChoiceRef<'a>>>,
        threshold: u16,
        food: &'a [String],
    },
    Actors {
        #[serde(skip_serializing_if = "Option::is_none")]
        room_chance: Option<&'a RoomChance>,
        bands: Vec<PooledDepthBandRef<PooledActorChoiceRef<'a>>>,
        avoid_protagonist_sight: bool,
    },
}

#[derive(Serialize)]
struct PooledItemChoiceRef<'a> {
    content: &'a str,
    weight: u32,
    quantity: &'a QuantityExpr,
    spec: usize,
}

#[derive(Serialize)]
struct PooledActorChoiceRef<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    carried_loot: Option<&'a CarriedLoot>,
    depth_growth: DepthGrowth,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    advancement: &'a Vec<crate::prepared_spawn::OrdinalAdvancement>,
    content: &'a str,
    weight: u32,
    turn_ticks: u64,
    actor: usize,
}

fn intern<'a, T: Eq>(pool: &mut Vec<&'a T>, value: &'a T) -> usize {
    if let Some(index) = pool.iter().position(|existing| *existing == value) {
        return index;
    }
    let index = pool.len();
    pool.push(value);
    index
}

fn encode_item_choice<'a>(
    choice: &'a PreparedItemChoice,
    item_specs: &mut Vec<&'a ItemRecipe>,
) -> PooledItemChoiceRef<'a> {
    PooledItemChoiceRef {
        content: &choice.content,
        weight: choice.weight,
        quantity: &choice.quantity,
        spec: intern(item_specs, &choice.spec),
    }
}

fn encode_item_bands<'a>(
    bands: &'a [DepthBand<PreparedItemChoice>],
    item_specs: &mut Vec<&'a ItemRecipe>,
) -> Vec<PooledDepthBandRef<PooledItemChoiceRef<'a>>> {
    bands
        .iter()
        .map(|band| PooledDepthBandRef {
            depth: band.depth,
            choices: band
                .choices
                .iter()
                .map(|choice| encode_item_choice(choice, item_specs))
                .collect(),
        })
        .collect()
}

fn encode_actor_bands<'a>(
    bands: &'a [DepthBand<PreparedActorChoice>],
    actors: &mut Vec<&'a PreparedActor>,
) -> Vec<PooledDepthBandRef<PooledActorChoiceRef<'a>>> {
    bands
        .iter()
        .map(|band| PooledDepthBandRef {
            depth: band.depth,
            choices: band
                .choices
                .iter()
                .map(|choice| PooledActorChoiceRef {
                    carried_loot: choice.carried_loot.as_ref(),
                    depth_growth: choice.depth_growth,
                    advancement: &choice.advancement,
                    content: &choice.content,
                    weight: choice.weight,
                    turn_ticks: choice.turn_ticks,
                    actor: intern(actors, &choice.actor),
                })
                .collect(),
        })
        .collect()
}

pub(super) fn serialize<S: Serializer>(
    plan: &PopulationPlan,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut actors = Vec::new();
    let mut item_specs = Vec::new();
    let carried_item_pools = plan
        .carried_item_pools
        .iter()
        .map(|(name, pool)| {
            (
                name.as_str(),
                PooledCarriedItemPoolRef {
                    version: pool.version,
                    choices: pool
                        .choices
                        .iter()
                        .map(|choice| encode_item_choice(choice, &mut item_specs))
                        .collect(),
                },
            )
        })
        .collect();
    let profiles = plan
        .profiles
        .iter()
        .map(|(name, profile)| {
            let stages = profile
                .stages
                .iter()
                .map(|stage| PooledStageRef {
                    id: &stage.id,
                    version: stage.version,
                    count: stage.count,
                    population: match &stage.population {
                        PopulationContent::RoomCluster {
                            chance,
                            item_count,
                            actor_count,
                            guards_above_loot,
                            aggressive_guards,
                            actor_depth_offset,
                            item_bands,
                            actor_bands,
                            avoid_protagonist_sight,
                        } => PooledContentRef::RoomCluster {
                            chance: *chance,
                            item_count: *item_count,
                            actor_count: *actor_count,
                            guards_above_loot: *guards_above_loot,
                            aggressive_guards: *aggressive_guards,
                            actor_depth_offset: *actor_depth_offset,
                            item_bands: encode_item_bands(item_bands, &mut item_specs),
                            actor_bands: encode_actor_bands(actor_bands, &mut actors),
                            avoid_protagonist_sight: *avoid_protagonist_sight,
                        },
                        PopulationContent::RoomItems { bands, chance } => {
                            PooledContentRef::RoomItems {
                                bands: encode_item_bands(bands, &mut item_specs),
                                chance: *chance,
                            }
                        }
                        PopulationContent::Items { bands } => PooledContentRef::Items {
                            bands: encode_item_bands(bands, &mut item_specs),
                        },
                        PopulationContent::ChanceItems { bands, chance } => {
                            PooledContentRef::ChanceItems {
                                bands: encode_item_bands(bands, &mut item_specs),
                                chance: *chance,
                            }
                        }
                        PopulationContent::FoodDrought {
                            bands,
                            threshold,
                            food,
                        } => PooledContentRef::FoodDrought {
                            bands: encode_item_bands(bands, &mut item_specs),
                            threshold: *threshold,
                            food,
                        },
                        PopulationContent::Actors {
                            room_chance,
                            bands,
                            avoid_protagonist_sight,
                        } => PooledContentRef::Actors {
                            room_chance: room_chance.as_ref(),
                            bands: encode_actor_bands(bands, &mut actors),
                            avoid_protagonist_sight: *avoid_protagonist_sight,
                        },
                    },
                })
                .collect();
            (
                name.as_str(),
                PooledProfileRef {
                    version: profile.version,
                    naturally_resting: &profile.naturally_resting,
                    stages,
                },
            )
        })
        .collect();
    PooledPlanRef {
        protagonist: plan.protagonist,
        actors,
        item_specs,
        carried_item_pools,
        profiles,
    }
    .serialize(serializer)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PooledItemChoice {
    content: String,
    weight: u32,
    quantity: QuantityExpr,
    spec: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PooledActorChoice {
    #[serde(default)]
    carried_loot: Option<CarriedLoot>,
    depth_growth: DepthGrowth,
    #[serde(default)]
    advancement: crate::bounded::Bounded<
        crate::prepared_spawn::OrdinalAdvancement,
        { crate::limits::HIT_DICE },
    >,
    content: String,
    weight: u32,
    turn_ticks: u64,
    actor: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PooledCarriedItemPool {
    version: u32,
    #[serde(deserialize_with = "read_pooled_carried_choices")]
    choices: Vec<PooledItemChoice>,
}

fn read_pooled_carried_choices<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<PooledItemChoice>, D::Error> {
    Ok(crate::bounded::Bounded::<PooledItemChoice, MAX_CARRIED_ITEM_CHOICES>::deserialize(d)?.0)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "T: Deserialize<'de>"))]
struct PooledDepthBand<T> {
    depth: DepthInterval,
    #[serde(deserialize_with = "read_choices")]
    choices: Vec<T>,
}

fn read_pooled_bands<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Vec<PooledDepthBand<T>>, D::Error> {
    Ok(crate::bounded::Bounded::<PooledDepthBand<T>, MAX_DEPTH_BANDS>::deserialize(d)?.0)
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PooledContent {
    RoomCluster {
        chance: CarryChance,
        item_count: [u16; 2],
        actor_count: [u16; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guards_above_loot: Option<u16>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aggressive_guards: bool,
        actor_depth_offset: u32,
        #[serde(deserialize_with = "read_pooled_bands")]
        item_bands: Vec<PooledDepthBand<PooledItemChoice>>,
        #[serde(deserialize_with = "read_pooled_bands")]
        actor_bands: Vec<PooledDepthBand<PooledActorChoice>>,
        avoid_protagonist_sight: bool,
    },
    RoomItems {
        #[serde(deserialize_with = "read_pooled_bands")]
        bands: Vec<PooledDepthBand<PooledItemChoice>>,
        chance: CarryChance,
    },
    Items {
        #[serde(deserialize_with = "read_pooled_bands")]
        bands: Vec<PooledDepthBand<PooledItemChoice>>,
    },
    ChanceItems {
        #[serde(deserialize_with = "read_pooled_bands")]
        bands: Vec<PooledDepthBand<PooledItemChoice>>,
        chance: CarryChance,
    },
    FoodDrought {
        #[serde(deserialize_with = "read_pooled_bands")]
        bands: Vec<PooledDepthBand<PooledItemChoice>>,
        threshold: u16,
        food: Vec<String>,
    },
    Actors {
        #[serde(default)]
        room_chance: Option<RoomChance>,
        #[serde(deserialize_with = "read_pooled_bands")]
        bands: Vec<PooledDepthBand<PooledActorChoice>>,
        avoid_protagonist_sight: bool,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PooledStage {
    id: String,
    version: u32,
    count: [u16; 2],
    population: PooledContent,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PooledProfile {
    version: u32,
    #[serde(default, deserialize_with = "read_naturally_resting")]
    naturally_resting: Vec<String>,
    #[serde(deserialize_with = "read_pooled_stages")]
    stages: Vec<PooledStage>,
}

fn read_pooled_stages<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PooledStage>, D::Error> {
    Ok(crate::bounded::Bounded::<PooledStage, MAX_STAGES>::deserialize(d)?.0)
}

fn read_pooled_carried_pools<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, PooledCarriedItemPool>, D::Error> {
    bounded_map::<_, _, _, MAX_CARRIED_ITEM_POOLS>(d)
}

fn read_pooled_profiles<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, PooledProfile>, D::Error> {
    bounded_map::<_, _, _, MAX_PROFILES>(d)
}

fn read_actor_pool<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PreparedActor>, D::Error> {
    Ok(crate::bounded::Bounded::<PreparedActor, MAX_POOLED_ACTORS>::deserialize(d)?.0)
}

fn read_item_spec_pool<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ItemRecipe>, D::Error> {
    Ok(crate::bounded::Bounded::<ItemRecipe, MAX_POOLED_ITEM_SPECS>::deserialize(d)?.0)
}

fn all_unique<T: Eq>(values: &[T]) -> bool {
    for (index, left) in values.iter().enumerate() {
        if values[index + 1..].iter().any(|right| left == right) {
            return false;
        }
    }
    true
}

fn decode_item_choice<E: serde::de::Error>(
    choice: PooledItemChoice,
    item_specs: &[ItemRecipe],
    used_items: &mut [bool],
) -> Result<PreparedItemChoice, E> {
    let spec = item_specs
        .get(choice.spec)
        .ok_or_else(|| E::custom("population item spec reference out of range"))?;
    used_items[choice.spec] = true;
    Ok(PreparedItemChoice {
        content: choice.content,
        weight: choice.weight,
        quantity: choice.quantity,
        spec: spec.clone(),
    })
}

fn decode_item_bands<E: serde::de::Error>(
    bands: Vec<PooledDepthBand<PooledItemChoice>>,
    item_specs: &[ItemRecipe],
    used_items: &mut [bool],
) -> Result<Vec<DepthBand<PreparedItemChoice>>, E> {
    bands
        .into_iter()
        .map(|band| {
            Ok(DepthBand {
                depth: band.depth,
                choices: band
                    .choices
                    .into_iter()
                    .map(|choice| decode_item_choice(choice, item_specs, used_items))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

fn decode_actor_bands<E: serde::de::Error>(
    bands: Vec<PooledDepthBand<PooledActorChoice>>,
    actors: &[PreparedActor],
    used_actors: &mut [bool],
) -> Result<Vec<DepthBand<PreparedActorChoice>>, E> {
    bands
        .into_iter()
        .map(|band| {
            Ok(DepthBand {
                depth: band.depth,
                choices: band
                    .choices
                    .into_iter()
                    .map(|choice| {
                        let actor = actors
                            .get(choice.actor)
                            .ok_or_else(|| E::custom("population actor reference out of range"))?;
                        used_actors[choice.actor] = true;
                        Ok(PreparedActorChoice {
                            carried_loot: choice.carried_loot,
                            depth_growth: choice.depth_growth,
                            advancement: choice.advancement.0,
                            content: choice.content,
                            weight: choice.weight,
                            turn_ticks: choice.turn_ticks,
                            actor: actor.clone(),
                        })
                    })
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<PopulationPlan, D::Error> {
    use serde::de::Error as _;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        protagonist: ActorId,
        #[serde(deserialize_with = "read_actor_pool")]
        actors: Vec<PreparedActor>,
        #[serde(deserialize_with = "read_item_spec_pool")]
        item_specs: Vec<ItemRecipe>,
        #[serde(deserialize_with = "read_pooled_carried_pools")]
        carried_item_pools: BTreeMap<String, PooledCarriedItemPool>,
        #[serde(deserialize_with = "read_pooled_profiles")]
        profiles: BTreeMap<String, PooledProfile>,
    }

    let fields: Fields = crate::bounded::named_map(deserializer)?;
    if !all_unique(&fields.actors) || !all_unique(&fields.item_specs) {
        return Err(D::Error::custom("duplicate entry in population plan pool"));
    }
    let mut used_actors = vec![false; fields.actors.len()];
    let mut used_items = vec![false; fields.item_specs.len()];

    let carried_item_pools = fields
        .carried_item_pools
        .into_iter()
        .map(|(name, pool)| {
            let choices = pool
                .choices
                .into_iter()
                .map(|choice| decode_item_choice(choice, &fields.item_specs, &mut used_items))
                .collect::<Result<_, _>>()?;
            Ok((
                name,
                PreparedCarriedItemPool {
                    version: pool.version,
                    choices,
                },
            ))
        })
        .collect::<Result<_, D::Error>>()?;

    let profiles = fields
        .profiles
        .into_iter()
        .map(|(name, profile)| {
            let stages = profile
                .stages
                .into_iter()
                .map(|stage| {
                    let population = match stage.population {
                        PooledContent::RoomCluster {
                            chance,
                            item_count,
                            actor_count,
                            guards_above_loot,
                            aggressive_guards,
                            actor_depth_offset,
                            item_bands,
                            actor_bands,
                            avoid_protagonist_sight,
                        } => PopulationContent::RoomCluster {
                            chance,
                            item_count,
                            actor_count,
                            guards_above_loot,
                            aggressive_guards,
                            actor_depth_offset,
                            item_bands: decode_item_bands(
                                item_bands,
                                &fields.item_specs,
                                &mut used_items,
                            )?,
                            actor_bands: decode_actor_bands(
                                actor_bands,
                                &fields.actors,
                                &mut used_actors,
                            )?,
                            avoid_protagonist_sight,
                        },
                        PooledContent::RoomItems { bands, chance } => {
                            PopulationContent::RoomItems {
                                bands: decode_item_bands(
                                    bands,
                                    &fields.item_specs,
                                    &mut used_items,
                                )?,
                                chance,
                            }
                        }
                        PooledContent::Items { bands } => PopulationContent::Items {
                            bands: decode_item_bands(bands, &fields.item_specs, &mut used_items)?,
                        },
                        PooledContent::ChanceItems { bands, chance } => {
                            PopulationContent::ChanceItems {
                                bands: decode_item_bands(
                                    bands,
                                    &fields.item_specs,
                                    &mut used_items,
                                )?,
                                chance,
                            }
                        }
                        PooledContent::FoodDrought {
                            bands,
                            threshold,
                            food,
                        } => PopulationContent::FoodDrought {
                            bands: decode_item_bands(bands, &fields.item_specs, &mut used_items)?,
                            threshold,
                            food,
                        },
                        PooledContent::Actors {
                            room_chance,
                            bands,
                            avoid_protagonist_sight,
                        } => PopulationContent::Actors {
                            room_chance,
                            bands: decode_actor_bands(bands, &fields.actors, &mut used_actors)?,
                            avoid_protagonist_sight,
                        },
                    };
                    Ok(PopulationStage {
                        id: stage.id,
                        version: stage.version,
                        count: stage.count,
                        population,
                    })
                })
                .collect::<Result<_, D::Error>>()?;
            Ok((
                name,
                PopulationProfile {
                    version: profile.version,
                    naturally_resting: profile.naturally_resting,
                    stages,
                },
            ))
        })
        .collect::<Result<_, D::Error>>()?;

    if used_actors.iter().any(|used| !used) || used_items.iter().any(|used| !used) {
        return Err(D::Error::custom(
            "unreferenced entry in population plan pool",
        ));
    }

    Ok(PopulationPlan {
        protagonist: fields.protagonist,
        carried_item_pools,
        profiles,
    })
}
