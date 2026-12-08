/// Backend material identity. Future materials add their own physical properties;
/// appearance strings are never used to determine solidity or interaction rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Material {
    Stone,
}

impl Material {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stone => "stone",
        }
    }
}

/// Empty allocated space is distinct from both solid material and missing space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Terrain {
    Empty,
    Solid(Material),
}

/// Sparse per-face scenery override stored on a supporting solid cell and local
/// outward face (`0..6`: `-X, +X, -Y, +Y, -Z, +Z`).
///
/// Explicitly authored face marks and runtime terrain mutations (such as
/// excavation cuts) write here, superseding procedural biome decorations on
/// that face without requiring server-stored procedural patch geometry.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceOverride {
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

impl FaceOverride {
    /// Bare exposure applied when a solid cell is removed without an authored
    /// operation treatment: suppresses ancient procedural decorations on newly
    /// opened rock faces.
    pub fn bare_exposure() -> Self {
        Self {
            suppress_procedural: true,
            ..Default::default()
        }
    }

    /// Worked excavation exposure (`shell.cut` with shallow `mark.tool` nicks).
    pub fn excavated() -> Self {
        Self {
            form: Some("shell.cut".into()),
            marks: vec!["mark.tool".into()],
            suppress_procedural: true,
            ..Default::default()
        }
    }
}

/// One deterministic procedural decoration rule stored in authoritative world
/// region style state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleDecoration {
    pub id: String,
    pub pattern: String,
    /// Face selector string (`"support"`, `"overhead"`, `"lateral"`, `"any"`, `"+x"`..`"-z"`).
    pub on: String,
    /// Coverage string (`"sparse"`, `"moderate"`, `"dense"`).
    pub coverage: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

/// Authoritative pairwise biome mix stored on a [`RegionStyle`].
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct StyleMix {
    pub secondary_surface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_form: Option<String>,
    /// Percentage of the secondary biome (`1..=99`).
    pub weight: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

/// Authoritative resolved semantic style stored per region in `World`.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct RegionStyle {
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decorations: Vec<StyleDecoration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<StyleMix>,
}

/// Ordered axis-aligned style box inside a region (`min..=max`, inclusive).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleBox {
    pub id: String,
    pub min: [i32; 3],
    pub max: [i32; 3],
    /// Index into `RegionStyles::palette`.
    pub style: u8,
}

impl StyleBox {
    pub fn contains(&self, p: crate::Position) -> bool {
        p.x >= self.min[0]
            && p.x <= self.max[0]
            && p.y >= self.min[1]
            && p.y <= self.max[1]
            && p.z >= self.min[2]
            && p.z <= self.max[2]
    }
}

/// Authoritative per-region style table and spatial assignments.
/// Precedence for a cell: `cell_overrides` -> last matching `boxes` -> `default_style`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionStyles {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<RegionStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_style: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<StyleBox>,
    #[serde(
        default,
        skip_serializing_if = "std::collections::BTreeMap::is_empty",
        with = "crate::checkpoint_map"
    )]
    pub cell_overrides: std::collections::BTreeMap<[i32; 3], u8>,
}

impl RegionStyles {
    pub fn is_empty(&self) -> bool {
        self.palette.is_empty()
            || (self.default_style.is_none()
                && self.boxes.is_empty()
                && self.cell_overrides.is_empty())
    }

    /// Intern `style` into `palette`, returning its `u8` index (or `None` if palette is full).
    pub fn intern(&mut self, style: RegionStyle) -> Option<u8> {
        if let Some(pos) = self.palette.iter().position(|s| *s == style) {
            return u8::try_from(pos).ok();
        }
        let idx = u8::try_from(self.palette.len()).ok()?;
        self.palette.push(style);
        Some(idx)
    }

    /// Resolve the style index at `pos` (`cell_overrides` -> last matching `boxes` -> `default_style`).
    pub fn style_index_at(&self, pos: crate::Position) -> Option<u8> {
        if let Some(&idx) = self.cell_overrides.get(&[pos.x, pos.y, pos.z]) {
            return Some(idx);
        }
        for b in self.boxes.iter().rev() {
            if b.contains(pos) {
                return Some(b.style);
            }
        }
        self.default_style
    }

    /// Resolve the [`RegionStyle`] at `pos`, if any.
    pub fn style_at(&self, pos: crate::Position) -> Option<&RegionStyle> {
        let idx = self.style_index_at(pos)?;
        self.palette.get(usize::from(idx))
    }
}

