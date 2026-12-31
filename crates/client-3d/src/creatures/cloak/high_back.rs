//! Gather a single lined panel between two nape studs. Fit its fall once to
//! the dressed spine. The sides stay behind the arms throughout the swing.
use super::*;
use crate::creatures::outfit::outerwear::{OuterwearAppearance as Style, OuterwearRecipe};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};

const PIVOT: Vec3 = Vec3::new(0., 0.53, -0.15);

pub(in crate::creatures) fn clasp(body: HumanoidBody, side: f32) -> Vec3 {
    Vec3::new(0.092 * side * body.build, 0.513, -0.182 * body.build)
}

pub(in crate::creatures) struct Panel {
    style: Style,
    cut: DrapeCut,
    lowered_hood: bool,
    anchor: Vec3,
    dorsal_gap: Option<DorsalGap>,
    hem: f32,
    depth: [f32; ROWS + 1],
}

impl Panel {
    pub(in crate::creatures) fn new(
        body: HumanoidBody,
        style: Style,
        cut: DrapeCut,
        support: crate::sdf::Sculpt,
        raised_hood: bool,
        dorsal_gap: Option<DorsalGap>,
    ) -> Self {
        let anchor = clasp(body, 1.) + Vec3::Z * 0.008;
        // A hanging fabric can fall clear of the waist. Following every
        // concavity of the armour would pull it back in under the rib cage.
        let mut rear = anchor.z;
        let depth = std::array::from_fn(|row| {
            if row == 0 {
                return rear;
            }
            let t = row as f32 / ROWS as f32;
            let y = anchor.y - cut.length * t;
            if y > 0. {
                for x in [-anchor.x, 0., anchor.x] {
                    if let Some(p) =
                        geometry::torso_surface_hit(&support, x / anatomy::HIP_SCALE.x, y, false)
                    {
                        rear = rear.min(p.z * anatomy::HIP_SCALE.z - THICKNESS - 0.006);
                    }
                }
            }
            rear - (0.035 * cut.length * t + 0.092 * (t * cut.length).powi(2))
        });
        // Limit the flare of short cuts. A short shoulder drop cannot
        // unfurl as much fabric as an ankle-length opera cloak.
        let hem = (0.185 * cut.fullness).min(0.135 + 0.305 * cut.length);
        Self {
            style,
            cut,
            anchor,
            dorsal_gap,
            lowered_hood: style == Style::HoodedCloak && !raised_hood,
            hem: hem * body.build,
            depth,
        }
    }

    // Shorten entire strands along the grain. Lifting just the final
    // rows of a deep tear can flip them over the row above.
    fn fall(&self, row: usize, u: f32, nick: f32) -> f32 {
        let t = row as f32 / ROWS as f32;
        let wear = match self.style {
            Style::FadedPall | Style::TatteredCape => {
                let bias = if self.style == Style::TatteredCape {
                    0.12 * (1. - u) * 0.5
                } else {
                    0.06 * u.abs()
                };
                bias + 0.22 * nick.powi(3) + 0.07 * (6. * u + 0.5).cos().abs()
            }
            Style::PieceOfCloth => {
                0.07 * (1. - u) + 0.18 * nick.powi(2) + 0.05 * (5. * u).sin().abs()
            }
            _ => return t,
        };
        t - wear * t * t
    }

