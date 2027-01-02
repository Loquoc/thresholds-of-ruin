//! Reference 3D sight: see docs/architecture/perception.md.
use std::collections::BTreeSet;

use tor_world::{Direction, Extent, Location, Passage, Position, Region, RegionId, World};

fn at(region: u64, x: i32, y: i32, z: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y, z },
    }
}

fn chamber(width: i32, depth: i32, height: i32) -> World {
    let mut world = World::new(vec![], vec![]).unwrap();
    world
        .add_chamber(Region {
            id: RegionId(1),
            name: "test".into(),
            bounds: Extent::new(width, depth, height).unwrap(),
        })
        .unwrap();
    world
}

/// Visible absolute positions in region 1 from an eye cell.
fn seen(world: &World, eye: Location) -> BTreeSet<(i32, i32, i32)> {
    world
        .eye_scene(eye, 0, 8)
        .iter()
        .map(|c| {
            let p = c.location.position;
            (p.x, p.y, p.z)
        })
        .collect()
}

fn manhattan(a: (i32, i32, i32), b: (i32, i32, i32)) -> i32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs()
}

/// Deterministic xorshift for reproducible random layouts.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

#[test]
fn open_room_discloses_every_floor_ceiling_and_wall_face_for_every_eye_height() {
    let (w, d, h) = (7, 7, 3);
    let world = chamber(w, d, h);
    // One-cell rat, two-cell humanoid, and three-cell giant eyes.
    for eye_z in 0..h {
        let eye = (3, 3, eye_z);
        let visible = seen(&world, at(1, eye.0, eye.1, eye.2));
        let mut expected = BTreeSet::new();
        for z in -1..=h {
            for y in -1..=d {
                for x in -1..=w {
                    let interior =
                        (0..w).contains(&x) && (0..d).contains(&y) && (0..h).contains(&z);
                    let outside = [x < 0 || x >= w, y < 0 || y >= d, z < 0 || z >= h];
                    // A shell cell has an exposed face only when it is outside
                    // the interior along exactly one axis.
                    let exposed = outside.iter().filter(|o| **o).count() == 1;
                    if (interior || exposed) && manhattan(eye, (x, y, z)) <= 8 {
                        expected.insert((x, y, z));
                    }
                }
            }
        }
        assert_eq!(visible, expected, "eye height {eye_z}");
        for cell in world.eye_scene(at(1, eye.0, eye.1, eye.2), 0, 8) {
            assert!(
                world.terrain(cell.location).is_some(),
                "never discloses missing geometry"
            );
        }
    }
}

#[test]
fn waist_wall_hides_nearby_floor_from_a_humanoid_and_all_of_it_from_a_rat() {
    let world = {
        let mut world = chamber(8, 3, 2);
        world.set_wall(at(1, 1, 1, 0), true).unwrap();
        world
    };
    let humanoid = seen(&world, at(1, 0, 1, 1));
    let rat = seen(&world, at(1, 0, 1, 0));
    assert!(
        !humanoid.contains(&(1, 1, -1)),
        "floor under the wall has no exposed face"
    );
    assert!(
        !humanoid.contains(&(2, 1, -1)),
        "floor just behind the wall"
    );
    assert!(
        humanoid.contains(&(3, 1, -1)),
        "floor further back, seen over the wall"
    );
    assert!(humanoid.contains(&(1, 1, 0)), "the wall itself");
    for x in 2..=5 {
        assert!(
            !rat.contains(&(x, 1, -1)),
            "rat sees no floor behind the wall at x={x}"
        );
    }
    assert!(
        rat.contains(&(1, 1, 1)),
        "rat sees the air just above the wall"
    );
    assert!(
        !rat.contains(&(4, 1, 1)),
        "a low line to air further back cuts the wall"
    );
}

#[test]
fn head_height_air_is_seen_from_every_eye_height() {
    let world = chamber(6, 3, 2);
    for eye_z in 0..2 {
        let visible = seen(&world, at(1, 0, 1, eye_z));
        for x in 0..6 {
            assert!(
                visible.contains(&(x, 1, 1)),
                "air at x={x} from eye height {eye_z}"
            );
        }
    }
}

#[test]
fn a_low_creature_can_see_legs_its_taller_neighbour_cannot_see_back() {
    // A shelf at head height in front of the humanoid; the rat is beyond it.
    let mut world = chamber(6, 3, 2);
    world.set_wall(at(1, 1, 1, 1), true).unwrap();
    world.set_wall(at(1, 2, 1, 1), true).unwrap();
    let humanoid_eye = seen(&world, at(1, 0, 1, 1));
    let rat_eye = seen(&world, at(1, 3, 1, 0));
    assert!(rat_eye.contains(&(0, 1, 0)), "rat sees the humanoid's legs");
    assert!(
        !humanoid_eye.contains(&(3, 1, 0)),
        "humanoid's eye can't see the rat"
    );
    assert!(
        !rat_eye.contains(&(0, 1, 1)),
        "eye-to-eye sight stays reciprocal"
    );
}

#[test]
fn sight_between_empty_cells_is_reciprocal_in_random_volumes() {
    for seed in 1..=4u64 {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ seed);
        let (w, d, h) = (5, 5, 3);
        let mut world = chamber(w, d, h);
        let mut empty = Vec::new();
        for z in 0..h {
            for y in 0..d {
                for x in 0..w {
                    if rng.chance(25) {
                        world.set_wall(at(1, x, y, z), true).unwrap();
                    } else {
                        empty.push((x, y, z));
                    }
                }
            }
        }
        let scenes: Vec<_> = empty
            .iter()
            .map(|&(x, y, z)| seen(&world, at(1, x, y, z)))
            .collect();
        for (i, a) in empty.iter().enumerate() {
            for (j, b) in empty.iter().enumerate() {
                assert_eq!(
                    scenes[i].contains(b),
                    scenes[j].contains(a),
                    "seed {seed}: {a:?} and {b:?}"
                );
            }
        }
    }
}

