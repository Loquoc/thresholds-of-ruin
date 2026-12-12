//! Disclosed place atmosphere and sparse per-face scenery overrides.
//!
//! Purely procedural biome decorations are sent as compact rules inside
//! [`AtmosphereView`] and evaluated deterministically in `client-common` from
//! `(cell_key, face_normal, recipe)`. Explicitly authored marks and runtime
//! terrain mutations travel sparsely as [`FaceOverrideView`] entries gated by
//! [`CellView::visible_faces`](crate::CellView::visible_faces).

use serde::{Deserialize, Serialize};

/// Maximum distinct cell styles referenced in one observation's style table.
pub const MAX_CELL_STYLES: usize = 32;
/// Maximum procedural decoration rules disclosed for one area.
pub const MAX_ATMOSPHERE_DECORATIONS: usize = 16;
/// Maximum face overrides on one solid cell (one per exposed face).
pub const MAX_FACE_OVERRIDES: usize = 6;
/// Maximum distinct marks on one overridden face.
pub const MAX_FACE_MARKS: usize = 8;
/// Maximum UTF-8 byte length for any semantic atmosphere token or rule ID.
pub const MAX_ATMOSPHERE_TOKEN_BYTES: usize = 64;

/// Exposed solid face index (`0..6`) to outward unit normal.
///
/// Matches `tor_world` face bit indexing: `2 * axis + side`, where `side = 0`
/// is `-1` and `side = 1` is `+1`.
pub const fn face_normal(face: u8) -> Option<[i8; 3]> {
    match face {
        0 => Some([-1, 0, 0]),
        1 => Some([1, 0, 0]),
        2 => Some([0, -1, 0]),
        3 => Some([0, 1, 0]),
        4 => Some([0, 0, -1]),
        5 => Some([0, 0, 1]),
        _ => None,
    }
}

/// Outward unit normal to exposed solid face index (`0..6`).
pub const fn normal_face(normal: [i8; 3]) -> Option<u8> {
    match normal {
        [-1, 0, 0] => Some(0),
        [1, 0, 0] => Some(1),
        [0, -1, 0] => Some(2),
        [0, 1, 0] => Some(3),
        [0, 0, -1] => Some(4),
        [0, 0, 1] => Some(5),
        _ => None,
    }
}

/// Which exposed solid faces a procedural decoration rule targets.
///
/// Gravity-relative selectors (`support`, `overhead`, `lateral`) resolve
/// against the local gravity vector rather than assuming `+Z` is a floor.
/// Explicit local-axis selectors (`+x`..`-z`) allow coordinate-aligned rules in
/// zero-gravity or gravity-less spaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FaceSelector {
    #[serde(rename = "support")]
    Support,
    #[serde(rename = "overhead")]
    Overhead,
    #[serde(rename = "lateral")]
    Lateral,
    #[serde(rename = "any")]
    Any,
    #[serde(rename = "+x")]
    PosX,
    #[serde(rename = "-x")]
    NegX,
    #[serde(rename = "+y")]
    PosY,
    #[serde(rename = "-y")]
    NegY,
    #[serde(rename = "+z")]
    PosZ,
    #[serde(rename = "-z")]
    NegZ,
}

impl FaceSelector {
    /// Whether an exposed face with outward unit `normal` matches this selector
    /// under `gravity` (in the same coordinate frame as `normal`).
    pub fn matches_face(self, normal: [i8; 3], gravity: Option<[i8; 3]>) -> bool {
        match self {
            Self::Any => true,
            Self::PosX => normal == [1, 0, 0],
            Self::NegX => normal == [-1, 0, 0],
            Self::PosY => normal == [0, 1, 0],
            Self::NegY => normal == [0, -1, 0],
            Self::PosZ => normal == [0, 0, 1],
            Self::NegZ => normal == [0, 0, -1],
            Self::Support | Self::Overhead | Self::Lateral => {
                let Some(g) = gravity else {
                    return false;
                };
                if g == [0, 0, 0] {
                    return false;
                }
                let dot = i16::from(normal[0]) * i16::from(g[0])
                    + i16::from(normal[1]) * i16::from(g[1])
                    + i16::from(normal[2]) * i16::from(g[2]);
                match self {
                    Self::Support => dot < 0,
                    Self::Overhead => dot > 0,
                    Self::Lateral => dot == 0,
                    _ => unreachable!(),
                }
            }
        }
    }
}

/// Relative density for a procedural decoration rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecorationCoverage {
    Sparse,
    Moderate,
    Dense,
}

/// One deterministic procedural decoration rule disclosed for an area.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecorationRuleView {
    pub id: String,
    pub pattern: String,
    pub on: FaceSelector,
    pub coverage: DecorationCoverage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

