//! Dense per-region summaries of the sparse geometry maps.
//!
//! Point queries such as [`World::contains`], [`World::terrain`], door
//! occupancy and link lookups are among the most frequent world reads. The
//! authoritative maps are keyed by location across every loaded region, so each
//! query costs several ordered-map searches. A region's summary answers the
//! common case ("plain cell, nothing special") with one array read and sends
//! only cells that do have a door, link or physical join to the maps.
//!
//! The index is derived: the maps stay authoritative, it is never saved, and
//! equality ignores it. A loaded region's summary is built on first use from
//! that region's map entries alone. Every edit to geometry a region owns
//! (bounds, chamber interior, terrain, door placement, passages, named stairs
//! and physical vertical joins) forgets that region's summary, so clones keep
//! sharing summaries until one of them edits the region. Opening or closing a
//! door keeps the summary, because a door's state is read from the map.
//! Regions larger than [`MAX_CELLS`] are not summarized and use the maps.
use std::sync::{Arc, OnceLock};

use super::region_slice::RegionKey;
use super::*;

/// Largest summarized region volume: 512 KiB of cells.
const MAX_CELLS: usize = 1 << 16;

/// What a loaded cell's summary says about its owner region's maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cell {
    /// The cell's terrain, including a chamber shell's default stone.
    pub(super) terrain: Terrain,
    /// One more than this cell's height above the highest door base at most
    /// `MAX_DOOR_HEIGHT - 1` cells below it in its column, or zero when there
    /// is none. Whether that door reaches this cell depends on its height.
    door: u8,
    /// Bit `direction as u32` is set when an ordinary passage or a named stair
    /// leaves this cell in that direction.
    links: u32,
    /// Physical vertical joins: bit 0 for up, bit 1 for down.
    vertical: u8,
}

impl Cell {
    const EMPTY: Self = Self {
        terrain: Terrain::Empty,
        door: 0,
        links: 0,
        vertical: 0,
    };

    /// The base a door occupying `at` would have, if any could.
    pub(super) fn door_base(&self, at: Location) -> Option<Location> {
        let below = i32::from(self.door.checked_sub(1)?);
        Some(Location {
            position: Position {
                z: at.position.z - below,
                ..at.position
            },
            ..at
        })
    }

    /// Whether a passage or named stair may leave this cell in `direction`.
    pub(super) fn may_link(&self, direction: Direction) -> bool {
        self.links & (1 << direction as u32) != 0
    }

    /// Whether a physical vertical join leaves this cell. `None` for
    /// directions other than up and down, which are not summarized.
    pub(super) fn vertical(&self, direction: Direction) -> Option<bool> {
        vertical_bit(direction).map(|bit| self.vertical & bit != 0)
    }
}

fn vertical_bit(direction: Direction) -> Option<u8> {
    match direction {
        Direction::Up => Some(1),
        Direction::Down => Some(2),
        _ => None,
    }
}

/// A loaded region's bounds and, unless it is too large, its cell summaries.
#[derive(Debug)]
pub(super) struct RegionCells {
    bounds: Extent,
    cells: Option<Box<[Cell]>>,
}

/// A location's standing in the index.
pub(super) enum CellLookup<'a> {
    /// The location is not inside a loaded region.
    NotLoaded,
    /// The location is loaded but its region is too large to summarize.
    Unsummarized,
    Summarized(&'a Cell),
}

impl RegionCells {
    fn slot(bounds: Extent, position: Position) -> Option<usize> {
        if !bounds.contains(position) {
            return None;
        }
        let origin = bounds.origin();
        let (width, depth, _) = bounds.dimensions();
        // Bounds containment keeps every offset non-negative and in range.
        let offset = |value: i32, start: i32| (i64::from(value) - i64::from(start)) as usize;
        Some(
            (offset(position.z, origin.z) * depth as usize + offset(position.y, origin.y))
                * width as usize
                + offset(position.x, origin.x),
        )
    }

