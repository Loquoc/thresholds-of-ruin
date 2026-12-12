//! Biome-appropriate secret doors and multi-cell overlapping staircases.
//!
//! Secret doors blend into their surrounding biome's rock, masonry, ironwork,
//! or timber while retaining a subtle seam and discreet release mechanism once
//! discovered. Staircases are not confined to a single 5'×5' (`1.0 × 1.0`)
//! cell: their lower entry steps, landing aprons, rock buttresses, and curbs
//! extend gracefully into surrounding open cells (`z` up to `+0.82`, `x` up to
//! `±0.68`) and are oriented by the scene toward open approaches.

use super::{rand, Accent, Parts, BRONZE, IRON, WOOD};
use crate::cave::CaveSurface;
use bevy::prelude::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
struct BiomePalette {
    primary: Vec3,
    secondary: Vec3,
    highlight: Vec3,
    up_accent: Accent,
    down_accent: Accent,
}

fn palette(surface: CaveSurface) -> BiomePalette {
    let def = surface.visual_def();
    let (up_accent, down_accent) = match surface {
        CaveSurface::Sculpted
        | CaveSurface::Stone
        | CaveSurface::Ancient
        | CaveSurface::Megalith
        | CaveSurface::Granite => (Accent::Teal, Accent::Abyss),
        CaveSurface::Watercourse
        | CaveSurface::Limestone
        | CaveSurface::Fungal
        | CaveSurface::Sewer => (Accent::Teal, Accent::Teal),
        CaveSurface::Sinter | CaveSurface::Basalt => (Accent::Ember, Accent::Ember),
        CaveSurface::Geode | CaveSurface::Threshold | CaveSurface::Obsidian => {
            (Accent::Violet, Accent::Violet)
        }
        CaveSurface::Sandstone
        | CaveSurface::Metal
        | CaveSurface::Wood
        | CaveSurface::Rootwork
        | CaveSurface::Talus
        | CaveSurface::MineRock
        | CaveSurface::Earth
        | CaveSurface::Catacomb => (Accent::Amber, Accent::Amber),
        CaveSurface::Ice => (Accent::Travel, Accent::Travel),
        CaveSurface::GreyMist => (Accent::White, Accent::Abyss),
    };
    BiomePalette {
        primary: def.prop_primary,
        secondary: def.prop_secondary,
        highlight: def.prop_highlight,
        up_accent,
        down_accent,
    }
}

/// Biome-matched recessed floor plate for a discovered trap mechanism.
pub(super) fn add_trap_plate(p: &mut Parts, surface: CaveSurface) {
    let pal = palette(surface);
    match surface {
        CaveSurface::Metal => {
            p.metal.cuboid(
                Vec3::Y * 0.012,
                Vec3::new(0.30, 0.012, 0.30),
                Quat::IDENTITY,
                pal.primary,
            );
            for (x, z) in [(-0.24, -0.24), (0.24, -0.24), (-0.24, 0.24), (0.24, 0.24)] {
                p.metal
                    .blob(Vec3::new(x, 0.024, z), Vec3::splat(0.014), 0, 0.0, IRON);
            }
        }
        CaveSurface::Wood | CaveSurface::MineRock | CaveSurface::Earth => {
            p.wood.cuboid(
                Vec3::Y * 0.012,
                Vec3::new(0.30, 0.012, 0.30),
                Quat::IDENTITY,
                pal.primary,
            );
        }
        CaveSurface::Ice => {
            p.glass.cuboid(
                Vec3::Y * 0.012,
                Vec3::new(0.30, 0.012, 0.30),
                Quat::IDENTITY,
                pal.primary,
            );
        }
        _ => {
            p.stone.cuboid(
                Vec3::Y * 0.012,
                Vec3::new(0.30, 0.012, 0.30),
                Quat::IDENTITY,
                pal.primary * 0.88,
            );
            p.stone.cuboid(
                Vec3::Y * 0.018,
                Vec3::new(0.24, 0.008, 0.24),
                Quat::IDENTITY,
                pal.secondary,
            );
        }
    }
}

/// Accent light color for an ascending staircase in the given biome.
pub(crate) fn stair_up_light_color(surface: CaveSurface) -> Color {
    palette(surface).up_accent.light()
}

/// Accent light color for a descending stairwell in the given biome.
pub(crate) fn stair_down_light_color(surface: CaveSurface) -> Color {
    palette(surface).down_accent.light()
}

/// Accent light color for an ordinary doorway sconce in the given biome.
pub(crate) fn door_light_color(surface: CaveSurface) -> Color {
    door_sconce_accent(surface).light()
}

fn door_sconce_accent(surface: CaveSurface) -> Accent {
    match surface {
        CaveSurface::Basalt => Accent::Ember,
        CaveSurface::Ice => Accent::Travel,
        CaveSurface::Threshold => Accent::Violet,
        CaveSurface::Granite => Accent::Teal,
        CaveSurface::GreyMist => Accent::White,
        _ => Accent::Amber,
    }
}

/// A biome-appropriate ordinary doorway two cells high, with a biome-matched
/// sconce lamp on its lintel. The opening spans the model's X axis.
pub(super) fn door_frame(surface: CaveSurface) -> Parts {
    let pal = palette(surface);
    let mut p = Parts {
        accent: Some(door_sconce_accent(surface)),
        ..default()
    };
    match surface {
        CaveSurface::Metal => {
            // Heavy riveted steel bulkhead arch with corner gussets & caged industrial lamp.
            for side in [-1.0f32, 1.0] {
                p.metal.cuboid(
                    Vec3::new(side * 0.47, 1.0, 0.0),
                    Vec3::new(0.07, 1.0, 0.18),
                    Quat::IDENTITY,
                    pal.primary,
                );
                // Corner gusset bracket at top of jamb.
                p.metal.cuboid(
                    Vec3::new(side * 0.39, 1.88, 0.0),
                    Vec3::new(0.06, 0.09, 0.16),
                    Quat::from_rotation_z(side * 0.55),
                    pal.secondary,
                );
                for k in 0..6 {
                    let y = 0.22 + k as f32 * 0.32;
                    for z in [-0.185, 0.185] {
                        p.metal.blob(
                            Vec3::new(side * 0.46, y, z),
                            Vec3::splat(0.015),
                            0,
                            0.0,
                            IRON,
                        );
                    }
                }
            }
            p.metal.cuboid(
                Vec3::new(0.0, 2.0, 0.0),
                Vec3::new(0.55, 0.10, 0.19),
                Quat::IDENTITY,
                pal.secondary,
            );
        }
        CaveSurface::Wood | CaveSurface::MineRock | CaveSurface::Earth => {
            // Carpentered heavy timber doorway with molded lintel & corner brackets.
            for side in [-1.0f32, 1.0] {
                p.wood.cuboid(
                    Vec3::new(side * 0.47, 1.0, 0.0),
                    Vec3::new(0.07, 1.0, 0.17),
                    Quat::IDENTITY,
                    pal.secondary,
                );
                p.wood.cuboid(
                    Vec3::new(side * 0.40, 1.86, 0.0),
                    Vec3::new(0.05, 0.08, 0.14),
                    Quat::from_rotation_z(side * 0.6),
                    pal.primary,
                );
            }
            p.wood.cuboid(
                Vec3::new(0.0, 2.0, 0.0),
                Vec3::new(0.56, 0.10, 0.19),
                Quat::IDENTITY,
                pal.primary,
            );
            p.wood.cuboid(
                Vec3::new(0.0, 2.11, 0.0),
                Vec3::new(0.58, 0.03, 0.21),
                Quat::IDENTITY,
                pal.highlight,
            );
        }
        CaveSurface::Ice => {
            // Frost-beveled glacial ice-pillar doorway with icy arch keystone.
            for side in [-1.0f32, 1.0] {
                for k in 0..5 {
                    let y = 0.20 + k as f32 * 0.38;
                    let j = (rand(k as u64 + 7, side.to_bits()) - 0.5) * 0.03;
                    p.glass.cuboid(
                        Vec3::new(side * (0.47 + j), y, 0.0),
                        Vec3::new(0.078 + j.abs(), 0.185, 0.175),
                        Quat::from_rotation_y(j * 1.4),
                        if k % 2 == 0 {
                            pal.primary
                        } else {
                            pal.secondary
                        },
                    );
                }
            }
            for k in -2..=2i32 {
                let x = k as f32 * 0.22;
                let half = if k == 0 {
                    Vec3::new(0.11, 0.14, 0.20)
                } else {
                    Vec3::new(0.10, 0.095, 0.18)
                };
                p.glass.cuboid(
                    Vec3::new(x, 2.0, 0.0),
                    half,
                    Quat::IDENTITY,
                    if k == 0 { pal.highlight } else { pal.primary },
                );
            }
        }
        CaveSurface::Basalt => {
            // Columnar dark volcanic basalt jambs & fractured lintel.
            for side in [-1.0f32, 1.0] {
                for k in 0..5 {
                    let y = 0.20 + k as f32 * 0.38;
                    let j = (rand(k as u64 + 13, side.to_bits()) - 0.5) * 0.025;
                    p.stone.prism(
                        Vec3::new(side * (0.47 + j), y - 0.19, 0.0),
                        Vec3::new(side * (0.47 - j), y + 0.19, 0.0),
                        0.12,
                        0.115,
                        6,
                        if k % 2 == 0 {
                            pal.primary
                        } else {
                            pal.secondary
                        },
                        0.0,
                    );
                }
            }
            for k in -2..=2i32 {
                let x = k as f32 * 0.22;
                p.stone.cuboid(
                    Vec3::new(x, 2.0, 0.0),
                    if k == 0 {
                        Vec3::new(0.11, 0.13, 0.20)
                    } else {
                        Vec3::new(0.105, 0.095, 0.18)
                    },
                    Quat::IDENTITY,
                    if k == 0 { pal.highlight } else { pal.primary },
                );
            }
        }
        _ => {
            // Biome-tinted carved stone arch (Limestone, Sandstone, Ancient, Threshold, Granite, Stone, Sculpted, GreyMist).
            for side in [-1.0f32, 1.0] {
                for k in 0..5 {
                    let y = 0.2 + k as f32 * 0.38;
                    let jitter = rand(k as u64 + 7, side.to_bits()) * 0.028;
                    let shade = if k % 2 == 0 {
                        pal.primary
                    } else {
                        pal.secondary
                    };
                    p.stone.cuboid(
                        Vec3::new(side * (0.47 + jitter), y, 0.0),
                        Vec3::new(0.072 + jitter, 0.18, 0.175),
                        Quat::from_rotation_y(jitter),
                        shade,
                    );
                }
            }
            for k in -2..=2i32 {
                let x = k as f32 * 0.22;
                let (half, color) = if k == 0 {
                    (Vec3::new(0.105, 0.135, 0.205), pal.highlight)
                } else {
                    (
                        Vec3::new(0.10, 0.09, 0.18),
                        if k % 2 == 0 {
                            pal.primary
                        } else {
                            pal.secondary
                        },
                    )
                };
                p.stone
                    .cuboid(Vec3::new(x, 2.0, 0.0), half, Quat::IDENTITY, color);
            }
            if surface == CaveSurface::Granite {
                for (x, y, z) in [(-0.44, 1.86, 0.18), (0.36, 2.09, 0.15), (0.46, 0.45, -0.17)] {
                    p.matte.blob(
                        Vec3::new(x, y, z),
                        Vec3::new(0.07, 0.045, 0.045),
                        2,
                        0.2,
                        pal.highlight,
                    );
                }
            } else if surface == CaveSurface::Threshold {
                // Subtle carved diamond keystone relief on threshold ruin arches.
                p.stone.cuboid(
                    Vec3::new(0.0, 2.0, 0.21),
                    Vec3::new(0.065, 0.065, 0.02),
                    Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
                    pal.highlight,
                );
            }
        }
    }
    // Lintel sconce bracket & glowing lantern crystal/flame.
    p.metal.cuboid(
        Vec3::new(0.0, 1.84, 0.2),
        Vec3::new(0.015, 0.05, 0.04),
        Quat::IDENTITY,
        IRON,
    );
    p.glow.blob(
        Vec3::new(0.0, 1.77, 0.24),
        Vec3::new(0.036, 0.052, 0.036),
        3,
        0.05,
        Vec3::ONE,
    );
    p
}

