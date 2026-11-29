//! Backend checkpoint encoding for ordered maps and sets with compound keys.
//! No I/O or protocol types; duplicate and out-of-order keys fail closed.
use crate::{Direction, Location, Passage, Position, RegionId, Shared};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

pub fn serialize<K: Serialize, V: Serialize, S: Serializer>(
    map: &BTreeMap<K, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(map.iter())
}

pub fn deserialize<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<K, V>, D::Error> {
    let entries = Vec::<(K, V)>::deserialize(deserializer)?;
    collect_ordered_map(entries)
}

fn collect_ordered_map<K: Ord, V, E: serde::de::Error>(
    entries: Vec<(K, V)>,
) -> Result<BTreeMap<K, V>, E> {
    if entries.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err(E::custom("checkpoint map keys must be unique and ordered"));
    }
    Ok(entries.into_iter().collect())
}

fn collect_ordered_set<K: Ord, E: serde::de::Error>(entries: Vec<K>) -> Result<BTreeSet<K>, E> {
    if entries.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(E::custom("checkpoint set keys must be unique and ordered"));
    }
    Ok(entries.into_iter().collect())
}

/// Preserve strict ordered-map decoding for copy-on-write backend maps.
pub mod shared {
    use super::*;
    pub fn serialize<K: Serialize, V: Serialize, S: Serializer>(
        map: &Shared<BTreeMap<K, V>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        super::serialize(map, serializer)
    }
    pub fn deserialize<
        'de,
        K: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    >(
        deserializer: D,
    ) -> Result<Shared<BTreeMap<K, V>>, D::Error> {
        super::deserialize(deserializer).map(Shared::new)
    }
}

/// Compact ordered `BTreeMap<Position, V>` encoded as `[x, y, z, value]`.
pub mod position_map {
    use super::*;
    pub fn serialize<V: Serialize, S: Serializer>(
        map: &BTreeMap<Position, V>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(map.iter().map(|(p, v)| (p.x, p.y, p.z, v)))
    }
    pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<Position, V>, D::Error> {
        let rows = Vec::<(i32, i32, i32, V)>::deserialize(deserializer)?;
        let entries = rows
            .into_iter()
            .map(|(x, y, z, v)| (Position { x, y, z }, v))
            .collect();
        collect_ordered_map(entries)
    }
    pub mod shared {
        use super::*;
        pub fn serialize<V: Serialize, S: Serializer>(
            map: &Shared<BTreeMap<Position, V>>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            super::serialize(map, serializer)
        }
        pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
            deserializer: D,
        ) -> Result<Shared<BTreeMap<Position, V>>, D::Error> {
            super::deserialize(deserializer).map(Shared::new)
        }
    }
}

/// Compact ordered `BTreeMap<Location, V>` encoded as `[region, x, y, z, value]`.
pub mod location_map {
    use super::*;
    pub fn serialize<V: Serialize, S: Serializer>(
        map: &BTreeMap<Location, V>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            map.iter()
                .map(|(l, v)| (l.region.0, l.position.x, l.position.y, l.position.z, v)),
        )
    }
    pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<Location, V>, D::Error> {
        let rows = Vec::<(u64, i32, i32, i32, V)>::deserialize(deserializer)?;
        let entries = rows
            .into_iter()
            .map(|(region, x, y, z, v)| {
                (
                    Location {
                        region: RegionId(region),
                        position: Position { x, y, z },
                    },
                    v,
                )
            })
            .collect();
        collect_ordered_map(entries)
    }
    pub mod shared {
        use super::*;
        pub fn serialize<V: Serialize, S: Serializer>(
            map: &Shared<BTreeMap<Location, V>>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            super::serialize(map, serializer)
        }
        pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
            deserializer: D,
        ) -> Result<Shared<BTreeMap<Location, V>>, D::Error> {
            super::deserialize(deserializer).map(Shared::new)
        }
    }
}

type ExitKey = (Location, Direction);
type ExitMap<V> = BTreeMap<ExitKey, V>;
type SharedExitMap<V> = Shared<ExitMap<V>>;

/// Compact ordered `BTreeMap<(Location, Direction), V>` encoded as `[region, x, y, z, dir, value]`.
pub mod exit_map {
    use super::*;
    pub fn serialize<V: Serialize, S: Serializer>(
        map: &ExitMap<V>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            map.iter()
                .map(|((l, d), v)| (l.region.0, l.position.x, l.position.y, l.position.z, *d, v)),
        )
    }
    pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ExitMap<V>, D::Error> {
        let rows = Vec::<(u64, i32, i32, i32, Direction, V)>::deserialize(deserializer)?;
        let entries = rows
            .into_iter()
            .map(|(region, x, y, z, d, v)| {
                (
                    (
                        Location {
                            region: RegionId(region),
                            position: Position { x, y, z },
                        },
                        d,
                    ),
                    v,
                )
            })
            .collect();
        collect_ordered_map(entries)
    }
    pub mod shared {
        use super::*;
        pub fn serialize<V: Serialize, S: Serializer>(
            map: &SharedExitMap<V>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            super::serialize(map, serializer)
        }
        pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
            deserializer: D,
        ) -> Result<SharedExitMap<V>, D::Error> {
            super::deserialize(deserializer).map(Shared::new)
        }
    }
}

