//! Reaper regalia. Shoulder and wrist plates follow their respective joints.
//! Leave the underlying skin and wardrobe on the common biped path.
use super::*;
use bevy::prelude::Vec3 as V;

pub(super) fn native(l: &Look) -> bool {
    l.model == CreatureModel::HornedReaper && l.wardrobe == Wardrobe::Native
}

#[derive(Clone, Copy)]
pub(super) struct Finish {
    pub(super) plate: V,
    pub(super) trim: V,
    pub(super) cloth: V,
}

impl Finish {
    pub(super) fn of(f: &Figure) -> Self {
        let dye = f.uniform;
        Self {
            plate: dye.metal.map_or_else(
                || {
                    if f.look.model == CreatureModel::DarkAngel {
                        V::new(0.165, 0.112, 0.169)
                    } else {
                        V::new(0.242, 0.127, 0.082)
                    }
                },
                insignia::metal,
            ),
            trim: dye.trim.map_or(
                if f.look.model == CreatureModel::DarkAngel {
                    V::new(0.71, 0.496, 0.301)
                } else {
                    V::new(0.98, 0.603, 0.261)
                },
                insignia::rgb,
            ),
            cloth: dye
                .primary
                .or(dye.secondary)
                .map_or(f.look.cloth, insignia::rgb),
        }
    }

    fn thorn(self, p: &mut Parts, at: V, tip: V, r: f32) {
        let n = tip.normalize();
        p.gold.torus(at, n, r, 0.005, 9, 4, self.trim * 0.67);
        p.gold
            .prism(at - n * 0.013, at + tip, r, 0.001, 8, self.trim * 1.2, 0.);
    }

    // A hollow flared plate turned about the local limb. Each end of the
    // plate has a folded return so its underside reads in raised poses.
    pub(super) fn shell(self, p: &mut Parts, at: impl Fn(f32, f32) -> V) {
        const STEPS: usize = 16;
        let point = |i: usize, t: f32| at(std::f32::consts::TAU * i as f32 / STEPS as f32, t);
        let rings = [0., 0.12, 0.56, 0.84, 1.];
        for i in 0..STEPS {
            for (j, pair) in rings.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                let quad = [point(i, a), point(i, b), point(i + 1, b), point(i + 1, a)];
                let mid = V::Y * (quad[0].y + quad[1].y) * 0.5;
                if j == 0 || j == 3 {
                    p.gold.quad_out(quad, mid, self.trim);
                } else {
                    p.metal
                        .quad_out(quad, mid, self.plate * if j == 1 { 1.18 } else { 0.91 });
                }
            }
            for t in [0., 1.] {
                let a = point(i, t);
                let b = point(i + 1, t);
                let inside = |v: V| v * V::new(0.71, 1., 0.71) + V::Y * (2. * t - 1.) * 0.008;
                p.gold.quad_out(
                    [a, b, inside(b), inside(a)],
                    a + V::Y * (2. * t - 1.),
                    self.trim * 0.78,
                );
            }
        }
    }

    fn shoulder(self, p: &mut Parts, side: f32, b: f32) {
        for row in 0..2 {
            let high = row == 1;
            let offset = if high { 0. } else { -0.067 };
            self.shell(p, |a, t| {
                let u = t * std::f32::consts::FRAC_PI_2;
                let width = if high { 0.157 } else { 0.142 };
                let r = width * (0.23 + 0.77 * u.sin()) * b;
                let arch = 0.139 * u.cos() - 0.026 * t
                    + 0.066 * t.powi(4) * (side * a.sin()).max(0.).powi(4);
                let cusp = 0.085 * a.cos().abs().powi(5) * t;
                V::new(
                    r * a.sin() + (0.024 + 0.036 * t * t) * side,
                    offset + arch - cusp,
                    r * a.cos() * 0.95,
                )
            });
        }
        // Flank spikes lean outwards, leaving the head sweep clear.
        for (x, y, z, len) in [
            (0.037, 0.132, 0., 0.117),
            (0.148, 0.093, 0., 0.12),
            (0.044, 0.105, -0.086, 0.075),
        ] {
            let at = V::new(x * side * b, y, z * b);
            self.thorn(p, at, V::new(x * side, y, z).normalize() * len, 0.043);
        }
        for sign in [-1., 1.] {
            for x in [-0.048, 0.048] {
                p.gold.blob(
                    V::new(0.024 * side + x, -0.027, sign * 0.137 * b),
                    V::splat(0.009),
                    4,
                    0.,
                    self.trim,
                );
            }
        }
    }

    fn bracer(self, p: &mut Parts, side: f32, b: f32) {
        self.shell(p, |a, t| {
            let r = b * (0.08 + 0.043 * (1. - t).powi(2) + 0.019 * t.powi(5));
            V::new(
                a.sin() * r,
                -0.064 - 0.23 * t + 0.054 * (side * a.sin()).max(0.).powi(5) * (1. - t),
                a.cos() * r,
            )
        });
        for (y, x) in [(-0.107, 0.094), (-0.222, 0.073)] {
            self.thorn(
                p,
                V::new(side * x * b, y, 0.),
                V::new(side * 0.089, 0.061, 0.),
                0.029,
            );
        }
    }

    fn gem(self, p: &mut Parts, c: V) {
        let corner = |i: usize| {
            let angle = i as f32 * std::f32::consts::TAU / 6.;
            V::new(0.054 * angle.sin(), 0.073 * angle.cos(), 0.)
        };
        let jewel = V::new(0.54, 0.159, 0.84);
        for i in 0..6 {
            let a = corner(i);
            let b = corner(i + 1);
            let seat = |v: V| c + v * 0.73 + V::Z * 0.012;
            p.gold
                .quad_out([c + a, c + b, seat(b), seat(a)], c - V::Z, self.trim);
            p.satin.tri_out(
                [seat(a), seat(b), c + V::Z * 0.044],
                c - V::Z,
                jewel * (0.6 + 0.45 * a.y / 0.073),
            );
        }
    }
}

