use super::*;
use crate::cave::{CaveSurface, CaveWorld, Solid};
use std::collections::{HashMap as Cells, HashSet};

const ROW: u32 = EDGE / SLOT;

fn atlas() -> RockAtlas {
    RockAtlas::with_images(default())
}

/// A floor of rock four cells square, meshed the way the dungeon is.
fn floor() -> Mesh {
    let mut cave = CaveWorld::default();
    let mut solids = Cells::new();
    let mut open = Cells::new();
    for x in 0..4 {
        for z in 0..4 {
            let solid = Solid {
                seen: true,
                lit: true,
                key: (x + 4 * z) as u64,
            };
            solids.insert(IVec3::new(x, -1, z), solid);
            open.insert(IVec3::new(x, 0, z), crate::lighting::Appearance::Lit);
        }
    }
    cave.update(solids, open, HashSet::new());
    cave.build(IVec3::new(0, 0, 0))
        .rock
        .or_else(|| cave.build(IVec3::new(0, -1, 0)).rock)
        .expect("a floor")
}

fn place(atlas: &mut RockAtlas, chunk: IVec3, mesh: &mut Mesh) -> Vec<Job> {
    let params = CaveSurface::Sculpted.cave_params();
    atlas.place(
        chunk,
        -0.5,
        None,
        &mut [Piece {
            surface: 0,
            params: &params,
            mesh,
        }],
    );
    std::mem::take(&mut atlas.jobs)
}

fn places(mesh: &Mesh) -> Vec<Vec2> {
    let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else {
        panic!("rock carries its place on the texture");
    };
    uv.iter().map(|&uv| Vec2::from_array(uv)).collect()
}

fn slot_of(texel: Vec2) -> UVec2 {
    (texel / SLOT as f32).floor().as_uvec2()
}

#[test]
fn every_corner_is_painted_with_its_own_world_position() {
    let mut mesh = floor();
    let rock = Rock::read(&mesh).unwrap();
    let jobs = place(&mut atlas(), IVec3::ZERO, &mut mesh);
    let uv = places(&mesh);
    // Texture row zero is at the top of clip space.
    let painted: Vec<(Vec2, Vec3)> = jobs
        .iter()
        .flat_map(|job| &job.dabs)
        .map(|dab| {
            let at = Vec2::new(dab.at[0] + 1.0, 1.0 - dab.at[1]) * 0.5;
            (at, Vec3::from_array(dab.world))
        })
        .collect();
    // One exact copy, and one grown copy or, around a sliver, a box of two.
    assert!((2 * uv.len()..=3 * uv.len()).contains(&painted.len()));
    for (uv, world) in uv.iter().zip(&rock.positions) {
        assert!(painted
            .iter()
            .any(|(at, p)| at.distance(*uv) < 1e-5 && p.distance(*world) < 1e-4));
    }
}

#[test]
fn exact_triangles_go_over_every_grown_one() {
    let mut mesh = floor();
    let rock = Rock::read(&mesh).unwrap();
    let jobs = place(&mut atlas(), IVec3::ZERO, &mut mesh);
    let mut faces: HashMap<UVec2, Vec<[Dab; 3]>> = HashMap::default();
    for triangle in jobs[0].dabs.as_chunks::<3>().0 {
        let at = triangle.map(|dab| Vec2::from_array(dab.at));
        let middle = (at[0] + at[1] + at[2]) / 3.0;
        let texel = Vec2::new(middle.x + 1.0, 1.0 - middle.y) * 0.5 * EDGE as f32;
        faces.entry(slot_of(texel)).or_default().push(*triangle);
    }
    assert!(faces.len() >= 16);
    // The rock itself, by the square that each triangle was given.
    let mut own: HashMap<UVec2, Vec<[Vec3; 3]>> = HashMap::default();
    for (i, at) in places(&mesh).as_chunks::<3>().0.iter().enumerate() {
        let middle = (at[0] + at[1] + at[2]) / 3.0 * EDGE as f32;
        own.entry(slot_of(middle))
            .or_default()
            .push(rock.corners(3 * i));
    }
    let area = |t: &[Dab; 3]| {
        let [a, b, c] = t.map(|dab| Vec2::from_array(dab.at));
        (b - a).perp_dot(c - a).abs()
    };
    for (slot, order) in &faces {
        // Every grown copy of the face comes before its first exact triangle.
        let own = &own[slot];
        let (grown, exact) = order.split_at(order.len() - own.len());
        assert!(grown.len() >= own.len());
        for corners in own {
            assert!(exact
                .iter()
                .any(|t| (0..3).all(|k| Vec3::from_array(t[k].world).distance(corners[k]) < 1e-4)));
        }
        assert!(grown.iter().map(area).sum::<f32>() > exact.iter().map(area).sum());
    }
}