    fn point(&self, row: usize, col: usize) -> Vec3 {
        let u = 2. * col as f32 / COLUMNS as f32 - 1.;
        let stride = if self.style == Style::PieceOfCloth {
            19
        } else {
            37
        };
        let nick = ((col * stride + col * col * 11) % 29) as f32 / 28.;
        let t = self.fall(row, u, nick);
        let edge = u.abs();
        let spread = t * (1.36 - 0.36 * t);
        let width = self.anchor.x + (self.hem - self.anchor.x) * spread;
        // Turn one side of the opera cloak around a rounded fold. The
        // lining is the reverse of this same panel. Carry the crease at
        // the start of the bend across the return to avoid self-contact.
        let turn = if self.style == Style::OperaCloak {
            let release = ((t - 0.30) / 0.65).clamp(0., 1.);
            (u - 1. + 0.55 * release * release * (3. - 2. * release)).max(0.)
        } else {
            0.
        };
        let grain = u - turn;
        let phase = PI * (grain * self.cut.folds as f32 * 0.6 + 0.27 * (4. * grain + 3. * t).sin());
        let folds = (1. + phase.cos()) * (0.006 + 0.014 * t) * (6. * t).min(1.);
        let mut y = self.anchor.y - self.cut.length * t - 0.016 * (1. - u * u) * (1. - t);
        // The centre falls into shallow nested arcs. Keep the hardware
        // fixed and let the crease fade into the long vertical folds.
        let gather = (1. - u * u) * (1. - t).powi(2) * (8. * t).min(1.);
        let pleat = (PI * (10. * t + 1.6 * u * u)).cos();
        let level = t * ROWS as f32;
        let above = level as usize;
        let depth = self.depth[above]
            + (self.depth[(above + 1).min(ROWS)] - self.depth[above]) * level.fract();
        let mut z = depth - folds - 0.021 * self.cut.length.min(1.) * gather * (1. + pleat);
        let mut x = width * grain;
        if turn > 0. {
            let radius = 0.085;
            let angle = (turn / radius).min(2.73);
            let tail = turn - angle * radius;
            let (sin, cos) = angle.sin_cos();
            x += width * (radius * sin + tail * cos);
            z -= width * (radius * (1. - cos) + tail * sin);
        }
        if matches!(
            self.style,
            Style::OperaCloak | Style::SlipperyCloak | Style::TatteredCape
        ) {
            x += 0.068 * t * t;
            z -= 0.085 * t * t * grain.abs().powi(3) * (1. + grain);
            y += 0.053 * u * t * t;
        }
        // Bias the free fabric toward the long corner. The return uses
        // the fold's grain coordinate so its lining stays tucked inside.
        if self.style == Style::OperaCloak {
            let sweep = t.powi(3) * (grain + 1.);
            x += 0.29 * width * sweep;
            z -= 0.040 * sweep + 0.018 * (turn * 21.).sin() * turn;
            y += 0.025 * (grain * 7. + 3. * t).sin() * t.powi(4);
        } else if matches!(self.style, Style::PieceOfCloth | Style::TatteredCape) {
            x += 0.090 * t.powi(3);
            z -= 0.024 * t * t * (1. + (5. * u + t).cos());
        }
        match self.style {
            Style::LeatherCloak => {
                // Successive pointed courses with a raised lip at each seam.
                y += (0.09 + 0.115 * t) * edge * (5. * t).min(1.);
                z -= 0.021 * (row % 5) as f32 / 4.;
            }
            Style::HoodedCloak if self.lowered_hood => {
                let cowl = (t - 0.23 + 0.14 * u * u) / 0.085;
                z -= 0.052 * (1. - u * u) * (1. - cowl * cowl).max(0.);
                y += 0.09 * edge * edge * t;
            }
            _ => {
                let lift = match self.cut.hem {
                    DrapeHem::Torn => 0.,
                    DrapeHem::Frayed => 0.04 * nick,
                    DrapeHem::Rounded => 0.12 * edge.powi(3),
                    DrapeHem::Rectangular => 0.018 * edge,
                };
                y += lift * t.powi(4);
            }
        }
        Vec3::new(x, y, z) - PIVOT
    }

    fn fit_dorsal_gap(&self, points: &mut [Vec3]) {
        let Some(gap) = self.dorsal_gap else {
            return;
        };
        // Fit the actual authored cross-section, including the asymmetric
        // sweep and torn grain, rather than its nominal unturned width.
        // One scale per row preserves the shape of the folds.
        for (row, vertices) in points
            .as_chunks_mut::<{ COLUMNS + 1 }>()
            .0
            .iter_mut()
            .enumerate()
        {
            let t = row as f32 / ROWS as f32;
            let pin_width = self.anchor.x * (1.0 - (t * 8.0).min(1.0));
            let scale = vertices.iter().fold(1.0_f32, |scale, point| {
                let limit = gap.limit(point.y + PIVOT.y).max(pin_width);
                scale.min(limit / point.x.abs().max(1e-5))
            });
            for point in vertices {
                point.x *= scale;
            }
        }
    }