// Fit the chain to the finished chest instead of projecting onto an
// approximate mannequin. Sample both sides before adding the links.
pub(super) fn gorget(p: &mut Parts, f: &Figure) {
    if !native(&f.look) || f.look.equipment.body.is_some() || f.look.equipment.back.is_some() {
        return;
    }
    let finish = Finish::of(f);
    let scale = f.body.shoulder(1.).x / 1.1;
    let station = |t: f32| {
        let at = V::new(
            scale * t,
            if f.fem { 0.456 } else { 0.402 } + 0.078 * t * t,
            -0.42,
        );
        let depth = [&p.skin, &p.matte, &p.satin]
            .into_iter()
            .filter_map(|surface| surface.outer_surface(at, V::Z))
            .map(|v| v.z)
            .fold(0.073, f32::max);
        V::new(at.x, at.y, depth + 0.033)
    };
    let points: [V; 11] = std::array::from_fn(|i| station(i as f32 / 5. - 1.));
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let u = (b - a).normalize();
        let v = if i % 2 == 0 { V::Y } else { V::Z };
        let n = u.cross(v).normalize();
        let c = (a + b) * 0.5;
        let at = |k: usize| {
            let t = std::f32::consts::TAU * k as f32 / 10.;
            c + u * (0.5 * a.distance(b) + 0.015) * t.cos() + n.cross(u) * 0.024 * t.sin()
        };
        for k in 0..10 {
            p.gold
                .prism(at(k), at(k + 1), 0.013, 0.013, 6, finish.trim, 0.);
        }
    }
    finish.gem(p, points[5] + V::Z * 0.024);
}