/// A biome-appropriate swinging door leaf, hinged at its origin (`x = 0..0.82`).
pub(super) fn door_leaf(surface: CaveSurface) -> Parts {
    let pal = palette(surface);
    let mut p = Parts::default();
    match surface {
        CaveSurface::Metal => {
            // Heavy riveted steel bulkhead door with brushed-steel trim & bronze wheel pull.
            p.metal.cuboid(
                Vec3::new(0.42, 0.97, 0.0),
                Vec3::new(0.41, 0.94, 0.042),
                Quat::IDENTITY,
                pal.primary * 1.18,
            );
            for y in [0.30, 0.97, 1.64] {
                p.metal.cuboid(
                    Vec3::new(0.42, y, 0.0),
                    Vec3::new(0.40, 0.04, 0.052),
                    Quat::IDENTITY,
                    IRON,
                );
            }
            for z in [-0.068, 0.068] {
                p.metal.torus(
                    Vec3::new(0.68, 0.95, z),
                    Vec3::Z,
                    0.055,
                    0.010,
                    10,
                    3,
                    BRONZE,
                );
            }
        }
        _ => {
            // Biome-tuned timber door (charred dark oak in basalt/threshold/granite,
            // sun-bleached cedar in sandstone, frost-rimmed timber in glacier, warm oak elsewhere).
            let (wood_a, wood_b, strap, ring) = match surface {
                CaveSurface::Basalt => (
                    Vec3::new(0.24, 0.17, 0.14),
                    Vec3::new(0.18, 0.13, 0.11),
                    IRON * 0.72,
                    BRONZE,
                ),
                CaveSurface::Threshold => (
                    Vec3::new(0.26, 0.22, 0.24),
                    Vec3::new(0.20, 0.17, 0.19),
                    IRON * 0.85,
                    BRONZE,
                ),
                CaveSurface::Granite => (
                    Vec3::new(0.30, 0.24, 0.18),
                    Vec3::new(0.24, 0.19, 0.14),
                    IRON * 0.78,
                    BRONZE,
                ),
                CaveSurface::Sandstone => (
                    Vec3::new(0.58, 0.39, 0.23),
                    Vec3::new(0.48, 0.31, 0.18),
                    BRONZE * 0.85,
                    BRONZE,
                ),
                CaveSurface::Ice => (
                    Vec3::new(0.36, 0.34, 0.36),
                    Vec3::new(0.29, 0.28, 0.31),
                    Vec3::new(0.62, 0.74, 0.84),
                    IRON,
                ),
                _ => (WOOD, WOOD * 0.85, IRON, BRONZE),
            };
            for k in 0..4 {
                let shade = if k % 2 == 0 { wood_a } else { wood_b };
                p.wood.cuboid(
                    Vec3::new(0.11 + k as f32 * 0.205, 0.97, 0.0),
                    Vec3::new(0.1, 0.94, 0.035),
                    Quat::IDENTITY,
                    shade,
                );
            }
            for y in [0.4, 1.5] {
                p.metal.cuboid(
                    Vec3::new(0.42, y, 0.0),
                    Vec3::new(0.41, 0.035, 0.045),
                    Quat::IDENTITY,
                    strap,
                );
                for k in 0..4 {
                    p.metal.blob(
                        Vec3::new(0.11 + k as f32 * 0.205, y, 0.05),
                        Vec3::splat(0.012),
                        0,
                        0.0,
                        strap,
                    );
                }
            }
            for z in [-0.07, 0.07] {
                p.metal
                    .torus(Vec3::new(0.7, 0.95, z), Vec3::Z, 0.045, 0.008, 10, 3, ring);
            }
        }
    }
    p
}

/// A concealed biome-matched doorway reveal with no hanging lantern.
/// The opening spans the model's X axis (`[-0.5, 0.5]`), height `0..2.0`.
pub(super) fn secret_door_frame(surface: CaveSurface) -> Parts {
    let pal = palette(surface);
    let mut p = Parts::default();
    match surface {
        CaveSurface::Metal => {
            // Flush riveted iron bulkhead flange.
            for side in [-1.0f32, 1.0] {
                p.metal.cuboid(
                    Vec3::new(side * 0.47, 1.0, 0.0),
                    Vec3::new(0.055, 1.0, 0.20),
                    Quat::IDENTITY,
                    pal.secondary,
                );
                for k in 0..6 {
                    let y = 0.22 + k as f32 * 0.32;
                    for z in [-0.205, 0.205] {
                        p.metal.blob(
                            Vec3::new(side * 0.46, y, z),
                            Vec3::splat(0.015),
                            0,
                            0.0,
                            IRON,
                        );
                    }
                }
            }
            p.metal.cuboid(
                Vec3::new(0.0, 1.98, 0.0),
                Vec3::new(0.52, 0.065, 0.21),
                Quat::IDENTITY,
                pal.primary,
            );
            p.metal.cuboid(
                Vec3::new(0.0, 0.018, 0.0),
                Vec3::new(0.46, 0.018, 0.20),
                Quat::IDENTITY,
                pal.secondary,
            );
        }
        CaveSurface::Wood | CaveSurface::MineRock | CaveSurface::Earth => {
            // Flush paneled timber casing.
            for side in [-1.0f32, 1.0] {
                p.wood.cuboid(
                    Vec3::new(side * 0.47, 1.0, 0.0),
                    Vec3::new(0.055, 1.0, 0.19),
                    Quat::IDENTITY,
                    pal.secondary,
                );
            }
            p.wood.cuboid(
                Vec3::new(0.0, 1.98, 0.0),
                Vec3::new(0.52, 0.065, 0.20),
                Quat::IDENTITY,
                pal.primary,
            );
            p.wood.cuboid(
                Vec3::new(0.0, 0.015, 0.0),
                Vec3::new(0.46, 0.015, 0.18),
                Quat::IDENTITY,
                pal.secondary,
            );
        }
        CaveSurface::Stone
        | CaveSurface::Ancient
        | CaveSurface::Megalith
        | CaveSurface::Threshold
        | CaveSurface::Granite
        | CaveSurface::GreyMist
        | CaveSurface::Catacomb
        | CaveSurface::Rootwork
        | CaveSurface::Sewer
        | CaveSurface::Obsidian => {
            // Flush coursed ashlar reveal.
            for side in [-1.0f32, 1.0] {
                for k in 0..5 {
                    let y = 0.20 + k as f32 * 0.38;
                    let shade = if k % 2 == 0 {
                        pal.primary
                    } else {
                        pal.secondary
                    };
                    p.stone.cuboid(
                        Vec3::new(side * 0.475, y, 0.0),
                        Vec3::new(0.058, 0.185, 0.205),
                        Quat::IDENTITY,
                        shade,
                    );
                }
            }
            for k in -2..=2 {
                let x = k as f32 * 0.21;
                let shade = if k % 2 == 0 {
                    pal.primary
                } else {
                    pal.secondary
                };
                p.stone.cuboid(
                    Vec3::new(x, 1.98, 0.0),
                    Vec3::new(0.105, 0.075, 0.21),
                    Quat::IDENTITY,
                    shade,
                );
            }
            if surface == CaveSurface::Granite {
                // Moss tufts tucked along the upper reveal seam.
                for (x, y, z) in [(-0.42, 1.88, 0.21), (0.38, 0.18, -0.21), (0.43, 1.55, 0.20)] {
                    p.matte.blob(
                        Vec3::new(x, y, z),
                        Vec3::new(0.06, 0.045, 0.03),
                        2,
                        0.2,
                        pal.highlight,
                    );
                }
            }
        }
        // Natural rock & ice caves: organic faceted jambs and craggy overhanging rock lintel.
        CaveSurface::Sculpted
        | CaveSurface::Geode
        | CaveSurface::Sinter
        | CaveSurface::Watercourse
        | CaveSurface::Talus
        | CaveSurface::Limestone
        | CaveSurface::Fungal
        | CaveSurface::Basalt
        | CaveSurface::Sandstone
        | CaveSurface::Ice => {
            let is_ice = surface == CaveSurface::Ice;
            for side in [-1.0f32, 1.0] {
                for k in 0..5 {
                    let y = 0.20 + k as f32 * 0.38;
                    let j = (rand(k as u64 + 19, side.to_bits()) - 0.5) * 0.04;
                    let shade = if k % 2 == 0 {
                        pal.primary
                    } else if surface == CaveSurface::Sandstone && k == 2 {
                        pal.highlight
                    } else {
                        pal.secondary
                    };
                    let builder = if is_ice { &mut p.glass } else { &mut p.stone };
                    if surface == CaveSurface::Basalt {
                        builder.prism(
                            Vec3::new(side * (0.47 + j), y - 0.20, j * 0.6),
                            Vec3::new(side * (0.47 - j), y + 0.20, -j * 0.5),
                            0.145,
                            0.135,
                            6,
                            shade,
                            0.0,
                        );
                    } else {
                        // Organic faceted rock/ice boulder segments instead of crisp rectangular blocks.
                        builder.blob(
                            Vec3::new(side * (0.47 + j), y, j * 0.5),
                            Vec3::new(0.095 + j.abs(), 0.23, 0.23),
                            2,
                            0.16,
                            shade,
                        );
                    }
                }
            }
            for k in -2..=2i32 {
                let x = k as f32 * 0.21;
                let j = (rand((k + 2) as u64 + 41, 7) - 0.5) * 0.04;
                let shade = if k == 0 { pal.highlight } else { pal.primary };
                let builder = if is_ice { &mut p.glass } else { &mut p.stone };
                builder.blob(
                    Vec3::new(x, 1.98 + j * 0.6, j * 0.4),
                    Vec3::new(0.15, 0.11 + j.abs(), 0.23),
                    2,
                    0.18,
                    shade,
                );
            }
        }
    }
    p
}

