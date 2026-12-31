use super::*;

/// The colour of this individual's hair, by kind.
pub(super) fn hair_color(l: &Look) -> Vec3 {
    if l.model == CreatureModel::Fairy {
        return if l.v.woman {
            Vec3::new(0.85, 0.32, 0.12)
        } else {
            Vec3::new(0.98, 0.73, 0.33)
        };
    }
    if l.model == CreatureModel::HornedReaper {
        return Vec3::new(0.24, 0.046, 0.063);
    }
    if l.model == CreatureModel::DarkElf && l.v.woman {
        // Cool tones complement the ash complexion and dark leather.
        return [
            Vec3::new(0.71, 0.72, 0.78),
            Vec3::new(0.19, 0.15, 0.22),
            Vec3::new(0.53, 0.52, 0.62),
            Vec3::new(0.28, 0.24, 0.34),
            Vec3::new(0.84, 0.83, 0.87),
            Vec3::new(0.12, 0.11, 0.16),
        ][l.v.hair_tone as usize];
    }
    if l.model == CreatureModel::Giant {
        return Vec3::new(0.72, 0.30, 0.12) * (0.9 + 0.1 * l.v.shade_f());
    }
    if l.model == CreatureModel::Drider && l.v.woman {
        return Vec3::new(0.265, 0.115, 0.071);
    }
    if l.model == CreatureModel::DarkAngel {
        return Vec3::new(0.108, 0.057, 0.127)
            * if l.v.woman { 1.42 } else { 1. }
            * (0.84 + 0.21 * l.v.shade_f());
    }
    let t = l.v.hair_tone as usize;
    match l.style {
        Style::Vampire => [HAIRS[0], HAIRS[0], HAIRS[1], HAIRS[5], HAIRS[0], HAIRS[1]][t],
        Style::Hobgoblin => [
            DARK * 3.0,
            HAIRS[0],
            HAIRS[1],
            DARK * 3.0,
            HAIRS[1],
            HAIRS[0],
        ][t],
        Style::Zombie => HAIRS[t] * 0.75 + Vec3::splat(0.05),
        Style::Orc | Style::Troll => {
            [HAIRS[0], HAIRS[1], DARK * 3.0, HAIRS[0], HAIRS[1], HAIRS[1]][t]
        }
        // Every leprechaun is a redhead, from copper to deep auburn.
        Style::Leprechaun => [
            Vec3::new(0.78, 0.32, 0.1),
            Vec3::new(0.7, 0.26, 0.08),
            Vec3::new(0.86, 0.4, 0.14),
            Vec3::new(0.6, 0.22, 0.08),
            Vec3::new(0.82, 0.36, 0.12),
            Vec3::new(0.66, 0.28, 0.12),
        ][t],
        Style::Nymph => [HAIRS[4], HAIRS[2], HAIRS[1], HAIRS[4], HAIRS[3], HAIRS[2]][t],
        // The dead go white: silver, ash and bone.
        Style::Phantom | Style::Wraith | Style::Ghost | Style::SolidGhost => [
            Vec3::new(0.86, 0.86, 0.9),
            Vec3::new(0.78, 0.8, 0.86),
            Vec3::new(0.9, 0.88, 0.84),
            Vec3::new(0.72, 0.74, 0.8),
            Vec3::new(0.84, 0.84, 0.86),
            Vec3::new(0.8, 0.78, 0.82),
        ][t],
        _ => HAIRS[t],
    }
}

/// A sculpted lock of hair: one solid clump, broad at the root and tapering
/// to its tip, laid along `path`.
pub(super) fn lock(b: &mut Builder, path: &[Vec3], width: f32, thick: f32, color: Vec3) {
    let n = path.len().max(2);
    let radii: Vec<_> = (0..path.len())
        .map(|i| lock_radius(width, thick, i as f32 / (n - 1) as f32))
        .collect();
    lock_with_radii(b, path, &radii, &|_, _, _| color);
}

fn lock_radius(width: f32, thick: f32, t: f32) -> Vec2 {
    Vec2::new(
        (width * (1.0 - 0.97 * t * t)).max(0.0015),
        (thick * (1.0 - 0.95 * t * t)).max(0.0015),
    )
}

const SKULL_CENTER: Vec3 = Vec3::new(0.0, 0.17, -0.005);

fn lock_with_radii(
    b: &mut Builder,
    path: &[Vec3],
    radii: &[Vec2],
    paint: &dyn Fn(Vec3, Vec3, f32) -> Vec3,
) {
    // Broad side along the scalp: across the lock and around the head.
    let tangent = (path[1] - path[0]).normalize_or(Vec3::Y);
    let outward = (path[0] - SKULL_CENTER).normalize_or(Vec3::Y);
    let across = tangent.cross(outward).normalize_or(Vec3::X);
    b.tube_framed(path, radii, 10, paint, Some(across));
}

/// Comb a lock with the vertices its rings already have: dark at the root,
/// streaked along its length, bright where it crests. Everything tapers away at
/// both ends so each closed cap and its rim agree even on very dark hair.
pub(super) fn scalp_lock(b: &mut Builder, path: &[Vec3], radii: &[Vec2], color: Vec3) {
    let sheen = color * 0.14 + Vec3::splat(0.02);
    let tangent = (path[1] - path[0]).normalize_or(Vec3::Y);
    lock_with_radii(b, path, radii, &|outward, at, along| {
        let crest = 4.0 * along * (1.0 - along);
        let radial = (at - SKULL_CENTER).normalize_or_zero();
        let facing = outward.dot(radial).max(0.0);
        // One dark and one light strand for every two sides of the ring.
        let turn = outward
            .dot(tangent.cross(radial))
            .atan2(outward.dot(radial));
        let strand = (turn * 5.0).cos();
        color * (0.86 + 0.11 * crest + 0.06 * crest * strand) + sheen * (crest * facing * facing)
    });
}

/// One strand of a sculpted hairstyle: points down its length and its
/// radius at the root and the tip.
pub(super) struct Strand {
    pub(super) attached: Vec<bool>,
    pub(super) support_side: Option<super::deformation::SupportSide>,
    pub(super) path: Vec<Vec3>,
    pub(super) root: f32,
    pub(super) tip: f32,
}

pub(super) const HAIR_SCALP_END_Y: f32 = 0.1;
const SCALP_CAP_CENTER: Vec3 = Vec3::new(0.0, 0.205, -0.02);
const SCALP_CAP_RADII: Vec3 = Vec3::new(0.105, 0.094, 0.110);

const NAPE_TAIL: [Vec3; 4] = [
    Vec3::new(0.0, 0.165, -0.13),
    Vec3::new(0.0, 0.11, -0.148),
    Vec3::new(0.0, 0.04, -0.142),
    Vec3::new(0.0, -0.04, -0.125),
];

pub(super) fn loose_strands(l: &Look) -> Vec<Strand> {
    // Swept copper hair hangs behind the giant's pelt, leaving the
    // shoulder brooches, beard and embossed leather visible in front.
    let giant = l.model == CreatureModel::Giant && uses_uncovered_hair_profile(l);
    if !giant
        && !(l.model == CreatureModel::DarkAngel && uses_uncovered_hair_profile(l))
        && !l.v.woman
        && hair_style(l) == 4
    {
        // The tie stays on the head. Only the short tail below it can
        // swing and should never displace a rigid collar like a skull.
        return vec![Strand {
            attached: vec![true, true, false, false],
            support_side: Some(super::deformation::SupportSide::Back),
            path: NAPE_TAIL.to_vec(),
            root: 0.030,
            tip: 0.002,
        }];
    }
    // A fitted brim owns the shape of its covered roots. Seat starts only
    // on exposed scalp, before the independently moving fall is built.
    let uncovered = uses_uncovered_hair_profile(l);
    let mut strands = long_hair_profile(hair_seed(l, 0), uncovered);
    if giant {
        use super::deformation::SupportSide;
        strands.retain(|s| matches!(s.support_side, Some(SupportSide::Back)));
        for (i, strand) in strands.iter_mut().enumerate() {
            let lane = i as f32 / 5. - 1.;
            let n = strand.path.len() - 1;
            for (j, point) in strand.path.iter_mut().enumerate().skip(1) {
                let t = j as f32 / n as f32;
                point.z -= t * (0.111 + 0.073 * (PI * t).sin());
                point.x += t * (lane * 0.022 + 0.021 * (8. * t + lane).sin());
                point.y -= t * (if l.v.woman { 0.168 } else { 0.077 }) * (1. - lane.abs() * 0.63);
            }
            strand.root = 0.034;
            strand.tip = 0.003;
        }
    }
    if uncovered && loose_fall(l) {
        use super::deformation::SupportSide;
        for strand in &mut strands {
            // The loose roots are closed tubes. Keep their full cross
            // section for the fall but seat the first ring in the scalp,
            // including the entirely pinned sweep over the forehead.
            let root = &mut strand.path[0];
            match strand.support_side {
                Some(SupportSide::Back) => {}
                Some(SupportSide::Front) => {
                    *root = Vec3::new(root.x.signum() * 0.049, 0.238, root.z);
                }
                None => {
                    *root = Vec3::new(root.x.signum() * 0.022, 0.246, 0.019);
                    // The next, also pinned station exits onto the cap
                    // rather than levering the swept lock up into a loop.
                    strand.path[1].y = 0.267;
                    strand.path[1].z = 0.063;
                }
            }
        }
    }
    if uncovered && l.model == CreatureModel::DarkAngel && !l.v.woman {
        strands.retain(|s| matches!(s.support_side, Some(super::deformation::SupportSide::Back)));
    }
    if uncovered && (l.v.woman || l.model == CreatureModel::DarkAngel) && loose_fall(l) {
        style_waves(&mut strands, l.model);
    }
    strands
}