impl DecorationRuleView {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !valid_token(&self.id) {
            return Err("invalid decoration rule id");
        }
        if !valid_dotted_token(&self.pattern) {
            return Err("invalid decoration pattern");
        }
        if let Some(tone) = &self.tone {
            if !valid_dotted_token(tone) {
                return Err("invalid decoration tone");
            }
        }
        Ok(())
    }
}

/// Valid semantic mix interaction styles for [`AtmosphereMixView::style`].
pub const ATMOSPHERE_MIX_STYLES: &[&str] = &["auto", "ruined", "encrusted", "veined", "layered"];

/// Pairwise secondary biome mix composited onto an area or cell's primary
/// atmosphere. `weight` is the integer percentage (`1..=99`) of the secondary
/// biome so wire values remain exact and deterministic.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtmosphereMixView {
    pub secondary_surface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_form: Option<String>,
    /// Percentage of the secondary biome (`1..=99`).
    pub weight: u8,
    /// Optional interaction hint: `"auto"`, `"ruined"`, `"encrusted"`, `"veined"`, or `"layered"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

impl AtmosphereMixView {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=99).contains(&self.weight) {
            return Err("atmosphere mix weight must be between 1 and 99");
        }
        if !valid_dotted_token(&self.secondary_surface) {
            return Err("invalid atmosphere mix secondary_surface token");
        }
        if let Some(form) = &self.secondary_form {
            if !valid_dotted_token(form) {
                return Err("invalid atmosphere mix secondary_form token");
            }
        }
        if let Some(style) = &self.style {
            if !ATMOSPHERE_MIX_STYLES.contains(&style.as_str()) {
                return Err("invalid atmosphere mix style");
            }
        }
        Ok(())
    }
}

/// Disclosed atmospheric defaults and procedural decoration rules for the
/// observer's current area.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtmosphereView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    /// Observer-frame unit gravity axis (`[-1|0|1; 3]`, at most one nonzero
    /// component), used to evaluate gravity-relative `FaceSelector`s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravity: Option<[i8; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decorations: Vec<DecorationRuleView>,
    /// Optional pairwise biome mix composited onto this area or cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<AtmosphereMixView>,
}

impl AtmosphereView {
    pub fn is_empty(&self) -> bool {
        self.form.is_none()
            && self.surface.is_none()
            && self.finish.is_none()
            && self.tone.is_none()
            && self.sound.is_none()
            && self.scent.is_none()
            && self.air.is_none()
            && self.exposure.is_none()
            && self.effect.is_none()
            && self.gravity.is_none()
            && self.decorations.is_empty()
            && self.mix.is_none()
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        for field in [
            &self.form,
            &self.surface,
            &self.finish,
            &self.tone,
            &self.sound,
            &self.scent,
            &self.air,
            &self.exposure,
            &self.effect,
        ]
        .into_iter()
        .flatten()
        {
            if !valid_dotted_token(field) {
                return Err("invalid atmosphere vocabulary token");
            }
        }
        if let Some(g) = self.gravity {
            if !valid_unit_gravity(g) {
                return Err("invalid atmosphere gravity axis");
            }
        }
        if self.decorations.len() > MAX_ATMOSPHERE_DECORATIONS {
            return Err("too many atmosphere decoration rules");
        }
        for rule in &self.decorations {
            rule.validate()?;
        }
        if let Some(mix) = &self.mix {
            mix.validate()?;
        }
        Ok(())
    }
}

/// Sparse per-face override projected only for visible faces of a solid cell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceOverrideView {
    /// Observer-frame face index (`0..6`).
    pub face: u8,
    /// Optional index into `Observation::cell_styles` overriding the owning
    /// cell's area style for this face (used on shared dividing walls between
    /// different biomes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppress_procedural: bool,
}

impl FaceOverrideView {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.face >= 6 {
            return Err("invalid face index");
        }
        for field in [&self.form, &self.surface, &self.finish, &self.tone]
            .into_iter()
            .flatten()
        {
            if !valid_dotted_token(field) {
                return Err("invalid face override vocabulary token");
            }
        }
        if self.marks.len() > MAX_FACE_MARKS {
            return Err("too many marks on face override");
        }
        for mark in &self.marks {
            if !valid_dotted_token(mark) {
                return Err("invalid face override mark token");
            }
        }
        Ok(())
    }
}

/// Validate a rule identifier (`[a-z0-9_-]+`, bounded).
pub fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ATMOSPHERE_TOKEN_BYTES
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Validate a dotted lowercase semantic vocabulary token.
pub fn valid_dotted_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ATMOSPHERE_TOKEN_BYTES
        && value.split('.').all(valid_token)
}

