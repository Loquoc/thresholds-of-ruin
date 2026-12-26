use super::*;
use crate::cave::{CaveStyle, FaceStyle};
use tor_protocol::{EchoCell, PlaneEcho};

#[derive(Clone, Copy)]
struct SourceStone {
    at: IVec3,
    style: CaveStyle,
    face: FaceStyle,
}

#[derive(Default)]
pub(crate) struct EchoScene {
    entities: Vec<Entity>,
    known: HashMap<String, SourceStone>,
    scope: Option<(tor_protocol::StreamId, tor_protocol::BranchId)>,
    offset: IVec3,
}

impl EchoScene {
    pub(super) fn clear(&mut self, commands: &mut Commands) {
        for entity in self.entities.drain(..) {
            commands.entity(entity).try_despawn();
        }
    }

    pub(super) fn update(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<CaveMaterial>,
        palette: &mut Palette,
        game: &Game,
        view: &View,
    ) {
        // A teleport advances the snapshot epoch, but the same observer's
        // material keys remain valid on this stream and branch.
        if !self.scope.as_ref().is_some_and(|(stream, branch)| {
            stream == &view.context.stream && branch == &view.branch
        }) {
            self.known.clear();
            self.scope = Some((view.context.stream.clone(), view.branch.clone()));
        }
        if view.has_planes {
            for cell in view.visible.iter().filter(|c| c.wall) {
                let at = bevy_cell(ivec(cell.position) + game.offset);
                if game.cave.solids.contains_key(&at) {
                    self.known.insert(
                        cell.key.clone(),
                        SourceStone {
                            at,
                            style: game.cave.cell_styles.get(&at).copied().unwrap_or_default(),
                            face: game.cave.face_styles.get(&at).copied().unwrap_or_default(),
                        },
                    );
                }
            }
        }
        if self.offset == game.offset
            && game
                .view
                .as_ref()
                .is_some_and(|old| old.feet == view.feet && old.echoes == view.echoes)
        {
            return;
        }
        self.clear(commands);
        self.offset = game.offset;
        for layer in &view.echoes {
            let source = source_origin(layer, &self.known).unwrap_or(bevy_cell(game.offset));
            let shift = (bevy_cell(game.offset) - source).as_vec3();
            let (mut terrain, chunks) = echo_terrain(layer, &self.known, source, view.feet.z);
            let mut variants = HashMap::new();
            for chunk in chunks {
                let built = terrain.build(chunk);
                let mut surfaces = Vec::new();
                if let Some(rock) = built.rock {
                    surfaces.push((palette.cave_mat.clone(), rock));
                }
                surfaces.extend(
                    built
                        .styled_rock
                        .into_iter()
                        .map(|(surface, mesh)| (palette.surface_mat(surface, materials), mesh)),
                );
                surfaces.extend(
                    built
                        .mixed_rock
                        .into_iter()
                        .map(|(mix, mesh)| (palette.mixed_mat(mix, materials), mesh)),
                );
                for (original, mesh) in surfaces {
                    let layers = variants.entry(original.id()).or_insert_with(|| {
                        let original = materials.get(&original).expect("terrain palette material");
                        let floor = (source.y + view.feet.z) as f32 - 0.5;
                        let [variant, veil] = seen_through(original, shift, floor);
                        [
                            (materials.add(variant), Vec3::ZERO),
                            (materials.add(veil), Vec3::new(0.045, 0.15, -0.035)),
                        ]
                    });
                    let mesh = meshes.add(mesh);
                    for (material, lift) in layers.iter() {
                        self.entities.push(
                            commands
                                .spawn((
                                    Mesh3d(mesh.clone()),
                                    MeshMaterial3d(material.clone()),
                                    Transform::from_translation(shift + *lift),
                                    lighting::Appearance::Lit,
                                    Unshadowed::default(),
                                ))
                                .id(),
                        );
                    }
                }
            }
        }
    }
}

/// How the light of this plane treats the rock of another.
#[derive(Bundle, Default)]
pub(crate) struct Unshadowed(bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver);

/// Rock of another plane, and the mist that drifts over it. Both are blended,
/// which is a shader of its own that has to be ready before the first crossing.
pub(crate) fn seen_through(original: &CaveMaterial, shift: Vec3, floor: f32) -> [CaveMaterial; 2] {
    let mut variant = original.clone();
    variant.base.alpha_mode = AlphaMode::Blend;
    variant.base.fog_enabled = false;
    // Another plane's rock is built apart from the atlas.
    variant.extension.paint = None;
    variant.extension.relief = None;
    let params = &mut variant.extension.params;
    params.echo = (-shift).extend(0.67);
    params.player.w = floor;
    params.cut_origin = IVec4::ZERO;
    params.cut_columns.fill(UVec4::ZERO);
    let mut veil = variant.clone();
    veil.extension.params.echo.w = -0.28;
    [variant, veil]
}

