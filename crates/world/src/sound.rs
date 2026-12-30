//! How far a sound carries: the cells a sound from one cell reaches through
//! open space, each with the steps it took. Creature hearing and alarms use
//! it; see `docs/reference/ai.md#sound`.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use crate::{Direction, Location, RegionId, World};

/// Axis steps a sound takes: the four horizontal directions and up and down.
const AXES: [Direction; 6] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
    Direction::Up,
    Direction::Down,
];

/// What entering a closed door's cell costs a sound, in steps: one for the
/// cell and three for the door.
pub const CLOSED_DOOR_STEPS: u8 = 4;

/// The cells a sound reached, each with the fewest steps it took. Built by
/// [`World::sound_field`]; clones share their cells.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundField {
    cells: Arc<BTreeMap<Location, u8>>,
    regions: Arc<BTreeSet<RegionId>>,
}

impl SoundField {
    /// The fewest steps the sound took to reach `at`, if it reached it.
    pub fn steps(&self, at: Location) -> Option<u8> {
        self.cells.get(&at).copied()
    }

    /// Every region holding a reached cell.
    pub fn regions(&self) -> &BTreeSet<RegionId> {
        &self.regions
    }

    /// Whether `self` and `other` share one set of cells, as a field and its
    /// clone, or two lookups of one cached flood, do.
    pub fn shares_cells(&self, other: &SoundField) -> bool {
        Arc::ptr_eq(&self.cells, &other.cells)
    }

    /// How many cells the sound reached, its source included.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether the sound reached no cell: its source is not in the world.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

impl World {
    /// The axis directions, in the region's own frame, from `at` toward the
    /// source of `field`: those whose neighbor the sound reached soonest.
    /// Empty where the sound was not heard and at its source.
    pub fn sound_bearing(&self, field: &SoundField, at: Location) -> Vec<Direction> {
        let Some(here) = field.steps(at) else {
            return Vec::new();
        };
        let nearer: Vec<(u8, Direction)> = AXES
            .into_iter()
            .filter_map(|direction| {
                let (to, _) = self.physical_geometry_neighbor(at, direction)?;
                let steps = field.steps(to).filter(|steps| *steps < here)?;
                Some((steps, direction))
            })
            .collect();
        let least = nearer.iter().map(|(steps, _)| *steps).min();
        nearer
            .into_iter()
            .filter(|(steps, _)| Some(*steps) == least)
            .map(|(_, direction)| direction)
            .collect()
    }

    /// The cells a sound from `source` reaches within `reach` steps.
    ///
    /// A sound moves by axis steps over physical geometry, the way a body
    /// falls or walks: through portals and rotated links, but not abstract
    /// stairs. Solid cells stop it. Entering a closed door's cell costs
    /// [`CLOSED_DOOR_STEPS`]; an open door costs one step like any open
    /// cell. The source is reached in zero steps when it is in the world.
    /// A flood is reused while the geometry and doors it read are unchanged.
    pub fn sound_field(&self, source: Location, reach: u8) -> SoundField {
        if !self.contains(source) {
            return SoundField::default();
        }
        if let Some(field) = self.sight.sound(source, reach) {
            return field;
        }
        let mut cells = BTreeMap::new();
        // Every region whose cells, walls or doors the flood looked at: a
        // change in any of them may change the field.
        let mut read = BTreeSet::from([source.region]);
        // Step costs are small, so a bucket per step count orders the search
        // without a heap: every cell is final when its bucket is drained.
        let mut buckets: Vec<Vec<Location>> = vec![Vec::new(); usize::from(reach) + 1];
        cells.insert(source, 0);
        buckets[0].push(source);
        for steps in 0..=reach {
            let mut bucket = std::mem::take(&mut buckets[usize::from(steps)]);
            for at in bucket.drain(..) {
                if cells.get(&at) != Some(&steps) {
                    continue;
                }
                for direction in AXES {
                    let Some((to, _)) = self.physical_geometry_neighbor(at, direction) else {
                        continue;
                    };
                    read.insert(to.region);
                    if self.is_wall(to) {
                        continue;
                    }
                    let cost = if self.door(to).is_some_and(|door| !door.open) {
                        CLOSED_DOOR_STEPS
                    } else {
                        1
                    };
                    let Some(next) = steps.checked_add(cost).filter(|next| *next <= reach) else {
                        continue;
                    };
                    if cells.get(&to).is_none_or(|old| next < *old) {
                        cells.insert(to, next);
                        buckets[usize::from(next)].push(to);
                    }
                }
            }
        }
        let regions = cells.keys().map(|at| at.region).collect();
        let field = SoundField {
            cells: Arc::new(cells),
            regions: Arc::new(regions),
        };
        self.sight.insert_sound(source, reach, read, field.clone());
        field
    }
}