/// A pivoting biome-matched secret door leaf, hinged at its origin (`x = 0..0.82`).
/// When closed it reads as a flush wall slab with a subtle seam and discreet release cue.
pub(super) fn secret_door_leaf(surface: CaveSurface) -> Parts {
    let pal = palette(surface);
    let mut p = Parts {
        accent: Some(pal.up_accent),
        ..default()
    };
    match surface {
        CaveSurface::Metal => {
            // Flush riveted iron hatch plate with recessed turn-wheel.
            p.metal.cuboid(
                Vec3::new(0.41, 0.96, 0.0),
                Vec3::new(0.40, 0.94, 0.065),
                Quat::IDENTITY,
                pal.primary,
            );
            // Perimeter seam flange + central rib.
            for y in [0.16, 0.96, 1.76] {
                p.metal.cuboid(
                    Vec3::new(0.41, y, 0.0),
                    Vec3::new(0.39, 0.032, 0.075),
                    Quat::IDENTITY,
                    pal.secondary,
                );
            }
            for z in [-0.085, 0.085] {
                p.metal.torus(
                    Vec3::new(0.68, 0.96, z),
                    Vec3::Z,
                    0.055,
                    0.011,
                    10,
                    3,
                    BRONZE,
                );
            }
            // Subtle warm indicator slit near latch.
            for z in [-0.078, 0.078] {
                p.glow.cuboid(
                    Vec3::new(0.77, 0.96, z),
                    Vec3::new(0.012, 0.045, 0.008),
                    Quat::IDENTITY,
                    Vec3::ONE,
                );
            }
        }
        CaveSurface::Wood | CaveSurface::MineRock | CaveSurface::Earth => {
            // Flush dark oak wainscoting panel with concealed brass catch.
            p.wood.cuboid(
                Vec3::new(0.41, 0.96, 0.0),
                Vec3::new(0.40, 0.94, 0.055),
                Quat::IDENTITY,
                pal.primary,
            );
            for y in [0.52, 1.40] {
                p.wood.cuboid(
                    Vec3::new(0.41, y, 0.0),
                    Vec3::new(0.30, 0.32, 0.068),
                    Quat::IDENTITY,
                    pal.secondary,
                );
            }
            for z in [-0.072, 0.072] {
                p.metal.cuboid(
                    Vec3::new(0.73, 0.96, z),
                    Vec3::new(0.024, 0.055, 0.014),
                    Quat::IDENTITY,
                    BRONZE,
                );
            }
        }
        CaveSurface::Stone
        | CaveSurface::Ancient
        | CaveSurface::Megalith
        | CaveSurface::Threshold
        | CaveSurface::Granite
        | CaveSurface::GreyMist
        | CaveSurface::Catacomb
        | CaveSurface::Rootwork
        | CaveSurface::Sewer
        | CaveSurface::Obsidian => {
            // Pivoting coursed masonry wall-panel (5 courses of staggered blocks).
            for row in 0..5 {
                let y = 0.20 + row as f32 * 0.375;
                let split = if row % 2 == 0 { 0.44 } else { 0.34 };
                let left_w = split * 0.5 - 0.008;
                let right_w = (0.81 - split) * 0.5 - 0.008;
                let s0 = if row % 2 == 0 {
                    pal.primary
                } else {
                    pal.secondary
                };
                let s1 = if row % 2 == 0 {
                    pal.secondary
                } else {
                    pal.primary
                };
                p.stone.cuboid(
                    Vec3::new(left_w + 0.006, y, 0.0),
                    Vec3::new(left_w, 0.175, 0.085),
                    Quat::IDENTITY,
                    s0,
                );
                p.stone.cuboid(
                    Vec3::new(split + right_w + 0.006, y, 0.0),
                    Vec3::new(right_w, 0.175, 0.085),
                    Quat::IDENTITY,
                    s1,
                );
            }
            // Recessed hairline mortar core & discreet flush push-medallion.
            p.stone.cuboid(
                Vec3::new(0.41, 0.96, 0.0),
                Vec3::new(0.39, 0.92, 0.072),
                Quat::IDENTITY,
                pal.secondary * 0.72,
            );
            for z in [-0.095, 0.095] {
                p.metal.cuboid(
                    Vec3::new(0.71, 0.98, z),
                    Vec3::new(0.032, 0.032, 0.012),
                    Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
                    BRONZE,
                );
                p.glow.cuboid(
                    Vec3::new(0.77, 0.98, z),
                    Vec3::new(0.009, 0.05, 0.008),
                    Quat::IDENTITY,
                    Vec3::ONE,
                );
            }
        }
        // Natural rock & ice caves: heavy pivoting rock/ice slab with staggered strata.
        CaveSurface::Sculpted
        | CaveSurface::Geode
        | CaveSurface::Sinter
        | CaveSurface::Watercourse
        | CaveSurface::Talus
        | CaveSurface::Limestone
        | CaveSurface::Fungal
        | CaveSurface::Basalt
        | CaveSurface::Sandstone
        | CaveSurface::Ice => {
            let is_ice = surface == CaveSurface::Ice;
            for row in 0..4 {
                let y = 0.25 + row as f32 * 0.47;
                let j = (rand(row as u64 + 73, surface.index() as u32) - 0.5) * 0.04;
                let shade = match (surface, row) {
                    (CaveSurface::Sandstone, 1) => pal.highlight,
                    (CaveSurface::Limestone, 2) => pal.highlight,
                    (_, r) if r % 2 == 0 => pal.primary,
                    _ => pal.secondary,
                };
                let builder = if is_ice { &mut p.glass } else { &mut p.stone };
                builder.cuboid(
                    Vec3::new(0.41 + j * 0.25, y, j * 0.35),
                    Vec3::new(0.385, 0.225, 0.088 + j.abs() * 0.35),
                    Quat::from_rotation_y(j * 0.9),
                    shade,
                );
                // Organic rock relief crust on both faces so the slab reads as sculpted cave wall.
                for z_side in [-1.0f32, 1.0] {
                    builder.blob(
                        Vec3::new(0.40 + j * 2.0, y, z_side * 0.085),
                        Vec3::new(0.34, 0.21, 0.042),
                        2,
                        0.15,
                        shade,
                    );
                }
            }
            // Telltale vertical seam glint along the latch edge so discovered secret doors read clearly.
            for z in [-0.105, 0.105] {
                p.glow.cuboid(
                    Vec3::new(0.76, 0.96, z),
                    Vec3::new(0.011, 0.07, 0.009),
                    Quat::IDENTITY,
                    Vec3::ONE,
                );
            }
            if surface == CaveSurface::Basalt {
                // Subtle ember crack across the basalt slab.
                for z in [-0.102, 0.102] {
                    p.glow.cuboid(
                        Vec3::new(0.45, 0.68, z),
                        Vec3::new(0.14, 0.012, 0.008),
                        Quat::from_rotation_z(0.18),
                        Vec3::ONE,
                    );
                }
            }
        }
    }
    p
}

/// Biome-appropriate ascending staircase, oriented with its broad entry apron
/// spilling along `+Z` (up to `z = +0.80`, `x = ±0.66`) and rising up toward `-Z`.
pub(super) fn stairs_up(surface: CaveSurface) -> Parts {
    let pal = palette(surface);
    let mut p = Parts {
        accent: Some(pal.up_accent),
        ..default()
    };

    match surface {
        CaveSurface::Megalith => build_stairs_up_megalith(&mut p, pal),
        CaveSurface::Metal => build_stairs_up_metal(&mut p, pal),
        CaveSurface::Wood | CaveSurface::MineRock | CaveSurface::Earth => {
            build_stairs_up_wood(&mut p, pal)
        }
        CaveSurface::Stone
        | CaveSurface::Ancient
        | CaveSurface::Threshold
        | CaveSurface::Granite
        | CaveSurface::GreyMist
        | CaveSurface::Catacomb
        | CaveSurface::Rootwork
        | CaveSurface::Sewer
        | CaveSurface::Obsidian => build_stairs_up_masonry(&mut p, surface, pal),
        CaveSurface::Basalt => build_stairs_up_basalt(&mut p, pal),
        CaveSurface::Sinter => build_stairs_up_sinter(&mut p),
        CaveSurface::Ice => build_stairs_up_ice(&mut p, pal),
        CaveSurface::Geode
        | CaveSurface::Watercourse
        | CaveSurface::Talus
        | CaveSurface::Limestone
        | CaveSurface::Fungal
        | CaveSurface::Sandstone
        | CaveSurface::Sculpted => build_stairs_up_natural(&mut p, surface, pal),
    }
    p
}