fn sabaton(p: &mut Parts, dye: Finish, b: f32) {
    let floor = -0.077;
    p.metal.blob(
        V::new(0., -0.017, 0.049 * b),
        V::new(0.091 * b, 0.06, 0.145 * b),
        4,
        0.,
        dye.plate,
    );
    p.metal.blob(
        V::new(0., floor + 0.012, 0.05 * b),
        V::new(0.097 * b, 0.012, 0.151 * b),
        5,
        0.,
        dye.plate * 0.48,
    );
    // Three articulated scales arch over the instep, tapering to a
    // burnished point. The toe cap stays clear of the walking plane.
    for row in [0., 1., 2.] {
        let at = |a: f32, t: f32| {
            let u = (row + t) / 3.;
            let width = b * (0.101 - 0.092 * u.powi(4));
            V::new(
                width * a.sin(),
                -0.045 + (0.102 - 0.059 * u + 0.009 * t) * a.cos(),
                b * (0.041 + u * 0.195 + 0.018 * a.cos().powi(4) * (1. - u)),
            )
        };
        for i in 0..14 {
            let angle = |j: usize| (j as f32 / 14. - 0.5) * 3.37;
            let (a, c) = (angle(i), angle(i + 1));
            let lip = |a: f32| at(a, 1.) - V::Y * (0.009 * a.cos() + 0.002);
            let bottom = |a: f32| V::new(lip(a).x * 0.5, -0.055, lip(a).z);
            let end = |a: f32| if row == 2. { bottom(a) } else { lip(a) };
            p.gold.quad_out(
                [at(a, 1.), at(c, 1.), end(c), end(a)],
                at(a, 1.) - V::Z,
                dye.trim * 0.64,
            );
            for (lo, hi) in [(0., 0.84), (0.84, 1.)] {
                let face = [at(a, lo), at(c, lo), at(c, hi), at(a, hi)];
                let inside = V::new(0., -0.061, face[0].z);
                if hi == 1. {
                    p.gold.quad_out(face, inside, dye.trim);
                } else {
                    p.metal.quad_out(face, inside, dye.plate * 1.2);
                }
            }
        }
    }
    dye.shell(p, |a, t| {
        let r = (0.083 + 0.017 * t) * b;
        V::new(
            a.sin() * r,
            0.063 - 0.097 * t + 0.034 * a.cos().max(0.).powi(6),
            r * a.cos() + 0.021 * t,
        )
    });
}

fn greave(p: &mut Parts, dye: Finish, b: f32, side: f32) {
    dye.shell(p, |a, t| {
        let r = b * (0.079 + 0.021 * (t * 4.4).sin() + 0.026 * t.powi(5));
        V::new(a.sin() * r, -0.068 - 0.322 * t, a.cos() * r - 0.016)
    });
    dye.shell(p, |a, t| {
        let r = b * (0.109 - 0.023 * t + 0.009 * (t * 3.).sin());
        let ridge = a.cos().max(0.).powi(5);
        V::new(
            a.sin() * r,
            0.04 - 0.16 * t + (0.077 - 0.154 * t) * ridge,
            a.cos() * r + 0.014,
        )
    });
    // Lower overlapping lame opens over the ankle in a sharp V.
    dye.shell(p, |a, t| {
        let r = b * (0.106 - 0.023 * t + 0.017 * t.powi(4));
        let ridge = a.cos().max(0.).powi(5);
        V::new(
            a.sin() * r,
            -0.149 - 0.145 * t + (0.056 - 0.12 * t) * ridge,
            a.cos() * r + 0.003,
        )
    });
    for (y, x) in [(0.015, 0.099), (-0.098, 0.087), (-0.177, 0.085)] {
        dye.thorn(
            p,
            V::new(side * x * b, y, -0.012),
            V::new(side * 0.08, 0.076, 0.),
            0.032,
        );
    }
}

/// The rigid regalia is worn around the hip shelf, not around a nominal
/// ellipse suspended above the cut of the pelvis. All dependent mounts
/// share the same fitted support and coordinate frame.
struct PelvicRegalia {
    support: crate::sdf::Sculpt,
    scale: V,
}

impl PelvicRegalia {
    fn of(f: &Figure) -> Self {
        Self {
            support: pelvis_shape(f.body),
            scale: storybook_part(Plan::Biped, J::Hips),
        }
    }

    fn point(&self, offset: f32, angle: f32, clearance: f32) -> V {
        // The front dip remains, but the top of the rigid band stays below
        // the seat's upper cut so torso bending cannot expose a loose hoop.
        let height = 0.007 - 0.024 * angle.cos().max(0.).powi(8) + offset;
        radial_parts::support_point(&self.support, 0., height, angle, clearance) * self.scale
    }

    fn ring(
        &self,
        b: &mut Builder,
        color: V,
        offset: f32,
        half_height: f32,
        clearance: f32,
        radial_half: f32,
    ) {
        let ring = radial_parts::RoundedBandProfile {
            height: offset,
            half_height,
            clearance,
            radial_half,
            sides: 48,
            sections: 8,
        }
        .resolve(|y, angle, gap| Some(self.point(y, angle, gap)), color)
        .expect("resolved pelvic support");
        for triangle in ring.surface_triangles() {
            b.tri(triangle, color);
        }
    }

