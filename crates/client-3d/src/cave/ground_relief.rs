//! Relief on the walking surface and exposed woody growth on the cave shell.
use super::*;

pub(super) fn lift(surface: CaveSurface, cell: IVec3, x: f32, z: f32) -> f32 {
    use CaveSurface::*;
    let scale = match surface {
        Megalith => return 0.0,  // Individual flags already project above their bed.
        Geode | Sinter => 0.032, // Small surface irregularities on the larger mineral shelves.
        Wood | Metal | Ice => 0.053,
        Stone | GreyMist | Ancient | Threshold | Sewer | Catacomb => 0.112,
        Obsidian | Granite | Basalt | MineRock => 0.148,
        _ => 0.19,
    };
    // The four interior knots of the existing terrain grid describe a pitched
    // stone, shallow hollow or bank. Shared rim vertices keep the shell closed.
    let knot = |a: i32, b: i32| {
        if a == 0 || b == 0 || a == N || b == N {
            return 0.0;
        }
        let p =
            cell.as_vec3() + Vec3::new(a as f32 / N as f32 - 0.5, 0.0, b as f32 / N as f32 - 0.5);
        let seam = (p.x * 1.7 - p.z * 1.2 + 1.35 * perlin(p * 0.73, 301)).sin();
        scale * (0.60 * seam + 0.48 * perlin(p * 2.8, 317))
    };
    interpolate(cell, x, z, knot)
}

// All support-height samples use the same diagonal as the rendered +Y face.
pub(super) fn interpolate(cell: IVec3, x: f32, z: f32, knot: impl Fn(i32, i32) -> f32) -> f32 {
    let uv = Vec2::new(x - cell.x as f32 + 0.5, z - cell.z as f32 + 0.5)
        .clamp(Vec2::ZERO, Vec2::ONE)
        * N as f32;
    let i = uv.x.floor().min((N - 1) as f32) as i32;
    let j = uv.y.floor().min((N - 1) as f32) as i32;
    let a = uv.x - i as f32;
    let b = uv.y - j as f32;
    if a < 0.00001 && b < 0.00001 {
        return knot(i, j);
    }
    // Face +Y runs across +X and -Z, so the mesh diagonal is anti-diagonal in XZ.
    if a + b <= 1.0 {
        knot(i, j) * (1.0 - a - b) + knot(i + 1, j) * a + knot(i, j + 1) * b
    } else {
        knot(i + 1, j + 1) * (a + b - 1.0) + knot(i, j + 1) * (1.0 - a) + knot(i + 1, j) * (1.0 - b)
    }
}

// A shallow runoff channel with a low bank of deposited clay on its outer bend.
// The floor shader uses the same channel to expose moist earth along its bed.
pub(super) fn clay_rill(x: f32, z: f32) -> f32 {
    let axis = x + 0.5 + 0.34 * (0.93 * z).sin() + 0.27 * (1.41 * z + 0.53 * x).sin() + 0.29 * z;
    let lane = (axis + 1.65).rem_euclid(3.3) - 1.65;
    let bed = (1.0 - (lane / 0.51).powi(2)).max(0.0);
    let bank = (1.0 - ((lane - 0.55) / 0.44).powi(2)).max(0.0);
    let bend = 0.71 + 0.29 * (1.25 * z - 0.65 * x).cos();
    -0.20 * bed * bed + 0.135 * bank * bend
}

// Broad windward ramps end in a short slip face. The crest bends around
// exposed paving, intermittently tapering down to the buried stone bed.
pub(super) fn sand_bank(x: f32, z: f32) -> f32 {
    let wind = 0.86 * x + 0.51 * z;
    let across = -0.51 * x + 0.86 * z;
    let bend = 0.37 * (across * 1.42).sin() + 0.16 * (across * 2.31 + wind * 0.71).sin();
    let phase = (wind + bend + 1.12).rem_euclid(2.56);
    let ramp = (phase / 1.83).min((2.56 - phase) / 0.73);
    let pocket = 0.58 + 0.42 * (across * 1.66 + 0.61 * wind.sin()).cos();
    0.34 * ramp * ramp * pocket
}