/// Biome-appropriate descending stairwell with a raised sculpted/masonry curb
/// and overlapping entry apron (`z = -0.46..+0.80`, `x = ±0.66`), plus visible
/// descending treads stepping into a dark biome-lit recess.
pub(super) fn stairs_down(surface: CaveSurface) -> Parts {
    let pal = palette(surface);
    let mut p = Parts {
        accent: Some(pal.down_accent),
        ..default()
    };

    match surface {
        CaveSurface::Megalith => build_stairs_down_megalith(&mut p, pal),
        CaveSurface::Metal => build_stairs_down_metal(&mut p, pal),
        CaveSurface::Wood | CaveSurface::MineRock | CaveSurface::Earth => {
            build_stairs_down_wood(&mut p, pal)
        }
        CaveSurface::Basalt => build_stairs_down_basalt(&mut p, pal),
        CaveSurface::Ice => build_stairs_down_ice(&mut p, pal),
        CaveSurface::Stone
        | CaveSurface::Ancient
        | CaveSurface::Threshold
        | CaveSurface::Granite
        | CaveSurface::GreyMist
        | CaveSurface::Catacomb
        | CaveSurface::Rootwork
        | CaveSurface::Sewer
        | CaveSurface::Obsidian => build_stairs_down_masonry(&mut p, surface, pal),
        CaveSurface::Geode
        | CaveSurface::Sinter
        | CaveSurface::Watercourse
        | CaveSurface::Talus
        | CaveSurface::Limestone
        | CaveSurface::Fungal
        | CaveSurface::Sandstone
        | CaveSurface::Sculpted => build_stairs_down_natural(&mut p, surface, pal),
    }
    p
}

// ---------------------------------------------------------------------------
// Ascending stair builders (entry at +Z, rising toward -Z)
// ---------------------------------------------------------------------------

// Quartered edge, battered shoulder and pitched crown from a single piece of rock.
fn barrow_slab(
    p: &mut Parts,
    foot: Vec3,
    half: Vec2,
    height: f32,
    lean: Vec2,
    seed: u64,
    tint: Vec3,
) {
    let outline = [
        Vec2::new(-0.71, -1.0),
        Vec2::new(0.83, -1.0),
        Vec2::new(1.0, -0.57),
        Vec2::new(1.0, 0.69),
        Vec2::new(0.68, 1.0),
        Vec2::new(-0.82, 1.0),
        Vec2::new(-1.0, 0.49),
        Vec2::new(-1.0, -0.68),
    ];
    let mut base = [Vec3::ZERO; 8];
    let mut lip = base;
    let mut top = base;
    for (i, v) in outline.iter().enumerate() {
        let r = rand(seed, i as u32);
        let xy = *v * half * (0.96 + 0.07 * r);
        base[i] = foot + Vec3::new(xy.x, 0.0, xy.y);
        let shoulder = xy + lean * 0.85;
        lip[i] = foot
            + Vec3::new(
                shoulder.x,
                height - (0.048 + 0.043 * r).min(height * 0.35),
                shoulder.y,
            );
        let crown = xy * (0.84 + 0.09 * rand(seed, 10 + i as u32)) + lean;
        top[i] = foot + Vec3::new(crown.x, height - 0.021 * r, crown.y);
    }
    let center = foot + Vec3::new(lean.x, height, lean.y);
    let inside = foot.lerp(center, 0.5);
    for i in 0..8 {
        let j = (i + 1) % 8;
        p.stone.quad_out(
            [base[i], base[j], lip[j], lip[i]],
            inside,
            tint * (0.75 + 0.16 * rand(seed, 30 + i as u32)),
        );
        p.stone.quad_out(
            [lip[i], lip[j], top[j], top[i]],
            inside,
            tint * (0.86 + 0.22 * rand(seed, 40 + i as u32)),
        );
        p.stone.tri_out([top[i], top[j], center], inside, tint);
        p.stone
            .tri_out([base[j], base[i], foot], inside, tint * 0.65);
    }
}

fn build_stairs_up_megalith(p: &mut Parts, pal: BiomePalette) {
    for i in 0..8 {
        let t = i as f32 / 7.0;
        let y = 0.12 + 1.80 * t;
        let foot = Vec3::new(0.03 * (2.8 * t).sin(), 0.0, 0.67 - 1.12 * t);
        let half = Vec2::new(0.65 - 0.18 * t, 0.15);
        // Bed the thick lintel tread on a narrower pier, leaving a shadow line.
        let depth = y.min(0.21);
        if y > depth {
            p.stone.cuboid(
                foot + Vec3::Y * ((y - depth) * 0.5),
                Vec3::new(half.x * 0.93, (y - depth) * 0.5, 0.131),
                Quat::IDENTITY,
                pal.secondary * 0.84,
            );
        }
        let stone = pal.primary.lerp(pal.highlight, 0.10 + 0.27 * rand(137, i));
        barrow_slab(
            p,
            foot + Vec3::Y * (y - depth),
            half,
            depth,
            Vec2::ZERO,
            41 + i as u64,
            stone,
        );
    }
    // A narrow inlay remains visible on the front edge of the first tread.
    p.glow.cuboid(
        Vec3::new(0.0, 0.044, 0.821),
        Vec3::new(0.29, 0.008, 0.008),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    for (x, z, h, lean, seed) in [
        (-0.58, 0.34, 1.06, 0.064, 71),
        (0.56, 0.01, 1.56, -0.059, 97),
    ] {
        barrow_slab(
            p,
            Vec3::new(x, 0.0, z),
            Vec2::new(0.112, 0.19),
            h,
            Vec2::new(lean, -0.045),
            seed,
            pal.primary,
        );
    }
}

fn build_stairs_down_megalith(p: &mut Parts, pal: BiomePalette) {
    barrow_slab(
        p,
        Vec3::new(0.0, 0.0, 0.66),
        Vec2::new(0.66, 0.16),
        0.09,
        Vec2::ZERO,
        62,
        pal.primary,
    );
    for (x, h, seed) in [(-0.51, 1.02, 77), (0.52, 1.04, 83)] {
        barrow_slab(
            p,
            Vec3::new(x, 0.0, -0.33),
            Vec2::new(0.135, 0.175),
            h,
            Vec2::new(-x * 0.08, 0.016),
            seed,
            pal.secondary,
        );
        barrow_slab(
            p,
            Vec3::new(x, 0.0, 0.18),
            Vec2::new(0.116, 0.33),
            0.21,
            Vec2::ZERO,
            seed + 7,
            pal.primary,
        );
    }
    barrow_slab(
        p,
        Vec3::new(-0.014, 0.99, -0.33),
        Vec2::new(0.70, 0.18),
        0.225,
        Vec2::new(0.024, -0.007),
        119,
        pal.primary.lerp(pal.highlight, 0.22),
    );
    add_descending_well_core(p, pal.primary, pal.secondary, false, false);
}

fn build_stairs_up_masonry(p: &mut Parts, surface: CaveSurface, pal: BiomePalette) {
    // Wide flared entry apron spilling into the open approach cell (+Z).
    p.stone.cuboid(
        Vec3::new(0.0, 0.03, 0.68),
        Vec3::new(0.66, 0.03, 0.16),
        Quat::IDENTITY,
        pal.secondary,
    );
    // 10 broad carved masonry steps rising from z = +0.58 to z = -0.38, y = 0.09..1.92.
    let steps = 10;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let y_top = 0.16 + t * 1.76;
        let z = 0.56 - t * 0.94;
        let half_w = if i < 2 { 0.62 - i as f32 * 0.05 } else { 0.50 };
        let shade = if i % 2 == 0 {
            pal.primary
        } else {
            pal.secondary
        };
        // Solid masonry riser support down to the floor so there are no gaps from any angle.
        p.stone.cuboid(
            Vec3::new(0.0, y_top * 0.5, z),
            Vec3::new(half_w, y_top * 0.5, 0.085),
            Quat::IDENTITY,
            shade,
        );
        // Slightly proud carved tread nosing.
        p.stone.cuboid(
            Vec3::new(0.0, y_top - 0.025, z + 0.015),
            Vec3::new(half_w + 0.015, 0.028, 0.09),
            Quat::IDENTITY,
            pal.primary,
        );
    }
    // Upper landing slab at the top (-Z).
    p.stone.cuboid(
        Vec3::new(0.0, 1.88, -0.41),
        Vec3::new(0.52, 0.06, 0.10),
        Quat::IDENTITY,
        pal.primary,
    );
    // Flanking stepped cheek-walls and entry newel monoliths.
    for side in [-1.0f32, 1.0] {
        for k in 0..4 {
            let kt = k as f32 / 3.0;
            let h = 0.42 + kt * 1.48;
            let z = 0.50 - kt * 0.86;
            p.stone.cuboid(
                Vec3::new(side * 0.56, h * 0.5, z),
                Vec3::new(0.085, h * 0.5, 0.16),
                Quat::IDENTITY,
                if k % 2 == 0 {
                    pal.secondary
                } else {
                    pal.primary
                },
            );
        }
        // Entry bollard/monolith on the flared apron.
        p.stone.cuboid(
            Vec3::new(side * 0.62, 0.28, 0.66),
            Vec3::new(0.09, 0.28, 0.09),
            Quat::IDENTITY,
            pal.primary,
        );
        p.stone.cuboid(
            Vec3::new(side * 0.62, 0.58, 0.66),
            Vec3::new(0.11, 0.045, 0.11),
            Quat::IDENTITY,
            pal.secondary,
        );
    }

    match surface {
        CaveSurface::Threshold => {
            // Glowing violet amethyst crystal clusters flanking the entry monoliths.
            for side in [-1.0f32, 1.0] {
                for (dx, dz, h, tilt) in [(0.0, 0.09, 0.26, 0.16), (side * 0.07, 0.05, 0.19, -0.22)]
                {
                    p.glow.prism(
                        Vec3::new(side * 0.62 + dx, 0.04, 0.66 + dz),
                        Vec3::new(
                            side * 0.62 + dx + side * tilt * 0.2,
                            0.04 + h,
                            0.66 + dz + 0.04,
                        ),
                        0.038,
                        0.008,
                        5,
                        Vec3::ONE,
                        0.0,
                    );
                }
            }
        }
        CaveSurface::Granite => {
            // Emerald moss mats & gnarled root tendrils draping over the cheek walls.
            for (x, y, z, sx, sz) in [
                (-0.56, 0.55, 0.48, 0.11, 0.14),
                (0.57, 1.05, 0.12, 0.10, 0.16),
                (-0.60, 0.62, 0.66, 0.10, 0.10),
                (0.42, 0.08, 0.74, 0.12, 0.09),
            ] {
                p.matte.blob(
                    Vec3::new(x, y, z),
                    Vec3::new(sx, 0.045, sz),
                    2,
                    0.25,
                    pal.highlight,
                );
            }
            p.glow.cuboid(
                Vec3::new(0.0, 0.065, 0.76),
                Vec3::new(0.36, 0.012, 0.016),
                Quat::IDENTITY,
                Vec3::ONE,
            );
        }
        _ => {
            // Subtle luminous threshold strip at the base of the ascent.
            p.glow.cuboid(
                Vec3::new(0.0, 0.065, 0.76),
                Vec3::new(0.42, 0.012, 0.016),
                Quat::IDENTITY,
                Vec3::ONE,
            );
        }
    }
}