/// Give the long cuts distinct silhouettes without overriding the contact
/// rig. The same curved rest paths feed both the mesh and its colliders.
fn style_waves(strands: &mut [Strand], model: CreatureModel) {
    use super::deformation::SupportSide;
    use CreatureModel::{DarkAngel, Drider, Fairy, Giant, HornedReaper};
    // Lateral sweep, wave amplitude, number of turns, length adjustment.
    let (sweep, amplitude, turns, length) = match model {
        DarkAngel => (-0.155, 0.067, 1.14, 0.065),
        Drider => (0.062, 0.048, 1.58, 0.033),
        Fairy => (-0.061, 0.031, 1.40, -0.090),
        Giant => (0.068, 0.046, 1.23, 0.0),
        HornedReaper => (0.132, 0.069, 1.38, 0.082),
        _ => return,
    };
    for (i, strand) in strands.iter_mut().enumerate() {
        match strand.support_side {
            Some(SupportSide::Back) => {
                // Two stations per original interval give the S bend enough
                // room to turn without faceting. Keep pinned roots unchanged.
                let lane = i as f32 / 5. - 1.;
                let mut path = vec![strand.path[0]];
                let mut pins = vec![true];
                for (j, pair) in strand.path.windows(2).enumerate() {
                    for frac in [0.5, 1.] {
                        let mut at = pair[0].lerp(pair[1], frac);
                        let t = (j as f32 + frac) / (strand.path.len() - 1) as f32;
                        let fall = ((t - 0.19) / 0.81).max(0.);
                        let phase =
                            turns * TAU * fall + 1.25 * lane + 0.24 * (i as f32 * 2.9).cos();
                        let flare = (PI * fall).sin();
                        at.x += fall * sweep
                            + lane * 0.058 * flare
                            + amplitude * phase.sin() * (flare + 0.57 * fall);
                        at.z -= fall * (0.072 + 0.026 * phase.cos()) + 0.029 * flare;
                        at.y -= fall * (length - 0.066 * lane.abs() + 0.025 * (lane * 9.).cos());
                        path.push(at);
                        pins.push(strand.attached[j + 1]);
                    }
                }
                strand.path = path;
                strand.attached = pins;
                strand.root = 0.036;
                strand.tip = 0.003;
            }
            Some(SupportSide::Front) => {
                // One longer cheek curl opposite the swept mass. Shorter
                // locks clear the collar, jewelry and shoulder plates.
                let side = strand.path[1].x.signum();
                let short = side * sweep > 0.;
                let layer = (i % 2) as f32;
                let end = if short { 0.012 } else { -0.114 } + 0.048 * layer;
                let n = strand.path.len() - 2;
                for (k, at) in strand.path.iter_mut().skip(2).enumerate() {
                    let t = (k + 1) as f32 / n as f32;
                    let a = t * TAU + layer * 0.66;
                    at.x = side * (0.106 + 0.025 * a.sin() + 0.031 * t * t + 0.012 * layer);
                    at.y = 0.145 + (end - 0.145) * t;
                    at.z = 0.019 + t * (if short { 0.043 } else { 0.128 }) + 0.014 * a.sin()
                        - 0.018 * layer;
                }
                strand.root = 0.022;
                strand.tip = 0.002;
            }
            None => {}
        }
    }
}

#[test]
fn dungeon_waves_follow_existing_contact_roots_and_clear_the_bodice() {
    use super::deformation::SupportSide;
    use CreatureModel::{DarkAngel, Drider, Fairy, Giant, HornedReaper};
    for model in [DarkAngel, Drider, Fairy, Giant, HornedReaper] {
        let look = Look::preview_adjusted(model, 7, |v| {
            v.woman = true;
            v.hair = 0;
        });
        let locks = loose_strands(&look);
        let mut width = 0.0f32;
        for lock in &locks {
            assert!(lock.attached[0]);
            assert_eq!(lock.attached.len(), lock.path.len());
            let points = hanging_controls(&look, lock);
            assert!(points.windows(2).all(|p| p[0].0.distance(p[1].0) > 0.001));
            if let Some(SupportSide::Front) = lock.support_side {
                assert!(lock.path.last().unwrap().y > -0.125);
            }
            if let Some(SupportSide::Back) = lock.support_side {
                for p in &lock.path {
                    width = width.max(p.x.abs());
                }
            }
        }
        assert!(width > 0.16, "{model:?} {width}");
    }
}

fn uses_uncovered_hair_profile(l: &Look) -> bool {
    hair_envelope::HairEnvelope::for_look(l).is_none()
}

#[cfg(test)]
pub(super) fn long_hair_strands(seed: u64) -> Vec<Strand> {
    long_hair_profile(seed, false)
}

fn long_hair_profile(seed: u64, seat_rear_roots: bool) -> Vec<Strand> {
    let skull = SKULL_CENTER;
    // The skull's horizontal radius at a height, a little proud of the scalp.
    let around = |y: f32| {
        let h = ((y - skull.y) / 0.118).clamp(-1.0, 1.0);
        (1.0 - h * h).max(0.0).sqrt()
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let mut strands = Vec::new();
    // Down the back, from one ear round to the other.
    let count = 11;
    for k in 0..count {
        let a = (k as f32 / (count - 1) as f32 - 0.5) * 2.3;
        let reach = -0.21 - 0.05 * rand(seed, 60 + k);
        let phase = rand(seed, 90 + k) * TAU;
        // Six segments carry its slow waves; each extra one costs every
        // sample of the sculpt.
        let path: Vec<Vec3> = (0..=6)
            .map(|i| {
                let s = i as f32 / 6.0;
                // Anchor the capped start inside the fitted scalp. Only this
                // pinned control moves: the rear locks keep their shoulder
                // clearance, taper and free fall below the root.
                if seat_rear_roots && i == 0 {
                    return Vec3::new(0.035 * a.sin(), 0.251, -0.020 - 0.038 * a.cos());
                }
                let y = lerp(0.27, reach, s);
                // Over the skull, then hanging clear of the neck and
                // spreading a little over the shoulder blades.
                let (wide, deep) = if y > HAIR_SCALP_END_Y {
                    let r = around(y);
                    (0.112 * r.max(0.62), 0.122 * r.max(0.62))
                } else {
                    let below = (HAIR_SCALP_END_Y - y) / (HAIR_SCALP_END_Y - reach);
                    // Carry the width at the ears down to the nape instead
                    // of pinching the rear locks inward below the scalp.
                    (lerp(0.108, 0.15, below), lerp(0.138, 0.105, below))
                };
                // Slow, broad waves: the fall moves as one sheet of hair.
                let wave = (y * 9.0 + phase).sin() * 0.014 * s;
                Vec3::new(
                    a.sin() * wide + a.cos() * wave,
                    y,
                    skull.z - a.cos() * deep - 0.012 + a.sin().abs() * 0.02,
                )
            })
            .collect();
        strands.push(Strand {
            attached: path.iter().map(|p| p.y > HAIR_SCALP_END_Y).collect(),
            support_side: Some(super::deformation::SupportSide::Back),
            path,
            root: 0.03,
            tip: 0.008,
        });
    }
    for side in [-1.0f32, 1.0] {
        // Keep both locks alongside the cheek to the base of the neck.
        // Stagger the turn onto the chest so they fall in overlapping layers.
        for (k, reach) in [-0.25, -0.21].into_iter().enumerate() {
            let phase = rand(seed, 70 + k as u32 + side.max(0.0) as u32 * 4) * TAU;
            let layer = k as f32;
            let path = [
                (0.097, 0.22, 0.00),
                (0.107, 0.145, 0.018),
                (0.110, 0.073, 0.025),
                (0.099, -0.010, 0.034),
                (0.102, -0.060, 0.084),
                (0.108, -0.108, 0.128),
                (0.111, -0.158, 0.144),
                (0.110, reach, 0.146),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (x, y, z))| {
                let t = i as f32 / 7.0;
                let wave = (y * 10.0 + phase).sin() * 0.012 * t;
                Vec3::new(side * (x + wave + 0.017 * t * layer), y, z - 0.036 * layer)
            })
            .collect::<Vec<_>>();
            strands.push(Strand {
                attached: path.iter().map(|p| p.y > HAIR_SCALP_END_Y).collect(),
                support_side: Some(super::deformation::SupportSide::Front),
                path,
                root: 0.03,
                tip: 0.013,
            });
        }
    }
    // A soft lock swept from the parting across the brow to the temple.
    let part = if seed.is_multiple_of(2) { 1.0f32 } else { -1.0 };
    strands.push(Strand {
        attached: vec![true; 5],
        support_side: None,
        path: vec![
            Vec3::new(part * 0.03, 0.3, 0.035),
            Vec3::new(-part * 0.02, 0.285, 0.085),
            Vec3::new(-part * 0.075, 0.25, 0.09),
            Vec3::new(-part * 0.103, 0.19, 0.06),
            Vec3::new(-part * 0.11, 0.12, 0.035),
        ],
        root: 0.026,
        tip: 0.014,
    });
    strands
}

/// Combed hair: fine streaks running down each strand, a soft sheen where
/// it turns to the light and darker undersides.
pub(super) fn hair_sheen(at: Vec3, normal: Vec3, seed: u64) -> f32 {
    let a = at.x.atan2(-at.z);
    let streak = 1.0
        + 0.07 * (a * 41.0 + at.y * 5.0 + seed as f32).sin()
        + 0.035 * (a * 97.0 - at.y * 3.0).sin();
    let sheen = 1.0 + 0.16 * normal.y.max(0.0).powi(2) * (1.0 - normal.z.abs());
    let under = if normal.y < -0.4 { 0.86 } else { 1.0 };
    0.94 * streak * sheen * under
}