/// Whether the eye-to-centre line for `offset` passes exactly through the
/// centre of a face of some opaque cell: a bevel tip, which only touches.
fn grazes_face_centre(world: &World, eye: Location, offset: (i32, i32)) -> bool {
    let (dx, dy) = (2 * offset.0, 2 * offset.1);
    (-9..=9).any(|x: i32| {
        (-9..=9).any(|y: i32| {
            let cell = at(1, eye.position.x + x, eye.position.y + y, 0);
            world.opaque(cell)
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(fx, fy)| {
                    let (px, py) = (2 * x + fx, 2 * y + fy);
                    px * dy == py * dx
                        && px * dx + py * dy > 0
                        && px.abs() <= dx.abs()
                        && py.abs() <= dy.abs()
                })
        })
    })
}

/// On single-level maps, empty cells match Ford's 2D shadowcasting except where
/// a line passes exactly through a bevel tip. Touching never blocks in 3D; Ford's
/// row scan breaks those exact ties by rounding. Wall cells differ because faces
/// are tested at their centres rather than by any exposed portion.
#[test]
fn single_level_maps_match_two_dimensional_shadowcasting_for_open_cells() {
    let mut wall_differences = 0;
    let mut grazes = 0;
    for seed in 1..=40u64 {
        let mut rng = Rng(0xD1B5_4A32_D192_ED03 ^ seed);
        let region = Region {
            id: RegionId(1),
            name: "plane".into(),
            bounds: Extent::new(11, 11, 1).unwrap(),
        };
        let mut world = World::new(vec![region], vec![]).unwrap();
        for y in 0..11 {
            for x in 0..11 {
                if (x, y) != (5, 5) && rng.chance(30) {
                    world.set_wall(at(1, x, y, 0), true).unwrap();
                }
            }
        }
        let eye = at(1, 5, 5, 0);
        let split = |cells: Vec<tor_world::SightCell>| {
            let mut open = BTreeSet::new();
            let mut walls = BTreeSet::new();
            for c in cells {
                let key = (c.offset.x, c.offset.y, c.offset.z);
                if world.opaque(c.location) {
                    walls.insert(key);
                } else {
                    open.insert(key);
                }
            }
            (open, walls)
        };
        let (open3, walls3) = split(world.eye_scene(eye, 0, 8));
        let (open2, walls2) = split(world.shadow_scene(eye, 0, 8));
        assert!(
            open2.is_subset(&open3),
            "seed {seed}: 3D hides an open cell"
        );
        for extra in open3.difference(&open2) {
            assert!(
                grazes_face_centre(&world, eye, (extra.0, extra.1)),
                "seed {seed}: {extra:?} is extra without an exact bevel-tip graze"
            );
            grazes += 1;
        }
        wall_differences += walls3.symmetric_difference(&walls2).count();
    }
    assert!(grazes > 0, "the fixture exercises exact bevel-tip grazes");
    eprintln!("bevel-tip grazes: {grazes}; wall-cell differences: {wall_differences}");
}