// A mature umbrella, a younger cap and a pin share a footing in a damp seam.
fn stair_fungi(p: &mut Parts, foot: Vec3, side: f32, scale: f32) {
    for (dx, dz, height, radius, lean, color) in [
        (0.0, 0.0, 0.19, 0.115, 0.028, Vec3::new(0.40, 0.12, 0.32)),
        (0.08, 0.045, 0.11, 0.073, 0.026, Vec3::new(0.52, 0.20, 0.38)),
        (
            -0.068,
            0.03,
            0.065,
            0.036,
            -0.012,
            Vec3::new(0.36, 0.16, 0.38),
        ),
    ] {
        let base = foot + Vec3::new(dx * side, -0.006, dz) * scale;
        let neck = base + Vec3::new(lean * side, height, 0.0) * scale;
        let rim = neck + Vec3::Y * radius * 0.23 * scale;
        let crown = rim + Vec3::new(0.012 * side, radius * 0.59, 0.0) * scale;
        let radius = radius * scale;
        p.matte.prism(
            base,
            neck,
            radius * 0.25,
            radius * 0.18,
            7,
            Vec3::new(0.56, 0.51, 0.43),
            dx,
        );
        p.matte.prism(
            neck,
            rim,
            radius * 0.18,
            radius,
            10,
            Vec3::new(0.64, 0.39, 0.48),
            dx,
        );
        p.matte
            .prism(rim, crown, radius, radius * 0.19, 10, color, dx);
    }
}

// Spring water leaves a pale projecting rim where it spills over a shelf.
fn build_stairs_up_sinter(p: &mut Parts) {
    let chalk = Vec3::new(0.60, 0.49, 0.33);
    let rust = Vec3::new(0.31, 0.16, 0.088);
    let water = Vec3::new(0.047, 0.16, 0.15);
    for step in 0..9 {
        let t = step as f32 / 8.0;
        let height = 0.12 + 1.80 * t;
        let center = Vec3::new(0.085 * (t * 4.4).sin(), height, 0.67 - 1.08 * t);
        let wet_side = match step {
            1 | 6 => -0.23,
            3 | 8 => 0.19,
            _ => 0.0,
        };
        let basin = center + Vec3::new(wet_side, -0.027, 0.005);
        let seed = 408 + step as u64;
        let rim_tint = chalk * (0.88 + 0.22 * rand(seed, 45));
        let phase = TAU * rand(seed, 72);
        let rings = |k: usize| {
            let i = k % 32;
            let angle = TAU * i as f32 / 32.0;
            let lobe =
                1.0 + 0.105 * (3.0 * angle + 3.1 * t).sin() + 0.045 * (5.0 * angle + phase).cos();
            let radial =
                Vec3::new(angle.cos() * (0.64 - 0.15 * t), 0.0, angle.sin() * 0.215) * lobe;
            let lip = center + radial + Vec3::Y * (0.019 * (angle * 2.0 + t * 8.0).sin());
            let base = (center + radial * 0.84).with_y(0.0);
            // Runoff builds rounded flutes on the apron. The thickest deposits
            // project furthest and hang lowest below the overflow rim.
            let flute =
                (0.5 + 0.5 * (9.0 * angle + phase + 0.75 * (3.0 * angle).sin()).cos()).powf(1.35);
            let drop = (0.09 + 0.094 * flute).min(height * 0.88);
            let curtain = center + radial * (0.89 + 0.17 * flute) - Vec3::Y * drop;
            let rib = center + radial * (0.99 + 0.10 * flute) - Vec3::Y * (drop * 0.42);
            let inside = (basin + radial * 0.36).with_y(basin.y);
            (base, curtain, rib, lip, inside, flute)
        };
        for k in 0..32 {
            let (base, skirt, rib, c, d, strength) = rings(k);
            let (next_base, next_skirt, next_rib, g, h, next_strength) = rings(k + 1);
            let interior = center - Vec3::Y * (height * 0.5);
            p.stone.quad_out(
                [base, next_base, next_skirt, skirt],
                interior,
                rust * (0.81 + 0.19 * rand(seed, k as u32)),
            );
            let flow = (strength + next_strength) * 0.5;
            let ochre = rust.lerp(rim_tint, 0.30 + 0.44 * flow);
            p.stone
                .quad_out([skirt, next_skirt, next_rib, rib], interior, ochre);
            p.stone.quad_out(
                [rib, next_rib, g, c],
                interior,
                rim_tint * (0.91 + 0.22 * flow),
            );
            if wet_side != 0.0 {
                let rim = |point: Vec3| basin + (point - basin) * 1.22 + Vec3::Y * 0.032;
                let (inner_c, inner_g) = (rim(d), rim(h));
                p.stone
                    .quad_out([c, g, inner_g, inner_c], interior, rim_tint * 0.83);
                p.stone
                    .quad_out([inner_c, inner_g, h, d], interior, rim_tint * 1.08);
                p.satin.tri_out([d, h, basin], interior, water);
            } else {
                p.stone.quad_out([c, g, h, d], interior, rim_tint * 0.83);
                p.stone.tri_out([d, h, basin], interior, rim_tint * 0.82);
            }
        }
    }
}

fn build_stairs_up_natural(p: &mut Parts, surface: CaveSurface, pal: BiomePalette) {
    // Sweeping curved natural rock terraces rising from z = +0.76 up to y = 1.92 at z = -0.38.
    let steps = 11;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let y_top = 0.12 + t * 1.80;
        let curve_x = (t * std::f32::consts::PI * 0.85).sin() * 0.14;
        let z = 0.70 - t * 1.08;
        let half_w = 0.64 - t * 0.18;
        let j = (rand(i as u64 + 11, surface.index() as u32) - 0.5) * 0.04;
        let shade = match (surface, i % 3) {
            (CaveSurface::Sandstone, 1) => pal.highlight,
            (CaveSurface::Limestone, _) => {
                let bed = 0.16 + 0.14 * (4.1 * t + 0.45).sin() + j;
                pal.primary.lerp(pal.secondary, bed)
            }
            (_, 2) => pal.secondary,
            _ => pal.primary,
        };
        p.stone.cuboid(
            Vec3::new(curve_x + j, y_top * 0.5, z),
            Vec3::new(half_w, y_top * 0.5, 0.115),
            Quat::from_rotation_y(j * 1.4 - t * 0.22),
            shade,
        );
        if surface == CaveSurface::Fungal {
            let colony = match i {
                1 => Some((-1.0, 1.0)),
                5 => Some((1.0, 0.90)),
                8 => Some((-1.0, 0.73)),
                _ => None,
            };
            if let Some((side, scale)) = colony {
                let offset = Quat::from_rotation_y(j * 1.4 - t * 0.22)
                    * Vec3::new(side * (half_w - 0.045), 0.0, 0.054);
                stair_fungi(p, Vec3::new(curve_x + j, y_top, z) + offset, side, scale);
            }
        } else if surface == CaveSurface::Limestone {
            // Seepage follows one shoulder for a few treads, then disappears
            // into a joint. The thinner ends expose the underlying step.
            let run = match i {
                1..=4 => Some((-1.0, [0.48, 0.92, 1.0, 0.55][i - 1])),
                7..=9 => Some((1.0, [0.64, 1.0, 0.40][i - 7])),
                _ => None,
            };
            if let Some((side, extent)) = run {
                let rotation = Quat::from_rotation_y(j * 1.4 - t * 0.22);
                let origin = Vec3::new(curve_x + j, y_top, z);
                let point = |x, y, z| origin + rotation * Vec3::new(side * x, y, z);
                let outer = half_w * 0.91;
                let width = 0.11 + 0.18 * extent;
                let interior = point(outer - width * 0.5, -0.045, 0.09);
                let calcite = pal.primary.lerp(pal.highlight, 0.75);
                // A thin scalloped shelf wraps the tread nose and drapes down
                // its face. Both ends taper back into the rock.
                let section = |k: usize| {
                    let u = k as f32 / 6.0;
                    let arch = (std::f32::consts::PI * u).sin().max(0.0);
                    let flute = [0.0, 0.55, 0.32, 1.0, 0.42, 0.62, 0.0][k];
                    let x = outer - width * u;
                    let nose = 0.115 + 0.025 * arch;
                    (
                        point(x, 0.001, 0.10 - 0.085 * arch),
                        point(x, 0.002 + 0.021 * extent * arch, nose),
                        point(x, -0.012 - extent * flute * 0.092, nose - 0.008),
                    )
                };
                for k in 0..6 {
                    let (a, b, c) = section(k);
                    let (d, e, f) = section(k + 1);
                    p.satin.quad_out([a, d, e, b], interior, calcite);
                    p.stone.quad_out([b, e, f, c], interior, calcite * 0.86);
                }
            }
        } else {
            // Organic rounded lip / flowstone ridge along the front of each terrace.
            p.stone.blob(
                Vec3::new(curve_x - half_w * 0.65, y_top - 0.04, z + 0.07),
                Vec3::new(0.14, 0.065, 0.09),
                2,
                0.18,
                pal.highlight,
            );
        }
    }
    // Flanking organic rock buttresses / stalagmites anchoring the ascent.
    for side in [-1.0f32, 1.0] {
        p.stone.prism(
            Vec3::new(side * 0.62, 0.0, 0.52),
            Vec3::new(side * 0.55, 0.62, 0.42),
            0.14,
            0.05,
            7,
            pal.secondary,
            0.0,
        );
        p.stone.prism(
            Vec3::new(side * 0.52, 0.0, -0.05),
            Vec3::new(side * 0.46, 1.35, -0.14),
            0.17,
            0.08,
            7,
            pal.primary,
            0.0,
        );
    }
    if surface == CaveSurface::Sandstone {
        // Golden wind-drifted sand fillets banked along the lower risers.
        for (x, z, sx) in [(-0.42, 0.78, 0.24), (0.38, 0.74, 0.26), (0.0, 0.80, 0.34)] {
            p.matte.blob(
                Vec3::new(x, 0.03, z),
                Vec3::new(sx, 0.04, 0.11),
                2,
                0.15,
                pal.highlight,
            );
        }
    }
    // Soft mineral/rune arc framing the base of the natural climb.
    p.glow.torus(
        Vec3::new(0.0, 0.018, 0.58),
        Vec3::Y,
        0.52,
        0.013,
        24,
        3,
        Vec3::ONE,
    );
}