pub(super) fn forge_fold(x: f32, z: f32) -> f32 {
    // Follow the cooling front in the iron/basalt material in cave.wgsl.
    let bend = 1.1 + 0.55 * (0.7 * x + 0.8 * z).sin() + 0.32 * (0.44 * x - 0.88 * z).cos();
    let front = (2.15 * x - 1.39 * z + bend).sin();
    let crest = ((0.30 - front) / 1.30).clamp(0.0, 1.0);
    let lobe = 0.23 + 0.05 * (0.82 * x + 1.30 * z).cos();
    lobe * crest * crest * (3.0 - 2.0 * crest)
}

// Negative bulb of percussion and widening shell of a detached glass flake.
// The obsidian shader follows the same footprint for its lip and arrest lines.
pub(super) fn obsidian_flake(x: f32, z: f32) -> f32 {
    let p = Vec2::new(x, z);
    let cell = (p * 0.5 + Vec2::splat(0.5)).floor();
    let turn = cell.dot(Vec2::new(2.71, 4.17)).sin();
    let offset = cell.dot(Vec2::new(4.61, -1.73)).sin();
    let q = p - 2.0 * cell - Vec2::new(0.15 * offset, -0.08 + 0.12 * turn);
    let axis = Vec2::new((turn * 2.9).sin(), (turn * 2.9).cos());
    let along = q.dot(axis);
    let across = q.perp_dot(axis);
    let radius = (along * along + 1.45 * across * across).sqrt() / (0.78 + 0.13 * offset);
    let edge = (1.0 - radius) * 4.5;
    let opening = (along + 0.15 - 0.85 * across.abs()) * 4.0;
    let exposure = (0.75 + cell.dot(Vec2::new(3.1, 1.4)).sin()).clamp(0.0, 1.0);
    -0.26
        * exposure
        * edge.clamp(0.0, 1.0)
        * opening.clamp(0.0, 1.0)
        * (1.0 - 0.50 * radius.min(1.0))
}

// Loose shale builds shallow overlapping lobes with a steep downhill toe.
pub(super) fn scree_lobe(x: f32, z: f32) -> f32 {
    let strike = 0.83 * x + 0.56 * z;
    let downslope = 0.83 * z - 0.56 * x;
    let phase =
        (downslope + 0.48 * (1.26 * strike).sin() + 0.33 * (0.71 * downslope + strike).cos())
            .rem_euclid(2.7);
    let wedge = (phase / 1.90).min((2.7 - phase) / 0.80);
    let span = 0.62 + 0.38 * (1.51 * strike + 0.53 * downslope).cos();
    0.39 * wedge * span - 0.074
}

// The cleaved quartz pockets in cave.wgsl use this same world-space outline.
pub(super) fn geode_socket(x: f32, z: f32) -> f32 {
    let point = Vec2::new(x, z);
    let tile = (point * 0.5 + Vec2::splat(0.5)).floor();
    let h = tile.dot(Vec2::new(2.73, -4.13)).sin();
    let k = tile.dot(Vec2::new(3.11, 1.85)).cos();
    let yield_factor =
        (0.82 + 0.75 * (tile.dot(Vec2::new(1.47, 3.17)) + 1.0).sin()).clamp(0.0, 1.0);
    let q = point - tile * 2.0 - Vec2::new(0.060 + 0.34 * h, -0.105 + 0.27 * k);
    let local = Vec2::new(q.x + 0.43 * k * q.y, q.y * (1.35 + 0.30 * h));
    let scale = 0.32 + 0.16 * k + 0.035 * (q.x * 8.0 + h).sin();
    let radius = local.length() / scale;
    // A planar break leaves an overlying tongue of host rock on one side.
    let cut = (0.73 + 0.40 * h - (local.x - 0.36 * local.y) / scale) * 3.5;
    let exposure = cut.clamp(0.0, 1.0) * yield_factor;
    let inner = (1.0 - radius * radius).max(0.0);
    let rim = (1.0 - ((radius - 0.98) / 0.30).abs()).max(0.0);
    exposure * (-0.25 * inner + 0.077 * rim * (0.76 + 0.24 * k))
}

