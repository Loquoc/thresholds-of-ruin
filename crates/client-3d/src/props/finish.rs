//! Resolve only the material roles authored for this item. The original
//! pigment is the fallback for partial assignments and unmarked gear.
use super::*;
use crate::creatures::insignia;
use tor_protocol::livery::Livery;

#[derive(Clone, Copy, Default)]
pub(crate) struct Finish(pub Livery);

impl Finish {
    pub(crate) fn primary(self, default: Vec3) -> Vec3 {
        self.0.primary.map_or(default, insignia::rgb)
    }

    pub(crate) fn secondary(self, default: Vec3) -> Vec3 {
        self.0.secondary.map_or(default, insignia::rgb)
    }

    pub(crate) fn metal(self, default: Vec3) -> Vec3 {
        self.0.metal.map_or(default, insignia::metal)
    }

    pub(crate) fn trim(self, default: Vec3) -> Vec3 {
        self.0.trim.map_or(default, insignia::rgb)
    }

    pub(crate) fn leather(self, default: Vec3) -> Vec3 {
        self.0.leather.map_or(default, insignia::rgb)
    }

    /// Upward-facing embroidery or engraving. Emit before any garment fold
    /// so the badge and the surface beneath it share the same curvature.
    pub(super) fn badge(self, builder: &mut Builder, at: Vec3, radius: f32, field: Vec3) {
        if let Some(mark) = self.0.emblem {
            let color = insignia::ink(self.0, field);
            insignia::triangles(mark, |triangle| {
                builder.tri(
                    triangle.map(|p| at + Vec3::new(p.x, 0., -p.y) * radius),
                    color,
                );
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_client_3d_model::WearableLook;

    fn pigments(p: &Parts) -> Vec<[f32; 4]> {
        p.all_builders()
            .into_iter()
            .flat_map(|b| b.colors.iter().copied())
            .collect()
    }

    #[test]
    fn livery_paints_equipment_and_uses_the_same_recipe_after_dropping() {
        let mut materials = Assets::default();
        let mut meshes = Assets::default();
        let mut library = PropLibrary::new(PropMaterials::new(&mut materials));
        let ids = |model: Model| model.parts.iter().map(|p| p.mesh.id()).collect::<Vec<_>>();
        for (kind, surface) in [
            Kind::Mace,
            Kind::Crossbow,
            Kind::Scythe,
            Kind::LongSword,
            Kind::Dagger,
            Kind::Greatsword,
            Kind::ShortSword,
            Kind::Shortbow,
            Kind::Arrow,
            Kind::Spear,
            Kind::Dart,
            Kind::Shuriken,
            Kind::Staff,
            Kind::Torch,
            Kind::Wand,
            Kind::Pick,
            Kind::Pouch,
            Kind::Spellbook,
            Kind::Amulet,
            Kind::Ring,
            Kind::LeatherArmor,
            Kind::StuddedLeather,
            Kind::RingMail,
            Kind::ScaleMail,
            Kind::ChainMail,
            Kind::SplintMail,
            Kind::BandedMail,
            Kind::PlateMail,
        ]
        .into_iter()
        .map(|kind| (kind, ItemSurface::Neutral))
        .chain(WearableLook::ALL.map(|look| (Kind::RingMail, ItemSurface::Wearable(look))))
        {
            let royal = surface.with_finish(Livery::ROYAL);
            let crimson = surface.with_finish(Livery::CRIMSON);
            let painted = surface_parts(kind, royal);
            assert_ne!(
                pigments(&painted),
                pigments(&surface_parts(kind, crimson)),
                "{kind:?} {surface:?}"
            );
            for b in painted.all_builders() {
                assert!(
                    b.positions.iter().flatten().all(|v| v.is_finite()),
                    "{kind:?}"
                );
                assert_eq!(b.positions.len(), b.normals.len());
                assert_eq!(b.positions.len(), b.colors.len());
            }
            let held = ids(library.item_surface(kind, royal, &mut meshes));
            assert!(!held.is_empty());
            assert_ne!(held, ids(library.item_surface(kind, crimson, &mut meshes)));
            assert_eq!(
                held,
                ids(library.ground_item_surface(kind, royal, &mut meshes))
            );
        }
    }

    #[test]
    fn dropped_uniform_pieces_keep_their_worn_material_channels() {
        use WearableLook::*;
        let dye = Livery::ROYAL;
        for (look, pigment, min_y) in [
            (SnowBoots, dye.primary, 0.),
            (JungleBoots, dye.secondary, 0.19),
            (FencingGloves, dye.secondary, 0.),
            (PaddedGloves, dye.primary, 0.),
            (CrestedHelmet, dye.primary, 0.1),
        ] {
            let parts = wearables::folded(look, Finish(dye));
            let color = insignia::rgb(pigment.unwrap()).extend(1.).to_array();
            assert!(
                parts.all_builders().into_iter().any(|builder| {
                    builder
                        .positions
                        .iter()
                        .zip(&builder.colors)
                        .any(|(point, ink)| point[1] > min_y && *ink == color)
                }),
                "{look:?}"
            );
        }
    }

    #[test]
    fn fixed_cutting_edges_and_exposed_wood_do_not_take_the_faction_dye() {
        for kind in [
            Kind::LongSword,
            Kind::Dagger,
            Kind::Greatsword,
            Kind::ShortSword,
            Kind::Arrow,
            Kind::Spear,
            Kind::Dart,
            Kind::Mace,
            Kind::Shuriken,
            Kind::Shortbow,
        ] {
            let base = build_item(kind, "neutral");
            let painted = surface_parts(kind, ItemSurface::Neutral.with_finish(Livery::CRIMSON));
            assert_eq!(base.steel.colors, painted.steel.colors, "{kind:?}");
            for (a, b) in base.all_builders().into_iter().zip(painted.all_builders()) {
                assert_eq!(a.positions, b.positions, "{kind:?}");
            }
            if kind == Kind::Shortbow {
                assert_eq!(base.wood.colors, painted.wood.colors);
            }
        }
    }

    #[test]
    fn partial_finishes_leave_unspecified_slots_and_identifying_pigments_alone() {
        let gold = Livery {
            trim: Livery::CRIMSON.trim,
            ..default()
        };
        let sword = surface_parts(Kind::Greatsword, ItemSurface::Neutral.with_finish(gold));
        let plain = build_item(Kind::Greatsword, "neutral");
        assert_eq!(sword.matte.colors, plain.matte.colors);
        assert_ne!(sword.metal.colors, plain.metal.colors);
        for (kind, a, b) in [
            (Kind::Wand, ItemSurface::Wand(1), ItemSurface::Wand(7)),
            (Kind::Staff, ItemSurface::Staff(1), ItemSurface::Staff(9)),
            (Kind::Ring, ItemSurface::Ring(2), ItemSurface::Ring(4)),
        ] {
            let first = surface_parts(kind, a.with_finish(Livery::ROYAL));
            let next = surface_parts(kind, b.with_finish(Livery::ROYAL));
            assert_ne!(pigments(&first), pigments(&next));
            assert_ne!(pigments(&first), pigments(&surface_parts(kind, a)));
        }
    }
}
