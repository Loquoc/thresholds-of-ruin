//! Independent torso armor fitted over the selected garment layers.
use super::super::outfit::BodyItem as Item;
use super::*;
use tor_protocol::livery::Livery;

pub(super) const TOP: f32 = 0.485;
pub(super) const BOTTOM: f32 = 0.055;

/// The cutter used for the shell also controls its facing and hardware.
fn opening_for(item: Item, body: HumanoidBody) -> Option<crate::sdf::Shape> {
    body.bust?;
    // The solid breastplate shares the guard's sternum cut. Retain room
    // for the articulated rows on the other tiers.
    let (depth, width) = match item {
        Item::Leather => (0.82, 0.16),
        Item::StuddedLeather => (0.76, 0.17),
        Item::RingMail => (0.72, 0.16),
        Item::ChainMail => (0.80, 0.18),
        Item::ScaleMail => (0.70, 0.18),
        Item::SplintMail => (0.66, 0.15),
        Item::BandedMail => (0.61, 0.18),
        Item::SteelBreastplate | Item::PlateMail => {
            return NecklineCut::resolve(Neckline::CUIRASS, body)
                .map(|cut| cut.opening(body, TOP, 0.014));
        }
    };
    NecklineCut::resolve(
        Neckline::Plunge {
            depth,
            width,
            wrap: false,
        },
        body,
    )
    .map(|cut| cut.opening(body, TOP, 0.014))
}

#[cfg(test)]
pub(super) fn opening(body: HumanoidBody) -> Option<crate::sdf::Shape> {
    opening_for(Item::SteelBreastplate, body)
}

pub(super) fn shell_for(
    item: Item,
    body: HumanoidBody,
    under: Option<&crate::sdf::Sculpt>,
    trim_neck: bool,
    decoration_depth: f32,
) -> crate::sdf::Sculpt {
    use crate::sdf::Shape::Beyond;
    // A contoured front follows the paired chest supports; the male variant
    // retains the broad pectoral plate. Both still enclose their underlayers.
    let material = if body.bust.is_some() {
        TorsoMaterial::Leather
    } else {
        TorsoMaterial::Plate
    };
    let mut plate = torso_shape(body, Some(material), trim_neck);
    if let Some(under) = under {
        plate.union(under.clone(), 0.0);
    }
    // Clearance includes the existing garment's sewn surface relief. This
    // is shared with accessory fitting and cloak contact, not a second proxy.
    plate
        .inflate(0.020 + decoration_depth)
        .carve(Beyond(Vec3::Y, TOP), 0.003)
        .carve(Beyond(Vec3::NEG_Y, -BOTTOM), 0.003);
    if let Some(cut) = opening_for(item, body) {
        plate.carve(cut, 0.003);
    }
    plate
}

/// Boiled leather and the darker leather that backs rings and splints.
const BOILED: Vec3 = Vec3::new(0.43, 0.24, 0.12);
const BACKING: Vec3 = Vec3::new(0.29, 0.16, 0.08);
const STITCH: Vec3 = Vec3::new(0.88, 0.8, 0.62);

/// Broad bindings remain visible when the distant mesh averages its
/// vertex colors. Follow the wearer's fold rather than a fixed garment row.
#[cfg(test)]
fn facing(item: Item, bust: &Bust, at: Vec3, edge: f32, base: Vec3) -> Vec3 {
    facing_dyed(item, bust, at, edge, base, Livery::default())
}

fn facing_dyed(item: Item, bust: &Bust, at: Vec3, edge: f32, base: Vec3, dye: Livery) -> Vec3 {
    let (binding, recess) = match item {
        Item::Leather => (STITCH * 0.86, BACKING * 0.64),
        Item::StuddedLeather => (GILT, BACKING * 0.56),
        Item::RingMail | Item::ChainMail => (STITCH, BACKING),
        Item::ScaleMail => (GILT, BACKING),
        Item::SplintMail | Item::BandedMail => (STEEL * 1.26, IRON * 0.54),
        Item::PlateMail | Item::SteelBreastplate => (GILT, IRON * 0.55),
    };
    let binding = dye.trim.map_or(binding, insignia::rgb);
    let recess = dye
        .primary
        .map_or(recess, |field| insignia::rgb(field) * 0.58);
    if edge < 0.021 {
        return binding;
    }
    if edge < 0.036 || (0.085..0.12).contains(&at.y) {
        return recess;
    }
    if at.z <= 0.0 {
        return base;
    }
    let x = at.x.abs();
    let across = ((x - bust.center.x) / bust.footprint).clamp(-1.0, 1.0);
    let seam = bust.fold - 0.020 + 0.034 * across * across;
    let delta = at.y - seam;
    if delta.abs() < 0.016 {
        return recess;
    }
    // A bright center ridge widens into the two curved upper borders.
    if matches!(item, Item::SteelBreastplate | Item::PlateMail)
        && ((0.016..0.030).contains(&delta) || (delta < 0.0 && x < 0.016))
    {
        return binding;
    }
    if delta < 0.0 {
        // Shade the side panels more strongly where the waist draws in.
        return base * (0.94 - 0.32 * (x / bust.center.x).min(1.0));
    }
    base
}

