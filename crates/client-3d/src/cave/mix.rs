//! Pairwise biome mixing: data model, canonical pair bucketing, three-tier
//! interaction resolution (hero-pair -> explicit hint -> trait-driven rules),
//! and secondary-visual blending helpers.
use super::{CaveForm, CaveParams, CaveStyle, CaveSurface};
use bevy::prelude::*;

/// Author/scene hint controlling how two biomes physically interact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MixStyle {
    /// Resolve automatically via hero-pair recipe, then surface/form traits.
    #[default]
    Auto,
    /// Constructed masonry/timber fractured along joints and partially buried.
    Ruined,
    /// Overburden creeping into rock crevices, seams, and corners.
    Encrusted,
    /// Geological strata, bands, or veins interlacing both surfaces.
    Veined,
    /// Gravity-biased vertical layering (heavier near floor/wall-foot).
    Layered,
}

/// Concrete shader/geometry mix mode after resolving [`MixStyle::Auto`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolvedMixStyle {
    Ruined,
    Encrusted,
    Veined,
    Layered,
}

impl ResolvedMixStyle {
    pub const fn shader_code(self) -> f32 {
        match self {
            Self::Ruined => 0.0,
            Self::Encrusted => 1.0,
            Self::Veined => 2.0,
            Self::Layered => 3.0,
        }
    }
}

/// Registered hero pairs with bespoke 3D structural mix features and tuned masks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeroPair {
    None,
    /// Coursed/ancient stone masonry broken and partially buried in packed earth.
    StoneEarth,
    /// Dark sculpted basalt encrusted with crystalline frost and ice wedges.
    BasaltIce,
    /// Planked timber splintering and rotting into packed earth.
    WoodEarth,
    /// Monumental ashlar/stone masonry half-buried in wind-drifted golden sandstone.
    AncientSand,
    /// Pale layered limestone interlaced with dark volcanic basalt dikes.
    LimestoneBasalt,
    /// Riveted dark iron plating frost-locked with crystalline ice shards.
    MetalIce,
    /// Moss-stained city sewer brickwork collapsing into dark subterranean mud.
    SewerEarth,
    /// Clean dungeon stonework overtaken by weeping algae-stained sewer channels.
    SewerStone,
    /// Bioluminescent mycelium and shelf-fungi overgrowing old stone/limestone.
    FungalStone,
    /// Glossy carved obsidian monoliths locked in jagged crystalline frost.
    ObsidianIce,
    SewerOutfall,
    RootedStone,
    MineGeode,
    MineFall,
    ThawVent,
    MegalithIce,
    MegalithEarth,
    MegalithRoots,
}

impl HeroPair {
    pub const fn shader_code(self) -> f32 {
        match self {
            Self::SewerOutfall => 11.0,
            Self::RootedStone => 12.0,
            Self::MineGeode => 13.0,
            Self::MineFall => 14.0,
            Self::ThawVent => 15.0,
            Self::MegalithIce => 16.0,
            Self::MegalithEarth => 17.0,
            Self::MegalithRoots => 18.0,
            Self::None => 0.0,
            Self::StoneEarth => 1.0,
            Self::BasaltIce => 2.0,
            Self::WoodEarth => 3.0,
            Self::AncientSand => 4.0,
            Self::LimestoneBasalt => 5.0,
            Self::MetalIce => 6.0,
            Self::SewerEarth => 7.0,
            Self::SewerStone => 8.0,
            Self::FungalStone => 9.0,
            Self::ObsidianIce => 10.0,
        }
    }