// World-space waterline shared with the sinter floor material in cave.wgsl.
pub(super) fn sinter_shelf(x: f32, z: f32) -> f32 {
    let level = 0.464
        + 0.14 * (1.3 * x + 0.75 * (1.43 * z).sin()).sin()
        + 0.102 * (1.84 * z + 0.49 * (2.1 * x).sin()).cos()
        + 0.020 * (3.2 * x + 4.0 * z).sin();
    let rim = (1.0 - (level - 0.45).abs() / 0.061).max(0.0);
    let shelf = ((level - 0.39) / 0.13).clamp(0.0, 1.0);
    let shelf = shelf * shelf * (3.0 - 2.0 * shelf);
    let bank = -0.11 + 0.18 * shelf + 0.24 * rim;
    if level <= 0.49 {
        return bank;
    }
    // Remnant cup rims break on one side where runoff spilled onto the shelf.
    // cave.wgsl uses the same outlines to place the pale crust and damp hollow.
    let pos = Vec2::new(x, z);
    let cell = (pos / 1.4).floor();
    let center = pos - (cell + Vec2::splat(0.5)) * 1.4;
    let h = (cell.dot(Vec2::new(2.24, 3.61)) + 0.8).sin();
    let k = (cell.dot(Vec2::new(-4.08, 1.37)) - 0.4).sin();
    let local = center - Vec2::new(0.17 * h, 0.16 * k);
    let skew = 0.36 * (cell.dot(Vec2::new(1.15, -0.88)) + 0.8).sin();
    let radius = (0.29 + 0.075 * h)
        * (1.0 + 0.09 * (9.0 * local.y + 3.0 * h).sin() + 0.035 * (11.0 * local.x - 2.0 * k).cos());
    let edge = Vec2::new(local.x + skew * local.y, 1.26 * local.y).length() - radius;
    let smooth = |lo: f32, hi: f32, v: f32| {
        let t: f32 = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let dry = smooth(0.49, 0.55, level) * (1.0 - smooth(0.58, 0.695, center.abs().max_element()));
    let spill = smooth(-0.18, 0.05, local.dot(Vec2::new(h, k)));
    let crest = (1.0 - smooth(0.012, 0.105, edge.abs())) * spill;
    let hollow = 1.0 - smooth(-0.16, -0.016, edge);
    bank + dry * (0.118 * crest - 0.14 * hollow)
}

// The floor pigment follows this same winding strike in cave.wgsl.
pub(super) fn basalt_dike(cell: IVec3, x: f32, z: f32) -> f32 {
    interpolate(cell, x, z, |i, j| {
        if i == 0 || i == N || j == 0 || j == N {
            return 0.0;
        }
        let x = cell.x as f32 - 0.5 + i as f32 / N as f32;
        let z = cell.z as f32 - 0.5 + j as f32 / N as f32;
        let y = cell.y as f32 + 0.5;
        let along = x * 0.57 + z * 0.39 + y * 0.21;
        let lane = x * 0.39 - z * 0.57
            + y * 0.66
            + 0.075 * (along * 2.1).sin()
            + 0.035 * (along * 4.7 + y * 0.69).sin();
        let phase = lane.rem_euclid(1.0) - 0.485;
        let width = if phase < 0.0 { 0.12 } else { 0.23 };
        let crest = (1.0 - phase.abs() / width).max(0.0);
        let exposure = (along * 4.3 + lane.floor() * 1.7).sin();
        0.30 * crest * (0.76 + 0.24 * exposure)
    })
}

/// Seat a short fan on the exposed lip of a rich socket. Sampling the rendered
/// bed keeps the buried ends attached even on a sloping or blended floor.
pub(super) fn quartz_rim(out: &mut Builder, grid: &FaceGrid, share: f32, tint: Vec3) {
    if share < 0.5 {
        return;
    }
    let mut rim = Vec2::ZERO;
    let mut relief = 0.018;
    for i in 0..7 {
        for j in 0..7 {
            let uv = Vec2::new(i as f32, j as f32) * 0.1 + Vec2::splat(0.2);
            let p = grid_sample(grid, uv);
            let height = geode_socket(p.x, p.z);
            if height > relief {
                relief = height;
                rim = uv;
            }
        }
    }
    if rim == Vec2::ZERO {
        return;
    }
    let center = grid_sample(grid, rim);
    let turn = (center.x * 1.37 + center.z * 2.13).sin() * 2.7;
    let run = Vec2::from_angle(turn);
    let owner = out.owner;
    out.owner = [owner[0] + 0.0625, owner[1] + 0.25];
    for (along, across, height, radius) in [
        (-0.067, -0.018, 0.19, 0.044),
        (0.0, 0.0, 0.28, 0.054),
        (0.059, 0.031, 0.15, 0.042),
    ] {
        let offset = run * along + run.perp() * across;
        let base = grid_sample(grid, rim + offset) - Vec3::Y * 0.018;
        let lean = run * 0.24 + offset * 6.0;
        let axis = Vec3::new(lean.x, 1.0, -lean.y).normalize();
        ice_shard(
            out,
            base,
            axis,
            height * (0.65 + 0.35 * share),
            radius,
            tint,
        );
    }
    out.owner = owner;
}

pub(super) fn grid_sample(grid: &FaceGrid, uv: Vec2) -> Vec3 {
    let uv = uv.clamp(Vec2::ZERO, Vec2::ONE) * N as f32;
    let i = (uv.x as usize).min(N as usize - 1);
    let j = (uv.y as usize).min(N as usize - 1);
    let a = uv.x - i as f32;
    let b = uv.y - j as f32;
    let lo = grid[i][j];
    let hi = grid[i + 1][j + 1];
    if a >= b {
        lo * (1.0 - a) + grid[i + 1][j] * (a - b) + hi * b
    } else {
        lo * (1.0 - b) + grid[i][j + 1] * (b - a) + hi * a
    }
}

// Intersect the spine's surface normal with the facets actually emitted for
// this face. Within a joint the underlying cave bed remains the support.
pub(super) fn dressed_support(vertices: &[[f32; 3]], bed: Vec3, normal: Vec3) -> Vec3 {
    bed + normal * facet_offset(vertices, bed, normal).max(0.0)
}

/// Signed distance to the outermost facet under a probe; an empty joint uses its bed.
pub(super) fn facet_offset(vertices: &[[f32; 3]], bed: Vec3, normal: Vec3) -> f32 {
    let mut height = f32::NEG_INFINITY;
    for tri in vertices.chunks_exact(3) {
        let a = Vec3::from_array(tri[0]);
        let ab = Vec3::from_array(tri[1]) - a;
        let ac = Vec3::from_array(tri[2]) - a;
        let area = ab.cross(ac).dot(normal);
        if area.abs() < 1e-7 {
            continue;
        }
        let probe = bed - a;
        let u = probe.cross(ac).dot(normal) / area;
        let v = ab.cross(probe).dot(normal) / area;
        if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
            height = height.max((ab * u + ac * v - probe).dot(normal));
        }
    }
    if height.is_finite() {
        height
    } else {
        0.0
    }
}