#[test]
fn dividing_a_space_into_regions_does_not_change_the_3d_scene() {
    let whole = World::new(
        vec![Region {
            id: RegionId(1),
            name: "whole".into(),
            bounds: Extent::new(10, 5, 2).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    let mut split = World::new(
        vec![
            Region {
                id: RegionId(1),
                name: "a".into(),
                bounds: Extent::new(5, 5, 2).unwrap(),
            },
            Region {
                id: RegionId(2),
                name: "b".into(),
                bounds: Extent::new(5, 5, 2).unwrap(),
            },
        ],
        vec![],
    )
    .unwrap();
    split
        .connect_area(
            Passage {
                from: at(1, 4, 0, 0),
                direction: Direction::East,
                to: at(2, 0, 0, 0),
            },
            0,
            5,
            2,
        )
        .unwrap();
    for eye in [at(1, 3, 2, 0), at(1, 3, 2, 1)] {
        let view = |world: &World| {
            world
                .eye_scene(eye, 0, 8)
                .iter()
                .map(|c| (c.offset, c.wall))
                .collect::<Vec<_>>()
        };
        assert_eq!(view(&split), view(&whole));
    }
}

fn stone_room(world: &mut World, id: u64, (w, d, h): (i32, i32, i32)) {
    world
        .add_chamber(Region {
            id: RegionId(id),
            name: "room".into(),
            bounds: Extent::new(w, d, h).unwrap(),
        })
        .unwrap();
}

fn shape(world: &World, eye: Location, frame: u8) -> Vec<(Position, bool)> {
    world
        .eye_scene(eye, frame, 8)
        .into_iter()
        .map(|c| (c.offset, c.wall))
        .collect()
}

/// The far half of a 6x3x2 room stored in region 2 under cube rotation `r`,
/// shifted so its storage starts at zero. Returns the local-to-storage map.
fn rotated_half(r: u8) -> (World, impl Fn(i32, i32, i32) -> Location) {
    rotated_half_height(r, 2)
}

fn rotated_half_height(r: u8, height: i32) -> (World, impl Fn(i32, i32, i32) -> Location) {
    use tor_world::{inverse_rotation, rotate_vector};
    let dims = [3i64, 3, i64::from(height)];
    let corners: Vec<[i64; 3]> = (0..8)
        .map(|i| {
            rotate_vector(
                r,
                [0, 1, 2].map(|a| if i >> a & 1 == 1 { dims[a] - 1 } else { 0 }),
            )
        })
        .collect();
    let min = [0, 1, 2].map(|a| corners.iter().map(|c| c[a]).min().unwrap());
    let size = rotate_vector(r, dims).map(|v| v.abs() as i32);
    let remote = move |x: i32, y: i32, z: i32| {
        let p = rotate_vector(r, [x, y, z].map(i64::from));
        at(
            2,
            (p[0] - min[0]) as i32,
            (p[1] - min[1]) as i32,
            (p[2] - min[2]) as i32,
        )
    };
    let mut world = World::new(vec![], vec![]).unwrap();
    stone_room(&mut world, 1, (3, 3, height));
    stone_room(&mut world, 2, (size[0], size[1], size[2]));
    world
        .connect_area(
            Passage {
                from: at(1, 2, 0, 0),
                direction: Direction::East,
                to: remote(0, 0, 0),
            },
            r,
            3,
            height as u16,
        )
        .unwrap();
    // The reverse join is anchored at the face's minimum storage corner.
    let face: Vec<_> = (0..3)
        .flat_map(|y| (0..height).map(move |z| (y, z)))
        .map(|(y, z)| (remote(0, y, z), (y, z)))
        .collect();
    let (anchor, (y0, z0)) = *face.iter().min_by_key(|(l, _)| l.position).unwrap();
    let back = Direction::West.rotated(r);
    let extent = |axis: fn(&Position) -> i32| {
        let values: Vec<_> = face.iter().map(|(l, _)| axis(&l.position)).collect();
        (values.iter().max().unwrap() - values.iter().min().unwrap() + 1) as u16
    };
    let (width, height) = match back {
        Direction::East | Direction::West => (extent(|p| p.y), extent(|p| p.z)),
        Direction::North | Direction::South => (extent(|p| p.x), extent(|p| p.z)),
        _ => (extent(|p| p.x), extent(|p| p.y)),
    };
    let passage = Passage {
        from: anchor,
        direction: back,
        to: at(1, 2, y0, z0),
    };
    // A vertical join must be physical; plain vertical links are stairs.
    if matches!(back, Direction::Up | Direction::Down) {
        world.connect_portal_area(passage, inverse_rotation(r), width, height)
    } else {
        world.connect_area(passage, inverse_rotation(r), width, height)
    }
    .unwrap();
    (world, remote)
}

#[test]
fn a_room_split_under_every_cube_rotation_looks_unsplit_from_both_sides() {
    let mut whole = World::new(vec![], vec![]).unwrap();
    stone_room(&mut whole, 1, (6, 3, 2));
    for r in 0..24 {
        let (split, remote) = rotated_half(r);
        for x in 1..5 {
            for y in 0..3 {
                for z in 0..2 {
                    let (eye, frame) = if x < 3 {
                        (at(1, x, y, z), 0)
                    } else {
                        (remote(x - 3, y, z), r)
                    };
                    assert_eq!(
                        shape(&split, eye, frame),
                        shape(&whole, at(1, x, y, z), 0),
                        "rotation {r}, eye ({x}, {y}, {z})"
                    );
                }
            }
        }
    }
}

#[test]
fn a_narrow_rotated_doorway_looks_unsplit_with_the_door_open_or_closed() {
    for turns in 0..4u8 {
        let remote = |x: i32, y: i32, z: i32| {
            let (x, y) = match turns {
                0 => (x, y),
                1 => (2 - y, x),
                2 => (4 - x, 2 - y),
                _ => (y, 4 - x),
            };
            at(2, x, y, z)
        };
        let mut split = World::new(vec![], vec![]).unwrap();
        let mut whole = World::new(vec![], vec![]).unwrap();
        for (world, width) in [(&mut split, 6), (&mut whole, 11)] {
            stone_room(world, 1, (width, 3, 2));
            for y in [0, 2] {
                for z in [0, 1] {
                    world.set_wall(at(1, 5, y, z), true).unwrap();
                }
            }
            world.place_door(at(1, 5, 1, 0), 1, true, 2).unwrap();
        }
        let far = if turns % 2 == 0 { (5, 3, 2) } else { (3, 5, 2) };
        stone_room(&mut split, 2, far);
        split
            .connect_area(
                Passage {
                    from: at(1, 5, 1, 0),
                    direction: Direction::East,
                    to: remote(0, 1, 0),
                },
                turns,
                1,
                2,
            )
            .unwrap();
        split
            .connect_area(
                Passage {
                    from: remote(0, 1, 0),
                    direction: Direction::West.rotated(turns),
                    to: at(1, 5, 1, 0),
                },
                (4 - turns) % 4,
                1,
                2,
            )
            .unwrap();
        for open in [true, false] {
            split.set_door(at(1, 5, 1, 0), open);
            whole.set_door(at(1, 5, 1, 0), open);
            for x in 0..11 {
                for y in 0..3 {
                    for z in 0..2 {
                        if !whole.walkable(at(1, x, y, z)) {
                            continue;
                        }
                        let (eye, frame) = if x < 6 {
                            (at(1, x, y, z), 0)
                        } else {
                            (remote(x - 6, y, z), turns)
                        };
                        assert_eq!(
                            shape(&split, eye, frame),
                            shape(&whole, at(1, x, y, z), 0),
                            "turns {turns}, eye ({x}, {y}, {z}), open {open}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_shaft_split_by_a_physical_vertical_portal_looks_unsplit() {
    let mut whole = World::new(vec![], vec![]).unwrap();
    stone_room(&mut whole, 1, (3, 3, 4));
    let mut split = World::new(vec![], vec![]).unwrap();
    stone_room(&mut split, 1, (3, 3, 2));
    stone_room(&mut split, 2, (3, 3, 2));
    split
        .connect_portal_area(
            Passage {
                from: at(1, 0, 0, 1),
                direction: Direction::Up,
                to: at(2, 0, 0, 0),
            },
            0,
            3,
            3,
        )
        .unwrap();
    split
        .connect_portal_area(
            Passage {
                from: at(2, 0, 0, 0),
                direction: Direction::Down,
                to: at(1, 0, 0, 1),
            },
            0,
            3,
            3,
        )
        .unwrap();
    for z in 0..4 {
        for y in 0..3 {
            for x in 0..3 {
                let eye = if z < 2 {
                    at(1, x, y, z)
                } else {
                    at(2, x, y, z - 2)
                };
                assert_eq!(
                    shape(&split, eye, 0),
                    shape(&whole, at(1, x, y, z), 0),
                    "eye ({x}, {y}, {z})"
                );
            }
        }
    }
}

#[test]
fn rotating_the_observer_frame_rotates_offsets_and_nothing_else() {
    use tor_world::rotate_vector;
    let mut world = chamber(5, 4, 3);
    world.set_wall(at(1, 3, 1, 0), true).unwrap();
    world.set_wall(at(1, 1, 2, 1), true).unwrap();
    let eye = at(1, 2, 2, 1);
    let upright: BTreeSet<_> = world
        .eye_scene(eye, 0, 8)
        .into_iter()
        .map(|c| (c.location, c.offset))
        .collect();
    for frame in 0..24 {
        let turned: BTreeSet<_> = world
            .eye_scene(eye, frame, 8)
            .into_iter()
            .map(|c| {
                let p = rotate_vector(frame, [c.offset.x, c.offset.y, c.offset.z].map(i64::from));
                let offset = Position {
                    x: p[0] as i32,
                    y: p[1] as i32,
                    z: p[2] as i32,
                };
                (c.location, offset)
            })
            .collect();
        assert_eq!(turned, upright, "frame {frame}");
    }
}

#[test]
fn abstract_stair_links_are_not_seen_through() {
    let mut world = World::new(vec![], vec![]).unwrap();
    stone_room(&mut world, 1, (3, 3, 2));
    stone_room(&mut world, 2, (3, 3, 2));
    world
        .connect(
            Passage {
                from: at(1, 1, 1, 1),
                direction: Direction::Up,
                to: at(2, 1, 1, 0),
            },
            0,
        )
        .unwrap();
    for z in 0..2 {
        let scene = world.eye_scene(at(1, 1, 1, z), 0, 8);
        assert!(scene.iter().all(|c| c.location.region == RegionId(1)));
        assert!(
            scene.iter().any(|c| c.location == at(1, 1, 1, 2)),
            "the physical ceiling above the stair is seen instead"
        );
    }
}

#[test]
fn only_physical_vertical_portals_project_their_solid_rim() {
    let mut stairs = World::new(vec![], vec![]).unwrap();
    stone_room(&mut stairs, 1, (8, 7, 3));
    stone_room(&mut stairs, 2, (9, 7, 1));
    let passage = Passage {
        from: at(1, 5, 3, 0),
        direction: Direction::Down,
        to: at(2, 1, 3, 0),
    };
    let mut portal = stairs.clone();
    portal.connect_portal_area(passage, 0, 1, 1).unwrap();
    stairs.connect(passage, 0).unwrap();

    // Two cells west of the opening, a physical join projects the lower
    // chamber's west wall. An abstract stair leaves the upper floor intact.
    for (world, support) in [(&portal, at(2, -1, 3, 0)), (&stairs, at(1, 3, 3, -1))] {
        assert_eq!(world.step(passage.from, Direction::Down), Some(passage.to));
        let feet = at(1, 3, 3, 0);
        let directly_below = Position { x: 0, y: 0, z: -1 };
        let neighborhood = world.neighborhood_scene(feet, 0);
        let below = neighborhood
            .iter()
            .find(|c| c.offset == directly_below)
            .unwrap();
        assert_eq!(below.location, support, "physical support next to the exit");

        let eye = at(1, 3, 3, 1);
        for scene in [
            world.eye_scene(eye, 0, 4),
            world.eye_scene_reference(eye, 0, 4),
        ] {
            let floor = scene
                .iter()
                .find(|c| {
                    c.offset
                        == Position {
                            z: -2,
                            ..directly_below
                        }
                })
                .unwrap();
            assert_eq!(
                floor.location, support,
                "eye-visible support next to the exit"
            );
            assert!(floor.wall && floor.visible_faces & (1 << 5) != 0);
        }
    }
}

fn assert_matches_reference(
    world: &World,
    eye: Location,
    frame: u8,
    radius: u8,
    context: &str,
) -> Vec<tor_world::SightCell> {
    let accelerated = world.eye_scene_uncached(eye, frame, radius);
    assert_eq!(
        accelerated,
        world.eye_scene_reference(eye, frame, radius),
        "{context}: eye {eye:?}, frame {frame}, radius {radius}"
    );
    accelerated
}

#[test]
fn accelerated_scene_matches_the_reference_in_random_rooms_with_doors() {
    for seed in 1..=12u64 {
        let mut rng = Rng(0xA076_1D64_78BD_642F ^ seed);
        let (w, d, h) = (7, 6, 3);
        let mut world = chamber(w, d, h);
        let mut doors = Vec::new();
        for z in 0..h {
            for y in 0..d {
                for x in 0..w {
                    let roll = rng.next() % 100;
                    if roll < 20 {
                        world.set_wall(at(1, x, y, z), true).unwrap();
                    } else if roll < 26 {
                        doors.push((at(1, x, y, z), roll < 23));
                    }
                }
            }
        }
        // Each door fills its opening; cells a lower door already fills are skipped.
        for (door_id, (location, open)) in (1..).zip(doors) {
            let height = world.door_clearance(location);
            if height > 0 {
                world.place_door(location, door_id, open, height).unwrap();
            }
        }
        for _ in 0..6 {
            let eye = at(
                1,
                (rng.next() % w as u64) as i32,
                (rng.next() % d as u64) as i32,
                (rng.next() % h as u64) as i32,
            );
            let frame = (rng.next() % 24) as u8;
            for radius in [3, 8] {
                assert_matches_reference(&world, eye, frame, radius, &format!("seed {seed}"));
            }
        }
    }
}

/// Chambers joined by one-cell doorways at random places, turns and targets.
/// Doorways on one face then carry a step different ways, and the rim between
/// them stays unresolved wherever they disagree.
#[test]
fn accelerated_scene_matches_the_reference_across_disagreeing_doorways() {
    use tor_world::inverse_rotation;
    let (mut joined, mut crossed) = (0, 0);
    for seed in 1..=40u64 {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ seed);
        let side = 4;
        let mut world = World::new(vec![], vec![]).unwrap();
        for id in 1..=3 {
            stone_room(&mut world, id, (side, side, 2));
        }
        let mut pick = |n: i32| (rng.next() % n as u64) as i32;
        for _ in 0..12 {
            // Any of a room's four walls, and the wall facing it after a turn.
            let wall = |region: u64, direction: Direction, along: i32, z: i32| match direction {
                Direction::East => at(region, side - 1, along, z),
                Direction::West => at(region, 0, along, z),
                Direction::South => at(region, along, side - 1, z),
                _ => at(region, along, 0, z),
            };
            let outward = [
                Direction::East,
                Direction::West,
                Direction::South,
                Direction::North,
            ][pick(4) as usize];
            let turns = pick(4) as u8;
            let into = outward.rotated(turns);
            let back = match into {
                Direction::East => Direction::West,
                Direction::West => Direction::East,
                Direction::South => Direction::North,
                _ => Direction::South,
            };
            let from = wall(1 + pick(3) as u64, outward, pick(side), pick(2));
            let to = wall(1 + pick(3) as u64, back, pick(side), pick(2));
            let there = world.connect(
                Passage {
                    from,
                    direction: outward,
                    to,
                },
                turns,
            );
            if there.is_ok() {
                joined += 1;
                // A one-way doorway must not disturb the comparison either.
                let _ = world.connect(
                    Passage {
                        from: to,
                        direction: back,
                        to: from,
                    },
                    inverse_rotation(turns),
                );
            }
        }
        for _ in 0..6 {
            let eye = at(1 + pick(3) as u64, pick(side), pick(side), pick(2));
            let frame = pick(24) as u8;
            let cells = assert_matches_reference(&world, eye, frame, 8, &format!("seed {seed}"));
            crossed += usize::from(cells.iter().any(|c| c.location.region != eye.region));
        }
    }
    assert!(
        joined > 200 && crossed > 100,
        "{joined} joined, {crossed} crossed"
    );
}

#[test]
fn accelerated_scene_matches_the_reference_across_portals_cycles_and_stairs() {
    for r in 0..24 {
        let (world, remote) = rotated_half(r);
        for (eye, frame) in [
            (at(1, 1, 1, 1), 0),
            (at(1, 2, 0, 0), 0),
            (remote(0, 2, 1), r),
            (remote(2, 1, 0), r),
        ] {
            assert_matches_reference(&world, eye, frame, 8, &format!("rotation {r}"));
        }
    }
    let mut cycle = World::new(
        vec![Region {
            id: RegionId(1),
            name: "cycle".into(),
            bounds: Extent::new(3, 3, 2).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    cycle
        .connect_area(
            Passage {
                from: at(1, 2, 0, 0),
                direction: Direction::East,
                to: at(1, 0, 0, 0),
            },
            0,
            3,
            2,
        )
        .unwrap();
    for frame in 0..24 {
        assert_matches_reference(&cycle, at(1, 1, 1, 0), frame, 8, "cycle");
    }
    let mut stairs = World::new(vec![], vec![]).unwrap();
    stone_room(&mut stairs, 1, (4, 4, 2));
    stone_room(&mut stairs, 2, (4, 4, 2));
    stairs
        .connect(
            Passage {
                from: at(1, 1, 1, 1),
                direction: Direction::Up,
                to: at(2, 1, 1, 0),
            },
            0,
        )
        .unwrap();
    for z in 0..2 {
        assert_matches_reference(&stairs, at(1, 1, 1, z), 0, 8, "stairs");
        assert_matches_reference(&stairs, at(1, 2, 2, z), 5, 8, "stairs");
    }
}

#[test]
fn accelerated_scene_matches_the_reference_in_the_first_dungeon_layout() {
    // 7x5x2 rooms in a row, joined by one-wide, two-high doorways.
    let mut world = World::new(vec![], vec![]).unwrap();
    for id in 1..=3 {
        stone_room(&mut world, id, (7, 5, 2));
    }
    for id in 1..=2 {
        for (from, direction, to) in [
            (at(id, 6, 2, 0), Direction::East, at(id + 1, 0, 2, 0)),
            (at(id + 1, 0, 2, 0), Direction::West, at(id, 6, 2, 0)),
        ] {
            world
                .connect_area(
                    Passage {
                        from,
                        direction,
                        to,
                    },
                    0,
                    1,
                    2,
                )
                .unwrap();
        }
    }
    world.place_door(at(2, 6, 2, 0), 1, false, 2).unwrap();
    for open in [false, true] {
        world.set_door(at(2, 6, 2, 0), open);
        for region in 1..=3 {
            for z in 0..2 {
                for y in 0..5 {
                    for x in 0..7 {
                        let eye = at(region, x, y, z);
                        if world.walkable(eye) {
                            assert_matches_reference(&world, eye, 0, 8, &format!("open {open}"));
                        }
                    }
                }
            }
        }
    }
}

/// Two 5x3x2 rooms joined by a one-wide, two-high doorway at (4, 1).
fn doorway_rooms() -> World {
    doorway_rooms_height(2)
}

fn doorway_rooms_height(height: i32) -> World {
    let mut world = World::new(vec![], vec![]).unwrap();
    stone_room(&mut world, 1, (5, 3, height));
    stone_room(&mut world, 2, (5, 3, height));
    for (from, direction, to) in [
        (at(1, 4, 1, 0), Direction::East, at(2, 0, 1, 0)),
        (at(2, 0, 1, 0), Direction::West, at(1, 4, 1, 0)),
    ] {
        world
            .connect_area(
                Passage {
                    from,
                    direction,
                    to,
                },
                0,
                1,
                height as u16,
            )
            .unwrap();
    }
    // Wall in the doorway's sides, so it is a one-wide, two-high gap.
    for y in [0, 2] {
        for z in 0..height {
            world.set_wall(at(1, 4, y, z), true).unwrap();
        }
    }
    world
}

#[test]
fn a_closed_door_filling_its_doorway_hides_the_far_room_from_every_eye_height() {
    let mut world = doorway_rooms();
    let base = at(1, 4, 1, 0);
    assert_eq!(world.door_clearance(base), 2);
    assert!(
        world.place_door(base, 1, false, 3).is_err(),
        "taller than the doorway"
    );
    // A one-cell door leaves the walled doorway open above it: a humanoid
    // sees over it. Package validation rejects that.
    assert!(world.doorway_open_above(base, 1));
    assert!(!world.doorway_open_above(base, 2));
    let mut low = world.clone();
    low.place_door(base, 1, false, 1).unwrap();
    assert!(low
        .eye_scene(at(1, 1, 1, 1), 0, 8)
        .iter()
        .any(|c| c.location.region == RegionId(2)));
    world.place_door(base, 1, false, 2).unwrap();
    for eye_z in 0..2 {
        let scene = world.eye_scene(at(1, 1, 1, eye_z), 0, 8);
        assert!(
            scene.iter().all(|c| c.location.region == RegionId(1)),
            "eye height {eye_z} sees past the closed door"
        );
        // Both door cells are seen, as the same door.
        for z in 0..2 {
            let door = scene.iter().find(|c| c.location == at(1, 4, 1, z)).unwrap();
            assert_eq!(world.door(door.location).map(|d| d.id), Some(1));
        }
    }
    // Opening it from its upper cell opens the whole door.
    world.set_door(at(1, 4, 1, 1), true);
    assert!(!world.opaque(at(1, 4, 1, 0)));
    let scene = world.eye_scene(at(1, 1, 1, 1), 0, 8);
    assert!(scene.iter().any(|c| c.location.region == RegionId(2)));
}

#[test]
fn door_cells_cannot_become_walls_or_hold_a_second_door() {
    let mut world = doorway_rooms();
    world.place_door(at(1, 4, 1, 0), 7, true, 2).unwrap();
    assert_eq!(world.door_location(7), Some(at(1, 4, 1, 0)));
    assert_eq!(
        world.door_cells(at(1, 4, 1, 0)).collect::<Vec<_>>(),
        vec![at(1, 4, 1, 0), at(1, 4, 1, 1)]
    );
    assert!(world.set_wall(at(1, 4, 1, 1), true).is_err());
    assert_eq!(world.door_clearance(at(1, 4, 1, 1)), 0);
    assert!(world.place_door(at(1, 4, 1, 1), 8, true, 1).is_err());
    assert!(world.checkpoint_valid(&|id| id < 8));
}

/// A hall one cell deep, so sight in its `y = 0` plane is two-dimensional.
fn corridor(width: i32, height: i32, walls: &[(i32, i32)]) -> World {
    let mut world = World::new(vec![], vec![]).unwrap();
    world
        .add_chamber(Region {
            id: RegionId(1),
            name: "test".into(),
            bounds: Extent::new(width, 1, height).unwrap(),
        })
        .unwrap();
    for &(x, z) in walls {
        world.set_wall(at(1, x, 0, z), true).unwrap();
    }
    world
}

/// Seen `(x, z)` cells in the corridor plane, checked against the reference.
fn seen_plane(world: &World, (x, z): (i32, i32)) -> BTreeSet<(i32, i32)> {
    let eye = at(1, x, 0, z);
    assert_matches_reference(world, eye, 0, 8, "corridor");
    seen(world, eye)
        .into_iter()
        .filter(|p| p.1 == 0)
        .map(|p| (p.0, p.2))
        .collect()
}

#[test]
fn a_lintel_hides_the_far_ceiling_and_head_height_air_behind_it() {
    // A three-cell hall with a lintel at x = 3 over a two-cell opening.
    let world = corridor(10, 3, &[(3, 2)]);
    let rat = seen_plane(&world, (0, 0));
    let humanoid = seen_plane(&world, (0, 1));
    let giant = seen_plane(&world, (0, 2));
    for eye in [&rat, &humanoid, &giant] {
        assert!(eye.contains(&(3, 2)), "the lintel's face");
        assert!(
            !eye.contains(&(3, 3)),
            "ceiling above the lintel is covered"
        );
        assert!(!eye.contains(&(4, 3)), "ceiling just behind the lintel");
    }
    // Sight passes the lintel's beveled lower edge to the ceiling one further.
    assert!(rat.contains(&(5, 3)));
    assert!(
        (4..=6).all(|x| rat.contains(&(x, 2))),
        "under the lintel, in range"
    );
    // At head height, the lintel shadows the next two cells, not the rest.
    assert!(!humanoid.contains(&(4, 2)) && !humanoid.contains(&(5, 2)));
    assert!(humanoid.contains(&(6, 2)) && humanoid.contains(&(7, 2)));
    assert!((4..=9).all(|x| !humanoid.contains(&(x, 3))));
    // Level with the lintel, a giant sees nothing at its own height beyond it,
    // but still sees the floor under it.
    assert!((4..=8).all(|x| !giant.contains(&(x, 2))));
    assert!((4..=5).all(|x| giant.contains(&(x, -1))));
    assert!((4..=6).all(|x| giant.contains(&(x, 1))));
    assert!(
        !giant.contains(&(7, 1)),
        "a shallower line crosses the lintel"
    );
}

#[test]
fn a_low_lintel_lets_a_rat_through_and_shows_a_humanoid_only_the_floor_beyond() {
    // A two-cell room with a one-cell opening under the lintel at x = 3.
    let world = corridor(10, 2, &[(3, 1)]);
    let rat = seen_plane(&world, (0, 0));
    let humanoid = seen_plane(&world, (0, 1));
    assert!((4..=8).all(|x| rat.contains(&(x, 0))));
    assert!((4..=6).all(|x| humanoid.contains(&(x, 0))));
    assert!(
        !humanoid.contains(&(7, 0)),
        "the lintel cuts the line just in range"
    );
    assert!((4..=5).all(|x| !humanoid.contains(&(x, 1))));
    assert!((4..=9).all(|x| !humanoid.contains(&(x, 2))));
}

#[test]
fn a_pit_rim_hides_the_bottom_beneath_it_until_the_observer_reaches_the_edge() {
    // Floor cells at z = 0 with a pit at x = 4..=6; its bottom is the shell.
    let floor: Vec<_> = (0..10)
        .filter(|x| !(4..=6).contains(x))
        .map(|x| (x, 0))
        .collect();
    let world = corridor(10, 3, &floor);
    let rat_at_edge = seen_plane(&world, (2, 1));
    let humanoid_at_edge = seen_plane(&world, (2, 2));
    let humanoid_back = seen_plane(&world, (0, 2));
    // The near rim is seen by its top face; the pit's air is open.
    for eye in [&rat_at_edge, &humanoid_at_edge, &humanoid_back] {
        assert!(eye.contains(&(3, 0)));
        assert!((4..=6).all(|x| eye.contains(&(x, 0))), "pit air");
    }
    // Sight passes the beveled rim to the far bottom, not the cell below it.
    assert!(!rat_at_edge.contains(&(4, -1)));
    assert!(rat_at_edge.contains(&(5, -1)) && rat_at_edge.contains(&(6, -1)));
    assert!((7..=9).all(|x| rat_at_edge.contains(&(x, 0))), "far floor");
    // Looking steeply down from the edge, a humanoid sees the whole bottom.
    assert!((4..=6).all(|x| humanoid_at_edge.contains(&(x, -1))));
    // Two cells back, the rim hides the bottom nearest to it.
    assert!(!humanoid_back.contains(&(4, -1)));
    assert!(humanoid_back.contains(&(5, -1)));
}

#[test]
fn a_giant_sees_over_a_wall_two_cells_high_that_hides_everything_from_a_humanoid() {
    // The layout of the `sight-3d-giant` scenario package.
    let world = corridor(9, 3, &[(3, 0), (3, 1)]);
    let humanoid = seen_plane(&world, (1, 1));
    let giant = seen_plane(&world, (1, 2));
    let beyond = |eye: &BTreeSet<(i32, i32)>| -> Vec<(i32, i32)> {
        eye.iter()
            .copied()
            .filter(|&(x, z)| x > 3 && z <= 1)
            .collect()
    };
    assert_eq!(beyond(&humanoid), vec![]);
    // Waist-height air from x = 5; the cell in the wall's lee and the floor
    // beyond stay hidden.
    assert_eq!(beyond(&giant), vec![(5, 1), (6, 1), (7, 1), (8, 1)]);
    assert!((4..=8).all(|x| giant.contains(&(x, 2))));
}

#[test]
fn blocks_touching_only_along_an_edge_let_sight_pass_between_them() {
    // Two full-height columns touching along a vertical edge.
    let mut world = chamber(5, 5, 2);
    for z in 0..2 {
        world.set_wall(at(1, 2, 1, z), true).unwrap();
        world.set_wall(at(1, 1, 2, z), true).unwrap();
    }
    for z in 0..2 {
        assert_matches_reference(&world, at(1, 1, 1, z), 0, 8, "columns");
        assert!(seen(&world, at(1, 1, 1, z)).contains(&(2, 2, z)));
        assert!(seen(&world, at(1, 2, 2, z)).contains(&(1, 1, z)));
    }
    // Two blocks touching along a horizontal edge, in a vertical plane.
    let world = corridor(5, 3, &[(1, 0), (2, 1)]);
    assert!(seen_plane(&world, (1, 1)).contains(&(2, 0)));
    assert!(seen_plane(&world, (2, 0)).contains(&(1, 1)));
}

#[test]
fn tall_portal_rooms_match_the_reference_and_preserve_reciprocity_at_every_eye_height() {
    let mut whole = World::new(vec![], vec![]).unwrap();
    stone_room(&mut whole, 1, (6, 3, 3));
    for rotation in 0..24 {
        let (split, remote) = rotated_half_height(rotation, 3);
        for z in 0..3 {
            let near = at(1, 1, 1, z);
            let far = remote(1, 1, z);
            for (eye, frame, unsplit) in
                [(near, 0, at(1, 1, 1, z)), (far, rotation, at(1, 4, 1, z))]
            {
                assert_matches_reference(&split, eye, frame, 8, "tall rotated room");
                assert_eq!(shape(&split, eye, frame), shape(&whole, unsplit, 0));
            }
            for other_z in 0..3 {
                let other = remote(1, 1, other_z);
                let sees = |eye, frame, target| {
                    split
                        .eye_scene(eye, frame, 8)
                        .iter()
                        .any(|c| c.location == target)
                };
                assert_eq!(sees(near, 0, other), sees(other, rotation, near));
            }
        }
    }
}

#[test]
fn a_three_cell_door_blocks_and_opens_for_every_eye_height() {
    let mut world = doorway_rooms_height(3);
    let door = at(1, 4, 1, 0);
    world.place_door(door, 1, false, 3).unwrap();
    for open in [false, true] {
        world.set_door(door, open);
        for z in 0..3 {
            let eye = at(1, 1, 1, z);
            assert_matches_reference(&world, eye, 0, 8, "three-cell door");
            assert_eq!(
                world
                    .eye_scene(eye, 0, 8)
                    .iter()
                    .any(|c| c.location.region == RegionId(2)),
                open
            );
        }
    }
}

#[test]
fn pit_rims_low_lintels_and_diagonal_blockers_are_checked_at_every_eye_height() {
    let floor: Vec<_> = (0..10)
        .filter(|x| !(4..=6).contains(x))
        .map(|x| (x, 0))
        .collect();
    let pit = corridor(10, 4, &floor);
    let lintel = corridor(10, 3, &[(3, 1), (3, 2)]);
    let mut diagonal = chamber(5, 5, 3);
    for z in 0..3 {
        diagonal.set_wall(at(1, 2, 1, z), true).unwrap();
        diagonal.set_wall(at(1, 1, 2, z), true).unwrap();
    }
    for height in 1..=3 {
        // The pit walkway is one cell above the room base.
        let edge = seen_plane(&pit, (2, height));
        assert!(edge.contains(&(6, -1)), "height {height}: far pit bottom");
        let back = seen_plane(&pit, (0, height));
        assert!(
            !back.contains(&(4, -1)),
            "height {height}: rim hides near bottom from a distance"
        );
        let eye = at(1, 0, 0, height - 1);
        assert_matches_reference(&lintel, eye, 0, 8, "low lintel");
        let view = seen(&lintel, eye);
        assert!(view.contains(&(3, 0, 1)), "height {height}: lintel face");
        if height > 1 {
            assert!(
                !view.contains(&(4, 0, height - 1)),
                "height {height}: lintel shadow"
            );
        }
        let eye = at(1, 1, 1, height - 1);
        assert_matches_reference(&diagonal, eye, 0, 8, "diagonal blockers");
        assert!(seen(&diagonal, eye).contains(&(2, 2, height - 1)));
    }
}

#[test]
fn stairs_cycles_and_one_sided_body_sight_are_checked_at_every_eye_height() {
    let mut stairs = World::new(vec![], vec![]).unwrap();
    stone_room(&mut stairs, 1, (3, 3, 3));
    stone_room(&mut stairs, 2, (3, 3, 3));
    stairs
        .connect(
            Passage {
                from: at(1, 1, 1, 2),
                direction: Direction::Up,
                to: at(2, 1, 1, 0),
            },
            0,
        )
        .unwrap();
    let mut cycle = World::new(
        vec![Region {
            id: RegionId(1),
            name: "cycle".into(),
            bounds: Extent::new(3, 3, 3).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    cycle
        .connect_area(
            Passage {
                from: at(1, 2, 0, 0),
                direction: Direction::East,
                to: at(1, 0, 0, 0),
            },
            0,
            3,
            3,
        )
        .unwrap();
    let mut shelf = chamber(6, 3, 3);
    shelf.set_wall(at(1, 1, 1, 1), true).unwrap();
    shelf.set_wall(at(1, 2, 1, 1), true).unwrap();
    let rat = seen(&shelf, at(1, 3, 1, 0));
    assert!(rat.contains(&(0, 1, 0)), "rat sees taller bodies' feet");
    for z in 0..3 {
        let eye = at(1, 1, 1, z);
        assert_matches_reference(&stairs, eye, 0, 8, "tall stairs");
        assert!(stairs
            .eye_scene(eye, 0, 8)
            .iter()
            .all(|c| c.location.region == RegionId(1)));
        for frame in 0..24 {
            assert_matches_reference(&cycle, eye, frame, 8, "tall cycle");
        }
        assert!(
            cycle
                .eye_scene(eye, 0, 8)
                .iter()
                .filter(|c| c.location == eye)
                .count()
                > 1
        );
        let taller = seen(&shelf, at(1, 0, 1, z));
        assert_matches_reference(&shelf, at(1, 0, 1, z), 0, 8, "one-sided body sight");
        if z > 0 {
            assert!(
                !taller.contains(&(3, 1, 0)),
                "eye height {z} cannot see the rat"
            );
        }
        assert_eq!(
            taller.contains(&(3, 1, 0)),
            rat.contains(&(0, 1, z)),
            "eye-to-eye reciprocity at height {z}"
        );
    }
}

#[test]
fn every_three_by_three_blocker_pattern_has_reciprocal_3d_sight_at_every_eye_height() {
    // Keep the legacy shadowcasting test as a reference, and run the same
    // exhaustive 512 patterns through the actual 3D builder in a tall room.
    let mut viewpoints = 0;
    let mut reciprocal_pairs = 0;
    for mask in 0..512 {
        let mut world = chamber(5, 5, 3);
        for bit in 0..9 {
            if mask & (1 << bit) != 0 {
                for z in 0..3 {
                    world
                        .set_wall(at(1, 1 + bit % 3, 1 + bit / 3, z), true)
                        .unwrap();
                }
            }
        }
        for z in 0..3 {
            let floors: Vec<_> = (0..5)
                .flat_map(|x| (0..5).map(move |y| at(1, x, y, z)))
                .filter(|p| world.walkable(*p))
                .collect();
            let views: Vec<BTreeSet<_>> = floors
                .iter()
                .map(|eye| {
                    assert_matches_reference(&world, *eye, 0, 8, "exhaustive blocker patterns")
                        .into_iter()
                        .map(|c| c.location)
                        .collect()
                })
                .collect();
            viewpoints += floors.len();
            for (i, a) in floors.iter().enumerate() {
                assert!(
                    views[i].contains(a),
                    "pattern {mask}, eye height {z}: self visibility {a:?}"
                );
                for (j, b) in floors.iter().enumerate().skip(i + 1) {
                    reciprocal_pairs += 1;
                    assert_eq!(
                        views[i].contains(b),
                        views[j].contains(a),
                        "pattern {mask}, eye height {z}: {a:?} and {b:?}"
                    );
                }
            }
        }
    }
    assert_eq!(viewpoints, 31_488);
    assert_eq!(reciprocal_pairs, 308_736);
}

#[test]
fn a_closed_door_and_stone_wall_have_the_same_front_face_for_disguise() {
    let eye = at(1, 0, 1, 0);
    let target = at(1, 3, 1, 0);
    let mut stone = chamber(6, 3, 2);
    let mut door = stone.clone();
    stone.set_wall(target, true).unwrap();
    door.place_door(target, 1, false, 1).unwrap();
    for project in [World::eye_scene, World::eye_scene_reference] {
        let mask = |world: &World| {
            project(world, eye, 0, 5)
                .into_iter()
                .find(|c| c.location == target)
                .unwrap()
                .visible_faces
        };
        assert_ne!(mask(&stone) & 1, 0);
        assert_eq!(mask(&door), mask(&stone));
    }
}