#[test]
fn faces_keep_clear_of_each_other_on_the_texture() {
    let mut mesh = floor();
    let jobs = place(&mut atlas(), IVec3::ZERO, &mut mesh);
    for triangle in places(&mesh).as_chunks::<3>().0 {
        let texels = triangle.map(|uv| uv * EDGE as f32);
        let slot = slot_of(texels[0]);
        let low = slot.as_vec2() * SLOT as f32;
        for texel in texels {
            assert!(texel.cmpge(low + MARGIN - 0.01).all());
            assert!(texel.cmple(low + SLOT as f32 - MARGIN + 0.01).all());
        }
    }
    for triangle in jobs[0].dabs.as_chunks::<3>().0 {
        let texels =
            triangle.map(|dab| Vec2::new(dab.at[0] + 1.0, 1.0 - dab.at[1]) * 0.5 * EDGE as f32);
        let low = slot_of((texels[0] + texels[1] + texels[2]) / 3.0).as_vec2() * SLOT as f32;
        for texel in texels {
            assert!(texel.cmpge(low - 0.01).all() && texel.cmple(low + SLOT as f32 + 0.01).all());
        }
    }
}

#[test]
fn an_unchanged_chunk_is_not_painted_again_and_a_changed_face_is() {
    let mut atlas = atlas();
    // The mesher lists the same triangles in another order each time.
    let built = floor();
    let mut first = built.clone();
    assert_eq!(place(&mut atlas, IVec3::ZERO, &mut first).len(), 1);
    let free = atlas.free.len();
    let mut again = built.clone();
    assert!(place(&mut atlas, IVec3::ZERO, &mut again).is_empty());
    assert_eq!(places(&first), places(&again));

    // Light alone lives in the vertex colors, not in the paint.
    let mut darker = built.clone();
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        darker.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        colors
            .iter_mut()
            .for_each(|color| *color = [0.2, 0.2, 0.2, 0.0]);
    }
    assert!(place(&mut atlas, IVec3::ZERO, &mut darker).is_empty());

    let mut bent = built.clone();
    if let Some(VertexAttributeValues::Float32x3(at)) = bent.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        at[0][1] += 0.01;
    }
    let jobs = place(&mut atlas, IVec3::ZERO, &mut bent);
    let slots: HashSet<UVec2> = jobs
        .iter()
        .flat_map(|job| job.dabs.as_chunks::<3>().0)
        .map(|t| t.iter().map(|d| Vec2::from_array(d.at)).sum::<Vec2>() / 3.0)
        .map(|c| slot_of(Vec2::new(c.x + 1.0, 1.0 - c.y) * 0.5 * EDGE as f32))
        .collect();
    assert_eq!(slots.len(), 1, "only the face that moved");
    assert_eq!(atlas.free.len(), free);
}

#[test]
fn squares_return_when_rock_goes_and_a_full_texture_leaves_plain_rock() {
    let mut atlas = atlas();
    let all = atlas.free.len();
    assert_eq!(all as u32, ROW * ROW - 1);
    place(&mut atlas, IVec3::ZERO, &mut floor());
    assert!(atlas.free.len() < all);
    atlas.place(IVec3::ZERO, -0.5, None, &mut []);
    assert_eq!(atlas.free.len(), all);
    place(&mut atlas, IVec3::ZERO, &mut floor());
    atlas.clear();
    assert_eq!(atlas.free.len(), all);

    atlas.free.clear();
    let mut mesh = floor();
    assert!(place(&mut atlas, IVec3::ZERO, &mut mesh).is_empty());
    assert!(places(&mesh)
        .iter()
        .all(|uv| slot_of(*uv * EDGE as f32) == UVec2::ZERO));
    // The shared plain square is never handed out afterwards.
    atlas.clear();
    assert!(atlas.free.is_empty());
}

#[test]
fn packed_normals_unpack_to_the_direction_bevy_packed() {
    for packed in [[0, 0], [32767, 0], [0, -32767], [-32767, 32767]] {
        let at = Vec2::new(f32::from(packed[0]), f32::from(packed[1])) / 32767.0;
        let bevys = bevy::mesh::octahedral_decode_signed(at);
        assert!(unpack_normal(packed).distance(bevys) < 1e-4, "{packed:?}");
    }
    assert!(unpack_normal([32767, 0]).distance(Vec3::X) < 1e-4);
    assert!(unpack_normal([-32767, 32767]).distance(Vec3::NEG_Z) < 1e-4);
}

fn corners(mesh: &Mesh) -> Vec<[Vec3; 3]> {
    let rock = Rock::read(mesh).unwrap();
    (0..rock.positions.len())
        .step_by(3)
        .map(|first| rock.corners(first))
        .collect()
}