    fn pigment(
        &self,
        recipe: &OuterwearRecipe,
        dye: tor_protocol::livery::Livery,
        row: usize,
        col: usize,
    ) -> Vec3 {
        let d = col.abs_diff(COLUMNS / 2);
        let cloth = recipe.cloth;
        match self.style {
            Style::OrnamentalCope if row >= ROWS - 3 || d >= COLUMNS / 2 - 2 => recipe.lining,
            Style::LeatherCloak if row.is_multiple_of(5) => cloth * 0.48,
            Style::LeatherCloak if d.is_multiple_of(8) => cloth * 0.66,
            Style::LeatherCloak if row % 5 == 4 => cloth * 1.3,
            Style::CoarseMantelet => cloth * (0.87 + 0.13 * ((row + col) % 3) as f32),
            Style::SlipperyCloak if d == COLUMNS / 2 || row == ROWS => {
                crate::props::Finish(dye).trim(Vec3::new(1., 0.83, 0.38))
            }
            Style::PieceOfCloth | Style::TatteredCape | Style::FadedPall => {
                let base = match self.style {
                    Style::PieceOfCloth if dye.primary.is_none() => Vec3::new(0.73, 0.53, 0.26),
                    Style::TatteredCape if dye.primary.is_none() => Vec3::new(0.55, 0.39, 0.23),
                    _ => cloth,
                };
                let t = row as f32 / ROWS as f32;
                let weather = ((col * 13 + row * 7) % 17) as f32 / 16.;
                base * (1. - t.powi(3) * (0.12 + 0.30 * weather))
            }
            _ => cloth,
        }
    }

    pub(in crate::creatures) fn spawn(
        self,
        commands: &mut Commands,
        library: &mut PropLibrary,
        meshes: &mut Assets<Mesh>,
        parent: Entity,
        ghost: bool,
        finish: Option<tor_protocol::livery::Livery>,
    ) -> Skin {
        let palette = self.style.recipe_dyed(finish);
        let dye = finish.unwrap_or_default();
        let mut points: Vec<_> = (0..GRID)
            .map(|i| self.point(i / (COLUMNS + 1), i % (COLUMNS + 1)))
            .collect();
        self.fit_dorsal_gap(&mut points);
        let mut normals = vec![Vec3::ZERO; GRID];
        surface_normals(&points, &mut normals);
        let (mesh, material) = if self.style == Style::OrnamentalCope && !ghost {
            // Modulate the shared brocade texture without allocating a material
            // per house. White leaves unassigned threads unchanged.
            let tint = crate::props::Finish(dye);
            let mut mesh = lined_mesh(0, &points, &normals, tint.secondary(Vec3::ONE), |r, c| {
                if r >= ROWS - 3 || c.abs_diff(COLUMNS / 2) >= COLUMNS / 2 - 2 {
                    tint.trim(Vec3::ONE)
                } else {
                    tint.primary(Vec3::ONE)
                }
            });
            if dye.primary.is_none() && dye.secondary.is_none() && dye.trim.is_none() {
                mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR);
            }
            let uv = (0..GRID)
                .map(|i| {
                    [
                        (i % (COLUMNS + 1)) as f32 / COLUMNS as f32,
                        (i / (COLUMNS + 1)) as f32 / ROWS as f32,
                    ]
                })
                .chain(std::iter::repeat_n(crate::surface::brocade::LINING, GRID))
                .collect::<Vec<_>>();
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
            (mesh, crate::surface::brocade::MATERIAL)
        } else {
            let mesh = lined_mesh(0, &points, &normals, palette.lining, |r, c| {
                self.pigment(&palette, dye, r, c)
            });
            (mesh, cloth_material(library, meshes, ghost, palette.satin))
        };

        Skin::bind(
            commands,
            meshes,
            parent,
            mesh,
            material,
            self.cut.length,
            Some(self.style),
        )
    }
}

/// Row rotations are relative to the moving drape pivot. The mesh remains
/// immutable even when this instance is installed from a worker world.
#[derive(Clone)]
pub(in crate::creatures) struct Skin {
    pub(in crate::creatures) pivot: Entity,
    rows: [Entity; ROWS],
    style: Option<Style>,
    parent: Entity,
}

