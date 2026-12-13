//! Evaluate cloth faces independently against one immutable solver round.
//! Workers own disjoint slots. Only the caller combines shifts, in mesh order.
use super::*;

#[derive(Default)]
pub(super) struct FaceSlot {
    cached: Option<([u32; 11], FaceOutcome)>,
    pub(super) bounds: [f32; 3],
    result: Option<Result<FaceOutcome, RadialFitFailure>>,
    #[cfg(test)]
    counts: FaceFitWork,
}

impl FaceSlot {
    pub(super) fn take(
        &mut self,
        _work: &mut FaceFitWork,
    ) -> Result<FaceOutcome, RadialFitFailure> {
        #[cfg(test)]
        {
            let work = _work;
            work.queries += self.counts.queries;
            work.clips += self.counts.clips;
            work.projections += self.counts.projections;
            work.hits += self.counts.hits;
            work.roof_hits += self.counts.roof_hits;
            work.empty_hits += self.counts.empty_hits;
            work.invalidations += self.counts.invalidations;
        }
        self.result.take().expect("face evaluated this round")
    }
}

// The support maximum never decreases. An identical point cannot win twice,
// even across sources, because ties retain the first witness. Hash collisions
// only evict an entry. Exact bit checks keep nearly coincident edges distinct.
struct ProjectedPoints([[u32; 3]; 128]);

impl Default for ProjectedPoints {
    fn default() -> Self {
        Self([[f32::NAN.to_bits(); 3]; 128])
    }
}

impl ProjectedPoints {
    fn keep_new(&mut self, points: &mut [Vec3]) -> usize {
        let mut count = 0;
        for i in 0..points.len() {
            let bits = points[i].to_array().map(f32::to_bits);
            let hash = bits[0] ^ bits[1].rotate_left(11) ^ bits[2].rotate_left(22);
            let slot = &mut self.0[(hash.wrapping_mul(0x9e37_79b9) >> 25) as usize];
            if *slot != bits {
                *slot = bits;
                points[count] = points[i];
                count += 1;
            }
        }
        count
    }
}

pub(super) fn vertices(id: usize) -> [usize; 3] {
    let cell = id / 2;
    let a = index(cell / COLUMNS, cell % COLUMNS);
    let c = a + COLUMNS + 1;
    if id.is_multiple_of(2) {
        [a, a + 1, c]
    } else {
        [a + 1, c + 1, c]
    }
}

pub(super) struct Round<'a> {
    pub(super) reference: &'a [Vec3],
    pub(super) directions: &'a [Vec3],
    pub(super) axes: &'a [Vec3],
    pub(super) budgets: &'a [f32],
    pub(super) support: FaceSupport<'a>,
    pub(super) collar_ceiling: f32,
    pub(super) cache_enabled: bool,
    #[cfg(test)]
    pub(super) iteration: usize,
    #[cfg(test)]
    pub(super) rotation: Quat,
    #[cfg(test)]
    pub(super) audit: serde_json::Value,
}