pub(super) fn roots(
    out: &mut Builder,
    grid: &[[Vec3; (N + 1) as usize]; (N + 1) as usize],
    stones: std::ops::Range<usize>,
    cell: IVec3,
    direction: IVec3,
    share: f32,
    bed: CaveSurface,
    dim: Vec3,
) {
    let seed = hash3(
        cell.x,
        cell.y,
        cell.z,
        (183 + direction.x + 3 * direction.y + 7 * direction.z) as u32,
    ) as u64;
    // In packed clay most of a root is buried. A few exposed knees carry the
    // low-weight transition across the banks and over the ground.
    let clay = bed == CaveSurface::Earth;
    let frequency = if clay { 0.69 } else { 0.49 };
    if share <= 0.001 || rand(seed, 21) > share.sqrt() * frequency {
        return;
    }
    let normal = direction.as_vec3();
    let angle = if direction == IVec3::Y {
        rand(seed, 31) * std::f32::consts::TAU
    } else {
        (rand(seed, 31) - 0.5) * 0.82 + std::f32::consts::PI
    };
    let along = Vec2::new(angle.cos(), angle.sin());
    let cross = Vec2::new(-along.y, along.x);
    let hand = if rand(seed, 33) > 0.5 { 1.0 } else { -1.0 };
    let offset = (rand(seed, 34) - 0.5) * 0.13;
    let width = (0.060 + 0.064 * rand(seed, 37)) * (0.58 + 0.42 * share);
    let width = if clay {
        width * (1.20 + 0.21 * rand(seed, 68))
    } else {
        width
    };
    let point = |out: &Builder, t: f32, lateral: f32, depth: f32| {
        let uv = (Vec2::splat(0.5) + along * t + cross * (offset + hand * lateral))
            .clamp(Vec2::splat(0.002), Vec2::splat(0.998));
        let bed = grid_sample(grid, uv);
        dressed_support(&out.positions[stones.clone()], bed, normal) + normal * depth
    };
    // Some stone runners buckle clear of the slabs and turn back into a joint.
    // Keep adjacent runners low so the exposed knees break up the silhouette.
    let knee = bed == CaveSurface::Stone && rand(seed, 82) > 0.32;
    let mut bend = -0.06 + 0.19 * rand(seed, 39);
    let mut arch = width * (0.68 + 0.58 * rand(seed, 40));
    let mut fork_at = -0.015;
    if knee {
        bend += 0.09 + 0.06 * rand(seed, 83);
        arch += 0.095 + width * (0.48 + 0.55 * rand(seed, 84));
        fork_at -= 0.03 + 0.05 * rand(seed, 85);
    } else if clay {
        arch += width * 0.80;
    }
    let fork = point(out, fork_at, bend, arch);
    let main = [
        (point(out, -0.39, -0.065, -width * 0.82), width * 0.70),
        (point(out, -0.30, -0.045, -width * 0.08), width),
        (point(out, -0.17, bend * 0.58, arch * 0.81), width * 0.88),
        (fork, width * 0.69),
        (point(out, 0.15, bend * 0.48, arch * 0.50), width * 0.47),
        (point(out, 0.29, -bend * 0.68, width * 0.13), width * 0.28),
        (point(out, 0.43, -bend * 0.90, -0.016), width * 0.07),
    ];
    let branch = [
        (fork, width * 0.49),
        (point(out, 0.083, bend + 0.08, arch * 0.6), width * 0.36),
        (point(out, 0.18, bend + 0.14, width * 0.19), width * 0.18),
        (point(out, 0.27, bend + 0.18, -0.012), width * 0.045),
    ];
    // The thick end prises apart the paving. Each fragment hinges on its
    // buried outer edge, with a short exposed fracture beside the bark.
    if bed == CaveSurface::Stone && direction == IVec3::Y {
        for side in [-1.0, 1.0] {
            let scale = if side < 0.0 { 0.85 } else { 1.15 };
            let inner = -0.045 + side * width * 0.58;
            let outer = inner + side * (0.075 + width * 0.51) * scale;
            let lip = width * scale * 0.87;
            let a = point(out, -0.39, outer, -0.014);
            let b = point(out, -0.35, inner, lip * 0.69);
            let c = point(out, -0.25, inner + 0.021, lip);
            let d = point(out, -0.19, outer, -0.009);
            let e = point(out, -0.35, inner, -0.012);
            let f = point(out, -0.25, inner + 0.021, -0.012);
            let inside = (a + d + e + f) * 0.25 - normal * 0.008;
            out.tri_out([a, b, c], inside, dim * 0.89);
            out.tri_out([a, c, d], inside, dim * 0.96);
            out.tri_out([b, e, f], inside, dim * 0.55);
            out.tri_out([b, f, c], inside, dim * 0.60);
            out.tri_out([a, e, b], inside, dim * 0.68);
            out.tri_out([d, c, f], inside, dim * 0.72);
        }
    }
    let owner = out.owner;
    // A quarter z tag on an exterior triangle selects bark in the cave material.
    out.owner = [owner[0], owner[1] + 0.25];
    root_tube(out, &main, normal, dim);
    if clay {
        // A second strand leaves the thick end low down, leans against the
        // exposed knee, then disappears into a different opening in the clay.
        let strand = [
            (main[1].0, width * 0.48),
            (
                point(out, -0.21, bend * 0.30 - width * 0.95, arch * 0.41),
                width * 0.45,
            ),
            (
                point(out, -0.11, bend - width * 0.76, arch * 0.92),
                width * 0.37,
            ),
            (
                point(out, -0.016, bend - width * 0.36, arch + width * 0.35),
                width * 0.28,
            ),
            (point(out, 0.10, bend - 0.085, arch * 0.43), width * 0.20),
            (point(out, 0.18, bend - 0.15, -0.015), width * 0.055),
        ];
        root_tube(out, &strand, normal, dim * 0.86);
    }
    root_tube(out, &branch, normal, dim * 0.91);
    if rand(seed, 44) > 0.48 {
        let spur = [
            (main[4].0, width * 0.29),
            (point(out, 0.21, -bend - 0.07, width * 0.22), width * 0.18),
            (point(out, 0.28, -bend - 0.15, -0.008), width * 0.045),
        ];
        root_tube(out, &spur, normal, dim * 0.87);
    }
    out.owner = owner;
}

