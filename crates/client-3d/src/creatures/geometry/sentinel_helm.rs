//! Faceted visor over the fitted helm shell. The dark slit and vents are
//! cells of the same folded plate, so they cannot float off the cheeks.
use super::*;

pub(super) fn dress(p: &mut Parts, dye: tor_protocol::livery::Livery, field: Vec3) {
    let face = dye.metal.map_or(STEEL, insignia::metal);
    let trim = dye.trim.map_or(HELM_RIM, insignia::rgb);
    let mut shadow = p.matte.empty_like();
    let plate = insignia::plate(p, dye.metal);
    visor(plate, &mut shadow, face, trim);
    plate.prism(Vec3::Y * 0.326, Vec3::Y * 0.383, 0.036, 0.048, 8, trim, 0.);
    p.matte.absorb(shadow);

    // A broad swept crest with two shorter outer vanes. Leave the braid
    // free beneath the tip and keep the plume clear of the shoulders.
    for side in [-1.0_f32, 0.0, 1.0] {
        let outer = side.abs();
        let x = side * 0.036;
        let path = [
            Vec3::new(x * 0.5, 0.37, 0.0),
            Vec3::new(x, 0.447, -0.029),
            Vec3::new(x * 1.2, 0.47 - 0.02 * outer, -0.105),
            Vec3::new(x * 1.35, 0.425 - 0.02 * outer, -0.195),
            Vec3::new(x * 1.55, 0.32, -0.247),
            Vec3::new(x * 1.7, 0.178 + 0.066 * outer, -0.29),
        ];
        tube(
            &mut p.matte,
            &path,
            &[
                (0.018, 0.026),
                (0.029, 0.04),
                (0.034, 0.05),
                (0.032, 0.052),
                (0.021, 0.034),
                (0.002, 0.002),
            ],
            field * (1.04 - 0.2 * outer),
        );
    }
}

fn visor(plate: &mut Builder, shadow: &mut Builder, face: Vec3, trim: Vec3) {
    let inside = Vec3::Y * 0.16;
    for side in [-1.0, 1.0] {
        // Rows run from chin to brow. Each cheek folds back into the shell
        // behind the temple. The eye opening narrows toward the nose.
        let center = [
            (0.052, 0.126),
            (0.068, 0.158),
            (0.082, 0.161),
            (0.144, 0.177),
            (0.164, 0.18),
            (0.184, 0.176),
            (0.218, 0.168),
            (0.236, 0.163),
            (0.323, 0.085),
        ];
        let cheek = [
            (0.068, 0.09),
            (0.084, 0.121),
            (0.096, 0.125),
            (0.15, 0.134),
            (0.17, 0.134),
            (0.199, 0.13),
            (0.241, 0.12),
            (0.258, 0.117),
            (0.296, 0.062),
        ];
        let point = |row: usize, u: f32| {
            let (y, z) = center[row];
            let (cy, cz) = cheek[row];
            let corner = Vec3::new(side * 0.08, cy, cz);
            if u <= 1. {
                Vec3::new(0., y, z).lerp(corner, u)
            } else {
                Vec3::new(side * 0.124, cy, 0.026)
            }
        };
        for row in 0..center.len() - 1 {
            let columns = [0., 0.11, 0.31, 0.46, 0.65, 0.8, 1., 2.];
            for (index, pair) in columns.windows(2).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                let corners = [
                    point(row, a),
                    point(row, b),
                    point(row + 1, b),
                    point(row + 1, a),
                ];
                let vent = row == 2 && matches!(index, 2 | 4);
                let slit = row == 4 && (1..=5).contains(&index);
                if vent || slit {
                    shadow.quad_out(corners, inside, DARK);
                } else {
                    let color = match row {
                        0 | 6 => trim,
                        7 if index == 0 => trim,
                        _ if index == 0 => face * 1.12,
                        _ => face,
                    };
                    plate.quad_out(corners, inside, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::livery::Livery;

    #[test]
    fn livery_visor_recesses_are_seated_in_the_plate_and_clear_the_shell() {
        let mut p = Parts::default();
        visor(&mut p.metal, &mut p.matte, STEEL, HELM_RIM);
        let mut shell = p.metal.empty_like();
        native_helm_shell(&mut shell, STEEL);
        for side in [-1., 1.] {
            for (x, y) in [(0.045, 0.18), (0.03, 0.12), (0.058, 0.12)] {
                let origin = Vec3::new(side * x, y, 0.);
                let slit = p.matte.outer_surface(origin, Vec3::Z).unwrap();
                let base = shell.outer_surface(origin, Vec3::Z).unwrap();
                assert!(slit.z > base.z);
                assert!(p.metal.outer_surface(origin, Vec3::Z).is_none());
            }
        }
        for point in p.matte.surface_triangles().flatten() {
            assert!(p.metal.surface_triangles().flatten().any(|v| v == point));
        }
    }

    #[test]
    fn livery_crest_is_specific_to_the_female_uniform() {
        let height = |woman, dye| {
            let look = Look::preview_adjusted(CreatureModel::Sentinel, 42, |v| v.woman = woman)
                .liveried(dye);
            let mut parts = Parts::default();
            Recipe::resolve(&look).emit(&mut parts, &look, HumanoidBody::resolve(&look));
            let mut top = 0_f32;
            for point in parts.matte.surface_triangles().flatten() {
                top = top.max(point.y);
            }
            top
        };
        assert_eq!(height(false, None), height(false, Some(Livery::CRIMSON)));
        assert!(height(true, Some(Livery::CRIMSON)) > height(true, None) + 0.025);
    }
}
