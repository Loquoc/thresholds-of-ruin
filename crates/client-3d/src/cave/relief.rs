//! Mesh the marks on one disclosed face into the cave skin itself. Every
//! detail inherits the rock's visibility, cutaway, shadow pass and material.
use super::{rand, Builder, CaveSurface, N};
use bevy::prelude::{Vec2, Vec3};

const FLOWSTONE: u32 = 1;
const BANDS: u32 = 1 << 1;
const STALAGMITE: u32 = 1 << 2;
const STALACTITE: u32 = 1 << 3;
const SPIRAL: u32 = 1 << 4;
const PANEL: u32 = 1 << 5;
const INCISED: u32 = 1 << 6;
const COFFER: u32 = 1 << 7;
const COLUMNS: u32 = 1 << 8;
const DRIP: u32 = 1 << 9;
const ROPY: u32 = 1 << 10;
const STAIN: u32 = 1 << 11;
const ASH: u32 = 1 << 12;
const STAR_LOZENGE: u32 = 1 << 13;
const NICHE: u32 = 1 << 14;
const AMETHYST: u32 = 1 << 15;
const STRATA_LEDGE: u32 = 1 << 16;
const ROOTS: u32 = 1 << 17;
const RIVETS: u32 = 1 << 18;
const GRATE: u32 = 1 << 19;
const GROWTH: u32 = 1 << 20;
const FROST: u32 = 1 << 21;
const SAND_DRIFT: u32 = 1 << 22;
const ICICLE: u32 = 1 << 23;
const ICE_SPIRE: u32 = 1 << 24;
const BEAMS: u32 = 1 << 25;
const TOOL: u32 = 1 << 26;
const SCATTER: u32 = 1 << 27;
const RUBBLE: u32 = 1 << 28;