pub(super) fn buttress(
    out: &mut Builder,
    base: Vec3,
    toward: Vec3,
    seed: u64,
    height: f32,
    tint: Vec3,
) {
    let side = Vec3::new(toward.z, 0.0, -toward.x);
    let hand = if rand(seed, 55) > 0.5 { 1.0 } else { -1.0 };
    let radius = 0.082 + rand(seed, 59) * 0.069;
    let sweep = 0.65 + 0.73 * rand(seed, 63);
    let height = height * (0.78 + 0.21 * rand(seed, 66));
    let at = |x: f32, y: f32, z: f32| {
        base + side * x * hand * sweep + Vec3::Y * (y * height) + toward * z
    };
    let fork = at(-0.018, 0.20, 0.34);
    let spine = [
        (at(-0.24, 1.0, 0.65), radius * 0.22),
        (at(-0.20, 0.94, 0.495), radius * 0.45),
        (at(-0.12, 0.79, 0.47), radius * 0.75),
        (at(0.02, 0.48, 0.40), radius * 0.83),
        (fork, radius),
        (at(0.07, 0.08, 0.16), radius * 0.76),
        (at(0.17, 0.035, -0.11), radius * 0.47),
        (at(0.30, -0.04, -0.37), radius * 0.08),
    ];
    let branch = [
        (fork, radius * 0.58),
        (at(-0.14, 0.11, 0.22), radius * 0.52),
        (at(-0.20, 0.028, 0.025), radius * 0.32),
        (at(-0.32, -0.03, -0.14), radius * 0.06),
    ];
    let old = out.owner;
    out.owner[1] += 0.25;
    let n = (Vec3::Y - toward).normalize();
    // A second anchoring strand winds back into the masonry above the knee.
    let anchor = [
        (spine[3].0, radius * 0.43),
        (at(0.13, 0.63, 0.435), radius * 0.32),
        (at(0.21, 0.75, 0.49), radius * 0.18),
        (at(0.27, 0.80, 0.55), radius * 0.05),
    ];
    root_tube(out, &anchor, n, tint * 0.86);
    root_tube(out, &spine, n, tint);
    root_tube(out, &branch, n, tint);
    out.owner = old;
}