    pub(super) fn lookup(&self, position: Position) -> CellLookup<'_> {
        let Some(slot) = Self::slot(self.bounds, position) else {
            return CellLookup::NotLoaded;
        };
        match &self.cells {
            Some(cells) => CellLookup::Summarized(&cells[slot]),
            None => CellLookup::Unsummarized,
        }
    }

    /// Summarizes `region` from the maps alone; never consults the index.
    fn build(world: &World, region: RegionId) -> Option<Self> {
        let bounds = world.regions.get(&region)?.bounds;
        let (width, depth, height) = bounds.dimensions();
        let volume = [width, depth, height]
            .into_iter()
            .try_fold(1usize, |volume, size| {
                volume.checked_mul(usize::try_from(size).ok()?)
            })
            .filter(|volume| *volume <= MAX_CELLS);
        let Some(volume) = volume else {
            return Some(Self {
                bounds,
                cells: None,
            });
        };
        let mut cells = vec![Cell::EMPTY; volume].into_boxed_slice();
        let at = |position: Position| Self::slot(bounds, position);
        if let Some(interior) = world.chambers.get(&region) {
            let origin = bounds.origin();
            for z in 0..height {
                for y in 0..depth {
                    for x in 0..width {
                        let position = Position {
                            x: origin.x + x,
                            y: origin.y + y,
                            z: origin.z + z,
                        };
                        if !interior.contains(position) {
                            let slot = at(position).expect("inside bounds");
                            cells[slot].terrain = Terrain::Solid(Material::Stone);
                        }
                    }
                }
            }
        }
        for (location, terrain) in in_region(&world.terrain, region) {
            if let Some(slot) = at(location.position) {
                cells[slot].terrain = *terrain;
            }
        }
        // Ascending key order visits each column's bases from the bottom up,
        // so a higher base overwrites the cells it shares with a lower one.
        for (base, _) in in_region(&world.doors, region) {
            for above in 0..MAX_DOOR_HEIGHT {
                let Some(z) = base.position.z.checked_add(i32::from(above)) else {
                    break;
                };
                let position = Position { z, ..base.position };
                if let Some(slot) = at(position) {
                    cells[slot].door = above + 1;
                }
            }
        }
        let links = in_region(&world.passages, region)
            .map(|(key, _)| key)
            .chain(in_region(&world.named_stairs, region).map(|(key, _)| key));
        for (from, direction) in links {
            if let Some(slot) = at(from.position) {
                cells[slot].links |= 1 << *direction as u32;
            }
        }
        for (from, direction) in world
            .physical_vertical
            .range(<(Location, Direction)>::first(region)..)
            .take_while(|(from, _)| from.region == region)
        {
            if let (Some(slot), Some(bit)) = (at(from.position), vertical_bit(*direction)) {
                cells[slot].vertical |= bit;
            }
        }
        Some(Self {
            bounds,
            cells: Some(cells),
        })
    }
}

fn in_region<K: RegionKey, V>(
    map: &BTreeMap<K, V>,
    region: RegionId,
) -> impl Iterator<Item = (&K, &V)> {
    map.range(K::first(region)..)
        .take_while(move |(key, _)| key.region() == region)
}

/// Loaded regions' summaries in region order, each built on first use.
type Slots = Vec<(RegionId, Arc<OnceLock<Option<RegionCells>>>)>;

/// Derived per-region cell summaries; see the module documentation.
///
/// Not world content: ignored by equality and never saved, so a loaded world
/// starts without summaries.
#[derive(Clone, Default)]
pub(crate) struct CellIndex(Arc<OnceLock<Slots>>);

impl PartialEq for CellIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for CellIndex {}

impl std::fmt::Debug for CellIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CellIndex")
    }
}