const PATTERNS: &[(&str, u32)] = &[
    ("relief.flowstone", FLOWSTONE),
    ("mark.band", BANDS),
    ("formation.stalagmite", STALAGMITE),
    ("formation.stalactite", STALACTITE),
    ("relief.spiral", SPIRAL),
    ("relief.panel", PANEL),
    ("relief.incised", INCISED),
    ("relief.coffer", COFFER),
    ("relief.columns", COLUMNS),
    ("formation.lava_drip", DRIP),
    ("relief.ropy", ROPY),
    ("mark.stain", STAIN),
    ("cover.ash", ASH),
    ("relief.star_lozenge", STAR_LOZENGE),
    ("relief.niche", NICHE),
    ("formation.amethyst", AMETHYST),
    ("relief.strata_ledge", STRATA_LEDGE),
    ("relief.roots", ROOTS),
    ("relief.rivets", RIVETS),
    ("relief.grate", GRATE),
    ("cover.growth", GROWTH),
    ("cover.frost", FROST),
    ("cover.sand_drift", SAND_DRIFT),
    ("formation.icicle", ICICLE),
    ("formation.ice_spire", ICE_SPIRE),
    ("relief.beams", BEAMS),
    ("mark.tool", TOOL),
    ("cover.scatter", SCATTER),
    ("formation.rubble", RUBBLE),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FaceMarks(u32);

fn timber_profile(p: Vec2) -> (f32, f32) {
    let post = (1.0 - ((p.x.abs() - 0.33).abs() / 0.085)).clamp(0.0, 1.0)
        * ((0.45 - p.y.abs()) * 10.0).clamp(0.0, 1.0);
    let cross = (1.0 - ((p.y - 0.31).abs() / 0.085)).clamp(0.0, 1.0)
        * ((0.45 - p.x.abs()) * 10.0).clamp(0.0, 1.0);
    (post, cross)
}

impl FaceMarks {
    pub(super) fn add(&mut self, token: &str) {
        if let Some(bits) = tor_client_common::atmosphere::lookup_dotted(PATTERNS, token) {
            self.0 |= bits;
        }
    }

    pub(super) fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(super) fn has_surface_marks(self) -> bool {
        self.0 & !(AMETHYST | ICE_SPIRE) != 0
    }

    pub(super) fn admits_deposit(self, surface: CaveSurface) -> bool {
        match surface {
            CaveSurface::Obsidian | CaveSurface::Basalt => self.0 & !(INCISED | SCATTER) == 0,
            CaveSurface::Sandstone => self.0 & !(INCISED | SAND_DRIFT | SCATTER) == 0,
            CaveSurface::Geode | CaveSurface::Talus => self.has_only_loose_minerals(),
            _ => false,
        }
    }

    pub(super) fn has_only_loose_minerals(self) -> bool {
        self.0 & !(AMETHYST | SCATTER | RUBBLE) == 0
    }

    pub(super) fn has_stalagmite(self) -> bool {
        self.0 & STALAGMITE != 0
    }

    pub(super) fn crystal_glow(self) -> Option<super::Glow> {
        if self.0 & AMETHYST != 0 {
            Some(super::Glow::Violet)
        } else if self.0 & ICE_SPIRE != 0 {
            Some(super::Glow::Teal)
        } else {
            None
        }
    }

    /// Subdivide only marked faces. Collapse extra rim samples onto the
    /// original shell vertices so a fine face and a plain neighbour share
    /// identical triangle edges (including across chunk boundaries).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mesh(
        self,
        out: &mut Builder,
        grid: &[[Vec3; N as usize + 1]; N as usize + 1],
        shade: &[[f32; N as usize + 1]; N as usize + 1],
        edge_tint: &[[Vec3; N as usize + 1]; N as usize + 1],
        dim: Vec3,
        normal: Vec3,
        up_uv: Vec2,
        mine_shoring: bool,
        seed: u64,
        clearance: f32,
    ) {
        // Stains, ash, frost, sand drifts and crystal-only markers do not need
        // full 4x mesh subdivision. Thin mineral bands get 2x. Physical relief
        // uses the full 4x interior grid.
        let step =
            if self.0 & !(STAIN | ASH | BANDS | AMETHYST | ICE_SPIRE | FROST | SAND_DRIFT) != 0 {
                4
            } else if self.0 & (BANDS | FROST | SAND_DRIFT) != 0 {
                2
            } else {
                1
            };
        let side = N as usize * step;
        const CAPACITY: usize = N as usize * 4 + 1;
        let phase = rand(seed, 0) * std::f32::consts::TAU;
        let offset = Vec2::new(rand(seed, 1) - 0.5, rand(seed, 2) - 0.5) * 0.14;
        let right_uv = Vec2::new(up_uv.y, -up_uv.x);
        let shoring = mine_shoring && self.0 & BEAMS != 0;
        let owner = out.owner;
        let wall_tag = if shoring {
            super::cutaway::timber(owner, 0.0, false)
        } else {
            owner
        };
        let mut vertices = [[(Vec3::ZERO, Vec3::ZERO, wall_tag); CAPACITY]; CAPACITY];
        for (i, row) in vertices[..=side].iter_mut().enumerate() {
            for (j, vertex) in row[..=side].iter_mut().enumerate() {
                let edge_i = i == 0 || i == side;
                let edge_j = j == 0 || j == side;
                let x = if edge_j { i / step * step } else { i };
                let y = if edge_i { j / step * step } else { j };
                let a = (x / step).min(N as usize - 1);
                let b = (y / step).min(N as usize - 1);
                let u = (x - a * step) as f32 / step as f32;
                let v = (y - b * step) as f32 / step as f32;
                // Barycentric weights on the same diagonal as the cave shell.
                let (c, d, w) = if u >= v {
                    (a + 1, b, u - v)
                } else {
                    (a, b + 1, v - u)
                };
                let weights = [1.0 - u.max(v), w, u.min(v)];
                let p = grid[a][b] * weights[0]
                    + grid[c][d] * weights[1]
                    + grid[a + 1][b + 1] * weights[2];
                let light = shade[a][b] * weights[0]
                    + shade[c][d] * weights[1]
                    + shade[a + 1][b + 1] * weights[2];
                let tint = edge_tint[a][b] * weights[0]
                    + edge_tint[c][d] * weights[1]
                    + edge_tint[a + 1][b + 1] * weights[2];
                if edge_i || edge_j {
                    *vertex = (p, dim * light * tint, wall_tag);
                } else {
                    let uv = Vec2::new(i as f32, j as f32) / side as f32 - Vec2::splat(0.5);
                    let rim = ((0.5 - uv.abs().max_element()) * 8.0).clamp(0.0, 1.0);
                    let local = Vec2::new(uv.dot(right_uv), uv.dot(up_uv));
                    let (height, color) = self.profile(local, offset, phase, seed);
                    *vertex = (
                        p + normal * (height.clamp(-0.19, clearance) * rim),
                        dim * light * tint * Vec3::ONE.lerp(color, rim),
                        if shoring {
                            let (post, cross) = timber_profile(local + offset);
                            super::cutaway::timber(
                                owner,
                                (post.max(cross) * 2.5).min(1.0) * rim,
                                cross > post,
                            )
                        } else {
                            owner
                        },
                    );
                }
            }
        }
        for i in 0..side {
            for j in 0..side {
                let quad = [
                    vertices[i][j],
                    vertices[i + 1][j],
                    vertices[i + 1][j + 1],
                    vertices[i][j + 1],
                ];
                for indices in [[0, 1, 2], [0, 2, 3]] {
                    let start = out.owners.len();
                    out.tri_colored(indices.map(|k| quad[k].0), indices.map(|k| quad[k].1));
                    if shoring && out.owners.len() == start + 3 {
                        out.owners[start..].copy_from_slice(&indices.map(|k| quad[k].2));
                    }
                }
            }
        }
    }

    fn profile(self, local: Vec2, offset: Vec2, phase: f32, seed: u64) -> (f32, Vec3) {
        let p = local + offset;
        let mut height = 0.0;
        let mut color = Vec3::ONE;
        let has = |mark| self.0 & mark != 0;
        // Organic calcite flowstone drapes: kept well below the 12-sample
        // Nyquist limit so folds sculpt smoothly without sawtooth aliasing.
        if has(FLOWSTONE) {
            let freq = 10.5 + rand(seed, 3) * 4.2;
            let primary = (p.x * freq + 0.85 * p.y + phase).cos();
            let secondary = (p.x * (freq * 0.52) - 1.4 * p.y + phase * 1.7).sin();
            let rib = (0.5 + 0.5 * primary).powf(1.4) * 0.78 + (0.5 + 0.5 * secondary) * 0.22;
            // Two-tier travertine curtain that tapers smoothly downward into flutes.
            let drape_edge = p.y + 0.24 + 0.13 * primary + 0.06 * secondary;
            let curtain = (drape_edge * 3.2).clamp(0.0, 1.0);
            let smooth_curtain = curtain * curtain * (3.0 - 2.0 * curtain);
            height += smooth_curtain * (-0.135 + 0.245 * rib);
            let tint = Vec3::new(0.84, 0.85, 0.88).lerp(Vec3::new(1.24, 1.18, 1.04), rib);
            color *= Vec3::ONE.lerp(tint, smooth_curtain);
        }
        if has(BANDS) {
            let tilt = (rand(seed, 4) - 0.5) * 2.2;
            let coord = p.y * 22.0 + p.x * tilt + 1.6 * (p.x * 3.2 + phase).sin();
            let main_vein = (coord.cos()).max(0.0).powi(3);
            let sub_vein = ((coord * 1.9 + 1.2).cos()).max(0.0).powi(4);
            color *= Vec3::ONE.lerp(Vec3::new(1.42, 1.35, 1.15), main_vein * 0.85);
            color *= Vec3::ONE.lerp(Vec3::new(1.22, 1.08, 0.88), sub_vein * 0.55);
        }
        if has(STALAGMITE) || has(STALACTITE) || has(DRIP) || has(ICICLE) {
            // Seed-varied 3-lobe cluster growing from one side of the face,
            // leaving room between its base and the opposite travel lane.
            let jx0 = (rand(seed, 5) - 0.5) * 0.08;
            let jx1 = (rand(seed, 6) - 0.5) * 0.08;
            let jx2 = (rand(seed, 7) - 0.5) * 0.08;
            let amp1 = 0.58 + rand(seed, 8) * 0.30;
            let amp2 = 0.44 + rand(seed, 9) * 0.28;
            let mut deposit = 0.0_f32;
            let mut ring_shade = 1.0_f32;
            for (x, y, radius, amplitude) in [
                (-0.21 + jx0, 0.31, 0.18 + rand(seed, 10) * 0.04, 1.0),
                (0.03 + jx1, 0.34, 0.13 + rand(seed, 11) * 0.03, amp1),
                (0.24 + jx2, 0.28, 0.14 + rand(seed, 12) * 0.03, amp2),
            ] {
                let delta = p - Vec2::new(x, y);
                let r = if has(DRIP) || has(ICICLE) {
                    (delta * Vec2::new(1.65, 0.72)).length()
                } else {
                    delta.length()
                };
                let norm_r = r / radius;
                let lobe = (1.0 - norm_r).max(0.0);
                // Smooth tapered cone with subtle mineral banding.
                let shaped = lobe.powf(if has(ICICLE) { 1.15 } else { 0.85 }) * amplitude;
                if shaped > deposit {
                    deposit = shaped;
                    ring_shade = 0.94 + 0.08 * (norm_r * 14.0 + phase).sin();
                }
            }
            let (depth, finish, base_ao) = if has(ICICLE) {
                (0.36, Vec3::new(1.18, 1.42, 1.56), 0.88)
            } else if has(DRIP) {
                (0.32, Vec3::new(0.62, 0.65, 0.74), 0.78)
            } else if has(STALACTITE) {
                (0.35, Vec3::new(1.32, 1.25, 1.12), 0.84)
            } else {
                deposit *= ((local.y - 0.18) * 12.0).clamp(0.0, 1.0);
                (0.46, Vec3::new(1.26, 1.19, 1.05), 0.82)
            };
            // Subtle darker collar where the cone meets the host rock, brightening toward the tip.
            let collar = (deposit * 3.5).clamp(0.0, 1.0) * (1.0 - deposit).clamp(0.0, 1.0);
            height += depth * deposit;
            color *=
                Vec3::ONE.lerp(finish * ring_shade, deposit) * (1.0 - (1.0 - base_ao) * collar);
        }
        if has(SPIRAL) {
            // Three seed-selected carved ancient motifs so masonry walls never
            // stamp-repeat one identical emblem: square meander, concentric
            // labyrinth, or double-diamond fretwork.
            let mut sp = p;
            if rand(seed, 13) > 0.5 {
                sp.x = -sp.x;
            }
            if rand(seed, 14) > 0.5 {
                sp.y = -sp.y;
            }
            let variant = (rand(seed, 24) * 3.0) as u32;
            let distance = if variant == 1 {
                // Concentric stepped labyrinth frames.
                let ring_a = (sp.abs().max_element() - 0.30).abs();
                let ring_b = (sp.abs().max_element() - 0.15).abs();
                ring_a.min(ring_b)
            } else if variant == 2 {
                // Carved double-diamond fretwork medallion.
                let d_out = (sp.x.abs() + sp.y.abs() - 0.36).abs();
                let d_in = (sp.x.abs() + sp.y.abs() - 0.19).abs();
                d_out.min(d_in)
            } else {
                let stroke = [
                    Vec2::new(-0.32, -0.31),
                    Vec2::new(-0.32, 0.31),
                    Vec2::new(0.31, 0.31),
                    Vec2::new(0.31, -0.27),
                    Vec2::new(-0.14, -0.27),
                    Vec2::new(-0.14, 0.12),
                    Vec2::new(0.10, 0.12),
                    Vec2::new(0.10, -0.08),
                    Vec2::new(0.0, -0.08),
                ];
                stroke
                    .windows(2)
                    .map(|ends| {
                        let closest = sp.clamp(ends[0].min(ends[1]), ends[0].max(ends[1]));
                        sp.distance(closest)
                    })
                    .fold(f32::INFINITY, f32::min)
            };
            let groove = (1.0 - distance / 0.068).clamp(0.0, 1.0);
            let lip = (1.0 - (distance - 0.082).abs() / 0.036).clamp(0.0, 1.0);
            height += 0.014 * lip - 0.078 * groove;
            color *= (1.0 + 0.12 * lip) * (1.0 - 0.52 * groove);
        }
        if has(PANEL) || has(COFFER) || has(INCISED) {
            let panel_variant = if has(PANEL) {
                (rand(seed, 25) * 3.0) as u32
            } else {
                0
            };
            if has(PANEL) && panel_variant == 1 {
                // Twin recessed vertical fluted lancet panels.
                let twin_x = (p.x.abs() - 0.16).abs();
                let edge = (twin_x * 2.1).max(p.y.abs() * 0.92);
                let border = (1.0 - (edge - 0.27).abs() / 0.055).max(0.0);
                let recess = ((0.28 - edge) * 10.0).clamp(0.0, 1.0);
                height -= 0.064 * recess;
                color *= (1.0 - border * 0.42) * (1.0 - 0.12 * recess);
            } else if has(PANEL) && panel_variant == 2 {
                // Framed rectangular plaque enclosing a raised inner diamond boss.
                let edge = p.abs().max_element();
                let border = (1.0 - (edge - 0.31).abs() / 0.052).max(0.0);
                let recess = ((0.32 - edge) * 11.0).clamp(0.0, 1.0);
                let boss = ((0.22 - (p.x.abs() + p.y.abs())) * 10.0).clamp(0.0, 1.0);
                height += 0.022 * boss - 0.060 * recess;
                color *= (1.0 + 0.14 * boss) * (1.0 - border * 0.44) * (1.0 - 0.10 * recess);
            } else {
                let aspect = if has(PANEL) {
                    if rand(seed, 15) > 0.5 {
                        Vec2::new(1.32, 0.88)
                    } else {
                        Vec2::new(1.08, 1.02)
                    }
                } else {
                    Vec2::ONE
                };
                let edge = (p * aspect).abs().max_element();
                let border = (1.0 - (edge - 0.31).abs() / 0.052).max(0.0);
                let outer_lip = (1.0 - (edge - 0.375).abs() / 0.035).max(0.0);
                let inner_step = (1.0 - (edge - 0.21).abs() / 0.035).max(0.0);
                if has(INCISED) {
                    // Four seed-selected carved floor slab motifs so adjacent tiles
                    // never stamp-repeat one identical square border.
                    let incised_variant = (rand(seed, 23) * 4.0) as u32;
                    if incised_variant == 1 {
                        // Axis-aligned recessed cross-inlay / corner-medallion slab
                        // (purely orthogonal strokes so the 12-sample grid stays crisp).
                        let arm_x = (p.x.abs() - 0.14).max(p.y.abs() - 0.34);
                        let arm_y = (p.y.abs() - 0.14).max(p.x.abs() - 0.34);
                        let cross_d = arm_x.min(arm_y);
                        let groove = (1.0 - cross_d.abs() / 0.052).max(0.0);
                        let lip = (1.0 - (cross_d - 0.062).abs() / 0.036).max(0.0);
                        height += 0.008 * lip - 0.026 * groove;
                        color *= (1.0 + 0.11 * lip) * (1.0 - groove * 0.42);
                    } else if incised_variant == 2 {
                        // Double-framed border with subtle inner step.
                        let dbl = border.max(inner_step * 0.85);
                        height += 0.009 * outer_lip - 0.028 * dbl;
                        color *= (1.0 + 0.10 * outer_lip) * (1.0 - dbl * 0.42);
                    } else if incised_variant == 3 {
                        // Subtle weathered slab with corner-notched outer groove.
                        let corner_mask = (p.x.abs().min(p.y.abs()) * 6.0).clamp(0.0, 1.0);
                        let g = border * (0.45 + 0.55 * corner_mask);
                        height += 0.006 * outer_lip - 0.022 * g;
                        color *= (1.0 + 0.08 * outer_lip) * (1.0 - g * 0.36);
                    } else {
                        height += 0.008 * outer_lip - 0.030 * border;
                        color *= (1.0 + 0.10 * outer_lip) * (1.0 - border * 0.46);
                    }
                } else {
                    let recess = ((0.33 - edge) * 12.0).clamp(0.0, 1.0);
                    let inner_recess = ((0.22 - edge) * 14.0).clamp(0.0, 1.0);
                    height += 0.014 * outer_lip - 0.062 * recess - 0.022 * inner_recess;
                    color *= (1.0 + 0.12 * outer_lip)
                        * (1.0 - border * 0.46)
                        * (1.0 - inner_step * 0.20)
                        * (1.0 - 0.10 * recess);
                }
            }
        }
        if has(COLUMNS) {
            // Broad prismatic basalt columns with flat front facets, dark
            // vertical joints, and staggered stepped fracture ledges.
            let freq = 2.5 + rand(seed, 16) * 0.7;
            let col_coord = p.x * freq + 0.06 * p.y + phase;
            let col_idx = col_coord.floor() as i32;
            let column = col_coord.rem_euclid(1.0);
            let col_seed = seed.wrapping_add((col_idx as u64).wrapping_mul(0x9e37_79b9));
            // Flat-topped prismatic facet with crisp beveled shoulders.
            let bevel = (column.min(1.0 - column) * 4.8).min(1.0);
            let step_y = (rand(col_seed, 17) - 0.5) * 0.32;
            let shelf = ((p.y - step_y) * 10.0).clamp(-1.0, 1.0) * 0.5 + 0.5;
            let col_height = 0.78 + 0.28 * rand(col_seed, 18) - 0.18 * shelf;
            height += -0.165 + 0.235 * bevel * col_height;
            let col_tone = 0.90 + 0.20 * rand(col_seed, 19);
            color *= (0.56 + 0.48 * bevel) * col_tone;
        }
        if has(ROPY) {
            // Organic domain-warped pahoehoe lava folds with per-cell flow
            // direction so volcanic floors swirl rather than stripe uniformly.
            let ang = rand(seed, 19) * std::f32::consts::TAU;
            let (s, c) = ang.sin_cos();
            let rp = Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c);
            let freq = 14.0 + rand(seed, 20) * 7.0;
            let bend = 2.4 + rand(seed, 21) * 1.6;
            let curl_a = (rp.y * freq + bend * (rp.x * 3.8 + phase).sin()).cos();
            let curl_b = (rp.y * (freq * 0.62) - 1.9 * (rp.x * 5.2 - phase * 1.3).cos()).sin();
            let ridge = (0.5 + 0.5 * (curl_a * 0.68 + curl_b * 0.32)).powf(1.45);
            height += 0.019 * ridge;
            color *= 0.84 + 0.24 * ridge;
        }
        if has(STAIN) {
            // Multi-streak oxidized iron-sienna mineral drip trails.
            let s1 = (1.0 - (p.x * 1.9 + 0.22 * (p.y * 6.5 + phase).sin()).abs() * 3.2).max(0.0);
            let s2 = (1.0
                - ((p.x - 0.24 * (rand(seed, 22) - 0.5)) * 2.6
                    + 0.18 * (p.y * 9.0 + phase * 1.4).cos())
                .abs()
                    * 3.8)
                .max(0.0);
            let streak = (s1 + s2 * 0.7).min(1.0);
            color *= Vec3::ONE.lerp(Vec3::new(2.15, 0.86, 0.42), streak * 0.9);
        }
        if has(ASH) {
            let drift = (p.x * 0.9 - p.y * 1.1 + (p.y * 4.2 + phase).sin() * 0.22) * 2.8;
            let powder = drift.clamp(0.0, 1.0) * (0.72 + 0.28 * (p.x * 9.0 + phase).cos());
            color *= Vec3::ONE.lerp(Vec3::new(1.65, 1.63, 1.54), powder.clamp(0.0, 1.0));
        }
        if has(STAR_LOZENGE) {
            // Threshold loading-screen pier emblem: bold carved diamond
            // lozenge framing a raised four-pointed star boss, sized cleanly
            // for the 12-sample relief grid without diagonal stair-stepping.
            let d_loz = p.x.abs() * 1.18 + p.y.abs() * 0.86;
            let outer_groove = (1.0 - (d_loz - 0.34).abs() / 0.078).clamp(0.0, 1.0);
            let outer_lip = (1.0 - (d_loz - 0.42).abs() / 0.065).clamp(0.0, 1.0);
            let inside_loz = ((0.32 - d_loz) * 8.0).clamp(0.0, 1.0);
            // Smooth four-pointed star boss centered inside the recessed lozenge.
            let star_r = (p.x.abs() * 1.20).powf(0.72) + (p.y.abs() * 0.90).powf(0.72);
            let star_body = ((0.35 - star_r) * 7.5).clamp(0.0, 1.0) * inside_loz;
            let recess = inside_loz * (1.0 - star_body * 0.9);
            height += 0.018 * outer_lip + 0.026 * star_body - 0.070 * outer_groove - 0.044 * recess;
            let highlight = 1.0 + 0.16 * outer_lip + 0.24 * star_body;
            let shadow = (1.0 - 0.48 * outer_groove) * (1.0 - 0.26 * recess);
            color *= Vec3::new(1.04, 1.00, 0.94) * highlight * shadow;
        }
        if has(NICHE) {
            // Deeply recessed arched sentinel alcove framed by pilasters and a
            // stepped plinth, with a carved hooded figure holding a vertical
            // blade in bas-relief.
            let arch_center = Vec2::new(0.0, 0.10);
            let arch_r = 0.24;
            let in_rect = p.x.abs() < arch_r && p.y > -0.32 && p.y <= arch_center.y;
            let in_arch = p.y > arch_center.y && p.distance(arch_center) < arch_r;
            let dist_wall = if p.y <= arch_center.y {
                (arch_r - p.x.abs()).min(p.y + 0.32)
            } else {
                arch_r - p.distance(arch_center)
            };
            let inside = if in_rect || in_arch {
                (dist_wall * 9.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // Framing pilasters and top/bottom architectural moldings.
            let pilaster = (1.0 - ((p.x.abs() - 0.31).abs() / 0.085)).clamp(0.0, 1.0)
                * ((0.38 - p.y.abs()) * 9.0).clamp(0.0, 1.0);
            let plinth = (1.0 - ((p.y + 0.36).abs() / 0.070)).clamp(0.0, 1.0)
                * ((0.39 - p.x.abs()) * 9.0).clamp(0.0, 1.0);
            let lintel = (1.0 - ((p.y - 0.37).abs() / 0.070)).clamp(0.0, 1.0)
                * ((0.39 - p.x.abs()) * 9.0).clamp(0.0, 1.0);
            let frame = pilaster.max(plinth).max(lintel);
            // Carved hooded sentinel silhouette or empty relic shelf inside alcove.
            let empty_alcove = rand(seed, 26) > 0.65;
            let statue = if empty_alcove {
                let shelf = (1.0 - ((p.y + 0.16).abs() / 0.055)).clamp(0.0, 1.0) * inside;
                shelf * 0.75
            } else {
                let hood_w = ((0.25 - p.y) * 0.58).clamp(0.0, 0.12);
                let hood = (1.0 - p.x.abs() / (hood_w + 0.03)).clamp(0.0, 1.0)
                    * ((p.y - 0.08) * 10.0).clamp(0.0, 1.0)
                    * ((0.26 - p.y) * 10.0).clamp(0.0, 1.0);
                let cloak_w = 0.13 + ((-p.y) * 0.08).clamp(0.0, 0.04);
                let cloak = (1.0 - p.x.abs() / cloak_w).clamp(0.0, 1.0)
                    * ((0.10 - p.y) * 9.0).clamp(0.0, 1.0)
                    * ((p.y + 0.30) * 10.0).clamp(0.0, 1.0);
                let sword = (1.0 - p.x.abs() / 0.045).clamp(0.0, 1.0)
                    * ((0.06 - p.y) * 10.0).clamp(0.0, 1.0)
                    * ((p.y + 0.29) * 10.0).clamp(0.0, 1.0);
                (hood.max(cloak * 0.85) + sword * 0.30).min(1.0) * inside
            };
            height += 0.024 * frame - 0.095 * inside + 0.058 * statue;
            let shade = (1.0 + 0.14 * frame) * (1.0 - 0.44 * inside + 0.34 * statue);
            color *= Vec3::splat(shade);
        }
        if has(STRATA_LEDGE) {
            // Horizontal wind-carved sandstone sedimentary ledges with undercut shadows.
            let freq = 9.0 + rand(seed, 27) * 5.0;
            let wave = (p.y * freq + 0.9 * (p.x * 3.0 + phase).sin()).sin();
            let ledge = (0.5 + 0.5 * wave).powf(0.7);
            let undercut = (0.5 - 0.5 * wave).powf(1.8);
            height += -0.11 + 0.20 * ledge;
            color *= Vec3::new(0.76, 0.62, 0.54).lerp(Vec3::new(1.18, 1.06, 0.90), ledge)
                * (1.0 - 0.22 * undercut);
        }
        if has(ROOTS) {
            // Gnarled branching root tendrils creeping across mossy crypt walls.
            let r1 = (1.0 - (p.x + 0.18 * (p.y * 5.2 + phase).sin()).abs() / 0.065).clamp(0.0, 1.0);
            let r2 = (1.0 - (p.x - 0.16 + 0.14 * (p.y * 7.4 + phase * 1.6).cos()).abs() / 0.048)
                .clamp(0.0, 1.0)
                * ((0.20 - p.y) * 5.0).clamp(0.0, 1.0);
            let tendril = r1.max(r2 * 0.85);
            height += 0.055 * tendril;
            color *= Vec3::ONE.lerp(Vec3::new(0.68, 0.54, 0.38), tendril);
        }
        if has(RIVETS) {
            // Two industrial forged-iron wall plate variants: beveled 4-rivet
            // armor plate or bolted horizontal louver vent panel.
            let edge = p.abs().max_element();
            let frame = (1.0 - (edge - 0.33).abs() / 0.055).clamp(0.0, 1.0);
            let recess = ((0.30 - edge) * 10.0).clamp(0.0, 1.0);
            let corner = (p.abs() - Vec2::splat(0.24)).length();
            let boss = (1.0 - corner / 0.075).clamp(0.0, 1.0);
            if rand(seed, 35) > 0.55 {
                let slat = ((p.y * 22.0).sin() * 0.5 + 0.5).powf(1.5) * recess;
                height += 0.022 * frame + 0.036 * boss - 0.042 * recess + 0.024 * slat;
                color *= (1.0 + 0.14 * frame + 0.22 * boss) * (0.80 + 0.26 * slat);
            } else {
                height += 0.022 * frame + 0.042 * boss - 0.036 * recess;
                color *= (1.0 + 0.14 * frame + 0.24 * boss) * (1.0 - 0.16 * recess);
            }
        }
        if has(GRATE) {
            // Two forged-iron floor grating variants: cross-hatched or slotted trench.
            let edge = p.abs().max_element();
            let frame = (1.0 - (edge - 0.36).abs() / 0.045).clamp(0.0, 1.0);
            let inside = ((0.34 - edge) * 12.0).clamp(0.0, 1.0);
            let slot = if rand(seed, 36) > 0.5 {
                let bars = ((p.x * 20.0).cos()).abs();
                (1.0 - bars).clamp(0.0, 1.0) * inside
            } else {
                let bar_x = ((p.x * 16.0).cos()).abs();
                let bar_y = ((p.y * 16.0).cos()).abs();
                (1.0 - bar_x.max(bar_y)).clamp(0.0, 1.0) * inside
            };
            height += 0.008 * frame - 0.019 * slot;
            color *= (1.0 + 0.12 * frame) * (1.0 - 0.64 * slot);
        }
        if has(GROWTH) {
            // Organic multi-lobe creeping moss & lichen mats hugging edges and
            // joints rather than stamping a centered green polka-dot circle.
            let mut mat = 0.0f32;
            for k in 0..3u32 {
                let cx = (rand(seed, 28 + k * 2) - 0.5) * 0.58;
                let cy = (rand(seed, 29 + k * 2) - 0.5) * 0.58;
                let rad = 0.15 + rand(seed, 37 + k) * 0.13;
                let d = (p - Vec2::new(cx, cy)).length();
                let warp = 0.055
                    * (p.x * 11.0 + phase + k as f32).sin()
                    * (p.y * 10.0 - phase * 0.7).cos();
                let lobe = ((rad - d + warp) * 7.5).clamp(0.0, 1.0);
                mat = mat.max(lobe);
            }
            let hue_t = rand(seed, 41);
            let moss_tint = Vec3::new(0.46, 0.76, 0.36).lerp(Vec3::new(0.32, 0.64, 0.34), hue_t);
            height += 0.015 * mat;
            color *= Vec3::ONE.lerp(moss_tint, mat * 0.74);
        }
        if has(FROST) {
            let drift =
                ((p.x * 0.8 + p.y * 1.1 + (p.x * 5.0 + phase).sin() * 0.22) * 2.6).clamp(0.0, 1.0);
            color *= Vec3::ONE.lerp(Vec3::new(1.32, 1.48, 1.62), drift * 0.78);
        }
        if has(SAND_DRIFT) {
            let ripple = (p.x * 18.0 + p.y * 10.0 + phase).sin() * 0.5 + 0.5;
            let dune = ((0.42 - p.y + 0.12 * (p.x * 4.0 + phase).sin()) * 2.5).clamp(0.0, 1.0);
            height += 0.014 * dune * (0.65 + 0.35 * ripple);
            color *= Vec3::ONE.lerp(Vec3::new(1.36, 1.18, 0.92), dune * 0.72);
        }
        if has(BEAMS) {
            // Heavy timber mine shoring: vertical posts flanking the wall face
            // plus a top cross-beam and iron-banded joint, standing proud of the cut rock.
            let (post, cross) = timber_profile(p);
            let beam = post.max(cross);
            let grain = 0.88 + 0.16 * (p.y * 28.0 + p.x * 6.0 + phase).sin();
            height += 0.068 * beam;
            let timber = Vec3::new(0.86, 0.54, 0.28) * grain;
            color = color.lerp(timber, beam * 0.90);
        }
        if has(TOOL) {
            // Shallow diagonal pickaxe/chisel grooves cut across excavated rock.
            let diag = ((p.x * 14.0 + p.y * 9.0 + phase).sin()).abs();
            let nick = (1.0 - diag * 3.5).clamp(0.0, 1.0)
                * ((0.38 - p.abs().max_element()) * 8.0).clamp(0.0, 1.0);
            height -= 0.016 * nick;
            color *= 1.0 + 0.12 * nick;
        }
        if has(SCATTER) {
            // Fine loose gravel and stone chips on mine/warren floors.
            let grit =
                ((p.x * 23.0 + phase).sin() * (p.y * 21.0 - phase).cos() * 0.5 + 0.5).powf(3.0);
            height += 0.010 * grit;
            color *= 1.0 - 0.14 * grit;
        }
        if has(RUBBLE) {
            // Low scattered angular cobbles and broken rock chunks (never stalagmites).
            let mut lump = 0.0f32;
            for k in 0..4u32 {
                let cx = (rand(seed, 30 + k * 2) - 0.5) * 0.56;
                let cy = (rand(seed, 31 + k * 2) - 0.5) * 0.56;
                let r = 0.08 + rand(seed, 40 + k) * 0.06;
                let d = (p - Vec2::new(cx, cy)).length();
                let chunk = (1.0 - d / r).clamp(0.0, 1.0).powf(0.65);
                lump = lump.max(chunk);
            }
            height += 0.024 * lump;
            color *= 0.86 + 0.24 * lump;
        }
        (height, color)
    }
}