fn build_stairs_up_basalt(p: &mut Parts, pal: BiomePalette) {
    // Clustered stepped hexagonal volcanic basalt columns rising in a sweeping arc.
    let cols: &[(f32, f32, f32, f32)] = &[
        (-0.36, 0.74, 0.14, 0.21),
        (0.00, 0.76, 0.16, 0.22),
        (0.36, 0.72, 0.14, 0.20),
        (-0.34, 0.52, 0.34, 0.22),
        (0.04, 0.50, 0.36, 0.23),
        (0.38, 0.48, 0.32, 0.21),
        (-0.28, 0.28, 0.62, 0.22),
        (0.10, 0.26, 0.64, 0.23),
        (0.42, 0.26, 0.58, 0.20),
        (-0.24, 0.04, 0.94, 0.22),
        (0.14, 0.02, 0.96, 0.23),
        (-0.18, -0.18, 1.30, 0.22),
        (0.18, -0.18, 1.32, 0.22),
        (-0.14, -0.38, 1.68, 0.22),
        (0.16, -0.38, 1.72, 0.22),
        (0.00, -0.44, 1.94, 0.24),
        // Taller flanking guard columns.
        (-0.60, 0.44, 0.78, 0.15),
        (0.60, 0.38, 0.84, 0.15),
        (-0.54, -0.10, 1.42, 0.16),
        (0.54, -0.14, 1.48, 0.16),
    ];
    for (idx, &(x, z, h, r)) in cols.iter().enumerate() {
        let shade = if idx % 3 == 0 {
            pal.highlight
        } else if idx % 2 == 0 {
            pal.primary
        } else {
            pal.secondary
        };
        p.stone.prism(
            Vec3::new(x, 0.0, z),
            Vec3::new(x, h, z),
            r,
            r * 0.96,
            6,
            shade,
            0.0,
        );
    }
    // Glowing ember fissures tucked between the lower basalt plinths.
    for (x, y, z, len) in [
        (-0.18, 0.02, 0.78, 0.22),
        (0.20, 0.02, 0.76, 0.20),
        (-0.46, 0.22, 0.46, 0.14),
        (0.46, 0.26, 0.40, 0.14),
    ] {
        p.glow.cuboid(
            Vec3::new(x, y, z),
            Vec3::new(len * 0.5, 0.015, 0.022),
            Quat::from_rotation_y(x * 1.1),
            Vec3::ONE,
        );
    }
}

fn build_stairs_up_ice(p: &mut Parts, pal: BiomePalette) {
    // Sweeping faceted glacial ice-shelf steps with frost-white treads and cyan spikes.
    let steps = 10;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let y_top = 0.14 + t * 1.78;
        let z = 0.68 - t * 1.06;
        let half_w = 0.62 - t * 0.14;
        let tilt = (rand(i as u64 + 5, 9) - 0.5) * 0.08;
        p.glass.cuboid(
            Vec3::new(0.0, y_top * 0.5, z),
            Vec3::new(half_w, y_top * 0.5, 0.10),
            Quat::from_rotation_y(tilt),
            if i % 2 == 0 {
                pal.primary
            } else {
                pal.secondary
            },
        );
        // Frosted snow-ice tread crust.
        p.matte.cuboid(
            Vec3::new(0.0, y_top - 0.015, z + 0.01),
            Vec3::new(half_w - 0.02, 0.02, 0.085),
            Quat::from_rotation_y(tilt),
            pal.highlight,
        );
    }
    // Translucent jagged ice spires flanking the ascent.
    for side in [-1.0f32, 1.0] {
        for (z, h, lean) in [(0.62, 0.68, 0.12), (0.18, 1.18, 0.08), (-0.24, 1.68, 0.05)] {
            p.glass.prism(
                Vec3::new(side * 0.58, 0.0, z),
                Vec3::new(side * (0.58 + lean), h, z - 0.04),
                0.11,
                0.015,
                5,
                pal.primary,
                0.0,
            );
        }
        // Glowing cyan core shards at the entry.
        p.glow.prism(
            Vec3::new(side * 0.62, 0.02, 0.72),
            Vec3::new(side * 0.66, 0.32, 0.76),
            0.042,
            0.008,
            5,
            Vec3::ONE,
            0.0,
        );
    }
}

fn build_stairs_up_metal(p: &mut Parts, pal: BiomePalette) {
    // Riveted industrial steel staircase with stringers, tread plates, stanchions & handrails.
    let steps = 10;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let y = 0.16 + t * 1.76;
        let z = 0.68 - t * 1.06;
        let half_w = if i == 0 { 0.58 } else { 0.48 };
        p.metal.cuboid(
            Vec3::new(0.0, y, z),
            Vec3::new(half_w, 0.026, 0.09),
            Quat::IDENTITY,
            if i % 2 == 0 {
                pal.primary
            } else {
                pal.secondary
            },
        );
        // Subtle front nosing bar.
        p.metal.cuboid(
            Vec3::new(0.0, y + 0.01, z + 0.085),
            Vec3::new(half_w, 0.012, 0.012),
            Quat::IDENTITY,
            IRON,
        );
    }
    // Twin diagonal steel stringers + vertical stanchions + handrails.
    let slope_len = (1.18f32 * 1.18 + 1.84 * 1.84).sqrt();
    let pitch = 1.84f32.atan2(1.18);
    for side in [-1.0f32, 1.0] {
        // Diagonal stringer beam.
        p.metal.cuboid(
            Vec3::new(side * 0.50, 0.96, 0.14),
            Vec3::new(0.038, 0.09, slope_len * 0.5),
            Quat::from_rotation_x(pitch),
            pal.secondary,
        );
        // Diagonal handrail bar.
        p.metal.cuboid(
            Vec3::new(side * 0.50, 1.48, 0.14),
            Vec3::new(0.022, 0.022, slope_len * 0.5),
            Quat::from_rotation_x(pitch),
            IRON,
        );
        // Vertical stanchions & floor baseplates.
        for (z, base_y, post_h) in [(0.74, 0.0, 0.62), (0.14, 0.92, 0.58), (-0.40, 1.76, 0.48)] {
            p.metal.cuboid(
                Vec3::new(side * 0.50, base_y + post_h * 0.5, z),
                Vec3::new(0.028, post_h * 0.5, 0.028),
                Quat::IDENTITY,
                pal.primary,
            );
        }
        p.metal.cuboid(
            Vec3::new(side * 0.50, 0.02, 0.74),
            Vec3::new(0.08, 0.02, 0.08),
            Quat::IDENTITY,
            pal.secondary,
        );
    }
    // Warm amber forge-lamp on the entry right stanchion.
    p.glow.blob(
        Vec3::new(0.50, 0.66, 0.74),
        Vec3::splat(0.045),
        2,
        0.05,
        Vec3::ONE,
    );
}

