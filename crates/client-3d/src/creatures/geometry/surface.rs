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
