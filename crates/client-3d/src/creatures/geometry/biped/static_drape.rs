//! Portable drape styling for specialized bodies without a humanoid cape
//! rig. Each wearer supplies its own supported sheet and clearance limits;
//! the resolved garment owns its cut, trim, fabric and seamed mesh grid.
use super::*;
use crate::creatures::outfit::outerwear::{DrapeCut, DrapeHem, OuterwearCut};
use bevy::prelude::Vec3 as V;

pub(super) struct StaticDrape {
    pub cut: DrapeCut,
    cloth: V,
    trim: V,
    satin: bool,
}

impl StaticDrape {
    pub fn resolve(f: &Figure) -> Option<Self> {
        let cloak = f.outfit.cloak?;
        let e = &f.look.equipment;
        let recipe = e.outerwear().map(|kind| kind.recipe_dyed(e.finishes.back));
        Some(Self {
            cut: recipe
                .and_then(|r| match r.cut {
                    OuterwearCut::Drape(cut) => Some(cut),
                    _ => None,
                })
                .unwrap_or(DrapeCut {
                    length: cloak.length,
                    fullness: 1.95,
                    folds: 12,
                    opening: 1.05,
                    hem: if cloak.ragged {
                        DrapeHem::Torn
                    } else {
                        DrapeHem::Rounded
                    },
                    shoulder_layer: false,
                }),
            cloth: recipe.map_or(cloak.exterior, |r| r.cloth),
            trim: recipe.map_or(GILT, |r| r.trim),
            satin: recipe.is_some_and(|r| r.satin),
        })
    }

    /// A static wearer limits the maximum drape to its supported sheet.
    /// Short styles take an earlier cut; cut relief is taken out of that sheet.
    pub fn section(cut: DrapeCut, u: f32) -> (f32, f32) {
        let angle = PI + u * (PI - cut.opening * 0.5);
        let length = cut.length.min(1.0);
        let nick = cut.hem.hem_drop(angle).max(0.) * u.abs() * 0.45;
        (angle, (length - nick).max(0.))
    }

    /// A broad garment may extend outward, while a narrow recipe cannot
    /// contract the garment through the anatomy fitted by the wearer.
    pub fn fullness(cut: DrapeCut) -> f32 {
        (cut.fullness / 1.95).max(1.)
    }

    /// The wearer owns the support and mesh coordinates. The shared emitter
    /// owns material and the external hem/side trim, preserving the pins.
    pub fn emit<const C: usize, const R: usize>(&self, p: &mut Parts, grid: [[V; R]; C]) {
        let sheet = if self.satin {
            &mut p.satin
        } else {
            &mut p.matte
        };
        for i in 0..C - 1 {
            for k in 0..R - 1 {
                sheet.quad_out(
                    [
                        grid[i][k],
                        grid[i + 1][k],
                        grid[i + 1][k + 1],
                        grid[i][k + 1],
                    ],
                    V::ZERO,
                    if k == R - 2 || i == 0 || i == C - 2 {
                        self.trim
                    } else {
                        self.cloth
                    },
                );
            }
        }
    }
}