/// Compact ordered `BTreeSet<(Location, Direction)>` encoded as `[region, x, y, z, dir]`.
pub mod exit_set {
    use super::*;
    pub fn serialize<S: Serializer>(
        set: &BTreeSet<ExitKey>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            set.iter()
                .map(|(l, d)| (l.region.0, l.position.x, l.position.y, l.position.z, *d)),
        )
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeSet<ExitKey>, D::Error> {
        let rows = Vec::<(u64, i32, i32, i32, Direction)>::deserialize(deserializer)?;
        let entries = rows
            .into_iter()
            .map(|(region, x, y, z, d)| {
                (
                    Location {
                        region: RegionId(region),
                        position: Position { x, y, z },
                    },
                    d,
                )
            })
            .collect();
        collect_ordered_set(entries)
    }
    pub mod shared {
        use super::*;
        pub fn serialize<S: Serializer>(
            set: &Shared<BTreeSet<ExitKey>>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            super::serialize(set, serializer)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(
            deserializer: D,
        ) -> Result<Shared<BTreeSet<ExitKey>>, D::Error> {
            super::deserialize(deserializer).map(Shared::new)
        }
    }
}

/// Compact ordered `World::passages` encoded as `[from_r, fx, fy, fz, dir, to_r, tx, ty, tz]`.
/// Eliminates duplicate `from`/`direction` fields; invalid mismatches are unrepresentable.
pub mod passages {
    use super::*;
    type PassageRow = (u64, i32, i32, i32, Direction, u64, i32, i32, i32);

    pub fn serialize<S: Serializer>(
        map: &SharedExitMap<Passage>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(map.iter().map(|((from, dir), p)| {
            debug_assert_eq!(*from, p.from);
            debug_assert_eq!(*dir, p.direction);
            (
                from.region.0,
                from.position.x,
                from.position.y,
                from.position.z,
                *dir,
                p.to.region.0,
                p.to.position.x,
                p.to.position.y,
                p.to.position.z,
            )
        }))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SharedExitMap<Passage>, D::Error> {
        let rows = Vec::<PassageRow>::deserialize(deserializer)?;
        let entries = rows
            .into_iter()
            .map(|(fr, fx, fy, fz, direction, tr, tx, ty, tz)| {
                let from = Location {
                    region: RegionId(fr),
                    position: Position {
                        x: fx,
                        y: fy,
                        z: fz,
                    },
                };
                let to = Location {
                    region: RegionId(tr),
                    position: Position {
                        x: tx,
                        y: ty,
                        z: tz,
                    },
                };
                (
                    (from, direction),
                    Passage {
                        from,
                        direction,
                        to,
                    },
                )
            })
            .collect();
        collect_ordered_map(entries).map(Shared::new)
    }
}

/// Compact ordered `RegionSlice::passages` encoded as `[from_r, fx, fy, fz, dir, to_r, tx, ty, tz, rot]`.
pub mod slice_passages {
    use super::*;
    type SlicePassageRow = (u64, i32, i32, i32, Direction, u64, i32, i32, i32, u8);

    pub fn serialize<S: Serializer>(
        map: &ExitMap<(Passage, u8)>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(map.iter().map(|((from, dir), (p, rot))| {
            debug_assert_eq!(*from, p.from);
            debug_assert_eq!(*dir, p.direction);
            (
                from.region.0,
                from.position.x,
                from.position.y,
                from.position.z,
                *dir,
                p.to.region.0,
                p.to.position.x,
                p.to.position.y,
                p.to.position.z,
                *rot,
            )
        }))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ExitMap<(Passage, u8)>, D::Error> {
        let rows = Vec::<SlicePassageRow>::deserialize(deserializer)?;
        let entries = rows
            .into_iter()
            .map(|(fr, fx, fy, fz, direction, tr, tx, ty, tz, rot)| {
                let from = Location {
                    region: RegionId(fr),
                    position: Position {
                        x: fx,
                        y: fy,
                        z: fz,
                    },
                };
                let to = Location {
                    region: RegionId(tr),
                    position: Position {
                        x: tx,
                        y: ty,
                        z: tz,
                    },
                };
                (
                    (from, direction),
                    (
                        Passage {
                            from,
                            direction,
                            to,
                        },
                        rot,
                    ),
                )
            })
            .collect();
        collect_ordered_map(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Extent, Region, World};

    #[test]
    fn compact_world_geometry_round_trips_and_rejects_unordered_entries() {
        let mut world = World::new(
            vec![
                Region {
                    id: RegionId(1),
                    name: "A".into(),
                    bounds: Extent::new(3, 3, 2).unwrap(),
                },
                Region {
                    id: RegionId(2),
                    name: "B".into(),
                    bounds: Extent::new(3, 3, 2).unwrap(),
                },
            ],
            vec![],
        )
        .unwrap();
        let left = Location {
            region: RegionId(1),
            position: Position { x: 2, y: 1, z: 0 },
        };
        let right = Location {
            region: RegionId(2),
            position: Position { x: 0, y: 1, z: 0 },
        };
        world
            .connect(
                Passage {
                    from: left,
                    direction: Direction::East,
                    to: right,
                },
                0,
            )
            .unwrap();
        world
            .connect(
                Passage {
                    from: right,
                    direction: Direction::West,
                    to: left,
                },
                0,
            )
            .unwrap();
        let encoded = serde_json::to_value(&world).unwrap();
        assert_eq!(
            encoded["passages"][0],
            serde_json::json!([1, 2, 1, 0, "East", 2, 0, 1, 0])
        );
        assert_eq!(
            serde_json::from_value::<World>(encoded.clone()).unwrap(),
            world
        );

        let mut swapped = encoded;
        swapped["passages"].as_array_mut().unwrap().reverse();
        assert!(serde_json::from_value::<World>(swapped).is_err());
    }
}