impl CellIndex {
    /// `world`'s summary of `region`, or `None` if it is not loaded. `world`
    /// must be the world holding this index.
    pub(super) fn region<'a>(&'a self, world: &World, region: RegionId) -> Option<&'a RegionCells> {
        let slots = self.0.get_or_init(|| {
            world
                .regions
                .keys()
                .map(|id| (*id, Arc::default()))
                .collect()
        });
        let slot = slots.binary_search_by_key(&region, |(id, _)| *id).ok()?;
        slots[slot]
            .1
            .get_or_init(|| RegionCells::build(world, region))
            .as_ref()
    }

    /// Call after any edit to geometry `region` owns, including loading or
    /// unloading it. Other worlds sharing this index are unaffected.
    pub(super) fn forget(&mut self, region: RegionId) {
        let Some(slots) = self.0.get() else {
            // Nothing summarized yet, but the empty index may still be shared
            // with an unedited clone, which must not see this world's summaries.
            *self = Self::default();
            return;
        };
        let mut slots = slots.clone();
        match slots.binary_search_by_key(&region, |(id, _)| *id) {
            Ok(slot) => slots[slot].1 = Arc::default(),
            Err(slot) => slots.insert(slot, (region, Arc::default())),
        }
        self.0 = Arc::new(OnceLock::from(slots));
    }

    /// Call after replacing a whole map, such as every door.
    pub(super) fn forget_all(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIRECTIONS: [Direction; 18] = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
        Direction::NorthEast,
        Direction::SouthEast,
        Direction::SouthWest,
        Direction::NorthWest,
        Direction::Up,
        Direction::Down,
        Direction::EastUp,
        Direction::WestUp,
        Direction::NorthUp,
        Direction::SouthUp,
        Direction::EastDown,
        Direction::WestDown,
        Direction::NorthDown,
        Direction::SouthDown,
    ];

    fn region(id: u64, width: i32, depth: i32, height: i32) -> Region {
        Region {
            id: RegionId(id),
            name: format!("region-{id}"),
            bounds: Extent::new(width, depth, height).unwrap(),
        }
    }

    fn at(region: u64, x: i32, y: i32, z: i32) -> Location {
        Location {
            region: RegionId(region),
            position: Position { x, y, z },
        }
    }

    /// Every cell of a small region and a cell beyond each face; a sample of
    /// a large one.
    fn probes(id: RegionId, bounds: Extent) -> Vec<Location> {
        let origin = bounds.origin();
        let (width, depth, height) = bounds.dimensions();
        let span = |start: i32, size: i32| -> Vec<i32> {
            if size <= 8 {
                (start - 1..=start + size).collect()
            } else {
                vec![
                    start - 1,
                    start,
                    start + 1,
                    start + size / 2,
                    start + size - 1,
                    start + size,
                ]
            }
        };
        let mut probes = Vec::new();
        for z in span(origin.z, height) {
            for y in span(origin.y, depth) {
                for x in span(origin.x, width) {
                    probes.push(Location {
                        region: id,
                        position: Position { x, y, z },
                    });
                }
            }
        }
        probes
    }

    /// Asserts that every indexed answer equals the maps' answer, everywhere
    /// in every known region, and returns how many probes were summarized.
    fn assert_agrees(world: &World) -> usize {
        let regions: Vec<_> = world
            .regions
            .values()
            .chain(world.absent.values())
            .map(|region| (region.id, region.bounds))
            .collect();
        let mut summarized = 0;
        for (id, bounds) in regions {
            for location in probes(id, bounds) {
                summarized +=
                    usize::from(matches!(world.cell(location), CellLookup::Summarized(_)));
                assert_eq!(
                    world.contains(location),
                    world.contains_by_maps(location),
                    "{location:?}"
                );
                assert_eq!(
                    world.terrain(location),
                    world.terrain_by_maps(location),
                    "{location:?}"
                );
                assert_eq!(
                    world.door_entry(location),
                    world.door_entry_by_maps(location),
                    "{location:?}"
                );
                for direction in DIRECTIONS {
                    let key = (location, direction);
                    assert_eq!(world.passage(location, direction), world.passages.get(&key));
                    assert_eq!(
                        world.named_stair(location, direction),
                        world.named_stairs.get(&key)
                    );
                    assert_eq!(
                        world.physical_join(location, direction),
                        world.physical_vertical.contains(&key),
                        "{key:?}"
                    );
                }
            }
        }
        summarized
    }

    /// Two plain regions joined east-west and by a physical vertical portal, a
    /// chamber with stacked doors, a named stair into an unbuilt region, and a
    /// region too large to summarize.
    fn fixture() -> World {
        let mut world = World::new(vec![region(1, 3, 3, 2), region(2, 3, 3, 2)], vec![]).unwrap();
        world
            .connect(
                Passage {
                    from: at(1, 2, 1, 0),
                    direction: Direction::East,
                    to: at(2, 0, 1, 0),
                },
                0,
            )
            .unwrap();
        world
            .connect_portal_area(
                Passage {
                    from: at(1, 1, 1, 0),
                    direction: Direction::Down,
                    to: at(2, 1, 1, 1),
                },
                0,
                1,
                1,
            )
            .unwrap();
        world.add_chamber(region(3, 4, 4, 3)).unwrap();
        world.place_door(at(3, 1, 1, 0), 1, false, 2).unwrap();
        world.place_door(at(3, 1, 1, 2), 2, true, 1).unwrap();
        world.place_door(at(3, 2, 2, 0), 3, false, 3).unwrap();
        world.add_unbuilt_region(region(4, 2, 2, 2), false).unwrap();
        world
            .connect_named_stair(
                at(1, 0, 0, 1),
                Direction::Up,
                NamedAnchor {
                    region: RegionId(4),
                    name: "top".into(),
                },
            )
            .unwrap();
        world.add_region(region(5, 300, 300, 1)).unwrap();
        world
    }

    #[test]
    fn indexed_answers_match_the_maps_through_every_kind_of_edit() {
        let mut world = fixture();
        assert!(assert_agrees(&world) > 0);
        assert!(matches!(
            world.cell(at(5, 150, 150, 0)),
            CellLookup::Unsummarized
        ));
        assert!(world.is_stair(at(1, 0, 0, 1), Direction::Up));
        assert_eq!(world.door(at(3, 1, 1, 1)).map(|door| door.id), Some(1));
        assert_eq!(world.door(at(3, 1, 1, 2)).map(|door| door.id), Some(2));
        assert_eq!(world.door(at(3, 2, 2, 2)).map(|door| door.id), Some(3));

        // Excavate the chamber shell, build interior walls, and edit the
        // large region and a plain one; open and close doors.
        for (location, wall) in [
            (at(3, -1, 1, 0), false),
            (at(3, 0, 0, 0), true),
            (at(3, 3, 3, 2), true),
            (at(5, 150, 150, 0), true),
            (at(2, 2, 2, 1), true),
            (at(2, 2, 2, 1), false),
        ] {
            world.set_wall(location, wall).unwrap();
            assert_eq!(world.is_wall(location), wall, "{location:?}");
            assert_agrees(&world);
        }
        world.set_door(at(3, 1, 1, 1), true);
        world.set_door(at(3, 2, 2, 1), true);
        assert!(world.walkable(at(3, 2, 2, 1)));
        assert_agrees(&world);

        // Unload and reload a region, and connect another passage.
        let slice = world.detach_region(RegionId(1)).unwrap();
        assert!(!world.contains(at(1, 0, 0, 0)));
        assert_agrees(&world);
        world.attach_region(slice).unwrap();
        assert!(world.contains(at(1, 0, 0, 0)));
        assert_agrees(&world);
        world
            .connect(
                Passage {
                    from: at(2, 1, 2, 0),
                    direction: Direction::South,
                    to: at(1, 1, 0, 0),
                },
                0,
            )
            .unwrap();
        assert!(world.passage(at(2, 1, 2, 0), Direction::South).is_some());
        assert_agrees(&world);
        assert!(world.checkpoint_valid(4));
    }

    #[test]
    fn an_edited_clone_never_shares_summaries_with_its_original() {
        let cell = at(1, 1, 1, 0);
        for summarize_first in [false, true] {
            let original = fixture();
            if summarize_first {
                assert_agrees(&original);
            }
            let mut edited = original.clone();
            edited.set_wall(cell, true).unwrap();
            // Whichever world builds a summary first, each reads its own maps.
            assert_eq!(edited.terrain(cell), Some(Terrain::Solid(Material::Stone)));
            assert_eq!(original.terrain(cell), Some(Terrain::Empty));
            assert_agrees(&edited);
            assert_agrees(&original);
        }
        // A loaded world starts unsummarized; adding a region reads nothing
        // first, so the edit itself must stop sharing the empty index.
        let original: World =
            serde_json::from_value(serde_json::to_value(fixture()).unwrap()).unwrap();
        let mut edited = original.clone();
        edited.add_region(region(9, 2, 2, 1)).unwrap();
        assert!(edited.contains(at(9, 0, 0, 0)));
        assert!(!original.contains(at(9, 0, 0, 0)));
        assert_agrees(&edited);
        assert_agrees(&original);
    }

    #[test]
    fn unedited_clones_share_summaries_and_door_toggles_keep_them() {
        let mut world = fixture();
        assert_agrees(&world);
        let clone = world.clone();
        assert!(Arc::ptr_eq(&world.cells.0, &clone.cells.0));
        world.set_door(at(3, 1, 1, 0), true);
        assert!(Arc::ptr_eq(&world.cells.0, &clone.cells.0));
        assert!(world.walkable(at(3, 1, 1, 0)));
        assert!(!clone.walkable(at(3, 1, 1, 0)));
        world.set_wall(at(2, 0, 0, 0), true).unwrap();
        assert!(!Arc::ptr_eq(&world.cells.0, &clone.cells.0));
        let shared = |world: &World, region| {
            let slots = world.cells.0.get().unwrap();
            let slot = slots
                .binary_search_by_key(&RegionId(region), |(id, _)| *id)
                .unwrap();
            slots[slot].1.clone()
        };
        assert!(Arc::ptr_eq(&shared(&world, 1), &shared(&clone, 1)));
        assert!(!Arc::ptr_eq(&shared(&world, 2), &shared(&clone, 2)));
    }

    #[test]
    fn restored_checkpoint_worlds_each_summarize_their_own_doors() {
        let mut closed = fixture();
        assert_agrees(&closed);
        let mut open = closed.clone();
        open.set_door(at(3, 2, 2, 0), true);
        // Placing a door changes only the door map, so this world shares its
        // saved geometry with `open`.
        let mut placed = open.clone();
        placed.place_door(at(3, 0, 3, 0), 4, false, 1).unwrap();
        closed.set_wall(at(3, 0, 1, 0), true).unwrap();
        let worlds = vec![closed.clone(), open, placed, closed];
        let saved =
            super::super::checkpoint::serialize(&worlds, serde_json::value::Serializer).unwrap();
        let restored = super::super::checkpoint::deserialize(saved).unwrap();
        assert_eq!(restored, worlds);
        // Summarize the world without the placed door first: a summary that
        // missed the door would let its geometry sibling walk through it.
        assert!(restored[1].walkable(at(3, 0, 3, 0)));
        assert!(!restored[2].walkable(at(3, 0, 3, 0)));
        for world in &restored {
            assert_agrees(world);
        }
        assert!(!restored[0].walkable(at(3, 2, 2, 1)));
        assert!(restored[1].walkable(at(3, 2, 2, 1)));
    }
}