    /// Detect whether `(a, b)` matches a registered hero pair, returning
    /// `(hero, default_style, overburden_is_b)`.
    pub fn detect(a: CaveSurface, b: CaveSurface) -> Option<(Self, ResolvedMixStyle, bool)> {
        use CaveSurface::*;
        // The second material forms the deposits at each contact.
        for (base, deposit, pair, style) in [
            (
                Sewer,
                Watercourse,
                Self::SewerOutfall,
                ResolvedMixStyle::Layered,
            ),
            (Stone, Rootwork, Self::RootedStone, ResolvedMixStyle::Ruined),
            (MineRock, Geode, Self::MineGeode, ResolvedMixStyle::Veined),
            (MineRock, Talus, Self::MineFall, ResolvedMixStyle::Ruined),
            (Ice, Sinter, Self::ThawVent, ResolvedMixStyle::Encrusted),
            (
                Megalith,
                Ice,
                Self::MegalithIce,
                ResolvedMixStyle::Encrusted,
            ),
            (
                Megalith,
                Earth,
                Self::MegalithEarth,
                ResolvedMixStyle::Layered,
            ),
            (
                Megalith,
                Rootwork,
                Self::MegalithRoots,
                ResolvedMixStyle::Ruined,
            ),
        ] {
            if (a, b) == (base, deposit) || (b, a) == (base, deposit) {
                return Some((pair, style, b == deposit));
            }
        }
        let is_masonry = |s: CaveSurface| {
            matches!(
                s,
                CaveSurface::Stone | CaveSurface::Ancient | CaveSurface::Catacomb
            )
        };
        if a == CaveSurface::Sewer && b == CaveSurface::Earth {
            return Some((Self::SewerEarth, ResolvedMixStyle::Ruined, true));
        }
        if a == CaveSurface::Earth && b == CaveSurface::Sewer {
            return Some((Self::SewerEarth, ResolvedMixStyle::Ruined, false));
        }
        if is_masonry(a) && b == CaveSurface::Sewer {
            return Some((Self::SewerStone, ResolvedMixStyle::Layered, true));
        }
        if a == CaveSurface::Sewer && is_masonry(b) {
            return Some((Self::SewerStone, ResolvedMixStyle::Layered, false));
        }
        if (is_masonry(a) || a == CaveSurface::Limestone) && b == CaveSurface::Fungal {
            return Some((Self::FungalStone, ResolvedMixStyle::Encrusted, true));
        }
        if a == CaveSurface::Fungal && (is_masonry(b) || b == CaveSurface::Limestone) {
            return Some((Self::FungalStone, ResolvedMixStyle::Encrusted, false));
        }
        if a == CaveSurface::Obsidian && b == CaveSurface::Ice {
            return Some((Self::ObsidianIce, ResolvedMixStyle::Encrusted, true));
        }
        if a == CaveSurface::Ice && b == CaveSurface::Obsidian {
            return Some((Self::ObsidianIce, ResolvedMixStyle::Encrusted, false));
        }
        if is_masonry(a) && b == CaveSurface::Earth {
            return Some((Self::StoneEarth, ResolvedMixStyle::Ruined, true));
        }
        if a == CaveSurface::Earth && is_masonry(b) {
            return Some((Self::StoneEarth, ResolvedMixStyle::Ruined, false));
        }
        if a == CaveSurface::Basalt && b == CaveSurface::Ice {
            return Some((Self::BasaltIce, ResolvedMixStyle::Encrusted, true));
        }
        if a == CaveSurface::Ice && b == CaveSurface::Basalt {
            return Some((Self::BasaltIce, ResolvedMixStyle::Encrusted, false));
        }
        if a == CaveSurface::Wood && b == CaveSurface::Earth {
            return Some((Self::WoodEarth, ResolvedMixStyle::Ruined, true));
        }
        if a == CaveSurface::Earth && b == CaveSurface::Wood {
            return Some((Self::WoodEarth, ResolvedMixStyle::Ruined, false));
        }
        if is_masonry(a) && b == CaveSurface::Sandstone {
            return Some((Self::AncientSand, ResolvedMixStyle::Ruined, true));
        }
        if a == CaveSurface::Sandstone && is_masonry(b) {
            return Some((Self::AncientSand, ResolvedMixStyle::Ruined, false));
        }
        if a == CaveSurface::Limestone && b == CaveSurface::Basalt {
            return Some((Self::LimestoneBasalt, ResolvedMixStyle::Veined, true));
        }
        if a == CaveSurface::Basalt && b == CaveSurface::Limestone {
            return Some((Self::LimestoneBasalt, ResolvedMixStyle::Veined, false));
        }
        if a == CaveSurface::Metal && b == CaveSurface::Ice {
            return Some((Self::MetalIce, ResolvedMixStyle::Encrusted, true));
        }
        if a == CaveSurface::Ice && b == CaveSurface::Metal {
            return Some((Self::MetalIce, ResolvedMixStyle::Encrusted, false));
        }
        None
    }
}

/// Intrinsic structural role derived from `(CaveSurface, CaveForm)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceRole {
    /// Masonry, timber, metal, or hewn architecture that fractures along joints.
    Constructed,
    /// Loose dirt, packed earth, or creeping ice/frost that mounds and fills crevices.
    Loose,
    /// Continuous natural cavern rock that stratifies and veins.
    Natural,
}