/// A detail site on the armour's surface: where it sits, its outward normal
/// and a tangent running around the body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Site {
    pub at: Vec3,
    pub normal: Vec3,
    pub around: Vec3,
}

/// Points around the shell at one height, at equal arc spacing. Staggered
/// rows are offset half a step, as studs, rings and scales are in the style
/// guide. Sites inside the female opening are left out.
pub(super) fn ring_sites(
    plate: &crate::sdf::Sculpt,
    opening: Option<&crate::sdf::Sculpt>,
    y: f32,
    spacing: f32,
    stagger: bool,
) -> Vec<Site> {
    const SAMPLES: usize = 96;
    let around: Vec<Vec3> = (0..=SAMPLES)
        .map(|i| {
            let angle = i as f32 / SAMPLES as f32 * std::f32::consts::TAU;
            let outward = Vec3::new(angle.sin(), 0.0, angle.cos());
            plate.onto(Vec3::Y * y + outward * 0.45, -outward)
        })
        .collect();
    let lengths: Vec<f32> = around.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f32 = lengths.iter().sum();
    // A cutout changes the measured circumference. Keep equal counts
    // on both sides so a half-step at the front stays staggered at the back.
    let count = (total / spacing).floor().max(1.0) as usize;
    let count = if opening.is_some() {
        count.next_multiple_of(2)
    } else {
        count
    };
    let mut sites = Vec::with_capacity(count);
    let (mut segment, mut walked) = (0, 0.0);
    for k in 0..count {
        let target = (k as f32 + if stagger { 0.5 } else { 0.0 }) / count as f32 * total;
        while segment + 1 < lengths.len() && walked + lengths[segment] < target {
            walked += lengths[segment];
            segment += 1;
        }
        let t = ((target - walked) / lengths[segment].max(1e-6)).clamp(0.0, 1.0);
        let at = around[segment].lerp(around[segment + 1], t);
        // A chord crossing the lip of a deep opening can interpolate
        // through air, even when both of its endpoints touch the shell.
        if opening.is_some_and(|cut| cut.distance(at) < 0.038 || plate.distance(at).abs() >= 0.002)
        {
            continue;
        }
        let horizontal = Vec3::new(at.x, 0.0, at.z).normalize_or(Vec3::Z);
        let normal = sculpt_surface_normal(plate, at, horizontal);
        let around = Vec3::Y.cross(normal).normalize_or(Vec3::X);
        sites.push(Site { at, normal, around });
    }
    sites
}

/// Rows of staggered sites between the armour's hems, top row first.
fn lattice(
    plate: &crate::sdf::Sculpt,
    opening: Option<&crate::sdf::Sculpt>,
    low: f32,
    high: f32,
    pitch: f32,
    spacing: f32,
) -> Vec<(usize, Site)> {
    let rows = ((high - low) / pitch).floor().max(1.0) as usize;
    (0..rows)
        .flat_map(|row| {
            let y = high - (row as f32 + 0.5) * pitch;
            ring_sites(plate, opening, y, spacing, row % 2 == 1)
                .into_iter()
                .map(move |site| (row, site))
        })
        .collect()
}

fn rotation(site: &Site) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(
        site.around,
        site.normal.cross(site.around),
        site.normal,
    ))
}

pub(super) fn limb_finish(look: &Look) -> Livery {
    if look.equipment.body.is_some_and(Item::articulated_limbs) {
        look.equipment.finishes.body.unwrap_or_default()
    } else {
        look.livery.unwrap_or_default()
    }
}