#[test]
fn rock_divides_at_the_cut_without_changing_shape() {
    // A lone block, so its walls cross the plane.
    let mut cave = CaveWorld::default();
    let solid = Solid {
        seen: true,
        lit: true,
        key: 7,
    };
    let around = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::Z, IVec3::NEG_Z];
    let at = IVec3::new(2, 2, 2);
    cave.update(
        Cells::from([(at, solid)]),
        around
            .map(|d| (at + d, crate::lighting::Appearance::Lit))
            .into(),
        HashSet::new(),
    );
    let mut mesh = cave.build(IVec3::ZERO).rock.expect("a block");
    let cut = 1.85;
    let surface = |mesh: &Mesh, above: bool| -> f32 {
        corners(mesh)
            .iter()
            .filter(|tri| above || tri.iter().all(|p| p.y <= cut))
            .map(|[a, b, c]| (*b - *a).cross(*c - *a).length() / 2.0)
            .sum()
    };
    let crossing = |mesh: &Mesh| {
        corners(mesh)
            .iter()
            .filter(|tri| tri.iter().any(|p| p.y < cut) && tri.iter().any(|p| p.y > cut))
            .count()
    };
    let facing = |mesh: &Mesh| -> Vec3 {
        let tris = corners(mesh);
        tris.iter().map(|[a, b, c]| (*b - *a).cross(*c - *a)).sum()
    };
    let faced = facing(&mesh);
    let (area, below) = (surface(&mesh, true), surface(&mesh, false));
    assert!(crossing(&mesh) > 0);
    split_at(&mut mesh, cut);
    assert_eq!(crossing(&mesh), 0);
    assert!((surface(&mesh, true) - area).abs() < 1e-3);
    assert!(surface(&mesh, false) > below);
    // Equal areas and equal vector areas: no triangle turned over.
    assert!(facing(&mesh).distance(faced) < 1e-3);

    // The shader reads the mark, and takes the place from what is left.
    let mut atlas = atlas();
    let params = CaveSurface::Sculpted.cave_params();
    let mut piece = [Piece {
        surface: 0,
        params: &params,
        mesh: &mut mesh,
    }];
    atlas.place(IVec3::ZERO, 1.5, Some(cut), &mut piece);
    for (tri, place) in corners(&mesh).iter().zip(places(&mesh).as_chunks::<3>().0) {
        let above = tri.iter().any(|p| p.y > cut);
        for at in place {
            assert_eq!(at.x > 1.5, above);
            assert!((0.0..=1.0).contains(&(at.x - if above { 2.0 } else { 0.0 })));
        }
    }
}

/// One upright strip of a wall, as rounded timber is made of.
fn strip(width: f32) -> Mesh {
    let [a, b, c, d] = [
        [0.4, -0.5, 0.0],
        [0.4 + width, -0.5, 0.0],
        [0.4 + width, 0.5, 0.0],
        [0.4, 0.5, 0.0],
    ];
    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![a, b, c, a, c, d])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 6])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0_f32; 2]; 6])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0_f32; 2]; 6])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; 6]);
    mesh.compress_normals().unwrap();
    mesh
}

/// A pixel on an edge blends the four texels around it. An unpainted one among
/// them shows as a dark speck.
#[test]
fn filtering_at_the_edge_of_a_narrow_strip_finds_only_paint() {
    for width in [0.2, 0.05, 0.02, 0.004] {
        let mut mesh = strip(width);
        let jobs = place(&mut atlas(), IVec3::ZERO, &mut mesh);
        let on_texture =
            |clip: [f32; 2]| Vec2::new(clip[0] + 1.0, 1.0 - clip[1]) * 0.5 * EDGE as f32;
        let painted: Vec<[Vec2; 3]> = jobs
            .iter()
            .flat_map(|job| job.dabs.as_chunks::<3>().0)
            .map(|tri| tri.map(|dab| on_texture(dab.at)))
            .collect();
        let covered = |texel: Vec2| {
            painted.iter().any(|&[a, b, c]| {
                let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| (q - p).perp_dot(texel - p));
                sides.iter().all(|&s| s >= -0.01) || sides.iter().all(|&s| s <= 0.01)
            })
        };
        // Every texel that bilinear filtering mixes in for a point on the strip.
        let places: Vec<_> = places(&mesh)
            .iter()
            .map(|at| Vec2::new(at.x.rem_euclid(2.0), at.y) * EDGE as f32)
            .collect();
        for tri in places.as_chunks::<3>().0 {
            for k in 0..3 {
                for step in 0..=200 {
                    let at = tri[k].lerp(tri[(k + 1) % 3], step as f32 / 200.0);
                    let first = (at - 0.5).floor() + 0.5;
                    for near in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                        assert!(
                            covered(first + near),
                            "{width} wide: nothing painted at {} beside {at}",
                            first + near
                        );
                    }
                }
            }
        }
    }
}