/// Radius of the first plait lobe, shared with an opening's attachment rule.
pub(super) const BRAID_ROOT_RADIUS: f32 = 0.032;

/// A plait with separately owned upper attachment and lower hairstyle endpoint.
/// Fitting a cap may change the insertion without pushing the tuft into a cloak.
#[derive(Clone, Copy)]
pub(super) struct BraidProfile {
    pub root: Vec3,
    pub end: Vec3,
}

impl BraidProfile {
    pub fn hanging(root: Vec3) -> Self {
        Self {
            root,
            end: root + Vec3::new(0.0, -0.26, -0.03),
        }
    }

    pub fn emit(self, p: &mut Parts, color: Vec3) {
        let axis = (self.end - self.root).normalize_or(Vec3::NEG_Y);
        let across = (Vec3::X - axis * axis.x).normalize_or(Vec3::X);
        let rear = across.cross(axis);
        // A gathered root meets the same scalp/rim landmark as the former
        // first lobe. Three interwoven, tapered locks carry the rest of the
        // plait; independent spheres looked like beads instead of hair.
        p.matte.tube_framed_gradient(
            &[
                self.root - axis * BRAID_ROOT_RADIUS,
                self.root - axis * 0.020,
                self.root,
                self.root + axis * 0.024,
            ],
            &[
                Vec2::ZERO,
                Vec2::splat(0.025),
                Vec2::new(0.030, 0.028),
                Vec2::new(0.028, 0.024),
            ],
            12,
            [color; 2],
            across,
        );
        for strand in 0..3 {
            const RINGS: usize = 19;
            let radius = |t: f32| BRAID_ROOT_RADIUS - 0.012 * t;
            let path: [Vec3; RINGS] = std::array::from_fn(|i| {
                let t = i as f32 / (RINGS - 1) as f32;
                let phase = (2.25 * t + strand as f32 / 3.0) * TAU;
                let gather = (1.0 - t).mul_add(8.0, 0.4).min(1.0);
                let center = self.root.lerp(self.end, t) + rear * (0.012 * (PI * t).sin());
                center
                    + across * (radius(t) * 0.46 * phase.sin() * gather)
                    + rear * (radius(t) * 0.36 * phase.cos() * gather)
            });
            let radii: [Vec2; RINGS] = std::array::from_fn(|i| {
                let t = i as f32 / (RINGS - 1) as f32;
                Vec2::new(radius(t) * 0.62, radius(t) * 0.59)
            });
            let pigment = color * [0.92, 1.0, 0.96][strand];
            p.matte
                .tube_framed_gradient(&path, &radii, 10, [pigment; 2], across);
        }
        lock(
            &mut p.matte,
            &[
                self.end + Vec3::new(0.0, -0.01, 0.0),
                self.end + Vec3::new(0.0, -0.06, -0.005),
            ],
            0.02,
            0.014,
            color,
        );
    }
}

/// A plait hanging from `top`, ending in a little tuft.
pub(super) fn braid(p: &mut Parts, top: Vec3, color: Vec3) {
    BraidProfile::hanging(top).emit(p, color);
}

/// A short beard along the jaw to the chin, and a moustache.
/// A closed lower-face guard covers this compact hairstyle; tuck it
/// beneath the guard rather than letting the cheek locks pierce the shell.
pub(super) fn short_beard(p: &mut Parts, color: Vec3, headwear: Headwear) {
    if headwear.covers_face() {
        return;
    }
    let c = color * 0.95;
    for side in [-1.0f32, 1.0] {
        lock(
            &mut p.matte,
            &[
                Vec3::new(side * 0.088, 0.13, 0.0),
                Vec3::new(side * 0.075, 0.08, 0.055),
                Vec3::new(side * 0.03, 0.055, 0.095),
                Vec3::new(0.0, 0.05, 0.1),
            ],
            0.026,
            0.02,
            c,
        );
        lock(
            &mut p.matte,
            &[
                Vec3::new(side * 0.004, 0.1, 0.112),
                Vec3::new(side * 0.025, 0.097, 0.108),
                Vec3::new(side * 0.034, 0.086, 0.1),
            ],
            0.01,
            0.008,
            c,
        );
    }
    p.matte.blob(
        Vec3::new(0.0, 0.058, 0.088),
        Vec3::new(0.036, 0.022, 0.026),
        2,
        0.0,
        c,
    );
}

#[test]
fn short_beard_obeys_face_coverage_across_head_adapters() {
    use crate::creatures::rogue_tests::spawn_one;
    use bevy::mesh::VertexAttributeValues;

    for model in [CreatureModel::Centaur, CreatureModel::Human] {
        for build in 0..3 {
            let look = Look::preview_adjusted(model, 42, |v| {
                v.woman = false;
                v.build = build;
                v.beard = true;
                v.hair_tone = 1;
            });
            let look = if model == CreatureModel::Human {
                look.dressed(Wardrobe::Commoner)
            } else {
                look
            };
            let c = hair_color(&look) * 0.95;
            let c = Color::srgb(c.x, c.y, c.z).to_linear();
            let pigment = Vec3::new(c.red, c.green, c.blue);
            for (hat, visible) in [
                (None, true),
                (Some("fedora"), true),
                (Some("plumed-helmet"), true),
                (Some("visored-helmet"), false),
            ] {
                let mut equipment = Equipment::default();
                if let Some(hat) = hat {
                    equipment.select(hat).unwrap();
                }
                let equipped = look.clone().equipped(equipment);
                let (world, rig, _, meshes) = spawn_one(&equipped);
                let mut count = 0;
                for surface in super::test_support::joint_meshes(
                    &world,
                    &rig,
                    &meshes,
                    rig.joint(J::Head).unwrap(),
                ) {
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        continue;
                    };
                    let Some(VertexAttributeValues::Float32x4(colors)) =
                        surface.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                    else {
                        continue;
                    };
                    count += points
                        .iter()
                        .zip(colors)
                        .filter(|(point, color)| {
                            let at = surface
                                .transform
                                .transform_point3(Vec3::from_array(**point));
                            at.y < 0.16
                                && at.z > 0.0
                                && Vec3::new(color[0], color[1], color[2]).distance(pigment) < 1e-5
                        })
                        .count();
                }
                eprintln!("{model:?} build {build} {hat:?}: {count} short beard vertices");
                if visible {
                    assert!(count > 20, "{model:?} {hat:?}: open face lost its beard");
                } else {
                    assert_eq!(
                        count, 0,
                        "{model:?} {hat:?}: short beard crosses closed face guard"
                    );
                }
            }
        }
    }
}