fn root_tube(out: &mut Builder, spine: &[(Vec3, f32)], normal: Vec3, tint: Vec3) {
    // A thick runner has three woody ribs separated by furrows. Keep finer
    // branches round and use fewer facets when their bark is too small to read.
    let sides = if spine.iter().any(|&(_, radius)| radius > 0.055) {
        12
    } else {
        8
    };
    let mut last = [Vec3::ZERO; 12];
    let mut distance = 0.0;
    for (i, &(p, r)) in spine.iter().enumerate() {
        if i > 0 {
            distance += p.distance(spine[i - 1].0);
        }
        let tangent = (spine[(i + 1).min(spine.len() - 1)].0 - spine[i.saturating_sub(1)].0)
            .normalize_or_zero();
        let side = normal.cross(tangent).normalize_or_zero();
        let crest = tangent.cross(side);
        let maturity = ((r - 0.022) / 0.054).clamp(0.0, 1.0);
        let twist = 0.30 * (distance * 2.4 + spine[0].0.dot(Vec3::new(1.3, 0.7, 1.9))).sin();
        let mut ring = [Vec3::ZERO; 12];
        for (k, point) in ring[..sides].iter_mut().enumerate() {
            let angle = k as f32 * std::f32::consts::TAU / sides as f32 + twist;
            let groove = if sides == 12 && k % 4 == 0 { 0.35 } else { 0.0 };
            let radius = r * (1.0 - groove * maturity);
            *point = p + radius
                * (side * angle.cos()
                    + crest * (angle.sin() * (0.83 + 0.10 * (angle * 3.0 + 0.4 * i as f32).cos())));
        }
        if i > 0 {
            let inside = (p + spine[i - 1].0) * 0.5;
            for k in 0..sides {
                let j = (k + 1) % sides;
                let recess = if sides == 12 && (k % 4 == 0 || j % 4 == 0) {
                    0.33 * maturity
                } else {
                    0.0
                };
                let shade = tint * (0.90 + 0.10 * (k as f32 * 1.83).cos() - recess);
                out.tri_out([last[k], last[j], ring[j]], inside, shade);
                out.tri_out([last[k], ring[j], ring[k]], inside, shade);
            }
        }
        last = ring;
    }
}