#[cfg(test)]
pub(super) fn emit(p: &mut Parts, plate: &crate::sdf::Sculpt, body: HumanoidBody, item: Item) {
    emit_dyed(p, plate, body, item, None);
}

pub(super) fn emit_dyed(
    p: &mut Parts,
    plate: &crate::sdf::Sculpt,
    body: HumanoidBody,
    item: Item,
    finish: Option<Livery>,
) {
    let dye = finish.unwrap_or_default();
    let leather = dye.leather.map_or(LEATHER, insignia::rgb);
    let boiled = dye.leather.map_or(BOILED, insignia::rgb);
    let backing = dye.leather.map_or(BACKING, |c| insignia::rgb(c) * 0.68);
    let stitch = dye.secondary.map_or(STITCH, insignia::rgb);
    let gilt = dye.trim.map_or(GILT, insignia::rgb);
    let steel = dye.metal.map_or(STEEL, insignia::metal);
    let iron = dye.metal.map_or(IRON, |m| insignia::metal(m) * 0.78);
    let b = body.build.max(1.0);
    let cutter = opening_for(item, body);
    let opening = cutter.map(|shape| {
        let mut cut = crate::sdf::Sculpt::default();
        cut.add(shape, 0.0);
        cut
    });
    let opening = opening.as_ref();
    let (low, high) = (BOTTOM + 0.018, TOP - 0.022);
    // Edges are bound in darker leather; a dashed stitch runs down the centre
    // seam and along the lower hem, thin enough not to fray the outline.
    let stitched = |at: Vec3, leather: Vec3, edge: bool| {
        let seam = at.x.abs() < 0.004;
        let hem = (at.y - (BOTTOM + 0.016)).abs() < 0.0025;
        if edge {
            leather * 0.62
        } else if (seam || hem) && (at.y * 70.0 + at.x * 70.0).rem_euclid(1.0) < 0.5 {
            stitch
        } else if seam {
            leather * 0.78
        } else {
            leather
        }
    };
    let (min, max) = (
        Vec3::new(-0.42, 0.035, -0.32) * b,
        Vec3::new(0.42, 0.51, 0.35) * b,
    );
    let builder = match item {
        Item::Leather | Item::StuddedLeather | Item::RingMail | Item::SplintMail => &mut p.satin,
        _ => &mut p.metal,
    };
    plate.mesh(builder, min, max, 0.008, &|at, normal| {
        let hem = at.y < BOTTOM + 0.008 || at.y > TOP - 0.008;
        let base = match item {
            Item::Leather | Item::StuddedLeather => stitched(at, boiled, hem),
            Item::RingMail | Item::SplintMail => stitched(at, backing, hem),
            Item::ChainMail if hem => backing,
            Item::ChainMail => {
                // Staggered rows of links at the sculpt's vertex spacing.
                let around = at.x.atan2(at.z) * 0.18;
                let row = (at.y / 0.017).floor();
                let column = (around / 0.017 + row * 0.5).floor();
                let lit = (row + column).rem_euclid(2.0) < 1.0;
                iron * if lit { 1.45 } else { 0.85 }
            }
            _ if hem => gilt,
            Item::SteelBreastplate | Item::PlateMail => {
                // Inlaid field tapers towards the waist. Keep the curved
                // breast and the binding of the opening in polished metal.
                let width = 0.095 + (at.y - BOTTOM) * 0.17;
                if let Some(field) = dye.primary.filter(|_| at.x.abs() < width && at.y < 0.27) {
                    if at.x.abs() > width - 0.014 || at.y > 0.256 {
                        gilt
                    } else {
                        insignia::rgb(field) * (0.89 + 0.11 * normal.z.abs())
                    }
                } else {
                    steel * (0.92 + 0.08 * normal.z.abs())
                }
            }
            Item::ScaleMail | Item::BandedMail => iron * 0.9,
        };
        if let (Some(bust), Some(cut)) = (&body.bust, cutter) {
            facing_dyed(item, bust, at, cut.distance(at).abs(), base, dye)
        } else {
            base
        }
    });
    match item {
        Item::Leather => side_straps(p, plate, opening, backing, gilt),
        Item::StuddedLeather => {
            for (_, site) in lattice(plate, opening, low, high, 0.04 * b, 0.042 * b) {
                p.metal.prism(
                    site.at - site.normal * 0.002,
                    site.at + site.normal * 0.007,
                    0.0065,
                    0.0045,
                    8,
                    gilt,
                    0.0,
                );
            }
            side_straps(p, plate, opening, backing, gilt);
        }
        Item::RingMail => {
            for (_, site) in lattice(plate, opening, low, high, 0.046 * b, 0.048 * b) {
                p.metal.torus(
                    site.at + site.normal * 0.005,
                    site.normal,
                    0.014,
                    0.0038,
                    10,
                    4,
                    iron * 1.25,
                );
                // Each ring is sewn on by a leather tab across its top.
                p.satin.cuboid(
                    site.at + site.normal * 0.006 + Vec3::Y * 0.012,
                    Vec3::new(0.0045, 0.006, 0.0035),
                    rotation(&site),
                    backing * 1.2,
                );
            }
        }
        Item::ScaleMail => {
            // Upper rows lie over the rows below, each tip pointing down and
            // lifting slightly off the backing.
            for (row, site) in lattice(plate, opening, low, high + 0.012, 0.036 * b, 0.046 * b) {
                emit_scale_dyed(&mut p.metal, &site, row, steel);
            }
        }
        Item::SplintMail => {
            // Vertical steel splints riveted at each end, gathered by a band.
            // A splint crossing the female opening is cut where it meets the
            // neckline, so splints still flank the V as on the sheet.
            const STEPS: usize = 13;
            for site in ring_sites(plate, None, (low + high) * 0.5, 0.044 * b, false) {
                let angle = site.at.x.atan2(site.at.z);
                let outward = Vec3::new(angle.sin(), 0.0, angle.cos());
                let path: Vec<Vec3> = (0..STEPS)
                    .map(|k| {
                        let y = low + (high - low) * k as f32 / (STEPS - 1) as f32;
                        plate.onto(Vec3::Y * y + outward * 0.45, -outward) + outward * 0.006
                    })
                    .collect();
                let clear = |at: &Vec3| !opening.is_some_and(|cut| cut.distance(*at) < 0.037);
                for run in path.split(|at| !clear(at)).filter(|run| run.len() >= 3) {
                    p.metal.tube_framed(
                        run,
                        &vec![Vec2::new(0.015, 0.003); run.len()],
                        4,
                        &|_, _, _| steel,
                        Some(site.around),
                    );
                    for end in [run[0], run[run.len() - 1]] {
                        p.metal.prism(
                            end,
                            end + outward * 0.006,
                            0.004,
                            0.003,
                            6,
                            steel * 1.1,
                            0.0,
                        );
                    }
                }
            }
            fitted_band(&mut p.satin, plate, 0.11, 0.135, 0.012, leather);
        }
        Item::BandedMail => {
            // Overlapping horizontal bands below the neckline, brass-riveted.
            let ceiling = opening_floor(opening).map_or(high, |floor| floor.min(high));
            let mut y = low;
            let mut k = 0;
            while y + 0.03 <= ceiling {
                fitted_band(
                    &mut p.metal,
                    plate,
                    y,
                    y + 0.034,
                    0.006 + 0.0015 * k as f32,
                    steel * (1.0 - 0.025 * (k % 2) as f32),
                );
                for site in ring_sites(plate, None, y + 0.017, 0.11 * b, k % 2 == 1) {
                    p.metal.prism(
                        site.at + site.normal * 0.004,
                        site.at + site.normal * 0.011,
                        0.0045,
                        0.0035,
                        6,
                        gilt,
                        0.0,
                    );
                }
                y += 0.03;
                k += 1;
            }
        }
        Item::ChainMail => {
            fitted_band(
                &mut p.satin,
                plate,
                BOTTOM + 0.004,
                BOTTOM + 0.016,
                0.004,
                leather,
            );
        }
        Item::SteelBreastplate | Item::PlateMail => {
            if let Some(mark) = dye.emblem {
                let field = dye.primary.map_or(steel, insignia::rgb);
                insignia::embroidered(
                    &mut p.matte,
                    plate,
                    Vec2::new(0., 0.179),
                    0.065,
                    insignia::Mount::Inlay,
                    insignia::ink(dye, field),
                    mark,
                );
            }
        }
    }
    if matches!(
        item,
        Item::SteelBreastplate | Item::PlateMail | Item::BandedMail | Item::ScaleMail
    ) {
        fitted_band(
            &mut p.metal,
            plate,
            BOTTOM + 0.006,
            BOTTOM + 0.013,
            0.003,
            gilt,
        );
        // A circumferential band would bridge the open neckline with triangles.
        if opening.is_none() {
            fitted_band(&mut p.metal, plate, TOP - 0.013, TOP - 0.006, 0.003, gilt);
        }
    }
}