impl SurfaceRole {
    pub fn classify(surface: CaveSurface, form: CaveForm) -> Self {
        match surface {
            CaveSurface::Earth | CaveSurface::Ice | CaveSurface::Fungal => Self::Loose,
            CaveSurface::Stone
            | CaveSurface::Ancient
            | CaveSurface::Catacomb
            | CaveSurface::Sewer
            | CaveSurface::Obsidian
            | CaveSurface::Wood
            | CaveSurface::Metal => Self::Constructed,
            _ => match form {
                CaveForm::Coursed | CaveForm::Planked | CaveForm::Cut => Self::Constructed,
                CaveForm::Packed => Self::Loose,
                CaveForm::Sculpted => Self::Natural,
            },
        }
    }
}

/// Pairwise secondary biome attached to a [`CaveStyle`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiomeMix {
    pub secondary_surface: CaveSurface,
    pub secondary_form: CaveForm,
    pub secondary_tint: Vec3,
    /// Fraction of the secondary biome in `0.0..=1.0`.
    pub weight: f32,
    pub style: MixStyle,
}

impl BiomeMix {
    pub fn new(secondary_surface: CaveSurface, secondary_form: CaveForm, weight: f32) -> Self {
        Self {
            secondary_surface,
            secondary_form,
            secondary_tint: Vec3::ONE,
            weight: weight.clamp(0.0, 1.0),
            style: MixStyle::Auto,
        }
    }

    pub fn with_style(mut self, style: MixStyle) -> Self {
        self.style = style;
        self
    }

    #[allow(dead_code)]
    pub fn with_tint(mut self, tint: Vec3) -> Self {
        self.secondary_tint = tint;
        self
    }
}

/// Canonical GPU material bucket key for a mixed pair of surfaces.
///
/// Always ordered `primary < secondary` so `(A, B, w)` and `(B, A, 1 - w)`
/// share one draw call and can smoothly interpolate weights across vertices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MixKey {
    pub primary: CaveSurface,
    pub secondary: CaveSurface,
    pub resolved_style: ResolvedMixStyle,
    pub overburden_is_secondary: bool,
    pub hero: HeroPair,
}

impl MixKey {
    /// Resolve `(a, form_a)` mixed with `weight_b` of `(b, form_b)` into a
    /// canonical [`MixKey`] and canonical `secondary_weight` in `0.0..=1.0`.
    /// Returns `None` if both sides are the same surface.
    pub fn canonical(
        a: CaveSurface,
        form_a: CaveForm,
        b: CaveSurface,
        form_b: CaveForm,
        weight_b: f32,
        hint: MixStyle,
    ) -> Option<(Self, f32)> {
        if a == b {
            return None;
        }
        let w = weight_b.clamp(0.0, 1.0);
        let (primary, p_form, secondary, s_form, canon_w) = if a < b {
            (a, form_a, b, form_b, w)
        } else {
            (b, form_b, a, form_a, 1.0 - w)
        };
        let (hero, default_style, default_overburden_secondary) = if let Some(detected) =
            HeroPair::detect(primary, secondary)
        {
            detected
        } else {
            let role_p = SurfaceRole::classify(primary, p_form);
            let role_s = SurfaceRole::classify(secondary, s_form);
            let (style, overburden_s) = match (role_p, role_s) {
                (SurfaceRole::Constructed, SurfaceRole::Loose) => (ResolvedMixStyle::Ruined, true),
                (SurfaceRole::Loose, SurfaceRole::Constructed) => (ResolvedMixStyle::Ruined, false),
                (SurfaceRole::Natural, SurfaceRole::Loose) => (ResolvedMixStyle::Encrusted, true),
                (SurfaceRole::Loose, SurfaceRole::Natural) => (ResolvedMixStyle::Encrusted, false),
                (SurfaceRole::Constructed, SurfaceRole::Natural) => {
                    (ResolvedMixStyle::Ruined, true)
                }
                (SurfaceRole::Natural, SurfaceRole::Constructed) => {
                    (ResolvedMixStyle::Ruined, false)
                }
                (SurfaceRole::Natural, SurfaceRole::Natural) => (ResolvedMixStyle::Veined, true),
                (SurfaceRole::Constructed, SurfaceRole::Constructed)
                | (SurfaceRole::Loose, SurfaceRole::Loose) => (ResolvedMixStyle::Layered, true),
            };
            (HeroPair::None, style, overburden_s)
        };
        let resolved_style = match hint {
            MixStyle::Auto => default_style,
            MixStyle::Ruined => ResolvedMixStyle::Ruined,
            MixStyle::Encrusted => ResolvedMixStyle::Encrusted,
            MixStyle::Veined => ResolvedMixStyle::Veined,
            MixStyle::Layered => ResolvedMixStyle::Layered,
        };
        Some((
            Self {
                primary,
                secondary,
                resolved_style,
                overburden_is_secondary: default_overburden_secondary,
                hero,
            },
            canon_w,
        ))
    }

