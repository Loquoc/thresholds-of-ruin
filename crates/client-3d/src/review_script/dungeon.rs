//! Bounded review-only room using the production sculpted cave geometry/shader.
//! This is a rendering fixture, not a simulated or network-disclosed dungeon.
use super::*;
use crate::cave::{
    BiomeMix, CaveExtension, CaveForm, CaveMaterial, CaveParams, CaveStyle, CaveSurface, CaveWorld,
    FaceStyle, MixKey, MixStyle, Solid,
};
use std::collections::{HashMap, HashSet};

pub(super) fn setup(
    commands: &mut Commands,
    script: &Script,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    cave_materials: &mut Assets<CaveMaterial>,
) {
    let (mut cave, dirty) = room(script);
    let cam_pos = Vec3::from_array(script.cameras[0].position).extend(1.5);
    let floor = Vec3::from_array(script.floor_color);
    let params = CaveParams {
        floor_a: (floor * 0.8).extend(1.0),
        floor_b: (floor * 1.15).extend(1.0),
        camera: cam_pos,
        ..default()
    };
    let rock = cave_materials.add(CaveMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.88,
            ..default()
        },
        extension: CaveExtension {
            params,
            lattice: None,
            sums: None,
        },
    });
    let mut styled_mats: HashMap<CaveSurface, Handle<CaveMaterial>> = HashMap::new();
    let mut mixed_mats: HashMap<MixKey, Handle<CaveMaterial>> = HashMap::new();
    let crystal = [
        (
            Color::srgb(0.35, 0.95, 0.85),
            LinearRgba::rgb(0.5, 2.6, 2.1),
        ),
        (Color::srgb(0.75, 0.5, 1.0), LinearRgba::rgb(1.7, 0.7, 2.8)),
    ]
    .map(|(base_color, emissive)| {
        materials.add(StandardMaterial {
            base_color,
            emissive,
            perceptual_roughness: 0.12,
            reflectance: 0.8,
            ..default()
        })
    });
    for chunk in dirty {
        let built = cave.build(chunk);
        if let Some(mesh) = built.rock {
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(rock.clone())));
        }
        for (surface, mesh) in built.styled_rock {
            let mat = styled_mats
                .entry(surface)
                .or_insert_with(|| {
                    let mut p = surface.cave_params();
                    p.camera = cam_pos;
                    cave_materials.add(CaveMaterial {
                        base: StandardMaterial {
                            base_color: Color::WHITE,
                            perceptual_roughness: surface.roughness(),
                            ..default()
                        },
                        extension: CaveExtension {
                            params: p,
                            lattice: None,
                            sums: None,
                        },
                    })
                })
                .clone();
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
        }
        for (key, mesh) in built.mixed_rock {
            let mat = mixed_mats
                .entry(key)
                .or_insert_with(|| {
                    let mut p = key.cave_params();
                    p.camera = cam_pos;
                    cave_materials.add(CaveMaterial {
                        base: StandardMaterial {
                            base_color: Color::WHITE,
                            perceptual_roughness: key.base_roughness(),
                            ..default()
                        },
                        extension: CaveExtension {
                            params: p,
                            lattice: None,
                            sums: None,
                        },
                    })
                })
                .clone();
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mat)));
        }
        for (mesh, material) in built.crystals.into_iter().zip(&crystal) {
            if let Some(mesh) = mesh {
                commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone())));
            }
        }
        for (at, glow) in built.lights {
            commands.spawn((
                PointLight {
                    color: glow.light(),
                    intensity: 9000.0,
                    range: 4.5,
                    radius: 0.15,
                    shadows_enabled: false,
                    ..default()
                },
                Transform::from_translation(at),
            ));
        }
    }
    crate::scene::studio_lights(commands);
}