#[cfg(test)]
fn emit_scale(builder: &mut Builder, site: &Site, row: usize) {
    emit_scale_dyed(builder, site, row, STEEL);
}

fn emit_scale_dyed(builder: &mut Builder, site: &Site, row: usize, steel: Vec3) {
    // The outline uses negative Y for its hanging tip. Its positive-Y
    // frame must therefore point up and into the support, not down and out.
    let up = (Vec3::Y * 0.94 - site.normal * 0.34).normalize();
    builder.extrude(
        &[
            Vec2::new(-0.025, 0.016),
            Vec2::new(0.025, 0.016),
            Vec2::new(0.023, -0.016),
            Vec2::new(0.0, -0.040),
            Vec2::new(-0.023, -0.016),
        ],
        site.at + site.normal * (0.004 + 0.0012 * row as f32),
        site.around,
        up,
        0.003,
        steel * (0.86 + 0.08 * ((row % 3) as f32)),
    );
}

/// Shoulder caps for armours that leave the sleeves free; plated arms bring
/// their own steel pauldrons, and mail shirts have none.
pub(super) fn shoulder_finish(item: Item) -> Option<PauldronFinish> {
    let leather = |rim| PauldronFinish {
        leather: true,
        face: BOILED,
        rim,
    };
    match item {
        Item::Leather => Some(leather(STITCH)),
        Item::StuddedLeather => Some(leather(GILT)),
        Item::RingMail => Some(PauldronFinish {
            face: BACKING,
            ..leather(IRON * 1.25)
        }),
        Item::ScaleMail => Some(PauldronFinish {
            leather: false,
            face: STEEL * 0.9,
            rim: BACKING,
        }),
        _ => None,
    }
}

