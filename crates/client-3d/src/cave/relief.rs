//! Mesh the marks on one disclosed face into the cave skin itself. Every
//! detail inherits the rock's visibility, cutaway, shadow pass and material.
use super::{rand, Builder, N};
use bevy::prelude::{Vec2, Vec3};

const FLOWSTONE: u16 = 1;
const BANDS: u16 = 1 << 1;
const STALAGMITE: u16 = 1 << 2;
const STALACTITE: u16 = 1 << 3;
const SPIRAL: u16 = 1 << 4;
const PANEL: u16 = 1 << 5;
const INCISED: u16 = 1 << 6;
const COFFER: u16 = 1 << 7;
const COLUMNS: u16 = 1 << 8;
const DRIP: u16 = 1 << 9;
const ROPY: u16 = 1 << 10;
const STAIN: u16 = 1 << 11;
const ASH: u16 = 1 << 12;

const PATTERNS: &[(&str, u16)] = &[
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
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FaceMarks(u16);

impl FaceMarks {
    pub(super) fn add(&mut self, token: &str) {
        if let Some(bits) = tor_client_common::atmosphere::lookup_dotted(PATTERNS, token) {
            self.0 |= bits;
        }
    }

    pub(super) fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(super) fn has_stalagmite(self) -> bool {
        self.0 & STALAGMITE != 0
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
        dim: Vec3,
        normal: Vec3,
        up_uv: Vec2,
        seed: u64,
        clearance: f32,
    ) {
        // Stains and ash only recolor the original vertices. Thin mineral
        // bands get one extra sample between them. Only a physical relief
        // needs the full interior grid.
        let step = if self.0 & !(STAIN | ASH | BANDS) != 0 {
            4
        } else if self.0 & BANDS != 0 {
            2
        } else {
            1
        };
        let side = N as usize * step;
        const CAPACITY: usize = N as usize * 4 + 1;
        let phase = rand(seed, 0) * std::f32::consts::TAU;
        let offset = Vec2::new(rand(seed, 1) - 0.5, rand(seed, 2) - 0.5) * 0.14;
        let right_uv = Vec2::new(up_uv.y, -up_uv.x);
        let mut vertices = [[(Vec3::ZERO, Vec3::ZERO); CAPACITY]; CAPACITY];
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
                if edge_i || edge_j {
                    *vertex = (p, dim * light);
                } else {
                    let uv = Vec2::new(i as f32, j as f32) / side as f32 - Vec2::splat(0.5);
                    let rim = ((0.5 - uv.abs().max_element()) * 8.0).clamp(0.0, 1.0);
                    let local = Vec2::new(uv.dot(right_uv), uv.dot(up_uv));
                    let (height, color) = self.profile(local, offset, phase);
                    *vertex = (
                        p + normal * (height.clamp(-0.19, clearance) * rim),
                        dim * light * Vec3::ONE.lerp(color, rim),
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
                    out.tri_colored(indices.map(|k| quad[k].0), indices.map(|k| quad[k].1));
                }
            }
        }
    }

    fn profile(self, local: Vec2, offset: Vec2, phase: f32) -> (f32, Vec3) {
        let p = local + offset;
        let mut height = 0.0;
        let mut color = Vec3::ONE;
        let has = |mark| self.0 & mark != 0;
        // Across-axis lobes hang together in a sheet of calcite; the lower
        // edge breaks into individually tapering folds.
        if has(FLOWSTONE) {
            let fold = (p.x * 23.0 + 1.1 * p.y + phase).cos();
            let curtain = ((p.y + 0.28 + 0.14 * fold) * 4.0).clamp(0.0, 1.0);
            height += curtain * (-0.145 + 0.23 * (0.5 + 0.5 * fold).powi(2));
            color *= Vec3::ONE.lerp(Vec3::new(1.22, 1.18, 1.05), curtain);
        }
        if has(BANDS) {
            let veins = (p.y * 28.0 + 1.8 * (p.x * 3.0 + phase).sin()).cos();
            color *= Vec3::ONE.lerp(Vec3::new(1.47, 1.42, 1.24), veins.max(0.0).powi(3));
        }
        if has(STALAGMITE) || has(STALACTITE) || has(DRIP) {
            // The group grows from one side of the face, leaving room between
            // its base and the opposite edge. Each lobe tapers to a single tip.
            let mut deposit = 0.0_f32;
            for (x, y, radius, amplitude) in [
                (-0.23, 0.31, 0.19, 1.0),
                (0.04, 0.34, 0.13, 0.69),
                (0.25, 0.27, 0.15, 0.52),
            ] {
                let delta = p - Vec2::new(x, y);
                let r = if has(DRIP) {
                    (delta * Vec2::new(1.55, 0.72)).length()
                } else {
                    delta.length()
                };
                let lobe = (1.0 - r / radius).max(0.0);
                deposit = deposit.max(lobe * amplitude);
            }
            let (depth, finish) = if has(DRIP) {
                (0.32, Vec3::new(0.68, 0.70, 0.78))
            } else if has(STALACTITE) {
                (0.34, Vec3::new(1.33, 1.27, 1.16))
            } else {
                deposit *= ((local.y - 0.18) * 12.0).clamp(0.0, 1.0);
                (0.46, Vec3::new(1.25, 1.20, 1.08))
            };
            height += depth * deposit;
            color *= Vec3::ONE.lerp(finish, deposit);
        }
        if has(SPIRAL) {
            // The masonry reference uses a square meander carved back into
            // the block. A continuous trench reads at the camera's play scale.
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
            let distance = stroke
                .windows(2)
                .map(|ends| {
                    let closest = p.clamp(ends[0].min(ends[1]), ends[0].max(ends[1]));
                    p.distance(closest)
                })
                .fold(f32::INFINITY, f32::min);
            let groove = (1.0 - distance / 0.065).clamp(0.0, 1.0);
            height -= 0.072 * groove;
            color *= 1.0 - 0.48 * groove;
        }
        if has(PANEL) || has(COFFER) || has(INCISED) {
            let edge = if has(PANEL) {
                (p * Vec2::new(1.30, 0.90)).abs().max_element()
            } else {
                p.abs().max_element()
            };
            let border = (1.0 - (edge - 0.31).abs() / 0.052).max(0.0);
            height -= if has(INCISED) {
                0.026 * border
            } else {
                0.070 * ((0.33 - edge) * 12.0).clamp(0.0, 1.0)
            };
            color *= 1.0 - border * 0.43;
        }
        if has(COLUMNS) {
            let column = (p.x * 3.8 + 0.08 * p.y + phase).rem_euclid(1.0);
            let bevel = (column.min(1.0 - column) * 4.0).min(1.0);
            height += -0.17 + 0.23 * bevel;
            color *= 0.66 + 0.39 * bevel;
        }
        if has(ROPY) {
            let curl = (p.y * 24.0 + 3.7 * (p.x * 3.8 + phase).sin()).cos();
            height += 0.020 * (0.5 + 0.5 * curl).powi(2);
            color *= 0.88 + 0.17 * curl;
        }
        if has(STAIN) {
            let streak =
                (1.0 - (p.x * 1.85 + 0.24 * (p.y * 6.5 + phase).sin()).abs() * 3.0).max(0.0);
            color *= Vec3::ONE.lerp(Vec3::new(2.2, 0.90, 0.48), streak);
        }
        if has(ASH) {
            let powder = ((p.x - p.y + (p.y * 4.0 + phase).sin() * 0.18) * 3.0).clamp(0.0, 1.0);
            color *= Vec3::ONE.lerp(Vec3::new(1.70, 1.68, 1.57), powder);
        }
        (height, color)
    }
}