/// Validate an observer-frame unit gravity axis: `[0, 0, 0]` or one axis `±1`.
pub fn valid_unit_gravity(g: [i8; 3]) -> bool {
    let mut nonzero = 0u8;
    for component in g {
        match component {
            -1 | 1 => nonzero += 1,
            0 => {}
            _ => return false,
        }
    }
    nonzero <= 1
}

/// Semantic vocabulary axes shared across scenario authoring, server
/// validation, protocol projection, and all clients.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VocabularyAxis {
    Form,
    Surface,
    Finish,
    Tone,
    Sound,
    Scent,
    Air,
    Exposure,
    Effect,
    Pattern,
}

/// Classification of a dotted semantic token against the canonical registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenMatch {
    /// Exact canonical token known to server and clients.
    Exact,
    /// Unknown dotted child token whose nearest known ancestor is `parent`.
    ChildOf(&'static str),
    /// Invalid syntax or no known canonical token/ancestor on this axis.
    Unknown,
}

pub const CANONICAL_FORMS: &[&str] = &[
    "shell",
    "shell.sculpted",
    "shell.cut",
    "shell.coursed",
    "shell.planked",
    "shell.packed",
];

pub const CANONICAL_SURFACES: &[&str] = &[
    "stone",
    "stone.limestone",
    "stone.basalt",
    "stone.granite",
    "stone.sandstone",
    "stone.ashlar",
    "stone.megalith",
    "stone.ruin_slate",
    "stone.sewer_brick",
    "stone.fungal",
    "stone.waterworn",
    "earth.rootbound",
    "stone.geode",
    "stone.talus",
    "stone.sinter",
    "stone.obsidian",
    "earth",
    "earth.clay",
    "earth.sand",
    "earth.packed",
    "wood",
    "wood.timber",
    "metal",
    "metal.iron",
    "plaster",
    "ice",
    "ice.glacial",
];

pub const CANONICAL_FINISHES: &[&str] = &[
    "finish",
    "finish.matte",
    "finish.damp",
    "finish.worn",
    "finish.painted",
    "finish.frosted",
];

pub const CANONICAL_TONES: &[&str] = &[
    "pale", "charcoal", "slate", "ochre", "moss", "rust", "frost", "iron", "violet", "warm", "grey",
];

pub const CANONICAL_SOUNDS: &[&str] = &[
    "ambient",
    "ambient.quiet",
    "ambient.drip",
    "ambient.drip.occasional",
    "ambient.wind",
    "ambient.leaves",
    "ambient.water",
    "ambient.echo",
];

pub const CANONICAL_SCENTS: &[&str] = &[
    "scent",
    "scent.earth",
    "scent.wood",
    "scent.stale",
    "scent.wax",
];

pub const CANONICAL_AIR: &[&str] = &["air", "cool", "still", "breezy", "close"];

pub const CANONICAL_EXPOSURES: &[&str] = &[
    "exposure",
    "exposure.enclosed",
    "exposure.sheltered",
    "exposure.open",
];

pub const CANONICAL_EFFECTS: &[&str] = &[
    "effect",
    "effect.haze",
    "effect.dust",
    "effect.embers",
    "effect.chill",
];

pub const CANONICAL_PATTERNS: &[&str] = &[
    "relief",
    "relief.ribs",
    "relief.flowstone",
    "relief.columns",
    "relief.ropy",
    "relief.spiral",
    "relief.panel",
    "relief.coffer",
    "relief.incised",
    "relief.star_lozenge",
    "relief.niche",
    "relief.strata_ledge",
    "relief.roots",
    "relief.rivets",
    "relief.grate",
    "relief.beams",
    "mark",
    "mark.band",
    "mark.stain",
    "mark.wear",
    "mark.tool",
    "mark.scorch",
    "cover",
    "cover.scatter",
    "cover.growth",
    "cover.ash",
    "cover.frost",
    "cover.sand_drift",
    "formation",
    "formation.crystal",
    "formation.amethyst",
    "formation.ice_spire",
    "formation.icicle",
    "formation.spire",
    "formation.rubble",
    "formation.stalagmite",
    "formation.stalactite",
    "formation.lava_drip",
];