/// Exposed solid face index (`0..6`) to outward unit normal.
pub const fn face_normal(face: u8) -> Option<[i64; 3]> {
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
pub const fn normal_face(normal: [i64; 3]) -> Option<u8> {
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

/// Convert a region-local face index (`0..6`) to an observer-frame face index
/// using `SightCell::rotation` (which maps observer vectors to local vectors).
pub fn local_face_to_observer(local_face: u8, rotation: u8) -> Option<u8> {
    let local_n = face_normal(local_face)?;
    let obs_n = crate::rotate_vector(crate::inverse_rotation(rotation), local_n);
    normal_face(obs_n)
}

/// Convert an observer-frame face index (`0..6`) to a region-local face index.
pub fn observer_face_to_local(obs_face: u8, rotation: u8) -> Option<u8> {
    let obs_n = face_normal(obs_face)?;
    let local_n = crate::rotate_vector(rotation, obs_n);
    normal_face(local_n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Extent, Location, Position, Region, RegionId, World};

    #[test]
    fn face_rotation_round_trips_all_24_cube_rotations() {
        for rot in 0..24u8 {
            for face in 0..6u8 {
                let obs = local_face_to_observer(face, rot).unwrap();
                assert_eq!(observer_face_to_local(obs, rot), Some(face));
            }
        }
    }

    #[test]
    fn visible_faces_excludes_back_side_of_wall_and_body_awareness() {
        let mut world = World::new(vec![], vec![]).unwrap();
        world
            .add_chamber(Region {
                id: RegionId(1),
                name: "test".into(),
                bounds: Extent::new(5, 3, 2).unwrap(),
            })
            .unwrap();
        // Place a pillar wall at (2, 1, 0) and (2, 1, 1).
        let pillar = Location {
            region: RegionId(1),
            position: Position { x: 2, y: 1, z: 0 },
        };
        world.set_wall(pillar, true).unwrap();
        let eye = Location {
            region: RegionId(1),
            position: Position { x: 0, y: 1, z: 1 },
        };
        let fast = world.eye_scene(eye, 0, 8);
        let oracle = world.eye_scene_reference(eye, 0, 8);
        assert_eq!(fast, oracle);
        let seen_pillar = fast.iter().find(|c| c.location == pillar).unwrap();
        // Standing at x=0, z=1 looking at pillar at x=2, z=0: -X (0) and +Z (5)
        // face the eye; +X (1) is the far side of the wall and must NOT be set.
        assert_ne!(seen_pillar.visible_faces & (1 << 0), 0);
        assert_ne!(seen_pillar.visible_faces & (1 << 5), 0);
        assert_eq!(seen_pillar.visible_faces & (1 << 1), 0);

        // Body awareness (neighborhood_scene) never discloses visual faces.
        let near = world.neighborhood_scene(
            Location {
                region: RegionId(1),
                position: Position { x: 1, y: 1, z: 0 },
            },
            0,
        );
        for cell in near {
            assert_eq!(cell.visible_faces, 0);
        }
    }

    #[test]
    fn excavation_updates_sparse_face_overrides_and_survives_detach_attach() {
        let mut world = World::new(vec![], vec![]).unwrap();
        world
            .add_chamber(Region {
                id: RegionId(1),
                name: "cave".into(),
                bounds: Extent::new(4, 3, 2).unwrap(),
            })
            .unwrap();
        // Solid block at (2,1,0) with an authored mark on its -X face (0),
        // backed by another solid cell at (3,1,0).
        let front = Location {
            region: RegionId(1),
            position: Position { x: 2, y: 1, z: 0 },
        };
        let back = Location {
            region: RegionId(1),
            position: Position { x: 3, y: 1, z: 0 },
        };
        world.set_wall(front, true).unwrap();
        world.set_wall(back, true).unwrap();
        let mark = FaceOverride {
            marks: vec!["relief.incised".into()],
            ..Default::default()
        };
        world.set_face_override(front, 0, mark).unwrap();
        assert!(world.face_override(front, 0).is_some());

        // Excavate `front`: its old mark disappears; `back`'s newly exposed -X face (0)
        // receives the excavation treatment (`shell.cut` + `mark.tool`).
        let cut = FaceOverride::excavated();
        world
            .set_wall_with_exposure(front, false, Some(&cut))
            .unwrap();
        assert!(world.face_override(front, 0).is_none());
        assert_eq!(world.face_override(back, 0), Some(&cut));

        // Region detach/attach preserves sparse overrides.
        let slice = world.detach_region(RegionId(1)).unwrap();
        world.attach_region(slice).unwrap();
        assert_eq!(world.face_override(back, 0), Some(&cut));

        // Re-filling `front` buries `back`'s -X face and removes its override.
        world.set_wall(front, true).unwrap();
        assert!(world.face_override(back, 0).is_none());
    }

    #[test]
    fn region_styles_precedence_and_slice_detach_attach_round_trip() {
        let region_id = RegionId(1);
        let region = Region {
            id: region_id,
            name: "test".into(),
            bounds: Extent::new(6, 6, 3).unwrap(),
        };
        let mut world = World::new(vec![region], vec![]).unwrap();

        let base = RegionStyle {
            surface: Some("stone.limestone".into()),
            ..Default::default()
        };
        let outer = RegionStyle {
            surface: Some("stone.basalt".into()),
            ..Default::default()
        };
        let inner = RegionStyle {
            surface: Some("ice.glacial".into()),
            ..Default::default()
        };
        let cell_ov = RegionStyle {
            surface: Some("metal.iron".into()),
            ..Default::default()
        };

        let mut styles = RegionStyles::default();
        let i_base = styles.intern(base.clone()).unwrap();
        let i_outer = styles.intern(outer.clone()).unwrap();
        let i_inner = styles.intern(inner.clone()).unwrap();
        let i_cell = styles.intern(cell_ov.clone()).unwrap();
        styles.default_style = Some(i_base);
        styles.boxes.push(StyleBox {
            id: "outer".into(),
            min: [1, 1, 0],
            max: [4, 4, 2],
            style: i_outer,
        });
        styles.boxes.push(StyleBox {
            id: "inner".into(),
            min: [2, 2, 0],
            max: [3, 3, 2],
            style: i_inner,
        });
        styles.cell_overrides.insert([2, 2, 0], i_cell);
        world.set_region_styles(region_id, styles);

        let loc = |x, y, z| Location {
            region: region_id,
            position: Position { x, y, z },
        };
        assert_eq!(world.style_at(loc(0, 0, 0)), Some(&base));
        assert_eq!(world.style_at(loc(1, 1, 0)), Some(&outer));
        assert_eq!(world.style_at(loc(3, 3, 0)), Some(&inner));
        assert_eq!(world.style_at(loc(2, 2, 0)), Some(&cell_ov));

        let loaded: World = serde_json::from_slice(&serde_json::to_vec(&world).unwrap()).unwrap();
        assert_eq!(loaded, world);
        let slice = world.detach_region(region_id).unwrap();
        assert_eq!(world.style_at(loc(0, 0, 0)), None);
        let loaded_slice = serde_json::from_slice(&serde_json::to_vec(&slice).unwrap()).unwrap();
        assert_eq!(slice, loaded_slice);
        world.attach_region(loaded_slice).unwrap();
        assert_eq!(world.style_at(loc(0, 0, 0)), Some(&base));
        assert_eq!(world.style_at(loc(3, 3, 0)), Some(&inner));
        assert_eq!(world.style_at(loc(2, 2, 0)), Some(&cell_ov));
    }

    #[test]
    fn region_style_overrides_use_ordered_compound_keys_without_changing_empty_encoding() {
        let legacy = r#"{"palette":[{"surface":"stone.limestone"}],"default_style":0}"#;
        let mut styles: RegionStyles = serde_json::from_str(legacy).unwrap();
        assert!(styles.cell_overrides.is_empty());
        assert_eq!(serde_json::to_string(&styles).unwrap(), legacy);

        styles.cell_overrides.insert([4, 2, 0], 0);
        styles.cell_overrides.insert([1, 4, 1], 0);
        let mut encoded = serde_json::to_value(&styles).unwrap();
        assert_eq!(
            encoded["cell_overrides"],
            serde_json::json!([[[1, 4, 1], 0], [[4, 2, 0], 0]])
        );
        assert_eq!(
            serde_json::from_value::<RegionStyles>(encoded.clone()).unwrap(),
            styles
        );
        for invalid in [
            serde_json::json!([[[1, 4, 1], 0], [[1, 4, 1], 0]]),
            serde_json::json!([[[4, 2, 0], 0], [[1, 4, 1], 0]]),
        ] {
            encoded["cell_overrides"] = invalid;
            assert!(serde_json::from_value::<RegionStyles>(encoded.clone()).is_err());
        }
    }
}