    fn sash_mount(&self, face: f32) -> V {
        self.point(0.005, if face > 0. { 0. } else { PI }, 0.018)
    }
}

// The jewel and chains ride with the pelvis, independently of the moving silk.
fn hip_chains(p: &mut Parts, f: &Figure, dye: Finish) {
    let fit = PelvicRegalia::of(f);
    let angel = f.look.model == CreatureModel::DarkAngel;
    let center = fit.point(0., 0., 0.026);
    let gem = if angel {
        V::new(0.68, 0.025, 0.072)
    } else {
        V::new(0.44, 0.067, 0.67)
    };
    p.gold.torus(center, V::Z, 0.045, 0.009, 4, 6, dye.trim);
    p.satin
        .blob(center, V::new(0.029, 0.039, 0.023), 4, 0., gem);
    for side in [-1., 1.] {
        for row in 0..2 {
            let count = if row == 0 { 14 } else { 18 };
            let at = |i: usize| {
                let t = i as f32 / count as f32;
                let angle = side * 1.337 * t;
                let sag = if row == 0 { 0.045 } else { 0.073 };
                let offset = -sag * (PI * t).sin();
                fit.point(offset, angle, 0.024)
            };
            let points: Vec<_> = (0..=count).map(at).collect();
            for (i, pair) in points.windows(2).enumerate() {
                let c = pair[0];
                p.gold.prism(c, pair[1], 0.004, 0.004, 5, dye.trim, 0.);
                if i % 2 == 1 {
                    p.gold.blob(c, V::splat(0.008), 3, 0., dye.trim * 1.16);
                }
            }
        }
    }
}

fn sash_panel(p: &mut Parts, f: &Figure, dye: Finish, fit: &PelvicRegalia, face: f32, pivot: V) {
    // Each front/back panel has its own belt-mounted pivot. Its upper seam
    // follows the ring; the hem still swings independently of the metal.
    let top: [V; 17] = std::array::from_fn(|i| {
        let x = i as f32 / 8. - 1.;
        let angle = (if face > 0. { 0. } else { PI }) + face * x * 0.62;
        fit.point(0.005, angle, 0.02)
    });
    let at = |i: usize, k: usize| {
        let x = i as f32 / 8. - 1.;
        let t = k as f32 / 7.;
        let tear = if i % 4 == 2 { 0.091 } else { 0. };
        let angel = f.look.model == CreatureModel::DarkAngel;
        let hem = if !f.fem {
            0.61 - 0.178 * x.abs() - tear
        } else if angel {
            0.68 - 0.18 * x.abs() - 0.12 * x - 0.53 * tear
        } else {
            0.43 - 0.15 * x.abs() - 0.42 * tear
        };
        let bias = if f.fem && angel { 0.074 * t * t } else { 0. };
        let top = top[i];
        V::new(
            top.x * (1. - if f.fem { 0.46 } else { 0.3 } * t) + bias,
            top.y - hem * t,
            top.z + face * (0.049 * t + (x * 10.).cos() * 0.011 * t),
        ) - pivot
    };
    for i in 0..16 {
        for k in 0..7 {
            let corners = [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)];
            let c = if f.fem && (i == 0 || i == 15 || k == 6) {
                dye.trim * 0.85
            } else {
                dye.cloth * (1.12 - 0.052 * k as f32)
            };
            p.matte.quad_out(corners, -pivot, c);
            p.matte.quad_out(corners, -pivot + V::Z * face, c * 0.64);
        }
    }
}

#[cfg(test)]
pub(super) fn sash(p: &mut Parts, f: &Figure, dye: Finish) {
    let fit = PelvicRegalia::of(f);
    for face in [-1., 1.] {
        sash_panel(p, f, dye, &fit, face, V::ZERO);
    }
}