/// A crown of sculpted clumps: broad locks radiating from the top of the
/// head down to the hairline, so the edge of the hair is a run of grouped
/// locks rather than the rim of a cap. `front`, `side` and `back` are the
/// heights the locks end at; `sweep` pushes them toward a parting.
#[allow(clippy::too_many_arguments)]
pub(super) fn crown(
    p: &mut Parts,
    tone: &dyn Fn(u32) -> Vec3,
    front: f32,
    side: f32,
    back: f32,
    sweep: f32,
    width: f32,
    count: u32,
) {
    crown_with_roots(
        p,
        tone,
        front,
        side,
        back,
        sweep,
        width,
        count,
        CrownRoots::Authored,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CrownRoots {
    Authored,
    Seated,
    Comb,
}

#[allow(clippy::too_many_arguments)]
fn crown_with_roots(
    p: &mut Parts,
    tone: &dyn Fn(u32) -> Vec3,
    front: f32,
    side: f32,
    back: f32,
    sweep: f32,
    width: f32,
    count: u32,
    roots: CrownRoots,
) {
    let seated = roots != CrownRoots::Authored;
    let skull = SKULL_CENTER;
    for k in 0..count {
        let a = k as f32 / count as f32 * TAU;
        let facing = a.cos(); // 1 at the front, -1 at the back.
        let end_y = if facing >= 0.0 {
            side + (front - side) * facing
        } else {
            side + (back - side) * -facing
        };
        let dir = Vec3::new(a.sin(), 0.0, a.cos());
        // Bury the closed start under the scalp. Full clump width starts
        // farther down the curve, where caps no longer pile up at the part.
        let root_y = if seated { 0.276 } else { 0.292 };
        let root = Vec3::new(0.0, root_y, -0.015) + dir * 0.025;
        // Points on the skull surface, a little proud of it.
        let on_skull = |y: f32, out: f32| {
            let h = ((y - skull.y) / 0.112).clamp(-1.0, 1.0);
            let r = (1.0 - h * h).max(0.0).sqrt();
            skull + Vec3::new(dir.x * 0.1 * r, y - skull.y, dir.z * 0.108 * r) * out
        };
        // Stay below the buried root as the locks spread out. Near the
        // pole the scalp radius collapses; letting the next station rise
        // that far sends the path back inward and turns the lock on end.
        let mid_y = (0.29 + end_y) * 0.5 + 0.02;
        let mid_y = if seated { mid_y.min(0.268) } else { mid_y };
        let mid = if roots == CrownRoots::Comb {
            // Comb the upper lock against the fitted scalp rather than
            // balancing a thick hair clump on the pole of the skull.
            let h = (mid_y - SCALP_CAP_CENTER.y) / SCALP_CAP_RADII.y;
            let edge = (1.0 - h * h).max(0.0).sqrt() * 0.97;
            let point = SCALP_CAP_CENTER + dir * SCALP_CAP_RADII * edge;
            Vec3::new(point.x, mid_y, point.z)
        } else {
            on_skull(mid_y, 1.16)
        } + Vec3::X * sweep * 0.5;
        let end = on_skull(end_y, 1.1) + Vec3::X * sweep;
        let radii = if seated {
            [
                Vec2::new(0.012, 0.009),
                if roots == CrownRoots::Comb {
                    Vec2::new(width * 0.7575, 0.012)
                } else {
                    Vec2::new(width * 0.7575, 0.03 * 0.7625)
                },
                Vec2::new((width * 0.03).max(0.0015), 0.0015),
            ]
        } else {
            [0.0, 0.5, 1.0].map(|t| lock_radius(width, 0.03, t))
        };
        scalp_lock(&mut p.matte, &[root, mid, end], &radii, tone(k));
    }
}

/// Hair as sculpted clumps over a fitted cap, with volume where the style
/// carries it. Men: swept, cropped, tousled, slicked, tied back. Women: long,
/// ponytail, bun, braid, bob, all falling over the ears and temples.
/// Which cut a person's hair takes: for men swept, cropped, tousled,
/// slicked or tied back; for women long, ponytail, bun, braid or bob.
pub(super) fn hair_style(l: &Look) -> u8 {
    if l.model == CreatureModel::DarkElf && l.v.woman {
        // Gathered cuts keep the ranger's long ears and face readable.
        return [3, 1, 2, 3, 1][l.v.hair as usize];
    }
    if matches!(
        l.model,
        CreatureModel::Giant
            | CreatureModel::DarkAngel
            | CreatureModel::Drider
            | CreatureModel::HornedReaper
    ) {
        return if l.v.woman { 0 } else { 4 };
    }
    let v = l.v;
    match l.style {
        Style::Vampire if !v.woman => 3,
        Style::Vampire => [0, 2, 0, 2, 4][v.hair as usize],
        Style::Zombie if !v.woman => 2,
        Style::Zombie => 0,
        // As drawn on their sheets: tousled or swept fey heads, a long
        // braid on her; the dead wear theirs long and loose.
        Style::Leprechaun if !v.woman => [2, 0, 2, 2, 0][v.hair as usize],
        Style::Leprechaun => 3,
        Style::Nymph if !v.woman => 2,
        Style::Nymph => 0,
        Style::Ghost | Style::SolidGhost => 0,
        Style::Phantom if !v.woman => [4, 3, 4, 4, 3][v.hair as usize],
        Style::Phantom => 0,
        _ => v.hair,
    }
}

/// A low closed helmet gathers long feminine cuts into one plait below
/// its rim. Short bobs and pinned buns fit inside instead: a helmet
/// should never supply a new long hairstyle to the wearer.
pub(super) fn closed_helm_plait(l: &Look) -> bool {
    l.v.woman && grows_scalp_hair(l) && matches!(hair_style(l), 0 | 1 | 3)
}

/// Whether a person's head is covered by a hood or helm rather than
/// showing hair.
pub(super) fn hooded(l: &Look) -> bool {
    match Outfit::worn(l).head {
        Headwear::Equipment(kind) => kind.covers_scalp(),
        head => matches!(
            head,
            Headwear::Hood { .. }
                | Headwear::Helm
                | Headwear::WingedHelm { .. }
                | Headwear::FoldedCap(_)
        ),
    }
}

/// Whether a person shows hair at all: not under a hood, and not a kind
/// whose head is bald, crested or crowned with serpents.
pub(super) fn shows_hair(l: &Look) -> bool {
    !hooded(l) && grows_scalp_hair(l)
}

/// Species hair identity stays separate from whether headwear covers it.
pub(super) fn grows_scalp_hair(l: &Look) -> bool {
    if matches!(
        l.model,
        CreatureModel::HornedReaper | CreatureModel::DarkElf
    ) {
        return l.v.woman;
    }
    if matches!(
        l.model,
        CreatureModel::Imp
            | CreatureModel::Skeleton
            | CreatureModel::Salamander
            | CreatureModel::Goblin
            | CreatureModel::BileDemon
    ) {
        return false;
    }
    !matches!(
        l.style,
        Style::Guardian
            | Style::Yeti
            | Style::Hobgoblin
            | Style::Orc
            | Style::Troll
            | Style::Medusa
    )
}

/// The authored cut occupies the nape, including rigid bobs and braids.
/// Headwear does not change the underlying haircut or its garment clearance.
pub(super) fn nape_hair(l: &Look) -> bool {
    grows_scalp_hair(l)
        && matches!((l.v.woman, hair_style(l)), (true, 0 | 1 | 3 | 4) | (false, 4))
}

/// A long fall or tied tail carried by the independent hair rig.
pub(in crate::creatures) fn loose_fall(l: &Look) -> bool {
    l.plan == Plan::Biped
        && matches!((l.v.woman, hair_style(l)), (true, 0) | (false, 4))
        && shows_hair(l)
}

/// The point on the crown long hair hangs from, in the head's space.
pub(super) const CROWN: Vec3 = Vec3::new(0.0, 0.25, -0.05);

/// The long fall of loose hair as it would sit on the head, for tests.
#[cfg(test)]
pub(in crate::creatures) fn long_hair_form_for(p: &mut Parts, l: &Look) {
    long_fall(p, l);
}

/// Each lock has its own topology; the head's fitted cap covers their roots.
#[cfg(test)]
pub(super) fn long_fall(p: &mut Parts, l: &Look) {
    for strand in loose_strands(l) {
        hanging_lock(p, l, &strand);
    }
}

pub(super) fn hanging_lock(p: &mut Parts, l: &Look, strand: &Strand) {
    hair_envelope::emit(p, l, |p| authored_hanging_lock(p, l, strand));
}

fn authored_hanging_lock(p: &mut Parts, l: &Look, strand: &Strand) {
    let color = hair_color(l);
    let seed = hair_seed(l, 0);
    // Linear subdivision stays inside the authored control envelope. Spline
    // overshoot would require a larger collider than the recipe advertises.
    // A fitted brim compresses each ring nonlinearly. Keep its denser
    // sampling to preserve clearance through the transition.
    let (steps, sides) = if uses_uncovered_hair_profile(l) {
        (2, 16)
    } else {
        (4, 20)
    };
    let mut path = Vec::new();
    let mut radii = Vec::new();
    let last = strand.path.len() - 1;
    for (segment, pair) in strand.path.windows(2).enumerate() {
        for step in 0..steps {
            let u = step as f32 / steps as f32;
            let t0 = segment as f32 / last as f32;
            let t1 = (segment + 1) as f32 / last as f32;
            let radius = |t: f32| strand.root + (strand.tip - strand.root) * t * t;
            path.push(pair[0].lerp(pair[1], u));
            radii.push(Vec2::splat(radius(t0) + (radius(t1) - radius(t0)) * u));
        }
    }
    path.push(*strand.path.last().unwrap());
    radii.push(Vec2::splat(strand.tip));
    let smooth = p.matte.smooth;
    let sides_mul = p.matte.sides_mul;
    p.matte.smooth = false;
    p.matte.sides_mul = 1;
    p.matte.tube_framed(
        &path,
        &radii,
        sides,
        &|normal, at, _| color * hair_sheen(at, normal, seed),
        None,
    );
    p.matte.smooth = smooth;
    p.matte.sides_mul = sides_mul;
}

/// Rest controls own a conservative volume as well as a centerline. Nonlinear
/// cap compression can shear a ring beyond its old scalar radius. Measure only
/// the affected pinned prefix, preserving every free-control radius and point.
pub(super) fn hanging_controls(l: &Look, strand: &Strand) -> Vec<(Vec3, f32)> {
    let last = strand.path.len() - 1;
    let mut controls: Vec<_> = strand
        .path
        .iter()
        .enumerate()
        .map(|(i, &at)| {
            let t = i as f32 / last as f32;
            (
                hair_envelope::fit_point(l, at),
                strand.root + (strand.tip - strand.root) * t * t,
            )
        })
        .collect();
    let Some(profile) = hair_envelope::HairEnvelope::for_look(l) else {
        return controls;
    };
    let mut source = Parts::default();
    source.soften();
    hanging_lock(&mut source, l, strand);
    let mut expansion = vec![0.0f32; controls.len()];
    for triangle in source.matte.surface_triangles() {
        let centroid = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
        let project = |point: Vec3, a: Vec3, b: Vec3| {
            ((point - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0)
        };
        // One segment owns the complete triangle. Its tapered capsule is
        // convex, so vertex containment also bounds the triangle interior.
        let segment = controls
            .windows(2)
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let distance = |pair: &[(Vec3, f32)]| {
                    centroid.distance_squared(
                        pair[0]
                            .0
                            .lerp(pair[1].0, project(centroid, pair[0].0, pair[1].0)),
                    )
                };
                distance(a).total_cmp(&distance(b))
            })
            .unwrap()
            .0;
        let (a, ra) = controls[segment];
        let (b, rb) = controls[segment + 1];
        // A moved endpoint changes the whole segment, including unchanged
        // surface below the envelope transition. Bound that entire ownership.
        if a == strand.path[segment]
            && b == strand.path[segment + 1]
            && triangle.iter().all(|p| p.y <= profile.transition())
        {
            continue;
        }
        for point in triangle {
            let t = project(point, a, b);
            let excess = (point.distance(a.lerp(b, t)) - (ra + (rb - ra) * t)).max(0.0);
            let attached_weight = if strand.attached[segment] {
                1.0 - t
            } else {
                0.0
            } + if strand.attached[segment + 1] { t } else { 0.0 };
            // Canonical hair places the entire cap transition on attached
            // controls. Never enlarge a free socket to conceal a mismatch.
            assert!(
                attached_weight > 0.0 || excess < 1e-6,
                "cap surface escaped its pinned control prefix"
            );
            if excess > 0.0 && attached_weight > 0.0 {
                let needed = excess / attached_weight;
                for endpoint in [segment, segment + 1] {
                    if strand.attached[endpoint] {
                        expansion[endpoint] = expansion[endpoint].max(needed);
                    }
                }
            }
        }
    }
    for ((_, radius), extra) in controls.iter_mut().zip(expansion) {
        *radius += extra;
    }
    controls
}

pub(super) fn hair_seed(l: &Look, style: u8) -> u64 {
    u64::from(l.v.hair_tone) * 31 + u64::from(style) + u64::from(l.v.skin) * 7
}

/// A person's hair, without the long fall when that hangs on its own.
pub(super) fn hair(p: &mut Parts, l: &Look, with_fall: bool) {
    covered_hair(p, l, with_fall);
    if let Some(bun) = fitted_bun(l) {
        emit_bun(p, l, bun);
    }
}

/// The scalp component is distinct from an exposed rear bun. The latter has
/// its own attachment and must not be squeezed into the covered crown volume.
pub(super) fn covered_hair(p: &mut Parts, l: &Look, with_fall: bool) {
    hair_envelope::emit_cached(p, l, |p| authored_covered_hair(p, l, with_fall));
}

pub(super) fn authored_covered_hair(p: &mut Parts, l: &Look, with_fall: bool) {
    authored_hair_parts(p, l, with_fall, fitted_bun(l).is_none());
}

#[cfg(test)]
pub(super) fn authored_hair(p: &mut Parts, l: &Look, with_fall: bool) {
    authored_hair_parts(p, l, with_fall, true);
}

#[derive(Clone, Copy)]
pub(super) struct BunProfile {
    pub center: Vec3,
    pub radii: Vec3,
}

impl BunProfile {
    pub const AUTHORED: Self = Self {
        center: Vec3::new(0.0, 0.25, -0.115),
        radii: Vec3::new(0.062, 0.056, 0.056),
    };
}

pub(super) fn fitted_bun(l: &Look) -> Option<BunProfile> {
    if !(l.v.woman && hair_style(l) == 2 && hair_envelope::HairEnvelope::for_look(l).is_some()) {
        return None;
    }
    let mut bun = BunProfile::AUTHORED;
    match Outfit::worn(l).head {
        Headwear::Veiled { .. } => {
            let cap = crown_parts::CrownProfile::veiled();
            // Retain height and dimensions; the front clears the cap's rear.
            let rear = cap
                .outer_point(PI, 0.0)
                .z
                .min(cap.rim_point(PI).z - crown_parts::VEILED_RIM_RADIUS);
            bun.center.z = rear - bun.radii.z - 0.001;
        }
        Headwear::Tricorn { .. } | Headwear::WitchHat { .. } => {
            // A broad brim owns the vertical clearance. Seat this rigid bun
            // below it, at the authored nape station, rather than crushing it
            // into the crown or pushing it beyond the brim's outer edge.
            let cap = match Outfit::worn(l).head {
                Headwear::WitchHat { .. } => crown_parts::CrownProfile::witch_hat(),
                _ => crown_parts::CrownProfile::tricorn(),
            };
            let tie_extent = 0.055 + 0.008;
            bun.center.y = cap.opening - 0.006 - bun.radii.y.max(tie_extent) - 0.002;
        }
        _ => unreachable!("only fitted headwear separates the exposed bun"),
    }
    Some(bun)
}

pub(super) fn emit_bun(p: &mut Parts, l: &Look, bun: BunProfile) {
    let c = hair_color(l);
    let color = c * (0.9 + 0.18 * rand(hair_seed(l, hair_style(l)), 6));
    p.matte.blob(bun.center, bun.radii, 2, 0.0, color);
    p.matte.torus(
        bun.center,
        Vec3::new(0.0, 0.3, -1.0).normalize(),
        0.055,
        0.008,
        12,
        4,
        c * 0.75,
    );
}

fn bob_temple_lock(p: &mut Parts, side: f32, color: Vec3) {
    // Start under the scalp cap, then grow into the cheek-length shape. A
    // full-width capped tube at the temple leaves a visible flat shelf.
    let path = [
        Vec3::new(side * 0.047, 0.268, 0.013),
        Vec3::new(side * 0.076, 0.245, 0.017),
        Vec3::new(side * 0.106, 0.206, 0.021),
        Vec3::new(side * 0.115, 0.150, 0.020),
        Vec3::new(side * 0.105, 0.070, 0.0),
    ];
    let radii = [
        Vec2::new(0.012, 0.009),
        Vec2::new(0.030, 0.019),
        Vec2::new(0.050, 0.031),
        Vec2::new(0.045, 0.027),
        Vec2::new(0.002, 0.002),
    ];
    scalp_lock(&mut p.matte, &path, &radii, color);
}

fn feminine_crown(p: &mut Parts, l: &Look, tone: &dyn Fn(u32) -> Vec3) {
    // On an exposed long cut the moving rear locks already have buried
    // roots. A shallower crown now combs into that fall without relying on
    // the old bulky root caps to hide the junction. Brimmed caps own a
    // separate fitted silhouette and retain their authored clumps.
    let cut = hair_style(l);
    let roots = if cut == 4 {
        CrownRoots::Seated
    } else if cut == 0 && loose_fall(l) && uses_uncovered_hair_profile(l) {
        CrownRoots::Comb
    } else {
        CrownRoots::Authored
    };
    let width = if roots == CrownRoots::Comb {
        0.063
    } else {
        0.068
    };
    crown_with_roots(p, tone, 0.235, 0.12, 0.09, 0.015, width, 12, roots);
}

/// A tapered forelock seated on the resolved forehead and the existing
/// cap, using the same hair material and coverage path as the crown. The
/// supported patch can extend a hairline without adding a rigid cone.
fn fitted_forelock(p: &mut Parts, l: &Look, profile: &[(f32, f32)], pigment: Vec3) {
    let mut support = face_shape(l, true).form;
    support.add(
        crate::sdf::Shape::Ellipsoid(SCALP_CAP_CENTER, SCALP_CAP_RADII),
        0.0,
    );
    fitted_panel(&mut p.matte, &support, profile, true, 0.0035, pigment);
}

const VAMPIRE_PEAK: [(f32, f32); 5] = [
    (0.202, 0.0015),
    (0.213, 0.009),
    (0.225, 0.020),
    (0.239, 0.036),
    (0.254, 0.045),
];

fn authored_hair_parts(p: &mut Parts, l: &Look, with_fall: bool, with_bun: bool) {
    let c = hair_color(l);
    let v = l.v;
    let style = hair_style(l);
    let seed = hair_seed(l, style);
    let tone = move |k: u32| c * (0.9 + 0.18 * rand(seed, k));
    let mass = |p: &mut Parts, at: Vec3, r: Vec3, color: Vec3| p.matte.blob(at, r, 2, 0.0, color);
    // The fitted cap under the clumps fills any gaps between them.
    mass(p, SCALP_CAP_CENTER, SCALP_CAP_RADII, c * 0.9);
    if l.style == Style::Vampire {
        fitted_forelock(p, l, &VAMPIRE_PEAK, c * 0.9);
    }
    if matches!(
        l.model,
        CreatureModel::DarkAngel | CreatureModel::HornedReaper
    ) && uses_uncovered_hair_profile(l)
    {
        // Lift the side locks over the temple behind the ear, clear of
        // the diadem and horn sockets at the forehead.
        for side in [-1., 1.] {
            for j in 0..5 {
                let t = j as f32 / 4.;
                let x = if l.model == CreatureModel::HornedReaper {
                    0.15
                } else {
                    0.126
                };
                let path = [
                    Vec3::new(side * 0.024, 0.264, -0.01),
                    Vec3::new(side * 0.084, 0.289 - t * 0.051, -0.025),
                    Vec3::new(side * x, 0.278 - t * 0.105, -0.078),
                    Vec3::new(side * (x + 0.061), 0.251 - t * 0.18, -0.114),
                    Vec3::new(side * (x + 0.093 - t * 0.057), 0.19 - t * 0.228, -0.166),
                    Vec3::new(side * (x + 0.109 - t * 0.077), 0.214 - t * 0.31, -0.207),
                ];
                lock(&mut p.matte, &path, 0.035, 0.024, c * (1.14 + 0.32 * t));
            }
        }
        if !v.woman {
            crown(p, &tone, 0.245, 0.19, 0.14, 0., 0.065, 10);
            if with_fall {
                for s in loose_strands(l) {
                    authored_hanging_lock(p, l, &s);
                }
            }
            return;
        }
    }
    if !v.woman {
        match style {
            // Swept up and over: a quiff above a crown of clumps.
            0 => {
                crown(p, &tone, 0.245, 0.19, 0.13, 0.0, 0.062, 11);
                lock(
                    &mut p.matte,
                    &[
                        Vec3::new(-0.06, 0.27, 0.05),
                        Vec3::new(-0.01, 0.315, 0.085),
                        Vec3::new(0.05, 0.3, 0.1),
                        Vec3::new(0.085, 0.255, 0.085),
                    ],
                    0.055,
                    0.04,
                    tone(40),
                );
            }
            // Cropped short and close.
            1 => crown(p, &tone, 0.25, 0.2, 0.15, 0.0, 0.05, 13),
            // Tousled: uneven clumps, tips lifting.
            2 => {
                crown(p, &tone, 0.235, 0.19, 0.12, 0.012, 0.06, 10);
                for k in 0..6 {
                    let a = k as f32 * 2.4;
                    let at = Vec3::new(a.cos() * 0.05, 0.29, a.sin() * 0.055);
                    let out = Vec3::new(a.cos(), 0.5, a.sin()).normalize();
                    lock(
                        &mut p.matte,
                        &[at, at + out * 0.05, at + out * 0.08 - Vec3::Y * 0.015],
                        0.045,
                        0.026,
                        tone(20 + k),
                    );
                }
            }
            // Slicked straight back.
            3 => {
                crown(p, &tone, 0.24, 0.19, 0.12, 0.0, 0.07, 9);
                mass(
                    p,
                    Vec3::new(0.0, 0.25, -0.05),
                    Vec3::new(0.104, 0.06, 0.1),
                    c,
                );
            }
            // Swept back and tied at the nape.
            _ => {
                crown(p, &tone, 0.245, 0.19, 0.14, 0.0, 0.065, 10);
                p.matte.torus(
                    Vec3::new(0.0, 0.165, -0.13),
                    Vec3::new(0.0, 0.3, -1.0).normalize(),
                    0.02,
                    0.007,
                    10,
                    4,
                    c * 0.6,
                );
                if with_fall {
                    lock(&mut p.matte, &NAPE_TAIL, 0.034, 0.026, c);
                }
            }
        }
        return;
    }
    feminine_crown(p, l, &tone);
    if style == 0
        && uses_uncovered_hair_profile(l)
        && matches!(
            l.model,
            CreatureModel::Giant
                | CreatureModel::DarkAngel
                | CreatureModel::Fairy
                | CreatureModel::HornedReaper
                | CreatureModel::Drider
        )
    {
        // Taper the crown into the part and trace the wave with a fine
        // highlight. Keep the silhouette low under horns and the circlet.
        let lift = match l.model {
            CreatureModel::Giant => 0.017,
            CreatureModel::Drider => 0.011,
            CreatureModel::Fairy => 0.008,
            _ => 0.003,
        };
        for i in 0..4 {
            let h = i as f32 * 0.009;
            let arch = lift + h * 0.43;
            let arc = [
                Vec3::new(0.052, 0.252, 0.027),
                Vec3::new(0.024, 0.266 + arch, 0.073 - h),
                Vec3::new(-0.023, 0.248 + arch, 0.116 - h),
                Vec3::new(-0.064, 0.221 + arch, 0.125 - h),
                Vec3::new(-0.101, 0.213 + arch, 0.093 - h),
                Vec3::new(-0.129, 0.217 + arch, 0.026 - h),
                Vec3::new(-0.119, 0.223 + h, -0.041 - h),
                Vec3::new(-0.093, 0.206, -0.100),
            ];
            lock(
                &mut p.matte,
                &arc,
                0.019,
                0.014,
                c * [1.07, 1.34, 0.88, 1.18][i],
            );
            if i == 0 {
                let line = arc.map(|v| v + Vec3::new(0., 0.007, 0.012));
                lock(&mut p.satin, &line, 0.004, 0.003, c * 1.6);
            }
        }
    }
    match style {
        // Long and loose over the shoulders, locks framing the face: one
        // sculpted fall of hair whose waving strands merge into a soft mass
        // at the scalp and part into separate locks towards their tips.
        0 => {
            if with_fall {
                for strand in loose_strands(l) {
                    authored_hanging_lock(p, l, &strand);
                }
            }
        }
        // A high ponytail.
        1 => {
            p.matte.torus(
                Vec3::new(0.0, 0.215, -0.125),
                Vec3::new(0.0, 0.5, -1.0).normalize(),
                0.024,
                0.009,
                10,
                4,
                c * 0.6,
            );
            lock(
                &mut p.matte,
                &[
                    Vec3::new(0.0, 0.215, -0.135),
                    Vec3::new(0.0, 0.17, -0.21),
                    Vec3::new(0.0, 0.04, -0.21),
                    Vec3::new(0.0, -0.07, -0.16),
                ],
                0.06,
                0.05,
                c,
            );
        }
        // A neat bun, kept as an independent exposed hair component when a
        // cap covers the scalp; ordinary hairstyles use the original profile.
        2 => {
            if with_bun {
                emit_bun(p, l, BunProfile::AUTHORED);
            }
        }
        // A single long braid.
        3 => braid(p, Vec3::new(0.0, 0.13, -0.13), c),
        // A bob to the jaw.
        _ => {
            for side in [-1.0f32, 1.0] {
                bob_temple_lock(p, side, tone(50 + side as u32));
            }
            // Locks round the back of the head curve in under the jaw line,
            // a softer, layered cut instead of one solid helmet of hair.
            for k in 0..7 {
                let a = (k as f32 / 6.0 - 0.5) * 2.6 + PI;
                let out = Vec3::new(a.sin(), 0.0, a.cos());
                let root = Vec3::new(out.x * 0.07, 0.24, out.z * 0.06 - 0.02);
                lock(
                    &mut p.matte,
                    &[
                        root,
                        Vec3::new(out.x * 0.11, 0.15, out.z * 0.11 - 0.02),
                        Vec3::new(out.x * 0.115, 0.07, out.z * 0.115 - 0.02),
                        Vec3::new(out.x * 0.095, 0.03, out.z * 0.095 - 0.02),
                    ],
                    0.056,
                    0.034,
                    tone(80 + k),
                );
            }
            // A side-swept fringe over the brow.
            lock(
                &mut p.matte,
                &[
                    Vec3::new(-0.06, 0.272, 0.04),
                    Vec3::new(0.0, 0.258, 0.072),
                    Vec3::new(0.055, 0.228, 0.083),
                ],
                0.044,
                0.016,
                tone(90),
            );
        }
    }
}

/// Visible hair retained beneath equipment, separate from the covered scalp.
pub(super) fn equipment_hair(p: &mut Parts, l: &Look, kind: equipment_headwear::HeadwearKind) {
    if !grows_scalp_hair(l) {
        return;
    }
    let style = hair_style(l);
    // Short male cuts are entirely covered. A tied-back style retains its tail.
    if !l.v.woman && style != 4 {
        return;
    }
    let edge = equipment_headwear::rear_hair_edge(kind);
    let face = face_shape(l, true);
    let root = |x: f32, y: f32, thickness: f32| {
        let (at, normal) = torso_surface_frame(&face.form, Vec2::new(x, y), false);
        // Bury only the innermost quarter of the lock in the skin, so its
        // attachment remains continuous without reserving a whole scalp wig.
        at + normal * thickness * 0.75
    };
    let color = hair_color(l);
    // Resolve the actual gathered insertion once. The scalp prefix and the
    // visible style must use this same anchor: a nominal nape endpoint can
    // leave a shaved strip or a floating fringe above the gathered hair.
    #[derive(Clone, Copy)]
    enum RearHair {
        Pony { top: Vec3, width: f32 },
        Bun { at: Vec3, radius: f32 },
        Braid { top: Vec3 },
        Locks { long: bool },
    }
    let pony = |width| RearHair::Pony {
        top: root(0.0, edge - 0.032, width * 0.4),
        width,
    };
    let rear = if !l.v.woman {
        pony(0.032)
    } else {
        match style {
            1 => pony(0.050),
            2 => {
                let radius = 0.040;
                RearHair::Bun {
                    at: root(0.0, (edge - radius - 0.006).min(0.15), radius),
                    radius,
                }
            }
            3 => RearHair::Braid {
                top: root(0.0, (edge - 0.036).min(0.13), BRAID_ROOT_RADIUS),
            },
            _ => RearHair::Locks { long: style == 0 },
        }
    };
    let gathered = match rear {
        RearHair::Pony { top, .. } | RearHair::Braid { top } => Some(top),
        RearHair::Bun { at, .. } => Some(at),
        RearHair::Locks { .. } => None,
    };
    // A thin scalp-following prefix runs inside the rear cavity. Only the
    // bulky style is below the opening: hiding the entire prefix would leave
    // an artificial shaved strip between the rear band and retained hair.
    for k in -4..=4 {
        let x = k as f32 * 0.014;
        let scalp = |x, y| {
            let (at, normal) = torso_surface_frame(&face.form, Vec2::new(x, y), false);
            at + normal * 0.003
        };
        let pigment = color * (0.94 + 0.015 * (k + 4) as f32);
        if let Some(anchor) = gathered {
            let middle_y = (edge - 0.018 + anchor.y) * 0.5;
            lock(
                &mut p.matte,
                &[
                    scalp(x, edge + 0.008),
                    scalp(x, edge - 0.018),
                    scalp(x * 0.25, middle_y),
                    anchor + Vec3::X * x * 0.12,
                ],
                0.014,
                0.003,
                pigment,
            );
        } else {
            lock(
                &mut p.matte,
                &[
                    scalp(x, edge + 0.008),
                    scalp(x, edge - 0.018),
                    scalp(x, 0.115),
                ],
                0.014,
                0.003,
                pigment,
            );
        }
    }
    match rear {
        RearHair::Pony { top, width } => {
            p.matte
                .torus(top, Vec3::NEG_Z, width * 0.30, 0.005, 10, 4, color * 0.6);
            lock(
                &mut p.matte,
                &[
                    top,
                    top + Vec3::new(0.0, -0.045, -0.04),
                    Vec3::new(0.0, 0.025, top.z - 0.045),
                    Vec3::new(0.0, -0.07, top.z - 0.01),
                ],
                width,
                width * 0.7,
                color,
            );
        }
        RearHair::Bun { at, radius } => {
            p.matte
                .blob(at, Vec3::new(0.047, radius, radius), 2, 0.0, color);
            p.matte
                .torus(at, Vec3::NEG_Z, 0.036, 0.006, 12, 4, color * 0.75);
        }
        RearHair::Braid { top } => braid(p, top, color),
        RearHair::Locks { long } => {
            // Bob and loose hair emerge as broad, separate rear locks. Roots
            // follow the actual skull, while their full widths clear the rim.
            for k in 0..7 {
                let x = (k as f32 - 3.0) * 0.018;
                let y = edge - 0.026;
                let top = root(x, y, 0.018);
                let end_y = if long {
                    -0.13 - 0.025 * (k % 2) as f32
                } else {
                    0.035 + 0.005 * (k % 2) as f32
                };
                lock(
                    &mut p.matte,
                    &[
                        top,
                        Vec3::new(x * 1.10, 0.09, top.z - 0.012),
                        Vec3::new(x * 1.13, end_y, top.z - if long { 0.025 } else { 0.005 }),
                    ],
                    0.026,
                    0.020,
                    color * (0.92 + 0.025 * (k % 4) as f32),
                );
            }
        }
    }
}

#[cfg(test)]
mod scalp_root_tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn crown_and_temple_locks_carry_soft_highlights_within_each_lock() {
        // A single pigment isolates the lock's own colour from per-lock variation.
        let tone = Vec3::splat(0.5);
        for roots in [
            Some(CrownRoots::Authored),
            Some(CrownRoots::Seated),
            Some(CrownRoots::Comb),
            None,
        ] {
            let mut p = Parts::default();
            p.soften();
            if let Some(roots) = roots {
                crown_with_roots(&mut p, &|_| tone, 0.235, 0.12, 0.09, 0.015, 0.068, 1, roots);
            } else {
                bob_temple_lock(&mut p, 1.0, tone);
            }
            let mut meshes = Assets::<Mesh>::default();
            let model = p.finish(
                &mut meshes,
                &crate::props::PropMaterials::new(&mut Assets::<StandardMaterial>::default()),
            );
            let mesh = meshes.get(&model.parts[0].mesh).unwrap();
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("missing lock pigment")
            };
            let mut shades = std::collections::HashSet::new();
            let mut darkest = 1.0_f32;
            let mut lightest = 0.0_f32;
            for &[r, g, b, _] in colors {
                assert_eq!([r, r], [g, b], "neutral hair must stay neutral");
                let red = Color::linear_rgb(r, g, b).to_srgba().red;
                darkest = darkest.min(red);
                lightest = lightest.max(red);
                shades.insert((red * 255.0).round() as u8);
            }
            assert!(
                darkest < 0.47 && lightest > 0.53,
                "flat lock {darkest}..{lightest}"
            );
            assert!(darkest >= 0.38 && lightest <= 0.62, "excessive contrast");
            assert!(shades.len() >= 8, "expected a graduated highlight");
        }
    }

    #[test]
    fn bob_and_uncovered_long_crown_lock_start_fans_stay_under_the_scalp() {
        for hair in [4, 0] {
            let look = Look::with_choice(
                CreatureModel::Human,
                76,
                Some(Variant {
                    woman: true,
                    hair,
                    ..default()
                }),
            );
            let mut p = Parts::default();
            p.soften();
            feminine_crown(&mut p, &look, &|_| Vec3::ONE);
            assert_root_fans_are_seated(p, hair);
        }
    }

    fn assert_root_fans_are_seated(p: Parts, hair: u8) {
        let mut meshes = Assets::<Mesh>::default();
        let model = p.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut Assets::<StandardMaterial>::default()),
        );
        let mesh = meshes.get(&model.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("crown lock positions")
        };
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        let mut fans = std::collections::HashMap::<[u32; 3], Vec<Vec3>>::new();
        for tri in indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| Vec3::from(points[i]));
            if a.y > 0.268 {
                fans.entry(a.to_array().map(f32::to_bits))
                    .or_default()
                    .extend([a, b, c]);
            }
        }
        let caps: Vec<_> = fans
            .into_values()
            .filter(|points| points.len() >= 24)
            .collect();
        assert_eq!(caps.len(), 12, "witness each upper start fan");
        let center = Vec3::new(0.0, 0.205, -0.02);
        let radius = Vec3::new(0.105, 0.094, 0.110);
        for fan in caps {
            for point in fan {
                let extent = ((point - center) / radius).length();
                assert!(
                    extent < 0.95,
                    "exposed scalp root fan on cut {hair} at {point:?}: {extent:.3}"
                );
            }
        }
        assert!(points
            .iter()
            .any(|&[x, y, z]| y < 0.22 && x.hypot(z) > 0.095));
    }

    #[test]
    fn uncovered_long_locks_start_under_the_scalp_without_pinning_the_fall() {
        let look = Look::with_choice(
            CreatureModel::Human,
            76,
            Some(Variant {
                woman: true,
                hair: 0,
                ..default()
            }),
        );
        let strands = loose_strands(&look);
        let fitted_profile = long_hair_strands(hair_seed(&look, 0));
        let mut meshes = Assets::<Mesh>::default();
        let materials = crate::props::PropMaterials::new(&mut Assets::default());
        let mut rear_locks = 0;
        let mut witnessed = 0;
        assert_eq!(strands.len(), fitted_profile.len());
        for (strand, original) in strands.iter().zip(&fitted_profile) {
            assert_eq!(strand.attached, original.attached);
            assert_eq!(strand.support_side, original.support_side);
            assert_eq!((strand.root, strand.tip), (original.root, original.tip));
            if strand.support_side.is_none() {
                let extent = |at: Vec3| {
                    ((at - Vec3::new(0.0, 0.205, -0.02)) / Vec3::new(0.105, 0.094, 0.110)).length()
                };
                assert!(original.attached[1] && extent(original.path[1]) > 1.15);
                assert!(extent(strand.path[1]) < 1.07, "raised swept lock");
                assert_eq!(strand.path[2..], original.path[2..]);
            } else {
                assert_eq!(strand.path[1..], original.path[1..]);
            }
            witnessed += 1;
            let mut p = Parts::default();
            authored_hanging_lock(&mut p, &look, strand);
            let model = p.finish(&mut meshes, &materials);
            let mesh = meshes.get(&model.parts[0].mesh).expect("long lock");
            let Some(VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("long lock positions")
            };
            let starts: Vec<_> = mesh
                .indices()
                .unwrap()
                .iter()
                .collect::<Vec<_>>()
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|face| Vec3::from(vertices[face[0]]) == strand.path[0])
                .flat_map(|face| face[1..].iter().map(|&index| Vec3::from(vertices[index])))
                .collect();
            assert!(starts.len() >= 32, "find the emitted root fan");
            for point in starts {
                let extent = ((point - Vec3::new(0.0, 0.205, -0.020))
                    / Vec3::new(0.105, 0.094, 0.110))
                .length();
                assert!(
                    extent < 0.94,
                    "exposed long lock root {:?} at {point:?}: {extent:.3}",
                    strand.support_side
                );
            }
            assert!(strand.attached[0] && strand.attached[1]);
            if strand.support_side.is_some() {
                assert!(!strand.attached[strand.attached.len() - 1]);
            }
            if strand.support_side == Some(super::super::deformation::SupportSide::Back) {
                rear_locks += 1;
                assert!(vertices.iter().any(|&[_, y, z]| y < -0.20 && z < -0.032));
            }
        }
        assert_eq!((rear_locks, witnessed), (11, 16));
    }

    #[test]
    fn both_bob_temple_root_caps_are_hidden_inside_the_scalp() {
        for side in [-1.0f32, 1.0] {
            let mut p = Parts::default();
            bob_temple_lock(&mut p, side, Vec3::ONE);
            let mut meshes = Assets::<Mesh>::default();
            let model = p.finish(
                &mut meshes,
                &crate::props::PropMaterials::new(&mut Assets::<StandardMaterial>::default()),
            );
            let mesh = meshes.get(&model.parts[0].mesh).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("bob side lock positions")
            };
            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
            // A closed start emits a flat fan facing back up the lock. Find
            // its repeated center from the actual triangles, not the recipe.
            let mut fans = std::collections::HashMap::<[u32; 3], Vec<Vec3>>::new();
            for tri in indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| Vec3::from(points[i]));
                let n = (b - a).cross(c - a).normalize_or_zero();
                if a.y > 0.22 && n.y > 0.36 {
                    fans.entry(a.to_array().map(f32::to_bits))
                        .or_default()
                        .extend([a, b, c]);
                }
            }
            let caps: Vec<_> = fans
                .into_values()
                .filter(|points| points.len() >= 24)
                .collect();
            assert_eq!(
                caps.len(),
                1,
                "find the emitted upper cap of each side lock"
            );
            // Independently authored envelope of the underlying scalp cap.
            let center = Vec3::new(0.0, 0.205, -0.02);
            let radius = Vec3::new(0.105, 0.094, 0.110);
            for &point in &caps[0] {
                let extent = ((point - center) / radius).length_squared();
                assert!(
                    extent < 0.95,
                    "exposed temple cap at {point:?}, normalized extent {extent:.2}"
                );
            }
            assert!(points.iter().any(|p| p[1] < 0.075 && side * p[0] > 0.10));
            assert!(points
                .iter()
                .any(|p| (0.137..0.195).contains(&p[1]) && side * p[0] > 0.133));
        }
    }
}

