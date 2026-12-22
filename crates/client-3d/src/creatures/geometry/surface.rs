//! Sampling for closed organic masses, separate from fitted shell resolution.

/// Keep a useful number of cells across small features while capping the work
/// for large masses. Projected surface-net vertices recover the actual contour.
pub(super) fn closed_surface_step(feature_radius: f32) -> f32 {
    assert!(feature_radius.is_finite() && feature_radius > 0.0);
    (feature_radius * 0.3).min(0.01)
}

/// Soft pigment boundary in the sampled field's own units. Choose a width
/// large enough to survive neighboring surface samples instead of a binary
/// pigment switch at a single vertex.
pub(super) fn pigment_edge(value: f32, edge: f32, feather: f32) -> f32 {
    super::ease((value - edge + feather) / (2.0 * feather))
}

/// Distinguish a carved interior from the original exterior using the same
/// signed fields that shape the mesh. The lip between them inherits a soft
/// boundary; a nearby cavity does not stain an intact outside cheek.
pub(super) fn carved_surface_weight(exterior: f32, cavity: f32, feather: f32) -> f32 {
    let inside = pigment_edge(-exterior, feather * 1.5, feather);
    let on_cut = 1.0 - pigment_edge(cavity.abs(), feather * 1.5, feather);
    inside * on_cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carved_pigment_is_confined_to_the_cut_and_eases_across_its_lip() {
        let feather = 0.015;
        assert_eq!(carved_surface_weight(0.0, 0.0, feather), 0.0);
        assert_eq!(carved_surface_weight(-0.060, 0.0, feather), 1.0);
        assert_eq!(carved_surface_weight(-0.060, 0.045, feather), 0.0);
        let lip = carved_surface_weight(-0.0225, 0.0, feather);
        assert!((lip - 0.5).abs() < 1e-5);
        for n in 0..50 {
            let x = -n as f32 * 0.001;
            assert!(
                (carved_surface_weight(x, 0.0, feather)
                    - carved_surface_weight(x + 0.0001, 0.0, feather))
                .abs()
                    < 0.01
            );
        }
    }
}
