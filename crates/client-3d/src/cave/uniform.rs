//! GPU uniform layout. ShaderType emits unused compile-time size checks.
#![allow(dead_code)]
use bevy::{prelude::*, render::render_resource::ShaderType};

/// Shader inputs: the cutaway and the motif's palette.
#[derive(ShaderType, Reflect, Debug, Clone)]
pub struct CaveParams {
    /// xyz: the player's chest; w: the floor surface under the player.
    pub player: Vec4,
    /// xyz: the camera; w: cutaway radius.
    pub camera: Vec4,
    pub wall_a: Vec4,
    pub wall_b: Vec4,
    pub floor_a: Vec4,
    pub floor_b: Vec4,
    /// rgb: moss; w: how brightly it glows.
    pub moss: Vec4,
    /// rgb: mineral flecks.
    pub accent: Vec4,
    /// x: the even light of a lit room on the rock the character sees.
    /// y: above a half, surface noise is read from the baked textures.
    /// z: above a half, the rock is lit as a matte surface.
    pub light: Vec4,
    /// Lower x/z of the packed wall grid, standing voxel height and mode.
    /// Offline display stages use a negative mode in place of live disclosure.
    pub cut_origin: IVec4,
    /// Two words per grid row. One set bit opens the corresponding rock column.
    pub cut_columns: [UVec4; 32],
    /// Secondary biome palette for mixed-biome buckets (`mix_meta.x >= 0.0`).
    pub wall_a2: Vec4,
    pub wall_b2: Vec4,
    pub floor_a2: Vec4,
    pub floor_b2: Vec4,
    pub moss2: Vec4,
    pub accent2: Vec4,
    /// x: secondary shader_mode (`< 0.0` disables mixing), y: resolved mix style,
    /// z: overburden sign (`+1.0` secondary is overburden, `-1.0` primary), w: hero pair code.
    pub mix_meta: Vec4,
    /// Material-plane sampling offset and spectral opacity; zero for physical terrain.
    pub echo: Vec4,
}

impl Default for CaveParams {
    fn default() -> Self {
        Self::for_surface(super::CaveSurface::Sculpted)
    }
}

impl CaveParams {
    pub(super) fn for_surface(surface: super::CaveSurface) -> Self {
        let def = surface.visual_def();
        Self {
            player: Vec4::new(0.0, 1.0, 0.0, -0.5),
            camera: Vec4::new(0.0, 10.0, 8.0, 1.5),
            wall_a: def.wall_a,
            wall_b: def.wall_b,
            floor_a: def.floor_a,
            floor_b: def.floor_b,
            moss: def.moss,
            accent: def.accent,
            light: Vec4::new(0.42, 0.0, 0.0, def.shader_mode),
            cut_origin: IVec4::new(0, 0, 0, -1),
            cut_columns: [UVec4::ZERO; 32],
            wall_a2: Vec4::ZERO,
            wall_b2: Vec4::ZERO,
            floor_a2: Vec4::ZERO,
            floor_b2: Vec4::ZERO,
            moss2: Vec4::ZERO,
            accent2: Vec4::ZERO,
            mix_meta: Vec4::new(-1.0, 0.0, 1.0, 0.0),
            echo: Vec4::ZERO,
        }
    }
}