// The same cell key is used on both planes. Restore the material chart's
// procedural coordinates even if a plane shift reset the local camera origin.
fn source_origin(layer: &PlaneEcho, known: &HashMap<String, SourceStone>) -> Option<IVec3> {
    let mut votes = HashMap::new();
    for c in &layer.cells {
        if let Some(src) = known.get(&c.key) {
            *votes
                .entry(src.at - bevy_cell(ivec(c.position)))
                .or_insert(0usize) += 1;
        }
    }
    votes
        .into_iter()
        .max_by_key(|(at, n)| (*n, at.to_array()))
        .map(|(at, _)| at)
}

fn disclosed_style(cell: &EchoCell) -> CaveStyle {
    let form = match cell.material.as_str() {
        "stone" => Some("shell.coursed".into()),
        "wood" => Some("shell.planked".into()),
        _ => None,
    };
    CaveStyle::from_atmosphere(Some(&tor_protocol::AtmosphereView {
        surface: Some(cell.material.clone()),
        form,
        ..default()
    }))
}

fn echo_terrain(
    layer: &PlaneEcho,
    known: &HashMap<String, SourceStone>,
    origin: IVec3,
    feet_z: i32,
) -> (CaveWorld, HashSet<IVec3>) {
    let mut terrain = CaveWorld::default();
    let mut solids = HashMap::new();
    let mut open = HashMap::new();
    let mut styles = HashMap::new();
    let mut faces = HashMap::new();
    let mut chunks = HashSet::new();
    let air: HashSet<_> = layer
        .cells
        .iter()
        .filter(|c| !c.wall)
        .map(|c| ivec(c.position))
        .collect();
    for c in layer
        .cells
        .iter()
        .filter(|c| c.position.z.saturating_sub(feet_z) < 2)
    {
        let pos = ivec(c.position);
        let at = bevy_cell(pos) + origin;
        if !c.wall {
            open.insert(at, lighting::Appearance::Lit);
            continue;
        }
        solids.insert(
            at,
            Solid {
                key: hash(&c.key),
                lit: true,
                seen: true,
            },
        );
        chunks.insert(cave::chunk_of(at));
        let src = known.get(&c.key);
        styles.insert(at, src.map_or_else(|| disclosed_style(c), |s| s.style));
        let mut face = src.map(|s| s.face).unwrap_or_default();
        // A remembered decoration may appear only on the side currently disclosed.
        let mut mask = 0;
        for (i, d) in [
            IVec3::NEG_X,
            IVec3::X,
            IVec3::NEG_Y,
            IVec3::Y,
            IVec3::NEG_Z,
            IVec3::Z,
        ]
        .into_iter()
        .enumerate()
        {
            if air.contains(&pos.saturating_add(d)) {
                mask |= 1 << i;
            }
        }
        face.retain_faces(mask);
        faces.insert(at, face);
    }
    terrain.update(solids, open, HashSet::new());
    terrain.update_styles(styles, faces);
    (terrain, chunks)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn echo_uses_source_coordinates_and_real_surface_for_disclosed_stone() {
        use crate::cave::CaveSurface;
        use tor_protocol::PlaneRef;
        let wall = EchoCell {
            key: "rock".into(),
            position: Position { x: 2, y: 3, z: -1 },
            wall: true,
            material: "stone".into(),
        };
        let air = EchoCell {
            key: "air".into(),
            position: Position { x: 2, y: 3, z: 0 },
            wall: false,
            material: String::new(),
        };
        let layer = PlaneEcho {
            plane: PlaneRef {
                key: "m".into(),
                description: "material".into(),
                known: true,
            },
            cells: vec![wall, air],
            actors: vec![],
        };
        let at = IVec3::new(12, -1, 7);
        let sample = SourceStone {
            at,
            style: CaveStyle {
                surface: CaveSurface::Ancient,
                ..default()
            },
            face: FaceStyle::default(),
        };
        let known = HashMap::from([("rock".to_owned(), sample)]);
        let origin = source_origin(&layer, &known).unwrap();
        assert_eq!(origin, IVec3::new(10, 0, 4));
        let (mut terrain, chunks) = echo_terrain(&layer, &known, origin, 0);
        assert_eq!(terrain.solids.len(), 1);
        assert_eq!(terrain.solids[&at].key, hash("rock"));
        assert!(terrain.open.contains_key(&(at + IVec3::Y)));
        assert_eq!(terrain.cell_styles[&at].surface, CaveSurface::Ancient);
        assert!(terrain
            .build(*chunks.iter().next().unwrap())
            .styled_rock
            .iter()
            .any(|(s, _)| *s == CaveSurface::Ancient));
        assert_eq!(disclosed_style(&layer.cells[0]).surface, CaveSurface::Stone);
    }
}