pub(super) fn belt(p: &mut Parts, f: &Figure, dye: Finish) {
    let fit = PelvicRegalia::of(f);
    fit.ring(&mut p.metal, dye.plate, 0., 0.021, 0.003, 0.009);
    for d in [-1., 1.] {
        fit.ring(&mut p.gold, dye.trim, d * 0.017, 0.004, 0.014, 0.003);
    }
    if !f.fem {
        let center = fit.point(0., 0., 0.031);
        p.gold.torus(center, V::Z, 0.046, 0.013, 4, 6, dye.trim);
        p.metal
            .blob(center, V::new(0.033, 0.039, 0.013), 4, 0., dye.plate);
    }
    for side in [-1., 1.] {
        let angle = 0.60 * side;
        let center = fit.point(0., angle, 0.025);
        let out = V::new(angle.sin(), 0., angle.cos());
        p.gold.torus(center, out, 0.03, 0.009, 12, 4, dye.trim);
    }
}

pub(super) fn attach_regalia(kit: &mut Kit, f: &Figure, dye: Finish, hips: Entity, prefix: &str) {
    kit.attach(hips, Transform::IDENTITY, &format!("{prefix}-belt"), |p| {
        belt(p, f, dye)
    });
    let fit = PelvicRegalia::of(f);
    for face in [-1., 1.] {
        let pivot = fit.sash_mount(face);
        let side = if face > 0. { "front" } else { "back" };
        kit.drape(
            hips,
            Transform::from_translation(pivot),
            Drape::Skirt(0.55),
            &format!("{prefix}-sash-{side}"),
            |p| sash_panel(p, f, dye, &fit, face, pivot),
        );
    }
}

// Fit the strap to the oblique cross-section of the *posed joint's*
// native thigh, including its forward muscle bulge.
fn thigh_band(p: &mut Parts, f: &Figure, dye: Finish, side: f32) {
    let form = limb_form(f.body.thigh);
    let angel = f.look.model == CreatureModel::DarkAngel;
    let at = |a: f32, t: f32| {
        let dir = V::new(a.sin(), 0., a.cos());
        let drop = if angel { -0.176 } else { -0.132 };
        let y = -(0.41 + side * drop * dir.x) * f.body.thigh.length + (0.5 - t) * 0.058;
        let mut v = V::Y * y + dir * 0.12;
        for _ in 0..5 {
            v += dir * (0.012 - form.distance(v));
        }
        v
    };
    dye.shell(p, at);
    let a = side * 0.58;
    let normal = V::new(a.sin(), 0., a.cos());
    let center = at(a, 0.5) + normal * 0.006;
    p.gold.torus(
        center,
        normal,
        0.029,
        0.007,
        if angel { 4 } else { 12 },
        5,
        dye.trim,
    );
    p.gold.blob(center, V::splat(0.012), 4, 0., dye.trim);
    if !angel {
        for i in [-1., 1.] {
            let pin = at(a + i * 0.49, 0.5);
            dye.thorn(p, pin, V::new(pin.x, -0.05, pin.z) * 0.31, 0.013);
        }
    }
}

pub(super) fn bindings(kit: &mut Kit, f: &Figure, dye: Finish) {
    if !f.fem {
        return;
    }
    if !f.trousered && f.outfit.legs != Legs::Plate {
        let hips = kit.rig.joint(J::Hips).expect("native pelvis");
        kit.attach(hips, Transform::IDENTITY, "hip-chains", |p| {
            hip_chains(p, f, dye)
        });
        for (side, joint) in [(1., J::LegL), (-1., J::LegR)] {
            kit.attach_fitted_joint(joint, &format!("bound-thigh{side}"), |p| {
                thigh_band(p, f, dye, side)
            });
        }
    }
    if f.look.equipment.shirt.is_some() {
        return;
    }
    kit.attach_fitted_joint(J::Torso, "bound-cuirass", |p| cuirass(p, f, dye));
}