impl Skin {
    pub(super) fn bind(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        parent: Entity,
        mut mesh: Mesh,
        material: Handle<StandardMaterial>,
        length: f32,
        style: Option<Style>,
    ) -> Self {
        // Both sides of the lining and the edge share each rigid cross-section.
        // The two pinned rows have the same rotation and share joint zero.
        let indices = (0..GRID * 2)
            .map(|i| {
                let row = (i % GRID) / (COLUMNS + 1);
                [row.saturating_sub(1) as u16, 0, 0, 0]
            })
            .collect();
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(indices),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            vec![[1.0f32, 0., 0., 0.]; GRID * 2],
        );
        let pivot = attach_cloth(commands, parent, meshes.add(mesh), material, length);
        let rows =
            std::array::from_fn(|_| commands.spawn((Transform::IDENTITY, ChildOf(pivot))).id());
        commands.queue(move |world: &mut World| {
            let inverse_bindposes = world
                .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                .add(SkinnedMeshInverseBindposes::from(vec![
                    Mat4::IDENTITY;
                    ROWS
                ]));
            if let Ok(mut entity) = world.get_entity_mut(pivot) {
                entity.insert(SkinnedMesh {
                    inverse_bindposes,
                    joints: rows.to_vec(),
                });
            }
        });
        Skin {
            pivot,
            rows,
            style,
            parent,
        }
    }

    pub(in crate::creatures) fn remap(&mut self, map: &impl Fn(Entity) -> Entity) {
        self.pivot = map(self.pivot);
        self.parent = map(self.parent);
        self.rows = self.rows.map(map);
    }

    pub(in crate::creatures) fn pose(&self, rotation: Quat, mut publish: impl FnMut(Entity, Quat)) {
        let inverse = rotation.inverse();
        for (i, &id) in self.rows.iter().enumerate() {
            let t = i as f32 / (ROWS - 1) as f32;
            let give = t * t * (3. - 2. * t);
            publish(id, inverse * Quat::IDENTITY.slerp(rotation, give));
        }
    }

    /// Read the actual installed mesh and propagated joint transforms during
    /// capture. This also catches stale bindings after worker transfer.
    pub(in crate::creatures) fn diagnostics(
        &self,
        meshes: &Assets<Mesh>,
        skins: &Query<(&Mesh3d, &SkinnedMesh)>,
        joints: &Query<&GlobalTransform>,
    ) -> Option<serde_json::Value> {
        let (handle, skin) = skins.get(self.pivot).ok()?;
        if skin.joints != self.rows {
            return None;
        }
        let mesh = meshes.get(&handle.0)?;
        let VertexAttributeValues::Float32x3(vertices) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
        else {
            return None;
        };
        let VertexAttributeValues::Uint16x4(indices) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)?
        else {
            return None;
        };
        let torso = joints.get(self.parent).ok()?.affine().inverse();
        let transforms = skin
            .joints
            .iter()
            .map(|&id| joints.get(id).map(|t| torso * t.affine()))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let rest =
            |i: usize| (Vec3::from_array(vertices[i]) + Vec3::from_array(vertices[i + GRID])) * 0.5;
        let point = |i: usize| transforms[indices[i][0] as usize].transform_point3(rest(i));
        let width = |r| point(index(r, 0)).distance(point(index(r, COLUMNS)));
        let pins = (0..=COLUMNS)
            .map(|i| point(i).distance(rest(i) + PIVOT))
            .fold(0., f32::max);
        Some(serde_json::json!({
            "layer":if self.style.is_some() {"high_back"} else {"free_back"},"style":self.style.map(|s| s.name()),"solves":0,
            "pattern_uvs":mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0),
            "skin_joints":skin.joints.len(),"pin_error":pins,"mesh":format!("{:?}",handle.0.id()),
            "anchor_width":width(0),"hem_width":width(ROWS),
            "top_max_z":(0..=COLUMNS).map(|i|point(i).z).fold(f32::NEG_INFINITY,f32::max),
            "hem":point(index(ROWS,COLUMNS/2)).to_array()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::outfit::{outerwear::OuterwearCut, Equipment};

    fn sample_panel(style: Style) -> Panel {
        let OuterwearCut::Drape(cut) = style.recipe().cut else {
            unreachable!()
        };
        Panel {
            style,
            dorsal_gap: None,
            cut,
            lowered_hood: false,
            anchor: Vec3::new(0.092, 0.513, -0.174),
            hem: (0.185 * cut.fullness).min(0.135 + 0.305 * cut.length),
            depth: [-0.2; ROWS + 1],
        }
    }

    #[test]
    fn dorsal_fit_preserves_authored_rows_inside_the_wing_gap() {
        let gap = DorsalGap {
            half_span: 0.18,
            lower_seat: 0.35,
        };
        for style in Style::ALL {
            if !matches!(style.recipe().cut, OuterwearCut::Drape(_)) {
                continue;
            }
            let mut panel = sample_panel(style);
            panel.dorsal_gap = Some(gap);
            let original: Vec<_> = (0..GRID)
                .map(|i| panel.point(i / (COLUMNS + 1), i % (COLUMNS + 1)))
                .collect();
            let mut fitted = original.clone();
            panel.fit_dorsal_gap(&mut fitted);
            assert_eq!(&original[..=COLUMNS], &fitted[..=COLUMNS]);
            for (row, (before, after)) in original
                .as_chunks::<{ COLUMNS + 1 }>()
                .0
                .iter()
                .zip(fitted.as_chunks::<{ COLUMNS + 1 }>().0)
                .enumerate()
            {
                let t = row as f32 / ROWS as f32;
                let pin_width = panel.anchor.x * (1.0 - (t * 8.0).min(1.0));
                let scale = after[0].x / before[0].x;
                for (a, b) in before.iter().zip(after) {
                    let limit = gap.limit(b.y + PIVOT.y).max(pin_width);
                    assert!(b.x.abs() <= limit + 1e-6, "{style:?}/{row}");
                    assert!((b.x - a.x * scale).abs() < 1e-6);
                    assert_eq!((a.y, a.z), (b.y, b.z));
                }
            }
        }
    }

    #[test]
    fn livery_keeps_the_drape_pattern_on_issued_back_panels() {
        use tor_protocol::livery::Livery;
        for style in [
            Style::HoodedCloak,
            Style::TatteredCape,
            Style::PieceOfCloth,
            Style::OperaCloak,
            Style::LeatherCloak,
            Style::SlipperyCloak,
        ] {
            let panel = sample_panel(style);
            let color =
                |dye| panel.pigment(&style.recipe_dyed(Some(dye)), dye, ROWS / 2, COLUMNS / 2);
            assert_ne!(color(Livery::ROYAL), color(Livery::CRIMSON), "{style:?}");
        }
    }

    #[test]
    fn opera_turns_the_lining_toward_the_viewer_below_the_shoulders() {
        let cape = sample_panel(Style::OperaCloak);
        for row in [0, 1, ROWS / 4] {
            assert!((1..=COLUMNS).all(|c| cape.point(row, c).x > cape.point(row, c - 1).x));
        }
        for row in [ROWS * 4 / 5, ROWS] {
            let rim = cape.point(row, COLUMNS);
            let fold = (0..=COLUMNS)
                .map(|c| cape.point(row, c))
                .max_by(|a, b| a.x.total_cmp(&b.x))
                .unwrap();
            if row == ROWS {
                let span = fold.x - cape.point(row, 0).x;
                assert!(span >= 1.85 * cape.hem, "turn narrowed the train to {span}");
            }
            assert!(
                fold.x - rim.x > 0.06 && fold.z - rim.z > 0.04,
                "missing turn at {row}"
            );
        }
    }

    #[test]
    fn ragged_hems_have_distinct_tails_and_no_upturned_rows() {
        for style in [Style::TatteredCape, Style::FadedPall, Style::PieceOfCloth] {
            let cape = sample_panel(style);
            let mut tips = 0;
            for col in 0..=COLUMNS {
                for row in 1..=ROWS {
                    assert!(
                        cape.point(row - 1, col).y > cape.point(row, col).y + 0.002,
                        "{style:?} row {row} column {col}"
                    );
                }
                if col > 0 && col < COLUMNS {
                    let y = cape.point(ROWS, col).y;
                    if y + 0.025 < cape.point(ROWS, col - 1).y.min(cape.point(ROWS, col + 1).y) {
                        tips += 1;
                    }
                }
            }
            assert!(tips >= 3, "{style:?} has {tips} distinct tails");
        }
    }

    #[test]
    fn high_back_drapes_pin_only_the_nape_and_release_the_hem() {
        let mut count = 0;
        for style in Style::ALL {
            if !matches!(style.recipe().cut, OuterwearCut::Drape(_)) {
                continue;
            }
            let mut equipment = Equipment::default();
            equipment
                .select(if count % 2 == 0 {
                    "plate-mail"
                } else {
                    "hawaiian-shirt"
                })
                .unwrap();
            equipment.select(style.name()).unwrap();
            let look = Look::with_choice(
                CreatureModel::Human,
                18,
                Some(Variant {
                    woman: count % 2 != 0,
                    ..default()
                }),
            )
            .equipped(equipment);
            let (mut world, rig, _, meshes) = crate::creatures::rogue_tests::spawn_one(&look);
            assert!(rig.cloaks.is_empty());
            assert!(rig.cloth_contact_workloads().is_empty());
            assert_eq!(rig.cloth_contact_fallbacks(), 0);
            let body = rig.humanoid.unwrap();
            let cape = rig.high_back.as_ref().unwrap();
            assert_eq!(cape.style, Some(style));
            let turn = Quat::from_euler(EulerRot::XYZ, 0.31, 0., -0.24);
            cape.pose(turn, |id, r| {
                world.get_mut::<Transform>(id).unwrap().rotation = r
            });
            let skin = world.get::<SkinnedMesh>(cape.pivot).unwrap();
            assert_eq!(skin.joints, cape.rows);
            let bind = world
                .resource::<Assets<SkinnedMeshInverseBindposes>>()
                .get(&skin.inverse_bindposes)
                .unwrap();
            assert_eq!(bind.len(), ROWS);
            let mesh = meshes
                .get(&world.get::<Mesh3d>(cape.pivot).unwrap().0)
                .unwrap();
            assert!(!mesh.contains_attribute(crate::surface::REST_POSITION));
            if style == Style::OrnamentalCope {
                let VertexAttributeValues::Float32x2(uv) =
                    mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap()
                else {
                    panic!()
                };
                assert_eq!(uv[0], [0., 0.]);
                assert_eq!(uv[GRID - 1], [1., 1.]);
                assert_eq!(&uv[GRID..], &[crate::surface::brocade::LINING; GRID]);
                assert_eq!(
                    world
                        .get::<MeshMaterial3d<StandardMaterial>>(cape.pivot)
                        .unwrap()
                        .0,
                    crate::surface::brocade::MATERIAL
                );
            } else {
                assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
            }
            let VertexAttributeValues::Float32x3(vertices) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!()
            };
            let VertexAttributeValues::Uint16x4(indices) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).unwrap()
            else {
                panic!()
            };
            let VertexAttributeValues::Float32x4(weights) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).unwrap()
            else {
                panic!()
            };
            let rest = |i: usize| Vec3::from_array(vertices[i]);
            let skinned = |i: usize| {
                let j = indices[i][0] as usize;
                assert_eq!(weights[i], [1., 0., 0., 0.]);
                let local = world.get::<Transform>(skin.joints[j]).unwrap();
                turn * local.transform_point(bind[j].transform_point3(rest(i)))
            };
            let centre = |i| (skinned(i) + skinned(i + GRID)) * 0.5;
            let at = |i| centre(i) + PIVOT;
            for (col, side) in [(0, -1.), (COLUMNS, 1.)] {
                assert!(at(col).distance(clasp(body, side)) < 0.012);
            }
            assert!((0..=COLUMNS).all(|i| at(i).z < -0.1 && at(i).x.abs() < 0.135));
            let tip = index(ROWS, COLUMNS / 2);
            assert!(centre(tip).distance(rest(tip)) > 0.025);
            for row in 0..=ROWS {
                let t = row.saturating_sub(1) as f32 / (ROWS - 1) as f32;
                let expected =
                    turn * row_swing(&SurfaceBinding::single(t * t * (3. - 2. * t)), turn);
                for col in 0..=COLUMNS {
                    let i = index(row, col);
                    assert!(
                        centre(i).distance(expected * ((rest(i) + rest(i + GRID)) * 0.5)) < 1e-6
                    );
                    assert!((skinned(i).distance(skinned(i + GRID)) - THICKNESS).abs() < 1e-6);
                }
            }
            count += 1;
        }
        assert_eq!(count, 9);
    }
}