fn build_stairs_up_wood(p: &mut Parts, pal: BiomePalette) {
    // Carpentered timber staircase with flared bottom tread, stringers, newel posts & banisters.
    let steps = 10;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let y_top = 0.16 + t * 1.76;
        let z = 0.66 - t * 1.04;
        let half_w = if i == 0 { 0.62 } else { 0.49 };
        // Closed wooden riser + proud tread.
        p.wood.cuboid(
            Vec3::new(0.0, y_top * 0.5, z),
            Vec3::new(half_w - 0.02, y_top * 0.5, 0.08),
            Quat::IDENTITY,
            pal.secondary,
        );
        p.wood.cuboid(
            Vec3::new(0.0, y_top - 0.02, z + 0.015),
            Vec3::new(half_w, 0.024, 0.09),
            Quat::IDENTITY,
            pal.primary,
        );
    }
    let slope_len = (1.14f32 * 1.14 + 1.80 * 1.80).sqrt();
    let pitch = 1.80f32.atan2(1.14);
    for side in [-1.0f32, 1.0] {
        // Wooden handrail.
        p.wood.cuboid(
            Vec3::new(side * 0.52, 1.48, 0.14),
            Vec3::new(0.032, 0.028, slope_len * 0.5),
            Quat::from_rotation_x(pitch),
            pal.highlight,
        );
        // Turned foot newel post.
        p.wood.cuboid(
            Vec3::new(side * 0.56, 0.36, 0.72),
            Vec3::new(0.052, 0.36, 0.052),
            Quat::IDENTITY,
            pal.secondary,
        );
        p.wood.blob(
            Vec3::new(side * 0.56, 0.76, 0.72),
            Vec3::splat(0.062),
            2,
            0.04,
            pal.highlight,
        );
        // Balusters.
        for k in 1..4 {
            let kt = k as f32 / 4.0;
            let z = 0.66 - kt * 1.04;
            let y0 = 0.16 + kt * 1.76;
            p.wood.cuboid(
                Vec3::new(side * 0.52, y0 + 0.28, z),
                Vec3::new(0.022, 0.28, 0.022),
                Quat::IDENTITY,
                pal.primary,
            );
        }
    }
    p.glow.blob(
        Vec3::new(0.56, 0.85, 0.72),
        Vec3::splat(0.036),
        2,
        0.04,
        Vec3::ONE,
    );
}

// ---------------------------------------------------------------------------
// Descending stairwell builders (entry apron at +Z, descending toward -Z)
// ---------------------------------------------------------------------------