pub(super) fn cuirass(p: &mut Parts, f: &Figure, dye: Finish) {
    let Some(bust) = f.body.bust else { return };
    let angel = f.look.model == CreatureModel::DarkAngel;
    let form = f.body_support();
    for side in [-1., 1.] {
        let (c, r) = bust.mass(side, 0.);
        let at = |x: f32, y: f32| Vec2::new(c.x + side * x * r.x, c.y + y * r.y);
        // Paired raised arcs turn down to meet in a central keel.
        let arc: Vec<_> = (0..=16)
            .map(|i| {
                let t = i as f32 / 16.;
                let a = t * 2.6 - 2.22;
                (at(a.cos() * 0.88, a.sin() * 0.94), 0.006 + 0.005 * t)
            })
            .collect();
        fitted_ribbon(&mut p.gold, &form, &arc, true, 0.008, dye.trim);
        let anchor = Vec2::new(0., 0.185);
        let keel = [
            (at(0.44, -0.76), 0.012),
            (at(-0.36, -0.92), 0.013),
            (anchor, 0.009),
            (Vec2::new(side * 0.073, 0.044), 0.007),
        ];
        if angel {
            fitted_ribbon(&mut p.gold, &form, &keel, true, 0.009, dye.trim);
            let scroll = [
                (at(0.72, -0.58), 0.012),
                (Vec2::new(side * 0.094, 0.187), 0.009),
                (Vec2::new(side * 0.038, 0.113), 0.006),
                (Vec2::new(0., 0.059), 0.004),
            ];
            fitted_ribbon(&mut p.gold, &form, &scroll, true, 0.008, dye.trim);
        } else {
            if side > 0. {
                // Lay a single pendant chain down the sternum to the belt.
                for i in 0..10 {
                    let y = (bust.fold + 0.012) * (1. - i as f32 / 10.) + 0.019 * i as f32 / 10.;
                    if let Some(c) = torso_surface_hit(&form, 0., y, true) {
                        let axis = if i % 2 == 0 {
                            V::Z
                        } else {
                            (V::Z + V::X * 1.7).normalize()
                        };
                        p.gold
                            .torus(c + V::Z * 0.019, axis, 0.014, 0.004, 9, 4, dye.trim);
                    }
                }
            }
            let back = [
                (Vec2::new(side * 0.064, 0.513), 0.011),
                (Vec2::new(0., 0.35), 0.013),
                (Vec2::new(-side * 0.127, 0.256), 0.017),
            ];
            fitted_ribbon(&mut p.metal, &form, &back, false, 0.007, dye.plate);
        }
    }
}

pub(super) fn attach(kit: &mut Kit, f: &Figure) {
    if !native(&f.look) {
        return;
    }
    let gear = &f.look.equipment;
    let dye = Finish::of(f);
    let b = f.build;
    let joint = |j| kit.rig.joint(j).expect("Reaper uses the articulated biped");
    let hips = joint(J::Hips);
    let limbs = [
        (1., joint(J::ArmL), joint(J::ForeL), joint(J::ShinL)),
        (-1., joint(J::ArmR), joint(J::ForeR), joint(J::ShinR)),
    ];
    if gear.body.is_none() && f.outfit.robe.is_none() {
        bindings(kit, f, dye);
        attach_regalia(kit, f, dye, hips, "reaper");
    }
    for (side, arm, fore, shin) in limbs {
        if gear.body.is_none() && f.outfit.robe.is_none() {
            kit.attach(
                arm,
                Transform::IDENTITY,
                &format!("reaper-shoulder{side}"),
                |p| dye.shoulder(p, side, b),
            );
            if gear.hands.is_none() {
                kit.attach(
                    fore,
                    Transform::IDENTITY,
                    &format!("reaper-cuff{side}"),
                    |p| dye.bracer(p, side, b),
                );
            }
        }
        if greaves(f) {
            kit.attach(
                shin,
                Transform::IDENTITY,
                &format!("reaper-shin{side}"),
                |p| greave(p, dye, b, side),
            );
        }
    }
}

pub(super) fn boots(f: &Figure) -> bool {
    (native(&f.look)
        || (f.look.model == CreatureModel::DarkAngel && f.look.wardrobe == Wardrobe::Native))
        && f.look.equipment.feet.is_none()
}

/// The body item owns articulated shin plate and a long robe owns the
/// visible shin layer. Neither claims the independent foot slot.
pub(super) fn greaves(f: &Figure) -> bool {
    boots(f) && f.outfit.legs != Legs::Plate && f.outfit.robe.is_none()
}

pub(super) fn foot(p: &mut Parts, finish: Finish, build: f32) {
    sabaton(p, finish, build)
}

