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
            plate: dye.metal.map_or(V::new(0.21, 0.126, 0.15), insignia::metal),
            trim: dye.trim.map_or(GILT, insignia::rgb),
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
            let offset = if high { 0. } else { -0.079 };
            self.shell(p, |a, t| {
                let u = t * std::f32::consts::FRAC_PI_2;
                let width = if high { 0.154 } else { 0.134 };
                let r = width * (0.23 + 0.77 * u.sin()) * b;
                let arch = 0.139 * u.cos() - 0.032 * t;
                let cusp = 0.044 * a.cos().abs().powi(8) * t;
                V::new(
                    r * a.sin() + 0.024 * side,
                    offset + arch - cusp,
                    r * a.cos() * 0.95,
                )
            });
        }
        // Flank spikes lean outwards, leaving the head sweep clear.
        for (x, y, z, len) in [
            (0.037, 0.132, 0., 0.117),
            (0.124, 0.082, 0., 0.102),
            (0.044, 0.105, -0.086, 0.075),
        ] {
            let at = V::new(x * side * b, y, z * b);
            self.thorn(p, at, V::new(x * side, y, z).normalize() * len, 0.037);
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
            let r = b * (0.073 + 0.041 * (1. - t).powi(2) + 0.014 * t.powi(5));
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
    if !f.fem && f.look.equipment.shirt.is_none() {
        // Lay pectorals and the abdominal ridge just over the finished skin.
        for side in [-1., 1.] {
            let at = V::new(0.087 * side * f.build, 0.366, -0.3);
            if let Some(front) = p.matte.outer_surface(at, V::Z) {
                p.skin.blob(
                    front - V::Z * 0.036,
                    V::new(0.095 * f.build, 0.093, 0.061),
                    6,
                    0.,
                    f.look.skin,
                );
            }
            for i in 0..3 {
                let y = 0.112 + 0.061 * i as f32;
                let at = V::new(0.047 * side * f.build, y, -0.3);
                if let Some(front) = p.matte.outer_surface(at, V::Z) {
                    p.skin.blob(
                        front - V::Z * 0.022,
                        V::new(0.054 * f.build, 0.041, 0.038),
                        4,
                        0.,
                        f.look.skin * 0.98,
                    );
                }
            }
        }
    }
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
        V::new(at.x, at.y, depth + 0.025)
    };
    let points: [V; 13] = std::array::from_fn(|i| station(i as f32 / 6. - 1.));
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let u = (b - a).normalize();
        let v = if i % 2 == 0 { V::Y } else { V::Z };
        let n = u.cross(v).normalize();
        let c = (a + b) * 0.5;
        let at = |k: usize| {
            let t = std::f32::consts::TAU * k as f32 / 10.;
            c + u * (0.5 * a.distance(b) + 0.011) * t.cos() + n.cross(u) * 0.018 * t.sin()
        };
        for k in 0..10 {
            p.gold
                .prism(at(k), at(k + 1), 0.009, 0.009, 6, finish.trim, 0.);
        }
    }
    finish.gem(p, points[6] + V::Z * 0.024);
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
    for i in -1..=1 {
        let x = i as f32;
        let at = V::new(x * 0.057 * b, -0.03, (0.158 - 0.018 * x.abs()) * b);
        p.metal.blob(
            at,
            V::new(0.036 * b, 0.046, 0.058 * b),
            9,
            0.,
            dye.plate * 1.16,
        );
        p.gold
            .torus(at - V::Z * 0.014, V::Z, 0.043, 0.006, 12, 5, dye.trim);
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
        let r = b * (0.081 + 0.019 * (t * 4.4).sin());
        V::new(a.sin() * r, -0.068 - 0.322 * t, a.cos() * r - 0.016)
    });
    dye.shell(p, |a, t| {
        let r = b * (0.109 - 0.023 * t + 0.009 * (t * 3.).sin());
        let ridge = a.cos().max(0.).powi(5);
        V::new(
            a.sin() * r,
            0.03 - 0.172 * t + 0.064 * ridge,
            a.cos() * r + 0.014,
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

pub(super) fn sash(p: &mut Parts, f: &Figure, dye: Finish) {
    let hips = f.body.pelvis_radii();
    let z = hips.z * 1.08 + 0.032;
    // Split, uneven points retain a common top edge as the cloth swings.
    for face in [-1., 1.] {
        let at = |i: usize, k: usize| {
            let x = i as f32 / 8. - 1.;
            let t = k as f32 / 7.;
            let tear = if i % 4 == 2 { 0.091 } else { 0. };
            let hem = 0.61 - 0.178 * x.abs() - tear;
            V::new(
                x * 0.103 * (1. - 0.3 * t),
                0.047 - hem * t,
                face * (z + 0.049 * t + (x * 10.).cos() * 0.011 * t),
            )
        };
        for i in 0..16 {
            for k in 0..7 {
                let corners = [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)];
                let c = dye.cloth * (1.12 - 0.052 * k as f32);
                p.matte.quad_out(corners, V::ZERO, c);
                p.matte.quad_out(corners, V::Z * face, c * 0.64);
            }
        }
    }
}

fn belt(p: &mut Parts, f: &Figure, dye: Finish) {
    let hips = f.body.pelvis_radii();
    let z = hips.z * 1.08 + 0.032;
    let belt = |i: usize| {
        let a = i as f32 * std::f32::consts::TAU / 24.;
        V::new(
            (hips.x * 1.1 + 0.004) * a.sin(),
            0.062 - 0.057 * a.cos().max(0.).powi(8),
            z * a.cos(),
        )
    };
    for i in 0..24 {
        let a = belt(i);
        let b = belt(i + 1);
        p.metal.prism(a, b, 0.031, 0.031, 6, dye.plate, 0.);
        for d in [-1., 1.] {
            let edge = |v: V| v * V::new(1.1, 1., 1.1) + V::Y * d * 0.022;
            p.gold
                .prism(edge(a), edge(b), 0.009, 0.009, 6, dye.trim, 0.);
        }
    }
    for side in [-1., 1.] {
        p.gold.torus(
            V::new(0.103 * side, 0.045, z * 1.01),
            V::Z,
            0.03,
            0.009,
            12,
            4,
            dye.trim,
        );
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
        kit.attach(hips, Transform::IDENTITY, "reaper-belt", |p| {
            belt(p, f, dye)
        });
        kit.drape(
            hips,
            Transform::IDENTITY,
            Drape::Skirt(0.55),
            "reaper-sash",
            |p| sash(p, f, dye),
        );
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
        if boots(f) {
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
        && f.outfit.legs != Legs::Plate
}

pub(super) fn foot(p: &mut Parts, f: &Figure) {
    sabaton(p, Finish::of(f), f.build)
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
        assert_eq!(matches!(f.outfit.bodice.cover, Cover::Crop(_)), woman);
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
