//! Sound propagation: the steps a sound takes around walls, through doors,
//! portals and rotated links, and never up an abstract stair.
use std::collections::BTreeSet;
use tor_world::{Direction, Extent, Location, Passage, Position, Region, RegionId, World};

fn cell(region: u64, x: i32, y: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y, z: 0 },
    }
}

fn hall(id: u64, x: i32, y: i32) -> Region {
    Region {
        id: RegionId(id),
        name: format!("Hall {id}"),
        bounds: Extent::new(x, y, 1).unwrap(),
    }
}

/// A 7x5 hall split by a wall at x = 3 with one gap at (3, 4).
fn walled_hall() -> World {
    let mut world = World::new(vec![hall(1, 7, 5)], vec![]).unwrap();
    for y in 0..4 {
        world.set_wall(cell(1, 3, y), true).unwrap();
    }
    world
}

#[test]
fn sound_counts_steps_in_open_space_and_stops_at_its_reach() {
    let world = World::new(vec![hall(1, 7, 5)], vec![]).unwrap();
    let field = world.sound_field(cell(1, 0, 0), 4);
    assert_eq!(field.steps(cell(1, 0, 0)), Some(0));
    assert_eq!(field.steps(cell(1, 2, 2)), Some(4));
    assert_eq!(field.steps(cell(1, 4, 0)), Some(4));
    assert_eq!(field.steps(cell(1, 3, 2)), None, "five steps away");
    // Every cell within four axis steps of a corner of the open hall.
    assert_eq!(field.len(), 15);
}

#[test]
fn sound_goes_around_a_wall_rather_than_through_it() {
    let world = walled_hall();
    let field = world.sound_field(cell(1, 2, 0), 10);
    assert_eq!(field.steps(cell(1, 3, 0)), None, "a wall is never reached");
    // Down to the gap, through it, and back up: four, two and four steps.
    assert_eq!(field.steps(cell(1, 4, 0)), Some(10));
    assert_eq!(
        world.sound_field(cell(1, 2, 0), 9).steps(cell(1, 4, 0)),
        None
    );
}

#[test]
fn a_closed_door_costs_three_extra_steps_and_an_open_one_none() {
    let mut world = walled_hall();
    world.place_door(cell(1, 3, 4), 7, false, 1).unwrap();
    let closed = world.sound_field(cell(1, 2, 4), 6);
    assert_eq!(closed.steps(cell(1, 3, 4)), Some(4));
    assert_eq!(closed.steps(cell(1, 4, 4)), Some(5));
    assert_eq!(closed.steps(cell(1, 6, 4)), None);
    world.set_door(cell(1, 3, 4), true);
    let open = world.sound_field(cell(1, 2, 4), 6);
    assert_eq!(open.steps(cell(1, 3, 4)), Some(1));
    assert_eq!(open.steps(cell(1, 6, 4)), Some(4));
}

#[test]
fn a_flood_is_reused_until_the_geometry_it_read_changes() {
    let mut world = walled_hall();
    let first = world.sound_field(cell(1, 2, 0), 10);
    assert_eq!(first.steps(cell(1, 0, 4)), Some(6));
    assert!(world.sound_field(cell(1, 2, 0), 10).shares_cells(&first));
    assert!(world
        .clone()
        .sound_field(cell(1, 2, 0), 10)
        .shares_cells(&first));
    assert!(
        !world.sound_field(cell(1, 2, 0), 9).shares_cells(&first),
        "the reach is part of the key"
    );
    world.set_wall(cell(1, 0, 4), true).unwrap();
    let rebuilt = world.sound_field(cell(1, 2, 0), 10);
    assert!(!rebuilt.shares_cells(&first));
    assert_eq!(rebuilt.steps(cell(1, 0, 4)), None);
    assert_eq!(rebuilt.steps(cell(1, 4, 0)), Some(10));
}

#[test]
fn sound_crosses_a_portal_and_a_rotated_link_into_their_regions() {
    // Region 2 is entered from region 1's east edge; region 3 from region 1's
    // north (low y) edge, a quarter turn around the vertical axis.
    let mut world = World::new(vec![hall(1, 3, 3), hall(2, 3, 3), hall(3, 3, 3)], vec![]).unwrap();
    world
        .connect(
            Passage {
                from: cell(1, 2, 1),
                direction: Direction::East,
                to: cell(2, 0, 1),
            },
            0,
        )
        .unwrap();
    world
        .connect(
            Passage {
                from: cell(1, 1, 0),
                direction: Direction::North,
                to: cell(3, 0, 1),
            },
            1,
        )
        .unwrap();
    let field = world.sound_field(cell(1, 1, 1), 3);
    assert_eq!(field.steps(cell(2, 0, 1)), Some(2));
    assert_eq!(field.steps(cell(2, 1, 1)), Some(3));
    assert_eq!(field.steps(cell(3, 0, 1)), Some(2));
    assert_eq!(
        field.regions(),
        &BTreeSet::from([RegionId(1), RegionId(2), RegionId(3)])
    );
}

#[test]
fn an_abstract_stair_carries_no_sound() {
    let stair = Passage {
        from: cell(1, 1, 1),
        direction: Direction::Down,
        to: cell(2, 1, 1),
    };
    let world = World::new(vec![hall(1, 3, 3), hall(2, 3, 3)], vec![stair]).unwrap();
    assert!(world.is_stair(cell(1, 1, 1), Direction::Down));
    let field = world.sound_field(cell(1, 1, 1), 10);
    assert_eq!(field.regions(), &BTreeSet::from([RegionId(1)]));
}

#[test]
fn a_source_outside_the_world_reaches_nothing() {
    let world = World::new(vec![hall(1, 3, 3)], vec![]).unwrap();
    assert!(world.sound_field(cell(9, 0, 0), 6).is_empty());
}
