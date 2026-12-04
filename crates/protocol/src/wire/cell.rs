//! Visible cells, doors and traps.
use super::*;

/// A visible cell. Fields holding their default (false, empty, absent) are
/// omitted on the wire and read back as that default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CellView {
    /// Sampled object art; stair flags remain authoritative.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_presentation: Option<crate::ObjectPresentation>,
    /// Current server illumination, independent of sight or body awareness.
    #[serde(skip_serializing_if = "is_false")]
    pub lit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub door: Option<DoorView>,
    /// Discovered physical presence only; family stays absent until examined or witnessed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trap: Option<TrapView>,
    /// Cosmetic material of a solid cell, not a physical interaction rule.
    /// Floors and ceilings are ordinary seen solid cells; clients derive them.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// Stable opaque identity for remembering a disclosed cell.
    pub key: String,
    #[serde(skip_serializing_if = "is_false")]
    pub stairs_up: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub stairs_down: bool,
    pub position: Position,
    #[serde(skip_serializing_if = "is_false")]
    pub wall: bool,
    /// Unnamed anchor hint, disclosed only with this cell; no area membership.
    #[serde(skip_serializing_if = "is_false")]
    pub place_hint: bool,
    /// The asset a client draws it with, from its palette. Absent when the
    /// scenario names none; clients then fall back to their own look.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Observer-frame 6-bit mask of visible exposed faces on a solid cell
    /// (`bit 2*axis + side`, `0=-X, 1=+X, 2=-Y, 3=+Y, 4=-Z, 5=+Z`). Always `0`
    /// for open cells and body-awareness-only cells.
    #[serde(skip_serializing_if = "is_zero_u8")]
    pub visible_faces: u8,
    /// Sparse per-face overrides projected only for faces set in `visible_faces`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub face_overrides: Vec<crate::FaceOverrideView>,
    /// Optional index into `Observation::cell_styles` identifying this cell's
    /// area style (absent for unstyled cells).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<u8>,
}

impl CellView {
    pub(crate) fn valid_presentation(&self) -> bool {
        let object_ok = self.object_presentation.as_ref().is_none_or(|p| {
            p.validate().is_ok() && !self.wall && (self.stairs_up || self.stairs_down)
        });
        if !object_ok {
            return false;
        }
        if self.visible_faces & !0x3f != 0 {
            return false;
        }
        if !self.wall && (self.visible_faces != 0 || !self.face_overrides.is_empty()) {
            return false;
        }
        if self.face_overrides.len() > crate::MAX_FACE_OVERRIDES {
            return false;
        }
        let mut seen_faces = 0u8;
        for ov in &self.face_overrides {
            if ov.validate().is_err() {
                return false;
            }
            let bit = 1u8 << ov.face;
            if seen_faces & bit != 0 || self.visible_faces & bit == 0 {
                return false;
            }
            seen_faces |= bit;
        }
        true
    }
}
impl<'de> Deserialize<'de> for CellView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(default)]
            object_presentation: Option<crate::ObjectPresentation>,
            #[serde(default)]
            lit: bool,
            #[serde(default)]
            door: Option<DoorView>,
            #[serde(default)]
            trap: Option<TrapView>,
            #[serde(default)]
            material: String,
            key: String,
            #[serde(default)]
            stairs_up: bool,
            #[serde(default)]
            stairs_down: bool,
            position: Position,
            #[serde(default)]
            wall: bool,
            #[serde(default)]
            place_hint: bool,
            #[serde(default)]
            asset: Option<String>,
            #[serde(default)]
            visible_faces: u8,
            #[serde(default)]
            face_overrides: Vec<crate::FaceOverrideView>,
            #[serde(default)]
            style: Option<u8>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        let value = Self {
            object_presentation: f.object_presentation,
            lit: f.lit,
            door: f.door,
            trap: f.trap,
            material: f.material,
            key: f.key,
            stairs_up: f.stairs_up,
            stairs_down: f.stairs_down,
            position: f.position,
            wall: f.wall,
            place_hint: f.place_hint,
            asset: f.asset,
            visible_faces: f.visible_faces,
            face_overrides: f.face_overrides,
            style: f.style,
        };
        if !value.valid_presentation() {
            return Err(serde::de::Error::custom("invalid cell presentation"));
        }
        Ok(value)
    }
}

/// A disclosed trap family; no effect operands or discovery difficulty cross the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrapFamily {
    Rust,
    SleepingGas,
    TrapDoor,
    Arrow,
    BearTrap,
    Teleport,
    PoisonDart,
    Mysterious,
}

impl<'de> Deserialize<'de> for TrapFamily {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = TrapFamily;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a canonical trap family string")
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "rust" => Ok(TrapFamily::Rust),
                    "sleeping_gas" => Ok(TrapFamily::SleepingGas),
                    "trap_door" => Ok(TrapFamily::TrapDoor),
                    "arrow" => Ok(TrapFamily::Arrow),
                    "bear_trap" => Ok(TrapFamily::BearTrap),
                    "teleport" => Ok(TrapFamily::Teleport),
                    "poison_dart" => Ok(TrapFamily::PoisonDart),
                    "mysterious" => Ok(TrapFamily::Mysterious),
                    _ => Err(E::unknown_variant(
                        value,
                        &[
                            "rust",
                            "sleeping_gas",
                            "trap_door",
                            "arrow",
                            "bear_trap",
                            "teleport",
                            "poison_dart",
                            "mysterious",
                        ],
                    )),
                }
            }
        }
        d.deserialize_str(Visitor)
    }
}

impl TrapFamily {
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "rust trap",
            Self::SleepingGas => "sleeping gas trap",
            Self::TrapDoor => "trapdoor",
            Self::Arrow => "arrow trap",
            Self::BearTrap => "bear trap",
            Self::Teleport => "teleport trap",
            Self::PoisonDart => "poison dart trap",
            Self::Mysterious => "mysterious trap",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrapView {
    pub id: TrapTarget,
    #[serde(deserialize_with = "required_option")]
    pub family: Option<TrapFamily>,
    pub reachable: bool,
}
impl<'de> Deserialize<'de> for TrapView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            id: TrapTarget,
            #[serde(deserialize_with = "required_option")]
            family: Option<TrapFamily>,
            reachable: bool,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            id: fields.id,
            family: fields.family,
            reachable: fields.reachable,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorView {
    pub id: DoorTarget,
    pub name: String,
    pub description: String,
    pub open: bool,
    pub reachable: bool,
    /// Currently perceived standing cells from which this door can be reached.
    /// These disclose no unobserved geometry and are not a planned route.
    pub approaches: Vec<String>,
    /// The asset a client draws it with, from its palette. Absent when the
    /// scenario names none; clients then fall back to their own look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}