impl Round<'_> {
    pub(super) fn run(&self, mut slots: &mut [FaceSlot], _work: &FaceFitWork) {
        const BATCH: usize = 16;
        let batch = |chunk: usize, slots: &mut [FaceSlot]| {
            // Each worker reuses its contact storage across adjacent faces.
            let mut points = Vec::new();
            for (i, slot) in slots.iter_mut().enumerate() {
                let id = chunk * BATCH + i;
                #[cfg(test)]
                if _work.owned_band_probe.is_some_and(|probe| {
                    let row = id / (2 * COLUMNS);
                    row < probe.first_band || row >= probe.end_band
                }) {
                    continue;
                }
                let mut counts = FaceFitWork::default();
                slot.result = Some(self.evaluate(id, slot, &mut counts, &mut points));
                #[cfg(test)]
                {
                    slot.counts = counts;
                }
            }
        };
        if self.cache_enabled {
            let pool = bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
            slots.par_chunk_map_mut(pool, BATCH, batch);
        } else {
            for (chunk, slots) in slots.chunks_mut(BATCH).enumerate() {
                batch(chunk, slots);
            }
        }
    }

    fn evaluate(
        &self,
        id: usize,
        slot: &mut FaceSlot,
        work: &mut FaceFitWork,
        points: &mut Vec<(Vec3, SupportSource)>,
    ) -> Result<FaceOutcome, RadialFitFailure> {
        let Self {
            reference,
            directions,
            axes,
            budgets,
            support,
            collar_ceiling,
            cache_enabled,
            ..
        } = *self;
        #[cfg(test)]
        let (iteration, rotation) = (self.iteration, self.rotation);
        let finite_obstacles = support.arms.is_some() || support.head.is_some();
        let row = id / (2 * COLUMNS);
        let column = (id / 2) % COLUMNS;
        let face = vertices(id);
        let vertices = face.map(|i| reference[i]);
        let rays = face.map(|i| directions[i]);
        let horizontal = rays.iter().copied().sum::<Vec3>().normalize_or(Vec3::NEG_Z);
        if rays.iter().any(|ray| horizontal.dot(*ray) <= 0.05) {
            return Err(RadialFitFailure {
                row,
                column,
                reason: "nonconvex angular footprint",
                detail: [
                    rays.iter()
                        .map(|r| horizontal.dot(*r))
                        .fold(f32::INFINITY, f32::min),
                    0.0,
                    0.0,
                ],
            });
        }
        let endpoints = face.map(|i| reference[i] + axes[i] * budgets[i]);
        let (low, high, radial_limit) = swept_face_bounds(vertices, endpoints, horizontal);
        slot.bounds = [low, high, radial_limit];
        let cacheable = cache_enabled && (row >= ROOF_ROWS || finite_obstacles);
        let domain_key =
            swept_domain_key(high, radial_limit, finite_obstacles.then_some(endpoints));
        let cached = slot.cached.filter(|(key, _)| *key == domain_key);
        #[cfg(test)]
        if slot.cached.is_some() && cached.is_none() {
            work.invalidations += 1;
        }
        let outcome = if let Some((_, outcome)) = cached {
            #[cfg(test)]
            {
                work.hits += 1;
                work.roof_hits += usize::from(row < ROOF_ROWS);
                work.empty_hits += usize::from(matches!(outcome, FaceOutcome::Empty));
            }
            outcome
        } else {
            #[cfg(test)]
            {
                work.queries += 1;
            }
            let tangent = Vec3::new(horizontal.z, 0.0, -horizontal.x);
            let (lo, hi) = rays
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), ray| {
                    let angle = ray.dot(tangent).atan2(ray.dot(horizontal));
                    (lo.min(angle), hi.max(angle))
                });
            let left = horizontal * lo.cos() + tangent * lo.sin();
            let right = horizontal * hi.cos() + tangent * hi.sin();
            let planes = [
                (Vec3::Y, low - THICKNESS),
                (Vec3::NEG_Y, -high - THICKNESS),
                (Vec3::new(left.z, 0.0, -left.x), -THICKNESS),
                (Vec3::new(-right.z, 0.0, right.x), -THICKNESS),
                (-horizontal, -radial_limit - THICKNESS),
            ];
            // Hanging cloth must stay outside the outermost retained
            // surface, including peaks beyond every vertex ray. Only
            // the roof uses a finite swept radial footprint.
            let inner_planes = &planes[..if row < ROOF_ROWS { 5 } else { 4 }];

            let cross = (vertices[1] - vertices[0]).cross(vertices[2] - vertices[0]);
            let authored = if cross.dot(horizontal).abs() > 1e-6 {
                (cross.y / cross.dot(horizontal)).clamp(-128.0, 128.0)
            } else {
                0.0
            };
            let mut normals = face_normals(horizontal, authored, cross.normalize_or_zero());
            // Both bands at the shoulder turnover have at least one radial
            // vertex. Inward normals cannot advance it. Use those candidate
            // slots for tangents around the curved deltoid instead.
            if (ROOF_ROWS..=YOKE_ROWS).contains(&row) && face.iter().any(|&i| axes[i].y == 0.0) {
                let tilted = [-0.5, -0.25, 0.25, 0.5].into_iter().flat_map(|side| {
                    [-0.5, -0.25, 0.0, 0.25, 0.5].into_iter().map(move |slope| {
                        (horizontal + tangent * side + Vec3::Y * slope).normalize()
                    })
                });
                let inward = normals[..FACE_NORMALS - 2]
                    .iter_mut()
                    .filter(|n| n.dot(horizontal) < 0.0);
                for (slot, normal) in inward.zip(tilted) {
                    *slot = normal;
                }
            }
            let admissible = normals.map(|n| face.iter().all(|&i| n.dot(axes[i]) > 1e-6));
            // One immutable hull per face/cache miss, shared by every
            // source evaluation. Inner containment keeps its own prism.
            let arm_planes =
                finite_obstacles.then(|| arm_contact_planes(vertices, endpoints, &planes));
            // The turnover sets the width of every layer above it. A
            // millimeter here displaces the entire outer silhouette. Prefer
            // to distribute the correction onto adjoining shoulder faces.
            // Weight only the choice among fully certified planes.
            let turnover = face.map(|i| i / (COLUMNS + 1) == YOKE_ROWS);
            let mut evaluate = |work: &mut FaceFitWork,
                                source_filter: Option<SupportSource>|
             -> Result<FaceOutcome, RadialFitFailure> {
                #[cfg(not(test))]
                let _ = work;
                // Preserve source and polygon order for equal-height witnesses.
                points.clear();
                let mut polygon = [Vec3::ZERO; MAX_CLIPPED_VERTICES];
                #[cfg(test)]
                let authored_normal = cross
                    .try_normalize()
                    .map(|n| if n.y < 0.0 { -n } else { n });
                #[cfg(test)]
                let mut authored_support = (f32::NEG_INFINITY, Vec3::ZERO, SupportSource::Inner);
                let mut seen = ProjectedPoints::default();
                for (surface, domain, is_arm) in [
                    (support.inner, inner_planes, SupportSource::Inner),
                    (
                        support.arms,
                        arm_planes.as_deref().unwrap_or(&[]),
                        SupportSource::Arms,
                    ),
                    (
                        support.head,
                        arm_planes.as_deref().unwrap_or(&[]),
                        SupportSource::Head,
                    ),
                ]
                .into_iter()
                .filter_map(|(surface, domain, is_arm)| {
                    surface
                        .filter(|_| source_filter.is_none_or(|wanted| wanted == is_arm))
                        .map(|s| (s, domain, is_arm))
                }) {
                    for &triangle in surface.clipped_candidates(domain) {
                        #[cfg(test)]
                        {
                            work.clips += 1;
                        }
                        if let Some(count) = clip_into(triangle, domain, &mut polygon) {
                            if matches!(is_arm, SupportSource::Head)
                                && attachment::clear_of_sweep(vertices, endpoints, triangle)
                            {
                                continue;
                            }
                            let count = if cache_enabled {
                                seen.keep_new(&mut polygon[..count])
                            } else {
                                count
                            };
                            if count == 0 {
                                continue;
                            }
                            #[cfg(test)]
                            if let Some(n) = authored_normal {
                                for &p in &polygon[..count] {
                                    let value = n.dot(p);
                                    if value > authored_support.0 {
                                        authored_support = (value, p, is_arm);
                                    }
                                }
                            }
                            points.extend(polygon[..count].iter().map(|&p| (p, is_arm)));
                        }
                    }
                }
                if points.is_empty() {
                    return Ok(FaceOutcome::Empty);
                }
                let mut best: Option<([f32; 3], f32)> = None;
                let mut winning_plane = (Vec3::ZERO, 0.0, Vec3::ZERO, SupportSource::Inner);
                let mut best_anchor_deficit = f32::INFINITY;
                #[cfg(test)]
                let mut rejected_plane = None;
                // Only unresolved bounded faces need more proposals.
                let mut extra = Vec::new();
                let mut candidate_index = 0;
                loop {
                    if candidate_index == FACE_NORMALS && best.is_none() {
                        let caps: Option<Vec<Vec3>> = face
                            .iter()
                            .map(|&i| {
                                let mut available = if i <= COLUMNS && axes[i].y > 0.0 {
                                    (collar_ceiling - reference[i].y).max(0.0) / axes[i].y
                                } else {
                                    f32::INFINITY
                                };
                                if let Some(&limit) = support.radial_limits.and_then(|v| v.get(i)) {
                                    let radial = axes[i].with_y(0.0).length();
                                    if radial > 0.0 {
                                        available = available.min(
                                            (limit - reference[i].with_y(0.0).length()).max(0.0)
                                                / radial,
                                        );
                                    }
                                }
                                available
                                    .is_finite()
                                    .then(|| reference[i] + axes[i] * available)
                            })
                            .collect();
                        if let Some(caps) = caps {
                            let caps = [caps[0], caps[1], caps[2]];
                            let sources = [
                                (support.inner, inner_planes, SupportSource::Inner),
                                (
                                    support.arms,
                                    arm_planes.as_deref().unwrap_or(&[]),
                                    SupportSource::Arms,
                                ),
                                (
                                    support.head,
                                    arm_planes.as_deref().unwrap_or(&[]),
                                    SupportSource::Head,
                                ),
                            ]
                            .map(|(surface, domain, kind)| {
                                (
                                    surface.filter(|_| {
                                        source_filter.is_none_or(|wanted| wanted == kind)
                                    }),
                                    domain,
                                    kind,
                                )
                            });
                            let mut propose = |normal: Vec3| {
                                if face.iter().all(|&i| normal.dot(axes[i]) > 1e-6) {
                                    let (height, witness, source) =
                                        project_feature_support(normal, &sources, work);
                                    extra.push((normal, height, witness, source));
                                }
                            };
                            for (surface, domain, _) in sources {
                                if let Some(n) = surface
                                    .and_then(|s| attachment::cap_surface_normal(s, domain, caps))
                                {
                                    propose(n);
                                }
                            }
                            // A turning shoulder can displace the support to
                            // one side of the neck. Search both tangents, then
                            // certify each direction against the entire source.
                            if row == 0 && source_filter == Some(SupportSource::Inner) {
                                for n in collar_planes(rays[0]) {
                                    propose(n);
                                }
                            }
                        }
                    }
                    let i = candidate_index;
                    candidate_index += 1;
                    let (normal, height, witness, is_arm) = if i < FACE_NORMALS {
                        if !admissible[i] {
                            continue;
                        }
                        #[cfg(test)]
                        {
                            work.projections += points.len();
                        }
                        let (height, witness, source) = furthest_point(normals[i], points);
                        (normals[i], height, witness, source)
                    } else if let Some(&candidate) = extra.get(i - FACE_NORMALS) {
                        candidate
                    } else {
                        break;
                    };
                    let plane = height + LAYER_GAP + THICKNESS;
                    let anchor_deficit = face
                        .iter()
                        .filter(|&&i| i <= COLUMNS)
                        .map(|&i| {
                            let mut available = if axes[i].y > 0.0 {
                                (collar_ceiling - reference[i].y).max(0.0) / axes[i].y
                            } else {
                                f32::INFINITY
                            };
                            if let Some(limit) =
                                support.radial_limits.and_then(|limits| limits.get(i))
                            {
                                let radial = axes[i].with_y(0.0).length();
                                if radial > 0.0 {
                                    available = available.min(
                                        (limit - reference[i].with_y(0.0).length()).max(0.0)
                                            / radial,
                                    );
                                }
                            }
                            (plane - normal.dot(reference[i]) - normal.dot(axes[i]) * available)
                                .max(0.0)
                        })
                        .fold(0.0, f32::max);
                    #[cfg(test)]
                    if anchor_deficit < best_anchor_deficit {
                        rejected_plane = Some((normal, plane, witness, is_arm));
                    }
                    best_anchor_deficit = best_anchor_deficit.min(anchor_deficit);
                    let mut shifts = [0.0; 3];
                    let mut feasible = true;
                    for (j, &i) in face.iter().enumerate() {
                        let deficit = (plane - normal.dot(reference[i])).max(0.0);
                        shifts[j] = deficit / normal.dot(axes[i]);
                        if i <= COLUMNS && reference[i].y + shifts[j] * axes[i].y > collar_ceiling {
                            feasible = false;
                            break;
                        }
                        if support
                            .radial_limits
                            .and_then(|limits| limits.get(i))
                            .is_some_and(|&limit| {
                                !limit.is_finite()
                                    || (reference[i] + axes[i] * shifts[j]).with_y(0.0).length()
                                        > limit
                            })
                        {
                            feasible = false;
                            break;
                        }
                    }
                    if !feasible {
                        continue;
                    }
                    let cost = travel_cost(shifts, turnover);
                    if best.is_none_or(|(_, old)| cost < old) {
                        best = Some((shifts, cost));
                        winning_plane = (normal, plane, witness, is_arm);
                        // Costs are nonnegative and ties keep the first plane.
                        // The uncached oracle still evaluates every candidate.
                        if cache_enabled && cost == 0.0 {
                            break;
                        }
                    }
                }
                let Some((shifts, _)) = best else {
                    #[cfg(test)]
                    if std::env::var_os("TOR_CLOAK_SUPPORT_AUDIT").is_some() {
                        let mut count = 0usize;
                        for (surface, domain, source) in [
                            (support.inner, inner_planes, "inner"),
                            (support.arms, arm_planes.as_deref().unwrap_or(&[]), "arms"),
                            (support.head, arm_planes.as_deref().unwrap_or(&[]), "head"),
                        ]
                        .into_iter()
                        .filter_map(|(s, d, k)| {
                            s.filter(|_| source_filter.is_none_or(|wanted| wanted.name() == k))
                                .map(|s| (s, d, k))
                        }) {
                            for &triangle in surface.clipped_candidates(domain) {
                                if let Some((polygon, size)) = clipped_polygon(triangle, domain) {
                                    eprintln!(
                                        "support audit polygon: {}",
                                        serde_json::json!({
                                            "context":self.audit,"layer":if support.inner.is_some(){"mantle"}else{"main"},"rotation":rotation.to_array(),
                                        "face":face,"iteration":iteration,"source":source,
                                            "points":polygon[..size].iter().map(|p|p.to_array()).collect::<Vec<_>>()
                                        })
                                    );
                                    count += 1;
                                }
                            }
                        }
                        eprintln!(
                            "support audit complete: {}",
                            serde_json::json!({"context":self.audit,"layer":if support.inner.is_some(){"mantle"}else{"main"},"rotation":rotation.to_array(),"face":face,"iteration":iteration,"polygons":count})
                        );
                    }
                    #[cfg(test)]
                    if let Some((normal, plane, witness, is_arm)) = rejected_plane {
                        eprintln!(
                            "infeasible face diagnostics: {}",
                            serde_json::json!({
                                "context":self.audit,"layer":if support.inner.is_some(){"mantle"}else{"main"},"rotation":rotation.to_array(),
                                "face":face,"row":row,"column":column,"iteration":iteration,
                                "source_mode":if source_filter.is_some(){"separate_source_planes"}else{"merged_plane"},"evaluated_source":source_filter.map(|s|s.name()),
                                "normal":normal.to_array(),"plane":plane,"support_point":witness.to_array(),
                                "source":is_arm.name(),"collar_deficit":best_anchor_deficit,
                                "face_reference":vertices.map(|p|p.to_array()),
                                "face_budget_endpoints":endpoints.map(|p|p.to_array()),
                                "face_axes":face.map(|i|axes[i].to_array()),"face_budgets":face.map(|i|budgets[i]),
                                "face_radial_limits":face.map(|i|support.radial_limits.and_then(|limits|limits.get(i)).copied()),
                                "collar_ceiling":collar_ceiling,"required_clearance":LAYER_GAP+THICKNESS,
                                "authored_plane_probe": authored_normal.map(|n| serde_json::json!({
                                    "normal": n.to_array(), "plane": authored_support.0 + LAYER_GAP + THICKNESS,
                                    "support_point": authored_support.1.to_array(), "source":authored_support.2.name(),
                                    "axis_admissible":face.iter().all(|&i|n.dot(axes[i])>1e-6),
                                    "predicted_heights":face.map(|i| if n.dot(axes[i])>1e-6 {
                                        Some(reference[i].y + axes[i].y * (authored_support.0 + LAYER_GAP + THICKNESS - n.dot(reference[i])).max(0.0)/n.dot(axes[i]))
                                    } else {None})
                                }))
                            })
                        );
                    }
                    return Err(RadialFitFailure {
                        row,
                        column,
                        reason: match source_filter {
                            Some(SupportSource::Inner) => INNER_COLLAR_CONFLICT,
                            Some(SupportSource::Head) => {
                                "head conflicts with bounded collar attachment"
                            }
                            Some(SupportSource::Arms) => {
                                "arm conflicts with bounded collar attachment"
                            }
                            None => "no separating plane preserves bounded collar attachment",
                        },
                        detail: [best_anchor_deficit, low, high],
                    });
                };
                Ok(FaceOutcome::Fit {
                    shifts,
                    planes: [winning_plane; 3],
                    plane_count: 1,
                })
            };
            let outcome = if support.inner.is_some() && support.head.is_some() {
                // A mantle may pass between the head and inner cloth.
                // Each source needs a separate separating plane, but all
                // planes use the SAME frozen vertex axes and swept domains.
                // Nonnegative shared maxima therefore preserve every plane.
                let mut combined = [0.0f32; 3];
                let mut planes = [None; 3];
                let mut plane_count = 0;
                for source in [
                    SupportSource::Inner,
                    SupportSource::Arms,
                    SupportSource::Head,
                ] {
                    if let FaceOutcome::Fit {
                        shifts,
                        planes: selected,
                        plane_count: count,
                    } = evaluate(work, Some(source))?
                    {
                        plane_count += count;
                        for j in 0..3 {
                            if planes[j].is_none() || shifts[j] > combined[j] {
                                planes[j] = Some(selected[j]);
                            }
                            combined[j] = combined[j].max(shifts[j]);
                        }
                    }
                }
                if plane_count == 0 {
                    FaceOutcome::Empty
                } else {
                    FaceOutcome::Fit {
                        shifts: combined,
                        planes: planes.map(Option::unwrap),
                        plane_count,
                    }
                }
            } else {
                evaluate(work, None)?
            };
            if cacheable {
                slot.cached = Some((domain_key, outcome));
            }
            outcome
        };

        Ok(outcome)
    }
}