// A short split in a worked floor can lever one end of a paving stone upward.
// Coordinates are in cell-local XZ; the cut lip lies within its source tile.
struct LiftedFlag {
    center: Vec2,
    scale: Vec2,
    height: f32,
    hand: f32,
}

impl LiftedFlag {
    const RIM: [Vec2; 6] = [
        Vec2::new(-0.94, -0.78),
        Vec2::new(0.64, -0.83),
        Vec2::new(0.94, -0.50),
        Vec2::new(0.94, -0.06),
        Vec2::new(-0.49, 0.91),
        Vec2::new(-0.96, 0.59),
    ];

    fn at(cell: IVec3, style: CaveStyle) -> Option<Self> {
        // A half-cell coursed flag is a different size from the long slate of the nave.
        let amount = |s| if s == CaveSurface::Stone { 1.0 } else { 0.0 };
        let host = amount(style.surface);
        let share = style.mix.map_or(host, |m| {
            host + (amount(m.secondary_surface) - host) * m.weight
        });
        if share <= 0.15 {
            return None;
        }
        let seed = hash3(cell.x, cell.y, cell.z, 7547) as u64;
        if rand(seed, 2) > 0.53 * share {
            return None;
        }
        let south = rand(seed, 5) > 0.5;
        let x = if south {
            if rand(seed, 7) > 0.5 {
                0.25
            } else {
                -0.25
            }
        } else {
            0.0
        };
        Some(Self {
            center: Vec2::new(x, if south { 0.25 } else { -0.25 }),
            scale: Vec2::splat(0.24),
            height: share * (0.065 + 0.068 * rand(seed, 9)),
            hand: if rand(seed, 11) > 0.5 { 1.0 } else { -1.0 },
        })
    }

    fn position(&self, p: Vec2) -> Vec2 {
        self.center + self.scale * Vec2::new(p.x * self.hand, p.y)
    }
    fn depth(&self, p: Vec2) -> f32 {
        self.height * (0.16 + 0.66 * (p.y + 0.83) + 0.19 * (p.x + 0.94)).clamp(0.04, 1.0)
    }
    fn uv_depth(&self, p: Vec2) -> f32 {
        let mut q = (p - self.center) / self.scale;
        q.x *= self.hand;
        // The beveled return drops to the bed in the last tenth of the outline.
        for i in 0..6 {
            let a = Self::RIM[i];
            let b = Self::RIM[(i + 1) % 6];
            let det = a.perp_dot(b);
            let u = q.perp_dot(b) / det;
            let v = a.perp_dot(q) / det;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                let t = u + v;
                if t > 0.89 {
                    return (self.depth(a) * u + self.depth(b) * v) / t * ((1.0 - t) / 0.11);
                }
                return self.depth(Vec2::ZERO) * (1.0 - t / 0.89)
                    + (self.depth(a) * u + self.depth(b) * v) / 0.89;
            }
        }
        0.0
    }
}

pub(super) fn flag_height(style: CaveStyle, cell: IVec3, p: Vec3) -> f32 {
    LiftedFlag::at(cell, style).map_or(0.0, |flag| {
        flag.uv_depth(Vec2::new(p.x - cell.x as f32, p.z - cell.z as f32))
    })
}