#[test]
fn dungeon_regalia_belt_stays_supported_by_the_emitted_pelvis() {
    let mut failures = Vec::new();
    for model in [CreatureModel::DarkAngel, CreatureModel::HornedReaper] {
        for woman in [true, false] {
            for build in 0..3 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let body = HumanoidBody::resolve(&look);
                let f = Figure::resolve(body, &look);
                let pelvis = pelvis_shape(body);
                let mut part = Parts::default();
                belt(&mut part, &f, Finish::of(&f));
                // The male front buckle projects by design. Trace the band
                // itself from the side and back, in the same resolved frame
                // as the seat emitted by the common biped path.
                let scale = storybook_part(Plan::Biped, J::Hips);
                let distances: Vec<_> = part
                    .metal
                    .surface_triangles()
                    .flatten()
                    .map(|v| v / scale)
                    .filter(|v| v.z < 0. || v.x.abs() > 0.082 * body.build)
                    .map(|v| pelvis.distance(v))
                    .collect();
                assert!(distances.len() >= 100, "substantial band surface");
                let min = distances.iter().copied().fold(f32::INFINITY, f32::min);
                let max = distances.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                if min < -0.012 || max > 0.037 {
                    failures.push((model, woman, build, min, max));
                }
            }
        }
    }
    assert!(failures.is_empty(), "detached or buried band: {failures:?}");
}

#[test]
fn dungeon_jewelled_sashes_fit_their_hips() {
    let mut lengths = Vec::new();
    for model in [CreatureModel::DarkAngel, CreatureModel::HornedReaper] {
        let look = Look::preview_adjusted(model, 7, |v| v.woman = true);
        let f = Figure::resolve(HumanoidBody::resolve(&look), &look);
        let dye = Finish::of(&f);
        let mut p = Parts::default();
        hip_chains(&mut p, &f, dye);
        for s in [-1., 1.] {
            assert!(p
                .gold
                .surface_triangles()
                .flatten()
                .any(|v| v.x * s > f.body.pelvis_radii().x && v.z > 0.));
        }
        sash(&mut p, &f, dye);
        lengths.push(
            p.matte
                .surface_triangles()
                .flatten()
                .map(|v| -v.y)
                .fold(0., f32::max),
        );
    }
    assert!(lengths[0] > lengths[1] + 0.14);
}

#[cfg(test)]
#[test]
fn dungeon_reaper_armor_leaves_skin_and_releases_equipped_slots() {
    for woman in [false, true] {
        let look = Look::preview_adjusted(CreatureModel::HornedReaper, 7, |v| v.woman = woman);
        let body = HumanoidBody::resolve(&look);
        let f = Figure::resolve(body, &look);
        assert!(!f.has_tabard() && f.outfit.skirt.is_none() && boots(&f));
        assert_eq!(f.outfit.sleeve(look.skin), look.skin);
        assert_eq!(f.outfit.pants(look.skin), look.skin);
        assert_eq!(matches!(f.outfit.bodice.cover, Cover::Bikini), woman);
        if woman {
            let mut chain = Parts::default();
            cuirass(&mut chain, &f, Finish::of(&f));
            assert!(chain
                .gold
                .surface_triangles()
                .flatten()
                .any(|v| v.z > 0. && v.x.abs() < 0.018 && (0.08..0.14).contains(&v.y)));
            let mut band = Parts::default();
            thigh_band(&mut band, &f, Finish::of(&f), 1.);
            let form = limb_form(f.body.thigh);
            let outer = band.metal.surface_triangles().flatten().collect::<Vec<_>>();
            assert!(!outer.is_empty());
            assert!(outer
                .iter()
                .all(|v| (0.002..0.025).contains(&form.distance(*v))));
            assert!(outer.iter().any(|v| v.y < -0.49 * f.body.thigh.length));
        }
        let mut plate = Parts::default();
        Finish::of(&f).shoulder(&mut plate, 1., f.build);
        assert!(plate.gold.surface_triangles().flatten().any(|v| v.y > 0.22));
        let dyed = look
            .clone()
            .liveried(Some(tor_protocol::livery::Livery::ROYAL));
        let uniform = Finish::of(&Figure::resolve(body, &dyed));
        assert_ne!(uniform.cloth, Finish::of(&f).cloth);
        let mut gear = crate::creatures::outfit::Equipment::default();
        gear.select("boots").unwrap();
        assert!(!boots(&Figure::resolve(body, &look.equipped(gear))));
    }
}