/// Shared dark recessed mouth + 4 visible descending steps inside a raised curb.
fn add_descending_well_core(
    p: &mut Parts,
    tread_color: Vec3,
    rim_color: Vec3,
    use_metal: bool,
    use_wood: bool,
) {
    // Deep black shaft floor slightly above y=0 so it never z-fights the cave floor.
    p.matte.cuboid(
        Vec3::new(0.0, 0.012, 0.05),
        Vec3::new(0.44, 0.008, 0.44),
        Quat::IDENTITY,
        Vec3::splat(0.012),
    );
    // Luminous rim line deep inside the shaft mouth.
    p.glow.cuboid(
        Vec3::new(0.0, 0.022, -0.34),
        Vec3::new(0.38, 0.012, 0.018),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    // 4 visible stepped treads descending from the +Z entry (y=0.15) into the dark recess (y=0.03).
    for i in 0..4 {
        let t = i as f32 / 3.0;
        let y = 0.15 - t * 0.115;
        let z = 0.42 - t * 0.54;
        let shade = if i % 2 == 0 { tread_color } else { rim_color };
        let b = if use_metal {
            &mut p.metal
        } else if use_wood {
            &mut p.wood
        } else {
            &mut p.stone
        };
        b.cuboid(
            Vec3::new(0.0, y * 0.5 + 0.01, z),
            Vec3::new(0.41, y * 0.5, 0.085),
            Quat::IDENTITY,
            shade,
        );
    }
}

fn build_stairs_down_masonry(p: &mut Parts, surface: CaveSurface, pal: BiomePalette) {
    // Broad overlapping stone apron spilling out into surrounding cells (+Z and ±X).
    p.stone.cuboid(
        Vec3::new(0.0, 0.024, 0.16),
        Vec3::new(0.66, 0.024, 0.62),
        Quat::IDENTITY,
        pal.secondary,
    );
    // Entry threshold step on +Z.
    p.stone.cuboid(
        Vec3::new(0.0, 0.08, 0.60),
        Vec3::new(0.56, 0.08, 0.14),
        Quat::IDENTITY,
        pal.primary,
    );
    // Raised 3-sided parapet curb wrapping -Z and ±X.
    p.stone.cuboid(
        Vec3::new(0.0, 0.15, -0.43),
        Vec3::new(0.60, 0.15, 0.095),
        Quat::IDENTITY,
        pal.primary,
    );
    for side in [-1.0f32, 1.0] {
        p.stone.cuboid(
            Vec3::new(side * 0.52, 0.14, 0.06),
            Vec3::new(0.095, 0.14, 0.54),
            Quat::IDENTITY,
            pal.primary,
        );
        // Corner plinths framing the entry.
        p.stone.cuboid(
            Vec3::new(side * 0.56, 0.23, 0.58),
            Vec3::new(0.10, 0.23, 0.10),
            Quat::IDENTITY,
            pal.secondary,
        );
    }
    add_descending_well_core(p, pal.primary, pal.secondary, false, false);

    if surface == CaveSurface::Threshold {
        for side in [-1.0f32, 1.0] {
            p.glow.prism(
                Vec3::new(side * 0.56, 0.44, 0.58),
                Vec3::new(side * 0.56, 0.64, 0.58),
                0.042,
                0.008,
                5,
                Vec3::ONE,
                0.0,
            );
        }
    } else if surface == CaveSurface::Granite {
        for (x, y, z) in [
            (-0.54, 0.28, -0.38),
            (0.52, 0.27, 0.18),
            (-0.56, 0.45, 0.58),
        ] {
            p.matte.blob(
                Vec3::new(x, y, z),
                Vec3::new(0.11, 0.045, 0.10),
                2,
                0.25,
                pal.highlight,
            );
        }
    }
}

fn build_stairs_down_natural(p: &mut Parts, surface: CaveSurface, pal: BiomePalette) {
    // Organic scalloped rock apron & terraced sinkhole rim spilling out to r ~ 0.68.
    let stones = 12;
    for k in 0..stones {
        let a = k as f32 * TAU / stones as f32;
        // Leave the +Z entry sector (a near PI/2) low & inviting; raise the back & sides.
        let entry_align = a.sin(); // +1 at +Z, -1 at -Z
        let h = if entry_align > 0.55 {
            0.075
        } else {
            0.16 + (1.0 - entry_align) * 0.06
        };
        let r = 0.55 + (rand(k as u64 + 3, surface.index() as u32) - 0.5) * 0.09;
        let shade = if k % 3 == 0 {
            pal.highlight
        } else if k % 2 == 0 {
            pal.primary
        } else {
            pal.secondary
        };
        p.stone.cuboid(
            Vec3::new(a.cos() * r, h * 0.5, a.sin() * r),
            Vec3::new(0.13, h * 0.5, 0.19),
            Quat::from_rotation_y(-a),
            shade,
        );
        if surface == CaveSurface::Fungal && matches!(k, 0 | 6 | 7) {
            let side = a.cos().signum();
            stair_fungi(
                p,
                Vec3::new(a.cos() * r, h, a.sin() * r),
                side,
                if k == 7 { 0.65 } else { 0.93 },
            );
        }
    }
    // Wide overlapping approach lip on +Z.
    p.stone.cuboid(
        Vec3::new(0.0, 0.04, 0.66),
        Vec3::new(0.56, 0.04, 0.16),
        Quat::IDENTITY,
        pal.primary,
    );
    add_descending_well_core(p, pal.primary, pal.secondary, false, false);
    if surface == CaveSurface::Sandstone {
        for (x, z) in [(-0.52, 0.68), (0.50, 0.66), (0.0, 0.78)] {
            p.matte.blob(
                Vec3::new(x, 0.03, z),
                Vec3::new(0.22, 0.035, 0.10),
                2,
                0.18,
                pal.highlight,
            );
        }
    }
}

fn build_stairs_down_basalt(p: &mut Parts, pal: BiomePalette) {
    // Low volcanic lava-crust apron anchoring the stepped hexagonal basalt columns into the floor.
    p.stone.prism(
        Vec3::new(0.0, 0.0, 0.08),
        Vec3::new(0.0, 0.035, 0.08),
        0.74,
        0.70,
        8,
        pal.secondary,
        0.0,
    );
    // Stepped hexagonal basalt columns breaking outward around a volcanic vent shaft.
    let stones = 10;
    for k in 0..stones {
        let a = k as f32 * TAU / stones as f32;
        let entry_align = a.sin();
        let h = if entry_align > 0.55 {
            0.08
        } else {
            0.18 + (1.0 - entry_align) * 0.12
        };
        let r = 0.56 + (k % 2) as f32 * 0.07;
        p.stone.prism(
            Vec3::new(a.cos() * r, 0.0, a.sin() * r),
            Vec3::new(a.cos() * r, h, a.sin() * r),
            0.15,
            0.14,
            6,
            if k % 2 == 0 {
                pal.primary
            } else {
                pal.secondary
            },
            0.0,
        );
    }
    add_descending_well_core(p, pal.highlight, pal.secondary, false, false);
    // Warm ember ring inside the volcanic vent.
    p.glow.torus(
        Vec3::new(0.0, 0.025, 0.04),
        Vec3::Y,
        0.41,
        0.014,
        18,
        3,
        Vec3::ONE,
    );
}

fn build_stairs_down_ice(p: &mut Parts, pal: BiomePalette) {
    // Jagged glacial crevasse rim spilling outward with frost-white ledges.
    let stones = 10;
    for k in 0..stones {
        let a = k as f32 * TAU / stones as f32;
        let entry_align = a.sin();
        let h = if entry_align > 0.55 {
            0.07
        } else {
            0.22 + (1.0 - entry_align) * 0.10
        };
        let r = 0.56 + (k % 2) as f32 * 0.06;
        p.glass.prism(
            Vec3::new(a.cos() * r, 0.0, a.sin() * r),
            Vec3::new(a.cos() * (r + 0.04), h, a.sin() * (r + 0.04)),
            0.14,
            0.04,
            5,
            if k % 2 == 0 {
                pal.primary
            } else {
                pal.secondary
            },
            0.0,
        );
    }
    add_descending_well_core(p, pal.highlight, pal.primary, false, false);
    p.glow.torus(
        Vec3::new(0.0, 0.025, 0.04),
        Vec3::Y,
        0.40,
        0.014,
        20,
        3,
        Vec3::ONE,
    );
}

fn build_stairs_down_metal(p: &mut Parts, pal: BiomePalette) {
    // Bolted steel floor-plate collar spilling beyond 1x1 + safety railings on 3 sides.
    p.metal.cuboid(
        Vec3::new(0.0, 0.024, 0.14),
        Vec3::new(0.66, 0.024, 0.62),
        Quat::IDENTITY,
        pal.secondary,
    );
    // Safety-rail stanchions & rails on back (-Z) and sides (±X).
    for (x, z) in [(-0.56, -0.42), (0.56, -0.42), (-0.56, 0.54), (0.56, 0.54)] {
        p.metal.cuboid(
            Vec3::new(x, 0.26, z),
            Vec3::new(0.028, 0.26, 0.028),
            Quat::IDENTITY,
            pal.primary,
        );
    }
    p.metal.cuboid(
        Vec3::new(0.0, 0.48, -0.42),
        Vec3::new(0.58, 0.022, 0.022),
        Quat::IDENTITY,
        IRON,
    );
    for side in [-1.0f32, 1.0] {
        p.metal.cuboid(
            Vec3::new(side * 0.56, 0.48, 0.06),
            Vec3::new(0.022, 0.022, 0.50),
            Quat::IDENTITY,
            IRON,
        );
    }
    add_descending_well_core(p, pal.primary, pal.secondary, true, false);
}

fn build_stairs_down_wood(p: &mut Parts, pal: BiomePalette) {
    // Timber cellar-stair curb + low oak railings on 3 sides + plank steps descending.
    p.wood.cuboid(
        Vec3::new(0.0, 0.024, 0.14),
        Vec3::new(0.64, 0.024, 0.60),
        Quat::IDENTITY,
        pal.secondary,
    );
    for (x, z) in [(-0.54, -0.42), (0.54, -0.42), (-0.54, 0.54), (0.54, 0.54)] {
        p.wood.cuboid(
            Vec3::new(x, 0.26, z),
            Vec3::new(0.042, 0.26, 0.042),
            Quat::IDENTITY,
            pal.secondary,
        );
    }
    p.wood.cuboid(
        Vec3::new(0.0, 0.48, -0.42),
        Vec3::new(0.56, 0.03, 0.03),
        Quat::IDENTITY,
        pal.highlight,
    );
    for side in [-1.0f32, 1.0] {
        p.wood.cuboid(
            Vec3::new(side * 0.54, 0.48, 0.06),
            Vec3::new(0.03, 0.03, 0.50),
            Quat::IDENTITY,
            pal.highlight,
        );
    }
    add_descending_well_core(p, pal.primary, pal.secondary, false, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cave::CaveSurface;

    fn bounds_xz(parts: &Parts) -> (f32, f32, f32, f32) {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for b in [
            &parts.matte,
            &parts.stone,
            &parts.metal,
            &parts.wood,
            &parts.glass,
            &parts.glow,
        ] {
            for p in &b.positions {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
                min_z = min_z.min(p[2]);
                max_z = max_z.max(p[2]);
            }
        }
        (min_x, max_x, min_z, max_z)
    }

    #[test]
    fn megalith_stairs_have_broken_shoulders_and_standing_side_stones() {
        for parts in [
            stairs_up(CaveSurface::Megalith),
            stairs_down(CaveSurface::Megalith),
        ] {
            let chipped = parts
                .stone
                .normals
                .iter()
                .filter(|n| n[1] > 0.16 && n[1] < 0.94 && n[0].abs() + n[2].abs() > 0.35)
                .count();
            assert!(
                chipped >= 30,
                "expected sloped stone shoulders, found {chipped} vertices"
            );
            for side in [-1.0, 1.0] {
                assert!(parts
                    .stone
                    .positions
                    .iter()
                    .any(|v| v[0] * side > 0.48 && v[1] > 0.85));
            }
        }
        let down = stairs_down(CaveSurface::Megalith);
        assert!(
            down.stone
                .positions
                .iter()
                .all(|p| p[2] < 0.32 || p[0].abs() > 0.3 || p[1] < 0.17),
            "keep the front approach open"
        );
    }

    #[test]
    fn remembered_and_visible_ascents_share_the_generated_tread_height() {
        use crate::props::{PropLibrary, PropMaterials, TerrainProp};
        let mut meshes = Assets::default();
        let mut materials = Assets::default();
        let mut library = PropLibrary::new(PropMaterials::new(&mut materials));
        for surface in [
            CaveSurface::Wood,
            CaveSurface::Sinter,
            CaveSurface::Megalith,
            CaveSurface::Ice,
        ] {
            library.terrain(TerrainProp::StairsUp(surface), true, &mut meshes);
            let rise = library.ascent_height(surface);
            assert!(
                (0.4..1.95).contains(&rise),
                "{surface:?} central tread is at {rise}"
            );
            library.terrain(TerrainProp::StairsUp(surface), false, &mut meshes);
            assert_eq!(rise, library.ascent_height(surface));
        }
    }

    #[test]
    fn limestone_stairs_have_two_broken_marginal_flowstone_runs() {
        let p = stairs_up(CaveSurface::Limestone);
        let mut left = std::collections::BTreeSet::new();
        let mut right = std::collections::BTreeSet::new();
        for &[x, y, _] in &p.satin.positions {
            let step = ((y - 0.12) / 0.18).round() as i32;
            if x < -0.12 {
                left.insert(step);
            }
            if x > 0.25 {
                right.insert(step);
            }
        }
        assert!(
            left.len() >= 3 && right.len() >= 2,
            "missing marginal flowstone runs"
        );
        assert!(left.union(&right).count() < 11, "every tread has a deposit");
    }

    #[test]
    fn sinter_risers_have_scalloped_deposits_below_the_lip() {
        let p = stairs_up(CaveSurface::Sinter);
        for step in 1..9 {
            let t = step as f32 / 8.0;
            let top = 0.12 + 1.80 * t;
            let front = 0.67 - 1.08 * t;
            let mut tips: Vec<_> = p
                .stone
                .positions
                .iter()
                .filter(|v| v[2] > front + 0.08 && (0.08..0.195).contains(&(top - v[1])))
                .collect();
            tips.sort_by(|a, b| a[0].total_cmp(&b[0]));
            tips.dedup_by(|a, b| (a[0] - b[0]).abs() < 0.001);
            assert!(tips.len() >= 7, "missing mineral curtain on riser {step}");
            let (low, high) = tips
                .iter()
                .map(|v| v[1])
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), y| {
                    (lo.min(y), hi.max(y))
                });
            assert!(
                high - low > 0.04,
                "mineral curtain has a level edge on riser {step}"
            );
        }
    }

    #[test]
    fn sinter_ascent_has_recessed_pools_on_both_sides_at_multiple_heights() {
        let p = stairs_up(CaveSurface::Sinter);
        let mut heights = std::collections::BTreeSet::new();
        let mut left = false;
        let mut right = false;
        for &[x, y, z] in &p.satin.positions {
            heights.insert((y * 100.0).round() as i32);
            left |= x < -0.22;
            right |= x > 0.22;
            assert!(
                p.stone.positions.iter().any(|q| (q[0] - x).abs() < 0.26
                    && (q[2] - z).abs() < 0.16
                    && q[1] > y + 0.012
                    && q[1] < y + 0.08),
                "pool lacks a nearby raised mineral lip"
            );
        }
        assert!(
            heights.len() >= 3 && left && right,
            "wet basins must alternate along the ascent"
        );
    }

    #[test]
    fn fungal_stairs_support_colonies_on_both_margins() {
        for parts in [
            stairs_up(CaveSurface::Fungal),
            stairs_down(CaveSurface::Fungal),
        ] {
            for side in [-1.0, 1.0] {
                let margin: Vec<_> = parts
                    .matte
                    .positions
                    .iter()
                    .filter(|v| side * v[0] > 0.30)
                    .collect();
                assert!(margin.len() > 20, "missing fruiting bodies on side {side}");
                assert!(margin.iter().any(|v| v[1] > 0.24));
            }
            assert!(parts.matte.positions.iter().all(|v| v[0].abs() > 0.23));
        }
    }

    #[test]
    fn every_biome_builds_nonempty_doors_traps_and_overlapping_staircases() {
        for surface in CaveSurface::ALL {
            let ordinary_frame = door_frame(surface);
            let ordinary_leaf = door_leaf(surface);
            let frame = secret_door_frame(surface);
            let leaf = secret_door_leaf(surface);
            let up = stairs_up(surface);
            let down = stairs_down(surface);
            let mut trap_parts = Parts::default();
            add_trap_plate(&mut trap_parts, surface);

            for (label, parts) in [
                ("door_frame", &ordinary_frame),
                ("door_leaf", &ordinary_leaf),
                ("secret_door_frame", &frame),
                ("secret_door_leaf", &leaf),
                ("trap_plate", &trap_parts),
            ] {
                assert!(
                    !parts.stone.positions.is_empty()
                        || !parts.metal.positions.is_empty()
                        || !parts.wood.positions.is_empty()
                        || !parts.glass.positions.is_empty(),
                    "{label} empty for {surface:?}"
                );
            }

            // Staircases intentionally overlap beyond the 1.0 x 1.0 ([-0.5, +0.5]) square
            // into surrounding cells for visual appeal.
            let (up_min_x, up_max_x, _, up_max_z) = bounds_xz(&up);
            assert!(
                up_max_z > 0.65 && (up_max_x - up_min_x) > 1.05,
                "stairs_up for {surface:?} should overlap beyond 1x1 cell (x: {up_min_x:.2}..{up_max_x:.2}, max_z: {up_max_z:.2})"
            );
            let (dn_min_x, dn_max_x, _, dn_max_z) = bounds_xz(&down);
            assert!(
                dn_max_z > 0.60 && (dn_max_x - dn_min_x) > 1.10,
                "stairs_down for {surface:?} should overlap beyond 1x1 cell (x: {dn_min_x:.2}..{dn_max_x:.2}, max_z: {dn_max_z:.2})"
            );
        }
    }
}