fn furthest_point(normal: Vec3, points: &[(Vec3, SupportSource)]) -> (f32, Vec3, SupportSource) {
    let mut best = (f32::NEG_INFINITY, Vec3::ZERO, SupportSource::Inner);
    for &(point, source) in points {
        let height = normal.dot(point);
        if height > best.0 {
            best = (height, point, source);
        }
    }
    best
}

/// Prefer eight times less movement at the turnover, but only over the
/// first cloth thickness. An unlimited preference can turn a large arm
/// displacement into a spike in the neighboring row during a strike.
fn travel_cost(shifts: [f32; 3], turnover: [bool; 3]) -> f32 {
    const EDGE_WEIGHT: f32 = 8.0 * 8.0;
    shifts
        .into_iter()
        .zip(turnover)
        .map(|(shift, edge)| {
            let squared = shift * shift;
            if !edge {
                squared
            } else if shift <= THICKNESS {
                squared * EDGE_WEIGHT
            } else {
                squared + (EDGE_WEIGHT - 1.0) * THICKNESS * THICKNESS
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turnover_preference_seats_the_edge_without_trading_for_a_strike_spike() {
        let cost = |edge, shoulder| travel_cost([edge, shoulder, 0.0], [true, false, false]);
        assert!(cost(0.002, 0.01) < cost(0.005, 0.0));
        assert!(cost(0.04, 0.05) < cost(0.0, 0.24));
        assert!(cost(THICKNESS, 0.0) < cost(THICKNESS + 0.001, 0.0));
    }

    #[test]
    fn support_preserves_the_first_source_on_ties_and_accepts_one_ulp_improvements() {
        let p = Vec3::X;
        let next = Vec3::X * f32::from_bits(1.0f32.to_bits() + 1);
        let points = [
            (p, SupportSource::Arms),
            (p + Vec3::Y, SupportSource::Head),
            (next, SupportSource::Inner),
        ];
        assert_eq!(
            furthest_point(Vec3::X, &points[..2]),
            (1.0, p, SupportSource::Arms)
        );
        assert_eq!(
            furthest_point(Vec3::X, &points),
            (next.x, next, SupportSource::Inner)
        );
    }

    #[test]
    fn shared_points_keep_first_order_and_preserve_one_ulp_differences() {
        let mut seen = ProjectedPoints::default();
        let neighbor = Vec3::X * f32::from_bits(1.0f32.to_bits() + 1);
        let mut points = [Vec3::X, Vec3::X, neighbor, neighbor];
        assert_eq!(seen.keep_new(&mut points), 2);
        assert_eq!(points[..2], [Vec3::X, neighbor]);
        assert_eq!(seen.keep_new(&mut [neighbor]), 0);
        assert_eq!(ProjectedPoints::default().keep_new(&mut [neighbor]), 1);
    }

    #[test]
    fn face_slots_follow_the_emitted_grid_diagonal() {
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let id = 2 * (row * COLUMNS + column);
                let a = index(row, column);
                let b = index(row, column + 1);
                let c = index(row + 1, column);
                let d = index(row + 1, column + 1);
                assert_eq!(vertices(id), [a, b, c]);
                assert_eq!(vertices(id + 1), [b, d, c]);
            }
        }
    }
}