    /// Whether either surface in this pair uses smoothed organic rock normals.
    pub fn is_organic_rock(self) -> bool {
        self.primary.is_organic_rock() || self.secondary.is_organic_rock()
    }

    /// Build the GPU uniform [`CaveParams`] for this canonical pair.
    pub fn cave_params(self) -> CaveParams {
        let mut params = self.primary.cave_params();
        let def_b = self.secondary.visual_def();
        params.wall_a2 = def_b.wall_a;
        params.wall_b2 = def_b.wall_b;
        params.floor_a2 = def_b.floor_a;
        params.floor_b2 = def_b.floor_b;
        params.moss2 = def_b.moss;
        params.accent2 = def_b.accent;
        params.mix_meta = Vec4::new(
            def_b.shader_mode,
            self.resolved_style.shader_code(),
            if self.overburden_is_secondary {
                1.0
            } else {
                -1.0
            },
            self.hero.shader_code(),
        );
        params
    }

    /// Perceptual roughness for the mixed `StandardMaterial` base.
    pub fn base_roughness(self) -> f32 {
        0.5 * (self.primary.visual_def().roughness + self.secondary.visual_def().roughness)
    }
}

/// Resolve the canonical `(MixKey, weight)` for a [`CaveStyle`], if it carries
/// an active mix (`weight` strictly inside `0.001..0.999` or explicit pair).
pub fn resolve_style_mix(style: CaveStyle) -> Option<(MixKey, f32)> {
    let mix = style.mix?;
    MixKey::canonical(
        style.surface,
        style.form,
        mix.secondary_surface,
        mix.secondary_form,
        mix.weight,
        mix.style,
    )
}

/// Linearly blend two RGB triplets by `w` (`0.0` = `a`, `1.0` = `b`).
pub fn lerp_rgb(a: [f32; 3], b: [f32; 3], w: f32) -> [f32; 3] {
    let t = w.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Deterministic spatial mask in `0.0..=1.0` estimating whether the secondary
/// biome covers a world-space vertex `p` at canonical `weight` (`0` = primary,
/// `1` = secondary). Used to blend mesh vertex displacement so constructed
/// blocks stay crisp where exposed while loose/natural overburden bulges.
pub fn vertex_mix_coverage(key: MixKey, weight: f32, world_pos: Vec3, support_dir: IVec3) -> f32 {
    let w = weight.clamp(0.0, 1.0);
    if w <= 0.001 {
        return 0.0;
    }
    if w >= 0.999 {
        return 1.0;
    }
    // World-space multi-frequency pseudo-noise matching the shader's spatial rhythm.
    let p = world_pos;
    let wave_low = ((p.x * 1.37 + p.z * 0.91).sin() * (p.y * 1.13 + p.x * 0.57).cos()) * 0.5 + 0.5;
    let wave_hi = ((p.x * 3.1 + p.y * 2.3 - p.z * 2.7).sin() * 0.5 + 0.5) * 0.35;
    // Gravity bias: overburden accumulates lower along `support_dir`.
    let height_in_cell = if support_dir != IVec3::ZERO {
        let h = p.dot(support_dir.as_vec3());
        (h - h.floor()).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let grav_bias = match key.resolved_style {
        ResolvedMixStyle::Ruined | ResolvedMixStyle::Layered => (0.5 - height_in_cell) * 0.28,
        ResolvedMixStyle::Encrusted => (0.5 - height_in_cell) * 0.14,
        ResolvedMixStyle::Veined => 0.0,
    };
    let overburden_w = if key.overburden_is_secondary {
        w
    } else {
        1.0 - w
    };
    let field = wave_low * 0.65 + wave_hi;
    let threshold = 1.0 - (overburden_w + grav_bias).clamp(0.02, 0.98);
    let overburden_cov = ((field - threshold) / 0.18 + 0.5).clamp(0.0, 1.0);
    if key.overburden_is_secondary {
        overburden_cov
    } else {
        1.0 - overburden_cov
    }
}