fn room(script: &Script) -> (CaveWorld, HashSet<IVec3>) {
    let mut solids = HashMap::new();
    let mut open = HashSet::new();
    for x in -5i32..=5 {
        for z in -4i32..=4 {
            let key = ((x + 5) * 131 + (z + 4) * 53 + 17) as u64;
            solids.insert(
                IVec3::new(x, -1, z),
                Solid {
                    seen: true,
                    lit: true,
                    key,
                },
            );
            open.insert(IVec3::new(x, 0, z));
            if script.biome_mix_study.is_some() {
                // Mark the upper interior air row observed so two-cell-tall walls
                // render full biome compositing instead of inferred cross-section rock.
                open.insert(IVec3::new(x, 1, z));
            }
            // Back and side boundaries leave the normal play camera unobscured.
            if z == -4 || x.abs() == 5 {
                for y in 0..=1 {
                    solids.insert(
                        IVec3::new(x, y, z),
                        Solid {
                            seen: true,
                            lit: true,
                            key: key + y as u64,
                        },
                    );
                }
            }
        }
    }
    let blocked = script
        .ground_items
        .iter()
        .map(|spec| {
            let p = ground_cell(spec.position);
            IVec3::new(p.x, p.z, p.y)
        })
        .chain(script.actors.iter().map(|actor| {
            let p = actor.position;
            IVec3::new(
                p[0].round() as i32,
                (p[1] + 0.5).round() as i32,
                p[2].round() as i32,
            )
        }))
        .collect();
    let mut cave = CaveWorld::default();
    let mut dirty = cave.update(
        solids.clone(),
        open.into_iter()
            .map(|cell| (cell, crate::lighting::Appearance::Lit))
            .collect(),
        blocked,
    );
    if let Some(study) = script.biome_mix_study.as_deref() {
        let (cell_styles, face_styles) = biome_mix_study_styles(study, solids.keys().copied());
        dirty.extend(cave.update_styles(cell_styles, face_styles));
    }
    (cave, dirty)
}