pub(super) fn flag_mesh(
    out: &mut Builder,
    grid: &[[Vec3; (N + 1) as usize]; (N + 1) as usize],
    weights: &[[[f32; 2]; (N + 1) as usize]; (N + 1) as usize],
    style: CaveStyle,
    cell: IVec3,
    pin: f32,
    tint: Vec3,
) {
    let Some(flag) = LiftedFlag::at(cell, style) else {
        return;
    };
    if pin <= 0.0 {
        return;
    }
    let sample = |q: Vec2, h: f32| {
        let local = flag.position(q);
        let flat = (Vec2::new(local.x, -local.y) + Vec2::splat(0.5)) * N as f32;
        let (i, j) = (flat.x as usize, flat.y as usize);
        let a = flat.x - i as f32;
        let b = flat.y - j as f32;
        let lo = grid[i][j];
        let hi = grid[i + 1][j + 1];
        let bed = if a >= b {
            lo * (1.0 - a) + grid[i + 1][j] * (a - b) + hi * b
        } else {
            lo * (1.0 - b) + grid[i][j + 1] * (b - a) + hi * a
        };
        let weight = Vec2::from_array(weights[i][j])
            .lerp(Vec2::from_array(weights[i + 1][j]), a)
            .lerp(
                Vec2::from_array(weights[i][j + 1])
                    .lerp(Vec2::from_array(weights[i + 1][j + 1]), a),
                b,
            );
        (bed + Vec3::Y * (h * pin), weight.to_array())
    };
    let center = sample(Vec2::ZERO, flag.depth(Vec2::ZERO));
    let mut tri = |a: (Vec3, [f32; 2]), b: (Vec3, [f32; 2]), c: (Vec3, [f32; 2]), light: f32| {
        let (mut pts, mut uv) = ([a.0, b.0, c.0], [a.1, b.1, c.1]);
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).y < 0.0 {
            pts.swap(1, 2);
            uv.swap(1, 2);
        }
        out.tri_colored_mixed(pts, [tint * light; 3], uv);
    };
    for i in 0..6 {
        let a = LiftedFlag::RIM[i];
        let b = LiftedFlag::RIM[(i + 1) % 6];
        let lo_a = sample(a, -0.015);
        let lo_b = sample(b, -0.015);
        let hi_a = sample(a * 0.89, flag.depth(a));
        let hi_b = sample(b * 0.89, flag.depth(b));
        tri(lo_a, lo_b, hi_b, 0.60);
        tri(lo_a, hi_b, hi_a, 0.65);
        tri(hi_a, hi_b, center, 1.01);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposed_quartz_rim_rises_above_the_bed_only_in_rich_pockets() {
        let grid = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                Vec3::new(i as f32 / N as f32 - 0.5, 0.04, 0.5 - j as f32 / N as f32)
            })
        });
        let mut mesh = Builder::default();
        quartz_rim(&mut mesh, &grid, 0.40, Vec3::ONE);
        assert!(mesh.positions.is_empty());
        quartz_rim(&mut mesh, &grid, 0.64, Vec3::ONE);
        assert!(mesh.positions.iter().any(|p| p[1] > 0.17));
        assert!(mesh
            .positions
            .iter()
            .all(|p| p[0].abs() < 0.5 && p[2].abs() < 0.5));
        assert!(mesh
            .positions
            .iter()
            .filter(|p| p[1] < 0.05)
            .any(|p| geode_socket(p[0], p[2]) > 0.025));
    }

    #[test]
    fn mature_root_has_recessed_furrows_in_its_cross_section() {
        let mut mesh = Builder::default();
        let spine = [(Vec3::ZERO, 0.11), (Vec3::X * 0.4, 0.11), (Vec3::X, 0.012)];
        root_tube(&mut mesh, &spine, Vec3::Y, Vec3::ONE);
        let mut ring: Vec<_> = mesh
            .positions
            .iter()
            .filter(|p| (p[0] - 0.4).abs() < 0.001)
            .map(|p| Vec2::new(p[1], p[2]))
            .collect();
        ring.sort_by(|a, b| a.y.atan2(a.x).total_cmp(&b.y.atan2(b.x)));
        ring.dedup();
        // A bark groove falls behind the chord joining the shoulders on its two sides.
        let grooves = (0..ring.len())
            .filter(|&i| {
                let a = ring[(i + ring.len() - 1) % ring.len()];
                let b = ring[(i + 1) % ring.len()];
                let behind = (b - a).perp_dot(ring[i] - a) / (b - a).length();
                behind > 0.006
            })
            .count();
        assert!(
            grooves >= 2,
            "exposed root looks cylindrical: {grooves} furrows"
        );
    }
}

#[cfg(test)]
mod support_tests {
    use super::*;

    #[test]
    fn root_support_uses_the_highest_overlapping_face_and_misses_the_joint() {
        let ledge = [[0.0, 0.1, 0.0], [1.0, 0.3, 0.0], [0.0, 0.1, 1.0]];
        let chipped = [[0.0, 0.09, 0.0], [1.0, 0.09, 0.0], [0.0, 0.09, 1.0]];
        let vertices = [ledge, chipped].concat();
        let on_stone = Vec3::new(0.25, 0.0, 0.2);
        assert!(dressed_support(&vertices, on_stone, Vec3::Y)
            .abs_diff_eq(on_stone + Vec3::Y * 0.15, 0.00001));
        let joint = Vec3::new(0.85, 0.0, 0.85);
        assert_eq!(dressed_support(&vertices, joint, Vec3::Y), joint);
    }
}