impl VocabularyAxis {
    pub const fn canonical_tokens(self) -> &'static [&'static str] {
        match self {
            Self::Form => CANONICAL_FORMS,
            Self::Surface => CANONICAL_SURFACES,
            Self::Finish => CANONICAL_FINISHES,
            Self::Tone => CANONICAL_TONES,
            Self::Sound => CANONICAL_SOUNDS,
            Self::Scent => CANONICAL_SCENTS,
            Self::Air => CANONICAL_AIR,
            Self::Exposure => CANONICAL_EXPOSURES,
            Self::Effect => CANONICAL_EFFECTS,
            Self::Pattern => CANONICAL_PATTERNS,
        }
    }

    pub fn classify(self, token: &str) -> TokenMatch {
        if !valid_dotted_token(token) {
            return TokenMatch::Unknown;
        }
        let table = self.canonical_tokens();
        if table.contains(&token) {
            return TokenMatch::Exact;
        }
        let mut current = token;
        while let Some((parent, _)) = current.rsplit_once('.') {
            if let Some(&known) = table.iter().find(|&&k| k == parent) {
                return TokenMatch::ChildOf(known);
            }
            current = parent;
        }
        TokenMatch::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_selector_follows_gravity_and_zero_g() {
        let standard = Some([0, 0, -1]);
        assert!(FaceSelector::Support.matches_face([0, 0, 1], standard));
        assert!(!FaceSelector::Support.matches_face([0, 0, -1], standard));
        assert!(FaceSelector::Overhead.matches_face([0, 0, -1], standard));
        assert!(FaceSelector::Lateral.matches_face([1, 0, 0], standard));
        assert!(!FaceSelector::Lateral.matches_face([0, 0, 1], standard));

        // Sideways gravity (+X): support is -X, overhead is +X, lateral is ±Y/±Z.
        let sideways = Some([1, 0, 0]);
        assert!(FaceSelector::Support.matches_face([-1, 0, 0], sideways));
        assert!(FaceSelector::Overhead.matches_face([1, 0, 0], sideways));
        assert!(FaceSelector::Lateral.matches_face([0, 0, 1], sideways));
        assert!(!FaceSelector::Support.matches_face([0, 0, 1], sideways));

        // Zero gravity: gravity-relative selectors match nothing; Any and explicit axes match.
        for g in [None, Some([0, 0, 0])] {
            assert!(!FaceSelector::Support.matches_face([0, 0, 1], g));
            assert!(!FaceSelector::Overhead.matches_face([0, 0, -1], g));
            assert!(!FaceSelector::Lateral.matches_face([1, 0, 0], g));
            assert!(FaceSelector::Any.matches_face([0, 0, 1], g));
            assert!(FaceSelector::PosZ.matches_face([0, 0, 1], g));
        }
    }

    #[test]
    fn face_normal_round_trips() {
        for face in 0..6u8 {
            let n = face_normal(face).unwrap();
            assert_eq!(normal_face(n), Some(face));
        }
        assert_eq!(face_normal(6), None);
    }

    #[test]
    fn atmosphere_and_override_validation_bounds() {
        let valid = AtmosphereView {
            form: Some("shell.sculpted".into()),
            surface: Some("stone.limestone".into()),
            finish: Some("finish.damp".into()),
            gravity: Some([0, 0, -1]),
            decorations: vec![DecorationRuleView {
                id: "wall_folds".into(),
                pattern: "relief.ribs".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Sparse,
                tone: None,
            }],
            ..Default::default()
        };
        assert!(valid.validate().is_ok());

        let bad_gravity = AtmosphereView {
            gravity: Some([1, 1, 0]),
            ..Default::default()
        };
        assert!(bad_gravity.validate().is_err());

        let bad_face = FaceOverrideView {
            face: 6,
            ..Default::default()
        };
        assert!(bad_face.validate().is_err());
    }

    #[test]
    fn canonical_vocabulary_classifies_exact_children_and_unknowns() {
        assert_eq!(
            VocabularyAxis::Surface.classify("stone.limestone"),
            TokenMatch::Exact
        );
        assert_eq!(
            VocabularyAxis::Surface.classify("stone.limestone.fossil"),
            TokenMatch::ChildOf("stone.limestone")
        );
        assert_eq!(
            VocabularyAxis::Surface.classify("stone.exotic"),
            TokenMatch::ChildOf("stone")
        );
        assert_eq!(
            VocabularyAxis::Surface.classify("bogus.material"),
            TokenMatch::Unknown
        );
        assert_eq!(
            VocabularyAxis::Surface.classify("stone.megalith.lichened"),
            TokenMatch::ChildOf("stone.megalith")
        );
        assert_eq!(VocabularyAxis::Tone.classify("ochre"), TokenMatch::Exact);
        assert_eq!(VocabularyAxis::Tone.classify("purpl"), TokenMatch::Unknown);
        assert_eq!(
            VocabularyAxis::Pattern.classify("relief.beams"),
            TokenMatch::Exact
        );
        assert_eq!(
            VocabularyAxis::Effect.classify("effect.chill"),
            TokenMatch::Exact
        );
    }
}