fn biome_mix_study_styles(
    study: &str,
    cells: impl IntoIterator<Item = IVec3>,
) -> (HashMap<IVec3, CaveStyle>, HashMap<IVec3, FaceStyle>) {
    let (primary_surf, primary_form, secondary_surf, secondary_form, gradient) = match study {
        "stone_earth_gradient" => (
            CaveSurface::Stone,
            CaveForm::Coursed,
            CaveSurface::Earth,
            CaveForm::Packed,
            true,
        ),
        "stone_earth_ruined" => (
            CaveSurface::Stone,
            CaveForm::Coursed,
            CaveSurface::Earth,
            CaveForm::Packed,
            false,
        ),
        "basalt_ice_gradient" => (
            CaveSurface::Basalt,
            CaveForm::Sculpted,
            CaveSurface::Ice,
            CaveForm::Sculpted,
            true,
        ),
        "basalt_ice_ruined" => (
            CaveSurface::Basalt,
            CaveForm::Sculpted,
            CaveSurface::Ice,
            CaveForm::Sculpted,
            false,
        ),
        "wood_earth_gradient" => (
            CaveSurface::Wood,
            CaveForm::Planked,
            CaveSurface::Earth,
            CaveForm::Packed,
            true,
        ),
        "wood_earth_ruined" => (
            CaveSurface::Wood,
            CaveForm::Planked,
            CaveSurface::Earth,
            CaveForm::Packed,
            false,
        ),
        "ancient_sand_gradient" => (
            CaveSurface::Ancient,
            CaveForm::Coursed,
            CaveSurface::Sandstone,
            CaveForm::Packed,
            true,
        ),
        "ancient_sand_ruined" => (
            CaveSurface::Ancient,
            CaveForm::Coursed,
            CaveSurface::Sandstone,
            CaveForm::Packed,
            false,
        ),
        "limestone_basalt_gradient" => (
            CaveSurface::Limestone,
            CaveForm::Sculpted,
            CaveSurface::Basalt,
            CaveForm::Sculpted,
            true,
        ),
        "limestone_basalt_ruined" => (
            CaveSurface::Limestone,
            CaveForm::Sculpted,
            CaveSurface::Basalt,
            CaveForm::Sculpted,
            false,
        ),
        "metal_ice_gradient" => (
            CaveSurface::Metal,
            CaveForm::Coursed,
            CaveSurface::Ice,
            CaveForm::Sculpted,
            true,
        ),
        "metal_ice_ruined" => (
            CaveSurface::Metal,
            CaveForm::Coursed,
            CaveSurface::Ice,
            CaveForm::Sculpted,
            false,
        ),
        "sewer_room" => (
            CaveSurface::Sewer,
            CaveForm::Coursed,
            CaveSurface::Sewer,
            CaveForm::Coursed,
            false,
        ),
        "fungal_room" => (
            CaveSurface::Fungal,
            CaveForm::Sculpted,
            CaveSurface::Fungal,
            CaveForm::Sculpted,
            false,
        ),
        "obsidian_room" => (
            CaveSurface::Obsidian,
            CaveForm::Cut,
            CaveSurface::Obsidian,
            CaveForm::Cut,
            false,
        ),
        "sewer_earth_gradient" => (
            CaveSurface::Sewer,
            CaveForm::Coursed,
            CaveSurface::Earth,
            CaveForm::Packed,
            true,
        ),
        "fungal_stone_gradient" => (
            CaveSurface::Stone,
            CaveForm::Coursed,
            CaveSurface::Fungal,
            CaveForm::Sculpted,
            true,
        ),
        "obsidian_ice_gradient" => (
            CaveSurface::Obsidian,
            CaveForm::Cut,
            CaveSurface::Ice,
            CaveForm::Sculpted,
            true,
        ),
        _ => return (HashMap::new(), HashMap::new()),
    };
    let mut cell_styles = HashMap::new();
    let mut face_styles = HashMap::new();
    let base = CaveStyle {
        form: primary_form,
        surface: primary_surf,
        formations: false,
        ..CaveStyle::default()
    };
    for cell in cells {
        let w = if primary_surf == secondary_surf {
            0.0
        } else if gradient {
            // Smooth 0% -> 100% gradient across x = -4..=4.
            ((cell.x + 4) as f32 / 8.0).clamp(0.0, 1.0)
        } else {
            // 30% primary / 70% secondary ruined room.
            0.70
        };
        let style = if w <= 0.001 {
            base
        } else if w >= 0.999 {
            CaveStyle {
                form: secondary_form,
                surface: secondary_surf,
                formations: false,
                ..CaveStyle::default()
            }
        } else {
            base.with_mix(
                BiomeMix::new(secondary_surf, secondary_form, w).with_style(MixStyle::Auto),
            )
        };
        cell_styles.insert(cell, style);
        // On ruined rooms, showcase per-face override: right wall (x == 5, facing -X = TOR face 0)
        // stays mostly intact (75% primary / 25% secondary) while the floor is 80% overburden.
        if !gradient && primary_surf != secondary_surf {
            let mut fs = FaceStyle::default();
            if cell.x == 5 && cell.y >= 0 {
                fs.set_face_style(
                    0,
                    base.with_mix(
                        BiomeMix::new(secondary_surf, secondary_form, 0.25)
                            .with_style(MixStyle::Auto),
                    ),
                );
                face_styles.insert(cell, fs);
            } else if cell.y == -1 {
                // Floor top face (+Y = TOR face 5) is 80% overburden.
                fs.set_face_style(
                    5,
                    base.with_mix(
                        BiomeMix::new(secondary_surf, secondary_form, 0.80)
                            .with_style(MixStyle::Auto),
                    ),
                );
                face_styles.insert(cell, fs);
            }
        }
    }
    (cell_styles, face_styles)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_room_uses_real_cave_and_keeps_loot_cells_clear_of_decoration() {
        let mut script =
            Script::parse(include_bytes!("../../review-scripts/rogue-armor.json")).unwrap();
        script.ground_items = vec![GroundProp {
            asset: None,
            model: "Coins".into(),
            position: [1.0, -0.5, 2.0],
            yaw: 0.0,
            disclosed_name: None,
            quantity: 1,
        }];
        let (mut cave, dirty) = room(&script);
        assert!(cave.blocked.contains(&IVec3::new(1, 0, 2)));
        assert!(cave.solids.contains_key(&IVec3::new(1, -1, 2)));
        assert!(cave.solids.contains_key(&IVec3::new(5, 1, 0)));
        assert!(!cave.solids.contains_key(&IVec3::new(0, 0, 0)));
        assert!(dirty
            .into_iter()
            .any(|chunk| cave.build(chunk).rock.is_some()));
    }
}
