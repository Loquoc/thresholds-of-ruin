//! Gather a single lined panel between two nape studs. Fit its fall once to
//! the dressed spine. The sides stay behind the arms throughout the swing.
use super::*;
use OuterwearAppearance as Style;

const PIVOT: Vec3 = Vec3::new(0., 0.53, -0.15);

pub(in crate::creatures) fn clasp(body: HumanoidBody, side: f32) -> Vec3 {
    Vec3::new(0.092 * side * body.build, 0.513, -0.182 * body.build)
}

pub(super) struct Panel {
    pub(super) style: Style,
    cut: DrapeCut,
    anchor: Vec3,
    hem: f32,
    depth: [f32; ROWS + 1],
}

impl Recipe {
    pub(in crate::creatures) fn high_back(
        body: HumanoidBody,
        style: Style,
        cut: DrapeCut,
        support: &crate::sdf::Sculpt,
    ) -> Self {
        let palette = style.recipe();
        let mut recipe = Self::new(body, palette.cloth, palette.lining, false);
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
                        geometry::torso_surface_hit(support, x / anatomy::HIP_SCALE.x, y, false)
                    {
                        rear = rear.min(p.z * anatomy::HIP_SCALE.z - THICKNESS - 0.006);
                    }
                }
            }
            rear - (0.035 * cut.length * t + 0.092 * (t * cut.length).powi(2))
        });
        recipe.satin = palette.satin;
        recipe.panel = Some(Panel {
            style,
            cut,
            anchor,
            hem: 0.193 * body.build * cut.fullness,
            depth,
        });
        recipe
    }
}

impl Panel {
    pub(super) fn point(&self, row: usize, col: usize) -> Vec3 {
        let t = row as f32 / ROWS as f32;
        let u = 2. * col as f32 / COLUMNS as f32 - 1.;
        let edge = u.abs();
        let spread = t * (1.65 - 0.65 * t);
        let width = self.anchor.x + (self.hem - self.anchor.x) * spread;
        let phase = PI * (u * self.cut.folds as f32 * 0.6 + 0.17 * (4. * u + 3. * t).sin());
        let folds = (1. + phase.cos()) * (0.006 + 0.014 * t) * (6. * t).min(1.);
        let mut y = self.anchor.y - self.cut.length * t - 0.016 * (1. - u * u) * (1. - t);
        let mut z = self.depth[row] - folds;
        let nick = ((col * 37 + col * col * 11) % 29) as f32 / 28.;
        match self.style {
            Style::LeatherCloak => {
                // Successive pointed courses with a raised lip at each seam.
                y += 0.19 * edge * t + 0.039 * (u * PI * 3.).sin().abs() * t.powi(4);
                z -= 0.021 * (row % 5) as f32 / 4.;
            }
            Style::HoodedCloak => {
                let cowl = (t - 0.23 + 0.14 * u * u) / 0.085;
                z -= 0.052 * (1. - u * u) * (1. - cowl * cowl).max(0.);
                y += 0.09 * edge * edge * t;
            }
            _ => {
                let lift = match self.cut.hem {
                    DrapeHem::Torn => 0.24 * nick.powi(3) + 0.065 * edge,
                    DrapeHem::Frayed => 0.04 * nick,
                    DrapeHem::Rounded => 0.12 * edge.powi(3),
                    DrapeHem::Rectangular => 0.018 * edge,
                };
                y += lift * t.powi(4);
            }
        }
        Vec3::new(width * u, y, z) - PIVOT
    }

    pub(super) fn pigment(&self, recipe: &Recipe, row: usize, col: usize) -> Vec3 {
        let d = col.abs_diff(COLUMNS / 2);
        let cloth = recipe.exterior;
        match self.style {
            Style::OrnamentalCope => {
                let border = (ROWS - row).min(COLUMNS / 2 - d);
                if border == 0 || border == 3 || d == 0 || (d <= 5 && row > 3 && row % 6 == d) {
                    Vec3::new(0.94, 0.66, 0.19)
                } else if border < 3 {
                    recipe.lining
                } else {
                    cloth
                }
            }
            Style::LeatherCloak if row.is_multiple_of(5) => cloth * 0.48,
            Style::LeatherCloak if row % 5 == 4 && d.is_multiple_of(8) => {
                Vec3::new(0.82, 0.53, 0.17)
            }
            Style::CoarseMantelet => cloth * (0.87 + 0.13 * ((row + col) % 3) as f32),
            Style::OperaCloak if d == COLUMNS / 2 => recipe.lining,
            Style::SlipperyCloak => cloth * 1.38,
            Style::PieceOfCloth => Vec3::new(0.73, 0.53, 0.26),
            Style::TatteredCape => Vec3::new(0.47, 0.34, 0.20),
            _ => cloth,
        }
    }
}