/// The lowest height the female opening reaches in front of the sternum.
pub(super) fn opening_floor(opening: Option<&crate::sdf::Sculpt>) -> Option<f32> {
    let cut = opening?;
    (0..80)
        .map(|k| TOP - k as f32 * 0.005)
        .filter(|&y| (0..20).any(|d| cut.distance(Vec3::new(0.0, y, 0.05 + d as f32 * 0.01)) < 0.0))
        .reduce(f32::min)
}

/// Two buckled straps closing each flexible side, as on the leather sheets.
fn side_straps(
    p: &mut Parts,
    plate: &crate::sdf::Sculpt,
    opening: Option<&crate::sdf::Sculpt>,
    backing: Vec3,
    gilt: Vec3,
) {
    for y in [0.2, 0.28] {
        for side in [-1.0f32, 1.0] {
            let outward = Vec3::new(side, 0.0, 0.25).normalize();
            let at = plate.onto(Vec3::Y * y + outward * 0.45, -outward);
            if opening.is_some_and(|cut| cut.distance(at) < 0.014) {
                continue;
            }
            let normal = sculpt_surface_normal(plate, at, outward);
            let around = Vec3::Y.cross(normal).normalize_or(Vec3::X);
            let site = Site { at, normal, around };
            p.satin.cuboid(
                at + normal * 0.004,
                Vec3::new(0.034, 0.008, 0.003),
                rotation(&site),
                backing,
            );
            p.metal.cuboid(
                at + normal * 0.008 + around * side * 0.012,
                Vec3::new(0.007, 0.010, 0.002),
                rotation(&site),
                gilt,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn woman(build: u8) -> HumanoidBody {
        HumanoidBody::resolve(&Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                build,
                bust: 3,
                ..default()
            }),
        ))
    }

    #[test]
    fn livery_armor_uses_captured_rims_and_preserves_the_female_opening() {
        let body = woman(1);
        let bust = body.bust.unwrap();
        for (_, item) in Item::NAMES {
            let base = Vec3::new(0.5, 0.5, 0.5);
            let rim = facing_dyed(item, &bust, Vec3::Z * 0.15, 0.001, base, Livery::CRIMSON);
            assert_eq!(rim, insignia::rgb(Livery::CRIMSON.trim.unwrap()));
            let look = Look::of(CreatureModel::Human, 42)
                .liveried(Some(Livery::ROYAL))
                .equipped(Equipment {
                    body: Some(item),
                    finishes: tor_client_3d_model::WearFinishes {
                        body: Some(Livery::CRIMSON),
                        ..default()
                    },
                    ..default()
                });
            if item.articulated_limbs() {
                assert_eq!(limb_finish(&look), Livery::CRIMSON);
            }
        }
        let plate = shell_for(Item::PlateMail, body, None, true, 0.0);
        let mut p = Parts::default();
        emit_dyed(&mut p, &plate, body, Item::PlateMail, Some(Livery::CRIMSON));
        let cut = opening_for(Item::PlateMail, body).unwrap();
        assert!(p.matte.surface_triangles().next().is_some());
        for point in p.matte.surface_triangles().flatten() {
            assert!(cut.distance(point) > 0., "crest spills into V");
        }
    }

    #[test]
    fn fitted_armor_tiers_have_distinct_openings_and_keep_the_waist_defined() {
        let body = woman(1);
        let bust = body.bust.unwrap();
        let mut floors = Vec::new();
        for (_, item) in Item::NAMES {
            let opening = opening_for(item, body).unwrap();
            let plate = shell_for(item, body, None, true, 0.0);
            for side in [-1.0, 1.0] {
                let apex = bust.apex(side);
                let surface = torso_surface_hit(&plate, apex.x, apex.y, true).unwrap();
                assert!(surface.z > apex.z + 0.012, "{item:?} coverage at {apex:?}");
            }
            let mut cut = crate::sdf::Sculpt::default();
            cut.add(opening, 0.0);
            let floor = opening_floor(Some(&cut)).unwrap();
            floors.push((floor * 1000.0).round() as i32);
            let front = Vec3::new(bust.center.x, bust.fold - 0.02, bust.center.z);
            let seam = facing(item, &bust, front, 1.0, STEEL);
            assert_ne!(seam, STEEL, "{item:?} underbust seam");
            let waist = facing(item, &bust, front.with_y(0.102), 1.0, STEEL);
            assert_ne!(waist, STEEL, "{item:?} waist");
            let rim = facing(item, &bust, front.with_y(0.42), 0.017, STEEL);
            assert_ne!(rim, STEEL, "{item:?} broad opening edge");
        }
        floors.sort_unstable();
        floors.dedup();
        assert!(floors.len() >= 4, "collapsed cuts: {floors:?}");
    }

    #[test]
    fn leather_shells_bindings_and_tabs_use_leather_grain_instead_of_wool() {
        let body = woman(1);
        for item in [
            Item::Leather,
            Item::StuddedLeather,
            Item::RingMail,
            Item::SplintMail,
            Item::ChainMail,
        ] {
            let plate = shell_for(item, body, None, true, 0.0);
            let mut parts = Parts::default();
            emit(&mut parts, &plate, body, item);
            assert!(
                parts.satin.surface_triangles().next().is_some(),
                "{item:?} leather"
            );
            assert!(
                parts.matte.surface_triangles().next().is_none(),
                "{item:?} wool"
            );
            assert!(
                parts.metal.surface_triangles().next().is_some(),
                "{item:?} hardware"
            );
            if let Some(finish) = shoulder_finish(item) {
                let mut shoulder = Parts::default();
                biped_pauldron(&mut shoulder, 1.0, body, finish);
                assert!(
                    shoulder.satin.surface_triangles().next().is_some(),
                    "{item:?} cap"
                );
                assert!(shoulder.matte.surface_triangles().next().is_none());
            }
        }
        let plate = shell_for(Item::SteelBreastplate, body, None, true, 0.0);
        let mut steel = Parts::default();
        emit(&mut steel, &plate, body, Item::SteelBreastplate);
        assert!(steel.satin.surface_triangles().next().is_none());
        assert!(steel.metal.surface_triangles().next().is_some());
    }

    #[test]
    fn scale_tips_point_down_and_lift_away_from_their_support() {
        for normal in [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
            let site = Site {
                at: Vec3::new(0.1, 0.3, -0.2),
                normal,
                around: Vec3::Y.cross(normal),
            };
            for row in [0, 5] {
                let mut builder = Builder::default();
                emit_scale(&mut builder, &site, row);
                let vertices: Vec<_> = builder.surface_triangles().flatten().collect();
                let origin = site.at + normal * (0.004 + 0.0012 * row as f32);
                // The authored narrow point is farther from the origin than
                // the face-center fan vertex; both have zero lateral offset.
                let tip = vertices
                    .iter()
                    .copied()
                    .filter(|p| (*p - origin).dot(site.around).abs() < 1e-5)
                    .max_by(|a, b| {
                        a.distance_squared(origin)
                            .total_cmp(&b.distance_squared(origin))
                    })
                    .expect("narrow tip");
                let roots: Vec<_> = vertices
                    .iter()
                    .copied()
                    .filter(|p| (*p - origin).dot(site.around).abs() > 0.0249)
                    .collect();
                assert!(!roots.is_empty(), "broad attached edge");
                let root = roots.iter().copied().sum::<Vec3>() / roots.len() as f32;
                assert!(
                    tip.y < root.y - 0.04,
                    "scale tip points upward: {normal:?}, {tip:?}/{root:?}"
                );
                assert!(
                    (tip - root).dot(normal) > 0.01,
                    "scale tip sinks into support"
                );
                assert_eq!(
                    builder.surface_triangles().count(),
                    20,
                    "retain closed five-sided plate"
                );
            }
        }
    }

    #[test]
    fn surface_details_keep_out_of_the_opening_and_sit_on_the_armour() {
        for build in [0, 2] {
            let body = woman(build);
            let plate = shell_for(Item::SteelBreastplate, body, None, true, 0.0);
            let mut cut = crate::sdf::Sculpt::default();
            cut.add(opening(body).expect("female opening"), 0.0);
            let sites = lattice(&plate, Some(&cut), BOTTOM + 0.018, TOP - 0.022, 0.04, 0.042);
            assert!(
                sites.len() > 60,
                "a full lattice of details: {}",
                sites.len()
            );
            for (_, site) in &sites {
                assert!(cut.distance(site.at) >= 0.014, "detail inside the opening");
                assert!(
                    plate.distance(site.at).abs() < 0.002,
                    "detail floats off the shell"
                );
                assert!(site.normal.dot(site.around).abs() < 1e-3);
            }
            // Staggered rows really are offset, rather than stacking in columns.
            let row = |r| {
                sites
                    .iter()
                    .filter(move |(k, _)| *k == r)
                    .map(|(_, s)| s.at.x)
            };
            let first = row(2).fold(f32::MAX, |a, x| a.min(x.abs()));
            let second = row(3).fold(f32::MAX, |a, x| a.min(x.abs()));
            assert!(
                (first - second).abs() > 0.004,
                "rows {first} and {second} align"
            );
        }
    }

    #[test]
    fn bands_stop_below_the_female_opening() {
        let body = woman(1);
        let mut cut = crate::sdf::Sculpt::default();
        cut.add(opening(body).expect("female opening"), 0.0);
        let floor = opening_floor(Some(&cut)).expect("the opening reaches the sternum");
        assert!(floor > BOTTOM && floor < TOP, "{floor}");
        assert_eq!(opening_floor(None), None);
    }

    #[test]
    fn female_plate_opens_the_upper_sternum_and_keeps_bust_landmarks_covered() {
        for model in [CreatureModel::Human, CreatureModel::Orc] {
            for build in [0, 2] {
                for volume in [0, 4] {
                    let look = Look::with_choice(
                        model,
                        7,
                        Some(Variant {
                            woman: true,
                            build,
                            bust: volume,
                            ..default()
                        }),
                    );
                    let body = HumanoidBody::resolve(&look);
                    let plate = shell_for(Item::SteelBreastplate, body, None, true, 0.0);
                    let skin = torso_shape(body, None, true);
                    let exposed = torso_surface_hit(&skin, 0.0, 0.455, true).unwrap();
                    assert!(
                        plate.distance(exposed + Vec3::Z * 0.025) > 0.005,
                        "{model:?} build={build} volume={volume}: plate closes the female neckline"
                    );
                    let apex = body.bust.unwrap().apex(1.0);
                    let covered = torso_surface_hit(&plate, apex.x, apex.y, true).unwrap();
                    assert!(
                        covered.z > apex.z + 0.012,
                        "{model:?}: breastplate must still cover the bust apex"
                    );
                }
            }
        }
    }
}