#[cfg(test)]
mod fitted_hairline_tests {
    use super::*;

    #[test]
    fn vampire_peak_is_seated_on_face_and_cap_for_both_sexes_and_builds() {
        for woman in [false, true] {
            for build in 0..3 {
                for tone in [0, 3, 5] {
                    let look = Look::with_choice(
                        CreatureModel::Vampire,
                        42,
                        Some(Variant {
                            woman,
                            build,
                            hair_tone: tone,
                            ..default()
                        }),
                    );
                    let mut support = face_shape(&look, true).form;
                    support.add(
                        crate::sdf::Shape::Ellipsoid(SCALP_CAP_CENTER, SCALP_CAP_RADII),
                        0.0,
                    );
                    let pigment = hair_color(&look) * 0.9;
                    let mut parts = Parts::default();
                    fitted_forelock(&mut parts, &look, &VAMPIRE_PEAK, pigment);
                    let triangles: Vec<_> = parts.matte.surface_triangles().collect();
                    assert!(
                        (20..=200).contains(&triangles.len()),
                        "bounded tapered patch"
                    );
                    let (min, max) = parts.matte.bounds();
                    assert!(
                        min.y > 0.195 && max.y < 0.265 && max.x > 0.035,
                        "peak remains above brows and blends into crown: {min:?} {max:?}"
                    );
                    // At least the exposed tip belongs to the facial surface,
                    // while the broad top joins the cap's actual envelope.
                    for point in triangles.into_iter().flatten() {
                        let d = support.distance(point);
                        assert!(
                            (-0.001..=0.010).contains(&d),
                            "{woman}/{build}/{tone}: unsupported hairline vertex {point:?}: {d}"
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod equipment_hair_tests {
    use super::*;

    #[test]
    fn feminine_crested_bob_stays_below_rear_shell_and_retains_short_cut() {
        // Exact native failure: seed 77, thin woman, hair 4 is a bob, not a braid.
        let look = Look::with_choice(
            CreatureModel::Human,
            77,
            Some(Variant {
                woman: true,
                build: 0,
                bust: 0,
                figure: 1,
                hair: 4,
                ..default()
            }),
        );
        assert_eq!(hair_style(&look), 4);
        let mut retained = Parts::default();
        equipment_hair(
            &mut retained,
            &look,
            equipment_headwear::HeadwearKind::Crested,
        );
        let (lo, hi) = retained.matte.bounds();
        // The bulky old braid crossed the rim; a thin scalp prefix may sit
        // safely inside the rear cavity. Actual interval checks below reject
        // shell penetration, including this exact fixture.
        assert!(
            hi.y < 0.20,
            "hair protrudes through closed rear band: {hi:?}"
        );
        assert!(lo.y > 0.0, "bob replaced by a long plait: {lo:?}");
        assert!(
            hi.x - lo.x > 0.10,
            "bob must retain a broad rear silhouette"
        );
    }
    #[test]
    fn retained_styles_clear_actual_rear_shells_across_head_shapes() {
        for model in [
            CreatureModel::Human,
            CreatureModel::Centaur,
            CreatureModel::DarkElf,
        ] {
            for kind in equipment_headwear::HeadwearKind::ALL {
                let mut hat = Parts::default();
                equipment_headwear::emit(&mut hat, kind);
                for style in 0..5 {
                    let look = Look::with_choice(
                        model,
                        77,
                        Some(Variant {
                            woman: true,
                            build: style % 3,
                            hair: style,
                            ..default()
                        }),
                    );
                    let mut retained = Parts::default();
                    equipment_hair(&mut retained, &look, kind);
                    let (lo, hi) = retained.matte.bounds();
                    assert!(
                        lo.is_finite() && hi.is_finite() && hi.distance(lo) > 0.05,
                        "style was deleted"
                    );
                    for x in [-0.10, -0.075, -0.04, 0.0, 0.008, 0.04, 0.075, 0.10] {
                        for y in [0.09, 0.13, 0.17, 0.18, 0.195, 0.215, 0.235] {
                            let origin = Vec3::new(x, y, 0.0);
                            let Some(near) = retained.matte.inner_surface(origin, Vec3::NEG_Z)
                            else {
                                continue;
                            };
                            let far = retained.matte.outer_surface(origin, Vec3::NEG_Z).unwrap();
                            for armor in [&hat.matte, &hat.metal, &hat.satin, &hat.ghost] {
                                if let Some(a) = armor.inner_surface(origin, Vec3::NEG_Z) {
                                    let b = armor.outer_surface(origin, Vec3::NEG_Z).unwrap();
                                    assert!(near.z < b.z - 0.001 || far.z > a.z + 0.001,
                                        "{model:?} {kind:?} style={style} x={x} y={y}: hair {near:?}..{far:?}, armor {a:?}..{b:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn gathered_hair_covers_the_rear_skin_between_rim_and_insertion() {
        use equipment_headwear::HeadwearKind;
        for kind in [HeadwearKind::IronSkullCap, HeadwearKind::Crested] {
            for style in [1, 2, 3] {
                let look = Look::with_choice(
                    CreatureModel::Human,
                    42,
                    Some(Variant {
                        woman: true,
                        hair: style,
                        ..default()
                    }),
                );
                let edge = equipment_headwear::rear_hair_edge(kind);
                let insertion_y = match style {
                    1 => edge - 0.032,
                    2 => (edge - 0.046).min(0.15),
                    _ => (edge - 0.036).min(0.13),
                };
                let mut hair = Parts::default();
                equipment_hair(&mut hair, &look, kind);
                let head = face_shape(&look, true).form;
                for i in 0..=8 {
                    let t = i as f32 / 8.0;
                    let lo = (insertion_y + 0.010).min(edge - 0.027);
                    let y = lo + (edge - 0.020 - lo) * t;
                    let origin = Vec3::new(0.0, y, 0.0);
                    let (skin, _) = torso_surface_frame(&head, origin.truncate(), false);
                    let strand = hair
                        .matte
                        .outer_surface(origin, Vec3::NEG_Z)
                        .expect("gathered style must cover the rear path");
                    assert!(
                        strand.z < skin.z - 0.0005,
                        "{kind:?}/{style} {y:.3}: hair is buried below rear skin"
                    );
                }
            }
        }
    }

    #[test]
    fn covered_hair_keeps_bun_braid_bob_and_loose_silhouettes_distinct() {
        let mut dimensions = Vec::new();
        for style in 0..5 {
            let look = Look::with_choice(
                CreatureModel::Human,
                77,
                Some(Variant {
                    woman: true,
                    hair: style,
                    ..default()
                }),
            );
            let mut p = Parts::default();
            equipment_hair(&mut p, &look, equipment_headwear::HeadwearKind::Crested);
            let (lo, hi) = p.matte.bounds();
            dimensions.push((lo, hi));
        }
        let width = |i: usize| dimensions[i].1.x - dimensions[i].0.x;
        assert!(
            width(0) > 0.14 && dimensions[0].0.y < -0.10,
            "long loose locks"
        );
        assert!(dimensions[1].0.y < -0.05 && width(1) < 0.17, "ponytail");
        assert!(dimensions[2].0.y > 0.07 && width(2) > 0.08, "compact bun");
        assert!(
            dimensions[3].0.y < -0.17 && width(3) < 0.17,
            "long narrow plait"
        );
        assert!(
            dimensions[4].0.y > 0.0 && width(4) > 0.14,
            "short broad bob"
        );
    }

    #[test]
    fn selected_bob_and_braid_reach_the_actual_head_recipe() {
        for style in [3, 4] {
            let mut equipment = Equipment::default();
            equipment.select("crested-helmet").unwrap();
            let look = Look::with_choice(
                CreatureModel::Human,
                77,
                Some(Variant {
                    woman: true,
                    build: 0,
                    bust: 0,
                    figure: 1,
                    hair: style,
                    ..default()
                }),
            )
            .equipped(equipment);
            let mut p = Parts::default();
            head::Recipe::resolve(&look).emit(&mut p, &look, HumanoidBody::resolve(&look));
            // Below the head/neck recipe: a normal braid reaches here, a bob
            // does not. Coordinates include the female 1.1 scale about y=.08.
            let tail = p
                .matte
                .outer_surface(Vec3::new(0.008, -0.12, 0.0), Vec3::NEG_Z);
            assert_eq!(
                tail.is_some(),
                style == 3,
                "actual head recipe style={style}"
            );
        }
    }

    #[test]
    fn equipment_retains_only_uncovered_male_tail_and_respects_bald_species() {
        for style in 0..5 {
            let mut look = Look::with_choice(
                CreatureModel::Human,
                77,
                Some(Variant {
                    woman: false,
                    hair: style,
                    ..default()
                }),
            );
            let mut p = Parts::default();
            equipment_hair(&mut p, &look, equipment_headwear::HeadwearKind::Visored);
            assert_eq!(p.matte.bounds().0.is_finite(), style == 4);
            look.style = Style::Guardian;
            let mut bald = Parts::default();
            equipment_hair(&mut bald, &look, equipment_headwear::HeadwearKind::Visored);
            assert!(!bald.matte.bounds().0.is_finite());
        }
    }
}

#[cfg(test)]
mod hanging_pigment_tests {
    use super::*;

    #[test]
    fn hanging_hair_pigment_uses_surface_position_then_outward_normal() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        // Straight, constant-radius witness isolates pigment from path fitting.
        let start = Vec3::new(0.12, 0.08, 0.09);
        let end = Vec3::new(0.12, -0.2, 0.09);
        let strand = Strand {
            attached: vec![false; 2],
            support_side: None,
            path: vec![start, end],
            root: 0.03,
            tip: 0.03,
        };
        let mut actual = Parts::default();
        authored_hanging_lock(&mut actual, &look, &strand);
        let path = [start, start.lerp(end, 0.5), end];
        let radii = [Vec2::splat(0.03); 3];
        let mut expected = Parts::default();
        let smooth = expected.matte.smooth;
        let sides = expected.matte.sides_mul;
        expected.matte.smooth = false;
        expected.matte.sides_mul = 1;
        expected.matte.tube_framed(
            &path,
            &radii,
            16,
            &|outward, position, _| {
                hair_color(&look) * hair_sheen(position, outward, hair_seed(&look, 0))
            },
            None,
        );
        expected.matte.smooth = smooth;
        expected.matte.sides_mul = sides;
        actual.matte.assert_same_recipe(&expected.matte);
    }
}
