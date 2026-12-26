//! Loose hair shares cached source geometry, but each wearer owns contact deformation.
//! Coordinates are explicit: hair mesh -> posed head/drape -> torso -> support.
use super::*;
mod batch;
mod chain;
use super::deformation::{ControlCurve, SupportSide, SurfaceBinding};
#[cfg(test)]
use bevy::asset::RenderAssetUsages;
use bevy::{camera::primitives::Aabb, mesh::VertexAttributeValues};

/// Distant locks still follow the same contact-aware control chains.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ContactDetail {
    Surface,
    Chains,
    /// Far silhouettes keep swept contacts with fewer relaxation passes.
    Distant,
}

/// A wearer's loose hair. Its solver state normally lives here; while a
/// background solve runs, that state is away on a worker thread, and
/// contacts or resets meanwhile wait for its return.
pub(super) struct HairRig {
    pub entity: Entity,
    state: Option<Box<HairState>>,
    away: Option<bevy::tasks::Task<Returned>>,
    contacts_while_away: Option<Vec<super::visual_contact::Cylinder>>,
    reset_while_away: bool,
    /// Seconds of motion since its last contact solve began.
    pub(super) wait: f32,
}

/// A background solve's return: the state it took, and what to write.
struct Returned {
    state: Box<HairState>,
    solved: Option<HairSolve>,
}

impl std::ops::Deref for HairRig {
    type Target = HairState;
    fn deref(&self) -> &HairState {
        self.state
            .as_deref()
            .expect("hair state is home, not away solving")
    }
}

impl std::ops::DerefMut for HairRig {
    fn deref_mut(&mut self) -> &mut HairState {
        self.state
            .as_deref_mut()
            .expect("hair state is home, not away solving")
    }
}

impl HairRig {
    pub(super) fn map_references(
        &mut self,
        entity: &impl Fn(Entity) -> Entity,
        mesh: &mut impl FnMut(&Handle<Mesh>) -> Handle<Mesh>,
    ) {
        assert!(
            self.away.is_none(),
            "only newly prepared hair can transfer worlds"
        );
        self.entity = entity(self.entity);
        for contact in &mut self
            .state
            .as_deref_mut()
            .expect("prepared hair state")
            .meshes
        {
            contact.handle = mesh(&contact.handle);
            #[cfg(test)]
            {
                contact.source = mesh(&contact.source);
            }
        }
    }
    pub(super) fn reset_presentation(&mut self) {
        match self.state.as_deref_mut() {
            Some(state) => state.reset_presentation(),
            None => self.reset_while_away = true,
        }
    }

    pub(super) fn set_contacts(&mut self, contacts: Vec<super::visual_contact::Cylinder>) {
        match self.state.as_deref_mut() {
            Some(state) => state.set_contacts(contacts),
            None => self.contacts_while_away = Some(contacts),
        }
    }

    /// Whether a background solve is running.
    pub(super) fn is_away(&self) -> bool {
        self.away.is_some()
    }

    /// Start a contact solve on a background thread, sending the state with it.
    pub(super) fn send(&mut self, frame: Affine3A, dt: f32, timing: bool, detail: ContactDetail) {
        let mut state = self.state.take().expect("one solve at a time");
        let pool = bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        self.away = Some(pool.spawn(async move {
            let solved = solve(&mut state, frame, dt, timing, detail);
            Returned { state, solved }
        }));
        self.wait = 0.0;
    }

    /// Take back a finished background solve, if there is one: its state
    /// comes home and its result is returned for writing. With `block`,
    /// waits for a running solve to finish.
    pub(super) fn receive(&mut self, block: bool) -> Option<Option<HairSolve>> {
        let returned = if block {
            bevy::tasks::block_on(self.away.take()?)
        } else {
            let returned = bevy::tasks::block_on(bevy::tasks::futures_lite::future::poll_once(
                self.away.as_mut()?,
            ))?;
            self.away = None;
            returned
        };
        let mut state = returned.state;
        if let Some(contacts) = self.contacts_while_away.take() {
            state.set_contacts(contacts);
        }
        let reset = std::mem::take(&mut self.reset_while_away);
        if reset {
            state.reset_presentation();
        }
        self.state = Some(state);
        // The returned state is reusable, but mesh writes from before a
        // presentation reset must not overwrite the newly entered scene.
        Some(if reset { None } else { returned.solved })
    }
}

/// What a contact solve works on, owned so it can travel to a worker.
pub(super) struct HairState {
    meshes: Vec<ContactMesh>,
    support: super::visual_contact::Scene,
    scale: Vec3,
    controls: Vec<ControlCurve>,
    radii: Vec<Vec<f32>>,
    last_frame: Option<(Affine3A, ContactDetail)>,
    settled: bool,
    rest_frame: Option<Affine3A>,
    fitted: Vec<Vec<Vec3>>,
    fitted_rest: Vec<Vec<Vec3>>,
}
impl HairState {
    /// Hair stays attached to the head between fits. Limit only the extra
    /// drape deformation during slow idle poses. Compare to the last solve
    /// so small movements accumulate and a sudden head toss breaks the hold.
    pub(super) fn defer_idle(&self, frame: Affine3A, detail: ContactDetail, wait: f32) -> bool {
        // For small silhouettes allow a small breathing bob and about
        // two degrees of head sway before refitting the loose ends.
        let (interval, translation, rotation): (f32, f32, f32) = match detail {
            ContactDetail::Surface => return false,
            ContactDetail::Chains => (1.0 / 8.0, 0.004, 0.02),
            ContactDetail::Distant => (0.5, 0.008, 0.035),
        };
        let Some((last, previous)) = self.last_frame else {
            return false;
        };
        previous == detail
            && wait < interval
            && last.translation.distance_squared(frame.translation) < translation.powi(2)
            && (0..3).all(|axis| {
                let old = last.matrix3.col(axis);
                old.distance_squared(frame.matrix3.col(axis))
                    < rotation.powi(2) * old.length_squared()
            })
    }

    pub(super) fn reset_presentation(&mut self) {
        self.last_frame = None;
        self.settled = false;
        self.rest_frame = None;
        self.fitted.clear();
        self.fitted_rest.clear();
    }

    pub(super) fn set_contacts(&mut self, contacts: Vec<super::visual_contact::Cylinder>) {
        if self.support.set_pose(contacts) {
            // Refit on the next solve while retaining the last head pose
            // for the background scheduler.
            self.settled = false;
        }
    }
}

// Attachment ownership comes from the same authored controls as deformation.
// Smooth the interpolated free weight without consulting wearer position/height.
fn attachment_influence(authored: f32) -> f32 {
    let t = authored.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn skin_attachment(rest: Vec3, deformed: Vec3, influence: f32) -> Vec3 {
    rest.lerp(deformed, influence)
}

#[cfg(test)]
mod attachment_tests {
    use super::*;
    #[test]
    fn authored_attachment_ownership_does_not_change_with_body_height() {
        for height in [0.4, 0.7, 1.2] {
            let curve = ControlCurve {
                points: (0..4)
                    .map(|i| (Vec3::new(0.1, height - i as f32 * 0.1, 0.0), 0.02))
                    .collect(),
                attached: vec![true, true, false, false],
                support_side: None,
            };
            assert_eq!(
                attachment_influence(curve.mobility(0, 0.5)),
                0.0,
                "an authored attachment became free at height {height}"
            );
            assert_eq!(
                attachment_influence(curve.mobility(2, 0.5)),
                1.0,
                "authored free hair became pinned at height {height}"
            );
        }
    }
    #[test]
    fn neighboring_surface_points_stay_continuous_at_scalp_boundary() {
        let upper = Vec3::new(0.1, 0.7, 0.1);
        let end = upper - Vec3::Y * 0.1;
        let t = 0.00002;
        let lower = upper.lerp(end, t);
        let curve = ControlCurve {
            points: vec![(upper, 0.02), (end, 0.02)],
            attached: vec![true, false],
            support_side: None,
        };
        let weight = |t| SurfaceBinding::single(t).evaluate_scalar(|&t| curve.mobility(0, t));
        let displacement = Vec3::new(0.12, -0.03, 0.08);
        let a = skin_attachment(
            upper,
            upper + displacement,
            attachment_influence(weight(0.0)),
        );
        let b = skin_attachment(lower, lower + displacement, attachment_influence(weight(t)));
        assert_eq!(a, upper, "scalp must remain exact");
        assert!(
            a.distance(b) < 0.00001,
            "attachment tears by {}",
            a.distance(b)
        );
    }
    #[test]
    fn attachment_retains_exact_scalp_and_free_fall() {
        assert_eq!(attachment_influence(0.0), 0.0);
        assert_eq!(attachment_influence(1.0), 1.0);
        let rest = Vec3::ONE;
        let target = Vec3::ZERO;
        assert_eq!(skin_attachment(rest, target, 0.0), rest);
        assert_eq!(skin_attachment(rest, target, 1.0), target);
    }
}

struct ContactMesh {
    #[cfg(test)]
    source: Handle<Mesh>,
    handle: Handle<Mesh>,
    deforming: bool,
    rest: Vec<Vec3>,
    bindings: Vec<SurfaceBinding<(usize, usize, f32)>>,
    #[cfg(test)]
    triangles: Vec<[usize; 3]>,
    face_contacts: Vec<FaceContact>,
    edges: Vec<[usize; 2]>,
    influence: Vec<f32>,
}
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    at: Transform,
    scale: Vec3,
    models: &[Model],
    support: crate::sdf::Sculpt,
    head: Affine3A,
    curves: &[ControlCurve],
    contacts: Vec<super::visual_contact::Cylinder>,
) -> HairRig {
    let entity = commands.spawn((at, Visibility::default())).id();
    commands.entity(parent).add_child(entity);
    for curve in curves {
        assert!(curve.points.len() >= 2);
        assert_eq!(curve.points.len(), curve.attached.len());
    }
    let frame = head * at.compute_affine();
    let mut hair = HairState {
        meshes: Vec::new(),
        support: super::visual_contact::Scene::new(support, contacts),
        scale,
        controls: curves.to_vec(),
        radii: curves
            .iter()
            .map(|curve| lock_radii(curve, scale, frame))
            .collect(),
        last_frame: None,
        settled: false,
        rest_frame: None,
        fitted: Vec::new(),
        fitted_rest: Vec::new(),
    };
    assert_eq!(
        models.len(),
        curves.len(),
        "each rendered lock owns one control curve"
    );
    for (curve, source, material) in models.iter().enumerate().flat_map(|(curve, model)| {
        model
            .parts
            .iter()
            .map(move |part| (curve, &part.mesh, &part.material))
    }) {
        // Never mutate the library mesh. Only deforming components need private
        // storage; fully attached components can stay shared under their joint.
        let mesh = retained_mesh(meshes, source);
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let rest: Vec<Vec3> = points.iter().map(|p| Vec3::from_array(*p)).collect();
        let bindings: Vec<_> = rest
            .iter()
            .map(|p| {
                // Ownership is authored by the component, never selected among
                // neighboring locks by proximity. Segment coordinates are bound
                // once in the immutable source frame.
                let (segment, t, _) = curves[curve]
                    .points
                    .windows(2)
                    .enumerate()
                    .map(|(segment, pair)| {
                        let a = pair[0].0;
                        let b = pair[1].0;
                        let t = ((*p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                        (segment, t, p.distance_squared(a.lerp(b, t)))
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                    .expect("lock segments");
                SurfaceBinding::single((curve, segment, t))
            })
            .collect();
        // Keep scalp/crown attachment vertices fixed; contact belongs to the fall.
        let influence: Vec<f32> = bindings
            .iter()
            .map(|binding| {
                attachment_influence(
                    binding
                        .evaluate_scalar(|&(curve, segment, t)| curves[curve].mobility(segment, t)),
                )
            })
            .collect();
        let indices: Vec<_> = mesh.indices().expect("hair topology").iter().collect();
        let triangles = indices.as_chunks::<3>().0.to_vec();
        let edges = triangles
            .iter()
            .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
            .map(|mut e| {
                e.sort_unstable();
                e
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let face_contacts = FaceContact::prepare(&triangles, &influence);
        let deforming = influence.iter().any(|&weight| weight > 0.0);
        let handle = if deforming {
            let mut private = mesh.clone();
            super::geometry::capture_rest_positions(&mut private);
            meshes.add(private)
        } else {
            source.clone()
        };
        let child = commands
            .spawn((
                Mesh3d(handle.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(scale),
                Visibility::default(),
                Aabb {
                    center: bevy::math::Vec3A::ZERO,
                    half_extents: bevy::math::Vec3A::splat(1.5),
                },
                crate::picking::LooseBounds,
            ))
            .id();
        commands.entity(entity).add_child(child);
        hair.meshes.push(ContactMesh {
            #[cfg(test)]
            source: source.clone(),
            handle,
            deforming,
            rest,
            bindings,
            #[cfg(test)]
            triangles,
            face_contacts,
            edges,
            influence,
        });
    }
    let mut hair = HairRig {
        entity,
        state: Some(Box::new(hair)),
        away: None,
        contacts_while_away: None,
        reset_while_away: false,
        wait: 0.0,
    };
    place(&mut hair, frame, 0.0, meshes);
    hair
}

pub(super) fn place(hair: &mut HairRig, frame: Affine3A, dt: f32, meshes: &mut Assets<Mesh>) {
    place_group(std::iter::once((hair, frame)), dt, meshes, None);
}

fn record_stage(
    profile: &mut Option<&mut [std::time::Duration; 4]>,
    stage: usize,
    started: Option<std::time::Instant>,
) {
    if let (Some(profile), Some(started)) = (profile.as_deref_mut(), started) {
        profile[stage] += started.elapsed();
    }
}

/// Each wearer owns its contact history. Fit those histories together,
/// join before drawing, then update shared mesh assets in input order.
/// Stage timings count work across wearers, while the caller times the frame.
pub(super) fn place_group<'a>(
    wearers: impl ExactSizeIterator<Item = (&'a mut HairRig, Affine3A)>,
    dt: f32,
    meshes: &mut Assets<Mesh>,
    mut profile: Option<&mut [std::time::Duration; 4]>,
) {
    let timing = profile.is_some();
    let mut jobs = wearers.map(|(hair, frame)| {
        if let Some(Some(earlier)) = hair.receive(true) {
            apply(earlier, meshes, ContactDetail::Surface);
        }
        (hair, frame)
    });
    // Construction and single-character reviews need no tasks or result list.
    if jobs.len() <= 1 {
        if let Some((hair, frame)) = jobs.next() {
            if let Some(solved) = solve(hair, frame, dt, timing, ContactDetail::Surface) {
                publish_surface(solved, meshes, &mut profile);
            }
        }
        return;
    }
    let pool = bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let results = pool.scope(|scope| {
        for (hair, frame) in jobs {
            scope.spawn(async move { solve(hair, frame, dt, timing, ContactDetail::Surface) });
        }
    });
    for solved in results.into_iter().flatten() {
        publish_surface(solved, meshes, &mut profile);
    }
}

fn publish_surface(
    solved: HairSolve,
    meshes: &mut Assets<Mesh>,
    profile: &mut Option<&mut [std::time::Duration; 4]>,
) {
    if let Some(profile) = profile.as_deref_mut() {
        for (total, stage) in profile.iter_mut().zip(solved.stages) {
            *total += stage;
        }
    }
    let started = profile.as_ref().map(|_| std::time::Instant::now());
    apply(solved, meshes, ContactDetail::Surface);
    record_stage(profile, 3, started);
}

/// One contact solve's result: the new positions of each deforming hair
/// mesh, and the time its stages took when asked.
pub(super) struct HairSolve {
    pub(super) detail: ContactDetail,
    scale: Vec3,
    writes: Vec<(Handle<Mesh>, Vec<[f32; 3]>)>,
    stages: [std::time::Duration; 4],
}

impl HairSolve {
    pub(super) fn stages(&self) -> [std::time::Duration; 4] {
        self.stages
    }
}

/// Keep simulation advancing even when a distant lock can retain its mesh.
/// A job can finish after the wearer approaches or enters the portrait.
pub(super) fn apply(solved: HairSolve, meshes: &mut Assets<Mesh>, current: ContactDetail) -> u64 {
    let can_reuse = solved.detail == current && current != ContactDetail::Surface;
    let mut reused = 0;
    // A live batch stores locks in solver order. Compare each lock with
    // its own last published slice, then recompute shading once per batch.
    for batch in solved.writes.chunk_by(|a, b| a.0 == b.0) {
        let Some(mut mesh) = meshes.get_mut(&batch[0].0) else {
            continue;
        };
        let mut offset = 0;
        let mut changed = false;
        for (_, points) in batch {
            let range = offset..offset + points.len();
            offset = range.end;
            if can_reuse {
                use super::animation::publication::{points_within_tolerance, DISTANT_TOLERANCE};
                let current = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                if points_within_tolerance(
                    &current[range.clone()],
                    solved.scale,
                    points,
                    DISTANT_TOLERANCE,
                ) {
                    reused += 1;
                    continue;
                }
            }
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            else {
                unreachable!("hair vertex positions")
            };
            positions[range].copy_from_slice(points);
            changed = true;
        }
        debug_assert_eq!(offset, mesh.count_vertices());
        if changed {
            mesh.compute_area_weighted_normals();
        }
    }
    reused
}

/// A lock flattens where it crosses the shoulder. Use its resting height
/// so nodding cannot change its thickness. Keep the lower fall off the chest.
fn lock_radii(curve: &ControlCurve, scale: Vec3, rest: Affine3A) -> Vec<f32> {
    let thickness = scale.max_element() / anatomy::HIP_SCALE.min_element();
    curve
        .points
        .iter()
        .map(|&(point, radius)| {
            let y = rest.transform_point3(point * scale).y / anatomy::HIP_SCALE.y;
            let below = ((0.54 - y) / 0.15).clamp(0.0, 1.0);
            let radius = radius * thickness;
            radius * (0.70 + 0.30 * below) + 0.010 * below
        })
        .collect()
}

/// Ease the conservative arm proxy at shoulder height. Let the lock
/// settle slightly into the sleeve without losing the torso surface.
fn hair_distance(support: &super::visual_contact::Scene, p: Vec3) -> f32 {
    let allowance = ((p.y - 0.50) * 0.75).clamp(0.0, 0.035);
    support.distance_with_inset(p, allowance)
}

fn drape_rest(
    curve: &ControlCurve,
    points: &[Vec3],
    radii: &[f32],
    support: &crate::sdf::Sculpt,
) -> Vec<Vec3> {
    super::deformation::fit_surface_controls(
        points,
        radii,
        &curve.attached,
        curve.support_side,
        |p, side, clearance| {
            // Above the collar the fall still follows the cheek. A horizontal
            // cast against the neck would force the locks apart at the jaw.
            if side == SupportSide::Front && p.y > 0.48 {
                return None;
            }
            geometry::torso_surface_hit_offset(
                support,
                p.x,
                p.y,
                side == SupportSide::Front,
                clearance,
            )
        },
    )
}

/// Ease sideways kinks in the initial fall before storing segment lengths.
/// Keep the roots and tips, and let contact settle the adjusted centerline.
fn fit_lock(
    curve: &ControlCurve,
    rest: &[Vec3],
    radii: &[f32],
    distance: impl Fn(Vec3) -> f32,
) -> Vec<Vec3> {
    let mut fitted = chain::fit(rest, radii, &curve.attached, &distance);
    if curve.support_side == Some(SupportSide::Front) {
        for _ in 0..2 {
            let mut left = fitted[0];
            for i in 1..fitted.len() - 1 {
                let point = fitted[i];
                if !curve.attached[i] {
                    let middle = (left + fitted[i + 1]) * 0.5;
                    fitted[i].x = point.x * 0.25 + middle.x * 0.75;
                }
                left = point;
            }
        }
        return chain::fit(&fitted, radii, &curve.attached, distance);
    }
    fitted
}

/// Fit the hair to its head `frame` and body contacts, without touching any
/// asset, so solves for many wearers can run side by side. None when there
/// is nothing new to show: a paused clock, or a still and settled head.
pub(super) fn solve(
    hair: &mut HairState,
    frame: Affine3A,
    dt: f32,
    timing: bool,
    detail: ContactDetail,
) -> Option<HairSolve> {
    // Keep a full initial fit for construction and resets at every distance.
    let detail = if hair.rest_frame.is_none() {
        ContactDetail::Surface
    } else {
        detail
    };
    assert!(dt.is_finite() && dt >= 0.0);
    // Construction fits once even at zero time. Existing presentation state
    // must hold while capture readback or an explicit pause stops the clock.
    if (dt == 0.0 && hair.rest_frame.is_some())
        || (hair.last_frame == Some((frame, detail)) && hair.settled)
    {
        return None;
    }
    let mut stages = [std::time::Duration::ZERO; 4];
    let mut writes = Vec::new();
    let mut profile = timing.then_some(&mut stages);
    let started = profile.as_ref().map(|_| std::time::Instant::now());
    let inverse = frame.inverse();
    let controls: Vec<Vec<Vec3>> = hair
        .controls
        .iter()
        .map(|curve| {
            curve
                .points
                .iter()
                .map(|(p, _)| frame.transform_point3(*p * hair.scale) / anatomy::HIP_SCALE)
                .collect()
        })
        .collect();
    let movement = hair.rest_frame.map(|previous| frame * previous.inverse());
    let fitted: Vec<_> = hair
        .controls
        .iter()
        .zip(&controls)
        .enumerate()
        .map(|(index, (source, targets))| {
            let pinned = &source.attached;
            let radii = &hair.radii[index];
            let distance = |p| hair_distance(&hair.support, p);
            if let (Some(movement), Some(points), Some(rest)) = (
                movement,
                hair.fitted.get(index),
                hair.fitted_rest.get(index),
            ) {
                // Rest and history live in torso support space. Only socket
                // targets follow head rotation; free history is never carried
                // through a rigid head transform before the contact solve.
                let posed: Vec<_> = rest
                    .iter()
                    .map(|p| {
                        movement.transform_point3(*p * anatomy::HIP_SCALE) / anatomy::HIP_SCALE
                    })
                    .collect();
                let target = super::deformation::hanging_targets(rest, &posed, pinned);
                if detail == ContactDetail::Distant {
                    chain::advance::<{ chain::DISTANT }>(
                        points, &target, rest, dt, radii, pinned, distance,
                    )
                } else {
                    chain::advance::<{ chain::MOTION }>(
                        points, &target, rest, dt, radii, pinned, distance,
                    )
                }
            } else {
                let rest = drape_rest(source, targets, radii, &hair.support);
                fit_lock(source, &rest, radii, distance)
            }
        })
        .collect();
    let deformers: Vec<_> = controls
        .iter()
        .zip(&fitted)
        .map(|(source, target)| chain::Deformer::new(source, target))
        .collect();
    record_stage(&mut profile, 0, started);
    for part in &hair.meshes {
        if !part.deforming {
            // The entity's joint transform already moves this rigid geometry.
            // Leave cached positions/normals untouched, including on first fit.
            continue;
        }
        let started = profile.as_ref().map(|_| std::time::Instant::now());
        let mut points = Vec::with_capacity(part.rest.len());
        for (index, rest) in part.rest.iter().enumerate() {
            let mut at = frame.transform_point3(*rest * hair.scale);
            if part.influence[index] > 0.0 {
                let deformed = part.bindings[index].evaluate(|&(curve, segment, t)| {
                    deformers[curve].point(at / anatomy::HIP_SCALE, segment, t)
                });
                at = skin_attachment(at / anatomy::HIP_SCALE, deformed, part.influence[index])
                    * anatomy::HIP_SCALE;
            }
            points.push(at / anatomy::HIP_SCALE);
        }
        record_stage(&mut profile, 1, started);
        let started = profile.as_ref().map(|_| std::time::Instant::now());
        if detail == ContactDetail::Surface {
            let rest_points: Vec<_> = part
                .rest
                .iter()
                .map(|p| frame.transform_point3(*p * hair.scale) / anatomy::HIP_SCALE)
                .collect();
            let edges: Vec<_> = part
                .edges
                .iter()
                .map(|&[a, b]| (a, b, rest_points[a].distance(rest_points[b])))
                .collect();
            constrain_faces(
                &mut points,
                &part.face_contacts,
                &edges,
                &part.influence,
                &|p| hair_distance(&hair.support, p),
            );
            record_stage(&mut profile, 2, started);
        }
        let started = profile.as_ref().map(|_| std::time::Instant::now());
        let points: Vec<_> = points
            .into_iter()
            .map(|p| (inverse.transform_point3(p * anatomy::HIP_SCALE) / hair.scale).to_array())
            .collect();
        writes.push((part.handle.clone(), points));
        record_stage(&mut profile, 3, started);
    }
    // A stationary attachment is not enough to cache a still-recovering chain.
    // This tolerance is in normalized torso space, independent of wearer scale.
    hair.settled = fitted.len() == hair.fitted.len()
        && fitted.iter().zip(&hair.fitted).all(|(now, before)| {
            now.len() == before.len()
                && now
                    .iter()
                    .zip(before)
                    .all(|(a, b)| a.distance_squared(*b) <= 1e-12)
        });
    hair.last_frame = Some((frame, detail));
    if hair.rest_frame.is_none() {
        hair.rest_frame = Some(frame);
        hair.fitted_rest = fitted.clone();
    }
    hair.fitted = fitted;
    Some(HairSolve {
        scale: hair.scale,
        writes,
        stages,
        detail,
    })
}

const FACE_SAMPLES: [[f32; 3]; 4] = [
    [1.0 / 3.0; 3],
    [0.5, 0.5, 0.0],
    [0.0, 0.5, 0.5],
    [0.5, 0.0, 0.5],
];

/// Contact mobility is fixed by authored attachment ownership, not pose.
/// Retain only faces with movable samples, in the original traversal order.
struct FaceContact {
    triangle: [usize; 3],
    active: u8,
}
impl FaceContact {
    fn prepare(triangles: &[[usize; 3]], influence: &[f32]) -> Vec<Self> {
        triangles
            .iter()
            .filter_map(|&triangle| {
                let mut active = 0;
                for (i, weights) in FACE_SAMPLES.into_iter().enumerate() {
                    if sample_mobility(triangle, weights, influence) >= 1e-6 {
                        active |= 1 << i;
                    }
                }
                (active != 0).then_some(Self { triangle, active })
            })
            .collect()
    }
}
fn sample_mobility(triangle: [usize; 3], weights: [f32; 3], influence: &[f32]) -> f32 {
    (0..3)
        .map(|i| weights[i] * weights[i] * influence[triangle[i]])
        .sum()
}

/// Resolve face/edge contact on shared vertices after the lock-volume fit.
/// Samples use barycentric weights; fixed attachment vertices have zero mobility.
fn constrain_faces(
    points: &mut [Vec3],
    contacts: &[FaceContact],
    edges: &[(usize, usize, f32)],
    influence: &[f32],
    distance: &impl Fn(Vec3) -> f32,
) {
    // Field values are keyed by the exact bits of the sample position. Edge
    // midpoints shared by neighbouring faces are queried once, and later
    // passes requery only samples that contact or stretching moved.
    let mut known: std::collections::HashMap<[u32; 3], f32> =
        std::collections::HashMap::with_capacity(contacts.len() * 3);
    for _ in 0..24 {
        let mut corrected = false;
        // Edge relaxation is cheap relative to support queries. Diffuse the
        // displacement through the mesh before the next collision sweep.
        for _ in 0..8 {
            let stretched = limit_stretch(points, edges, influence, distance);
            corrected |= stretched;
            // With unchanged points and a stable contact field, another
            // identical sweep cannot improve the result. Keep the complete
            // first sweep, then continue with face contact as usual.
            if !stretched {
                break;
            }
        }
        for contact in contacts {
            let tri = contact.triangle;
            for (sample, weights) in FACE_SAMPLES.into_iter().enumerate() {
                if contact.active & (1 << sample) == 0 {
                    continue;
                }
                let p = points[tri[0]] * weights[0]
                    + points[tri[1]] * weights[1]
                    + points[tri[2]] * weights[2];
                if !(0.04..0.60).contains(&p.y) {
                    continue;
                }
                let gap = *known
                    .entry(p.to_array().map(f32::to_bits))
                    .or_insert_with(|| distance(p));
                if gap >= 0.006 {
                    continue;
                }
                let mobility = sample_mobility(tri, weights, influence);
                let e = 0.001;
                let gradient = Vec3::new(
                    distance(p + Vec3::X * e) - distance(p - Vec3::X * e),
                    distance(p + Vec3::Y * e) - distance(p - Vec3::Y * e),
                    distance(p + Vec3::Z * e) - distance(p - Vec3::Z * e),
                )
                .normalize_or_zero();
                let correction = gradient * (0.006 - gap).min(0.03);
                for i in 0..3 {
                    if influence[tri[i]] > 0.0 {
                        points[tri[i]] += correction * (weights[i] * influence[tri[i]] / mobility);
                    }
                }
                corrected = true;
            }
        }
        // Contact updates shared vertices after the initial length sweep. Finish
        // each iteration by distributing that displacement through the edges;
        // otherwise the final collision sample leaves an unchecked stretch.
        for _ in 0..64 {
            let stretched = limit_stretch(points, edges, influence, distance);
            corrected |= stretched;
            if !stretched {
                break;
            }
        }
        if !corrected {
            break;
        }
    }
}

/// A unilateral stretch constraint: contact may bend a lock, but should not
/// turn a few source faces into a wide sheet. Shared edges spread displacement.
fn limit_stretch(
    points: &mut [Vec3],
    edges: &[(usize, usize, f32)],
    influence: &[f32],
    distance: &impl Fn(Vec3) -> f32,
) -> bool {
    let mut changed = false;
    for &(a, b, rest) in edges {
        let delta = points[b] - points[a];
        let length = delta.length();
        let excess = length - (rest * 1.5 + 0.002);
        let mobility = influence[a] + influence[b];
        if excess <= 0.0001 || mobility == 0.0 {
            continue;
        }
        let direction = delta / length;
        let slide = |p: Vec3, desired: Vec3| {
            if distance(p) >= 0.008 {
                return desired;
            }
            let e = 0.001;
            let normal = Vec3::new(
                distance(p + Vec3::X * e) - distance(p - Vec3::X * e),
                distance(p + Vec3::Y * e) - distance(p - Vec3::Y * e),
                distance(p + Vec3::Z * e) - distance(p - Vec3::Z * e),
            )
            .normalize_or_zero();
            desired - normal * desired.dot(normal).min(0.0)
        };
        let da = if influence[a] > 0.0 {
            slide(points[a], direction) * influence[a]
        } else {
            Vec3::ZERO
        };
        let db = if influence[b] > 0.0 {
            slide(points[b], -direction) * influence[b]
        } else {
            Vec3::ZERO
        };
        let weight = da.dot(direction) - db.dot(direction);
        if weight < 1e-5 {
            continue;
        }
        let shift = (excess / weight).min(0.01);
        points[a] += da * shift;
        points[b] += db * shift;
        changed = true;
    }
    changed
}

/// Immutable cached geometry; animated instances intentionally have other handles.
#[cfg(test)]
pub(super) fn source_meshes(hair: &HairRig) -> Vec<AssetId<Mesh>> {
    hair.meshes.iter().map(|part| part.source.id()).collect()
}

#[cfg(test)]
pub(super) fn attachment_witnesses(hair: &HairRig) -> (Vec<bool>, Vec3) {
    let crown = hair
        .controls
        .iter()
        .map(|curve| curve.points[0].0)
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("hair roots")
        * hair.scale;
    (
        hair.meshes
            .iter()
            .rev()
            .flat_map(|part| part.influence.iter().map(|w| *w == 0.0))
            .collect(),
        crown,
    )
}

// Match the depth-first scene helper: children are pushed in insertion order
// and popped in reverse, while vertices within each mesh retain their order.
#[cfg(test)]
pub(super) fn authored_points(hair: &HairRig) -> Vec<Vec3> {
    hair.meshes
        .iter()
        .rev()
        .flat_map(|part| part.rest.iter().map(|p| *p * hair.scale))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn long_haired_woman() -> Look {
        Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        )
        .dressed(Wardrobe::Leotard)
    }

    fn positions(hair: &HairRig, meshes: &Assets<Mesh>) -> Vec<Vec<[f32; 3]>> {
        hair.meshes
            .iter()
            .filter(|part| part.deforming)
            .map(|part| {
                match meshes
                    .get(&part.handle)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                {
                    Some(VertexAttributeValues::Float32x3(points)) => points.clone(),
                    _ => panic!("hair positions"),
                }
            })
            .collect()
    }

    #[test]
    #[ignore = "local CPU diagnostic, not a CI performance threshold"]
    fn profile_long_lock_surface_work() {
        use std::hash::{Hash, Hasher};
        for (model, build) in [
            (CreatureModel::Phantom, 0),
            (CreatureModel::Phantom, 1),
            (CreatureModel::Phantom, 2),
            (CreatureModel::Human, 1),
        ] {
            let look = if model == CreatureModel::Human {
                long_haired_woman()
            } else {
                Look::preview_adjusted(model, 42, |v| {
                    v.woman = true;
                    v.build = build;
                    v.hair = 2;
                })
            };
            let (_, mut rig, _, mut meshes) = super::super::rogue_tests::spawn_one(&look);
            let hair = rig.hair.as_mut().expect("loose hair");
            let frame = hair.rest_frame.unwrap();
            let mut stage_samples = Vec::new();
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            let mut triangles = 0;
            let mut pinned = 0;
            for part in hair.meshes.iter().filter(|p| p.deforming) {
                triangles += part.triangles.len();
                pinned += part
                    .triangles
                    .iter()
                    .filter(|t| t.iter().all(|&i| part.influence[i] == 0.0))
                    .count();
            }
            for step in 0..30 {
                let pose = frame * Affine3A::from_rotation_x(0.15 * (step as f32 * 0.28).sin());
                let solved = solve(hair, pose, 0.02, true, ContactDetail::Surface).unwrap();
                stage_samples.push(solved.stages().map(|stage| stage.as_secs_f64() * 1000.0));
                for (_, points) in &solved.writes {
                    for point in points {
                        point.map(f32::to_bits).hash(&mut hash);
                    }
                }
                apply(solved, &mut meshes, ContactDetail::Surface);
            }
            let averages: [f64; 4] = std::array::from_fn(|i| {
                stage_samples.iter().map(|s| s[i]).sum::<f64>() / stage_samples.len() as f64
            });
            eprintln!("profile {model:?} build={build} triangles={triangles} pinned={pinned} stages_ms={averages:?} fingerprint={:016x}", hash.finish());
        }
    }

    #[test]
    fn deformed_normals_follow_fine_locks_and_caps() {
        let (_, mut rig, _, mut meshes) =
            super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().unwrap();
        let frame = hair.rest_frame.unwrap() * Affine3A::from_rotation_x(0.2);
        let solved = solve(hair, frame, 0.06, false, ContactDetail::Surface).unwrap();
        let handles: Vec<_> = solved
            .writes
            .iter()
            .map(|(handle, _)| handle.clone())
            .collect();
        assert_eq!(apply(solved, &mut meshes, ContactDetail::Surface), 0);
        super::super::animation::publication::assert_deformed_normals(
            handles.iter().map(|handle| meshes.get(handle).unwrap()),
        );
    }

    #[test]
    fn mid_range_hair_avoids_uploads_until_a_lock_visibly_moves() {
        check_accumulated_motion(ContactDetail::Chains);
    }

    #[test]
    fn distant_locks_accumulate_small_changes_against_each_published_mesh() {
        check_accumulated_motion(ContactDetail::Distant);
    }

    fn check_accumulated_motion(detail: ContactDetail) {
        let (_, mut rig, _, mut meshes) =
            super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().unwrap();
        let initial = positions(hair, &meshes);
        assert!(initial.len() > 1);
        let frame = hair.rest_frame.unwrap();
        for (step, displacement) in [0.002, 0.004].into_iter().enumerate() {
            let pose = frame * Affine3A::from_rotation_x(0.1 + step as f32 * 0.1);
            let mut solved = solve(hair, pose, 0.06, false, detail).unwrap();
            for (i, (_, points)) in solved.writes.iter_mut().enumerate() {
                points.clone_from(&initial[i]);
                // A single moving vertex must suffice to publish this lock.
                let offset = if i == 0 { displacement } else { 0.001 };
                points[0][0] += offset / hair.scale.x;
            }
            let expected = solved.writes[0].1.clone();
            let reused = apply(solved, &mut meshes, detail);
            assert_eq!(reused as usize, initial.len() - step);
            let actual = positions(hair, &meshes);
            assert!(
                actual[1..] == initial[1..],
                "independent locks were rewritten"
            );
            if step == 0 {
                assert!(actual[0] == initial[0], "subpixel motion forced an upload");
            } else {
                assert!(actual[0] == expected, "small movements did not accumulate");
            }
        }
    }

    #[test]
    fn close_views_and_full_solves_never_retain_distant_lock_positions() {
        let (_, mut rig, _, mut meshes) =
            super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().unwrap();
        let frame = hair.rest_frame.unwrap();
        use ContactDetail::*;
        for (index, (sent, current)) in [
            (Distant, Surface),
            (Distant, Chains),
            (Surface, Distant),
            (Chains, Distant),
        ]
        .into_iter()
        .enumerate()
        {
            let pose = frame * Affine3A::from_rotation_x(0.05 * (index + 1) as f32);
            let mut solved = solve(hair, pose, 0.06, false, sent).unwrap();
            let mut expected = positions(hair, &meshes);
            for ((_, points), target) in solved.writes.iter_mut().zip(&mut expected) {
                target[0][0] += 0.0001;
                points.clone_from(target);
            }
            assert_eq!(apply(solved, &mut meshes, current), 0);
            assert!(positions(hair, &meshes) == expected);
        }
    }

    #[test]
    fn idle_pacing_yields_to_motion_detail_changes_and_resets() {
        let (_, mut rig, _, _) = super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().unwrap();
        let frame = hair.rest_frame.unwrap();
        let detail = ContactDetail::Chains;
        assert!(!hair.defer_idle(frame, detail, 0.01));
        solve(hair, frame, 0.02, false, detail).unwrap();
        assert!(hair.defer_idle(frame, detail, 0.01));
        assert!(!hair.defer_idle(frame, detail, 0.125));
        assert!(!hair.defer_idle(frame, ContactDetail::Distant, 0.01));
        assert!(!hair.defer_idle(frame, ContactDetail::Surface, 0.01));
        assert!(!hair.defer_idle(frame * Affine3A::from_rotation_y(0.05), detail, 0.01));
        let mut shifted = frame;
        shifted.translation.x += 0.01;
        assert!(!hair.defer_idle(shifted, detail, 0.01));
        hair.reset_presentation();
        assert!(!hair.defer_idle(frame, detail, 0.01));
    }

    #[test]
    fn distant_idle_hair_holds_small_motion_but_refreshes_before_drift() {
        let (_, mut rig, _, _) = super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().unwrap();
        let frame = hair.rest_frame.unwrap();
        let detail = ContactDetail::Distant;
        solve(hair, frame, 0.02, false, detail).unwrap();
        let mut idle = frame;
        idle.translation.y += 0.006;
        idle *= Affine3A::from_rotation_y(0.03);
        assert!(hair.defer_idle(idle, detail, 0.4));
        assert!(!hair.defer_idle(idle, detail, 0.5));
        idle.translation.y += 0.004;
        assert!(!hair.defer_idle(idle, detail, 0.02));
        assert!(!hair.defer_idle(frame * Affine3A::from_rotation_y(0.04), detail, 0.02));
        assert!(!hair.defer_idle(frame, ContactDetail::Chains, 0.02));
        assert!(!hair.defer_idle(frame, ContactDetail::Surface, 0.02));
    }

    #[test]
    fn held_idle_locks_track_every_frame_of_a_slow_head_turn() {
        use ContactDetail::{Chains, Distant};
        // Check the small-screen transition against the previous eight-pass
        // path as well as measuring deferral at each fixed level of detail.
        for (reference_detail, detail) in [(Chains, Chains), (Distant, Distant), (Chains, Distant)]
        {
            let look = long_haired_woman();
            let (_, mut a, _, mut exact_meshes) = super::super::rogue_tests::spawn_one(&look);
            let (_, mut b, _, mut held_meshes) = super::super::rogue_tests::spawn_one(&look);
            let exact = a.hair.as_mut().unwrap();
            let held = b.hair.as_mut().unwrap();
            let rest = exact.rest_frame.unwrap();
            let dt = 0.025;
            let mut skipped = 0;
            let mut worst = 0.0_f32;
            for i in 1..=20 {
                let t = i as f32 * dt;
                let yaw = 0.3 * (0.37 * t).sin() + 0.2 * (0.13 * t).sin();
                let frame = rest
                    * Affine3A::from_rotation_y(yaw)
                    * Affine3A::from_rotation_x(0.012 * (1.3 * t).sin());
                apply(
                    solve(exact, frame, dt, false, reference_detail).unwrap(),
                    &mut exact_meshes,
                    reference_detail,
                );
                held.wait += dt;
                if held.defer_idle(frame, detail, held.wait) {
                    skipped += 1;
                } else {
                    let step = held.wait;
                    apply(
                        solve(held, frame, step, false, detail).unwrap(),
                        &mut held_meshes,
                        detail,
                    );
                    held.wait = 0.0;
                }
                let reference = positions(exact, &exact_meshes);
                let actual = positions(held, &held_meshes);
                for (a, b) in reference.iter().flatten().zip(actual.iter().flatten()) {
                    let offset = (Vec3::from_array(*a) - Vec3::from_array(*b)) * held.scale;
                    worst = worst.max(offset.length());
                }
            }
            eprintln!(
                "{reference_detail:?} vs {detail:?} held {skipped}/20 frames, max drift {worst}"
            );
            assert!(skipped >= 10, "{detail:?} skipped {skipped}");
            assert!(worst < 0.009, "{detail:?} drift {worst}");
        }
    }

    #[test]
    fn far_silhouettes_keep_sockets_and_track_the_full_chain_through_turns() {
        let look = long_haired_woman();
        let (_, mut near, _, _) = super::super::rogue_tests::spawn_one(&look);
        let (_, mut far, _, _) = super::super::rogue_tests::spawn_one(&look);
        let full = near.hair.as_mut().unwrap();
        let hair = far.hair.as_mut().unwrap();
        let frame = hair.rest_frame.unwrap();
        for tilt in [0.12, 0.25, -0.15, 0.0] {
            let pose = frame * Affine3A::from_rotation_x(tilt);
            solve(full, pose, 0.06, false, ContactDetail::Chains).unwrap();
            let solved = solve(hair, pose, 0.06, true, ContactDetail::Distant).unwrap();
            assert_eq!(solved.detail, ContactDetail::Distant);
            assert_eq!(solved.stages()[2], std::time::Duration::ZERO);
            assert!(!hair.fitted.is_empty());
            for ((curve, actual), exact) in hair.controls.iter().zip(&hair.fitted).zip(&full.fitted)
            {
                for ((a, b), fixed) in actual.iter().zip(exact).zip(&curve.attached) {
                    if *fixed {
                        assert_eq!(a, b);
                    }
                    assert!(a.distance(*b) < 0.04, "tilt {tilt}: {a:?} vs {b:?}");
                }
            }
        }
        let returned = solve(hair, frame, 0.06, false, ContactDetail::Surface).unwrap();
        assert_eq!(returned.detail, ContactDetail::Surface);
    }

    #[test]
    fn distant_motion_keeps_lock_controls_and_skips_face_contacts() {
        let look = long_haired_woman();
        let (_, mut near, _, mut reference) = super::super::rogue_tests::spawn_one(&look);
        let (_, mut far, _, mut meshes) = super::super::rogue_tests::spawn_one(&look);
        let full = near.hair.as_mut().unwrap();
        let hair = far.hair.as_mut().unwrap();
        let initial = positions(hair, &meshes);
        let frame = hair.rest_frame.unwrap();
        for tilt in [0.12, 0.25, -0.15, 0.0] {
            let pose = frame * Affine3A::from_rotation_x(tilt);
            place(full, pose, 0.06, &mut reference);
            hair.send(pose, 0.06, true, ContactDetail::Chains);
            let solved = hair.receive(true).unwrap().unwrap();
            assert_eq!(solved.stages()[2], std::time::Duration::ZERO);
            apply(solved, &mut meshes, ContactDetail::Chains);
            assert_eq!(hair.fitted, full.fitted);
            let moved = positions(hair, &meshes);
            assert_ne!(moved, initial);
            let mut max_gap = 0.0_f32;
            for (points, exact) in moved.iter().zip(positions(full, &reference)) {
                for (p, q) in points.iter().zip(exact) {
                    let v = Vec3::from_array(*p);
                    assert!(v.is_finite());
                    max_gap = max_gap.max(v.distance(Vec3::from_array(q)));
                }
            }
            assert!(max_gap < 0.04, "lock deviates by {max_gap} at tilt {tilt}");
        }
    }

    #[test]
    fn a_settled_lock_refits_once_when_the_camera_returns() {
        let (_, mut rig, _, _) = super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().unwrap();
        let frame = hair.rest_frame.unwrap();
        for _ in 0..100 {
            if solve(hair, frame, 0.1, false, ContactDetail::Chains).is_none() {
                break;
            }
        }
        assert!(hair.settled);
        assert!(solve(hair, frame, 0.0, false, ContactDetail::Surface).is_none());
        assert!(solve(hair, frame, 0.1, false, ContactDetail::Surface).is_some());
        assert!(solve(hair, frame, 0.1, false, ContactDetail::Surface).is_none());
    }

    #[test]
    fn grouped_fits_publish_each_wearer_at_the_current_pose() {
        let look = long_haired_woman();
        let (mut world, mut first, mut library, mut meshes) =
            super::super::rogue_tests::spawn_one(&look);
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut second = super::super::spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            &look,
        );
        queue.apply(&mut world);
        let a = first.hair.as_mut().unwrap();
        let b = second.hair.as_mut().unwrap();
        let rest = a.rest_frame.unwrap();
        let left = rest * Affine3A::from_rotation_z(0.22);
        let right = rest * Affine3A::from_rotation_x(-0.18);
        let mut profile = [std::time::Duration::ZERO; 4];
        place_group(
            [(a, left), (b, right)].into_iter(),
            0.02,
            &mut meshes,
            Some(&mut profile),
        );
        assert!(profile[0] > std::time::Duration::ZERO);
        let (_, mut reference, _, mut assets) = super::super::rogue_tests::spawn_one(&look);
        let serial = reference.hair.as_mut().unwrap();
        for (actual, frame) in [
            (first.hair.as_ref().unwrap(), left),
            (second.hair.as_ref().unwrap(), right),
        ] {
            serial.reset_presentation();
            place(serial, rest, 0.0, &mut assets);
            place(serial, frame, 0.02, &mut assets);
            assert!(!actual.is_away());
            assert_eq!(actual.fitted, serial.fitted);
            assert_eq!(positions(actual, &meshes), positions(serial, &assets));
        }
    }

    #[test]
    fn a_background_solve_fits_exactly_as_the_same_solve_inline() {
        let look = long_haired_woman();
        let (_, mut inline_rig, _, mut inline_meshes) = super::super::rogue_tests::spawn_one(&look);
        let (_, mut away_rig, _, mut away_meshes) = super::super::rogue_tests::spawn_one(&look);
        let inline = inline_rig.hair.as_mut().expect("loose hair fixture");
        let away = away_rig.hair.as_mut().expect("loose hair fixture");
        // The head tips forward and to one side from where it was fitted.
        let tipped = inline.rest_frame.unwrap()
            * Affine3A::from_rotation_x(0.25)
            * Affine3A::from_rotation_z(0.15);
        place(inline, tipped, 0.1, &mut inline_meshes);
        away.send(tipped, 0.1, false, ContactDetail::Surface);
        assert!(away.is_away());
        let solved = away
            .receive(true)
            .expect("a solve was running")
            .expect("the head moved");
        apply(solved, &mut away_meshes, ContactDetail::Surface);
        assert!(!away.is_away());
        assert_eq!(away.fitted, inline.fitted);
        assert_eq!(
            positions(away, &away_meshes),
            positions(inline, &inline_meshes)
        );
        assert_ne!(
            away.fitted, away.fitted_rest,
            "the tipped head moved the hair"
        );
    }

    #[test]
    fn a_reset_asked_while_away_applies_when_the_state_returns() {
        let (_, mut rig, _, _) = super::super::rogue_tests::spawn_one(&long_haired_woman());
        let hair = rig.hair.as_mut().expect("loose hair fixture");
        let frame = hair.rest_frame.unwrap() * Affine3A::from_rotation_x(0.2);
        hair.send(frame, 0.1, false, ContactDetail::Surface);
        hair.reset_presentation();
        assert!(
            hair.receive(true).expect("a solve was running").is_none(),
            "reset must discard mesh writes from the previous presentation"
        );
        assert!(hair.rest_frame.is_none() && hair.fitted.is_empty());
        // Nothing is away any more, so there is nothing more to receive.
        assert!(hair.receive(false).is_none());
        // Reset invalidates one result, not the next presentation's solver.
        let new_frame = frame * Affine3A::from_rotation_z(-0.15);
        hair.send(new_frame, 0.1, false, ContactDetail::Surface);
        assert!(hair
            .receive(true)
            .expect("fresh solve was running")
            .is_some());
        assert!(!hair.is_away());
        assert!(hair.rest_frame.is_some() && !hair.fitted.is_empty());
    }

    #[test]
    fn independent_locks_do_not_share_deforming_triangles() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        )
        .dressed(Wardrobe::Leotard);
        let (_, rig, _, _) = super::super::rogue_tests::spawn_one(&look);
        let hair = rig.hair.as_ref().expect("loose hair fixture");
        let mut witnessed = std::collections::BTreeSet::new();
        for part in &hair.meshes {
            for triangle in &part.triangles {
                let mut owners = std::collections::BTreeSet::new();
                for &vertex in triangle {
                    part.bindings[vertex].evaluate(|&(curve, _, _)| {
                        owners.insert(curve);
                        Vec3::ZERO
                    });
                }
                assert_eq!(
                    owners.len(),
                    1,
                    "triangle bridges independently moving locks: {owners:?}"
                );
                witnessed.extend(owners);
            }
        }
        assert_eq!(
            witnessed.len(),
            hair.controls.len(),
            "every authored lock needs rendered coverage"
        );
    }

    #[test]
    fn wearers_keep_independent_contact_meshes_and_cached_sources() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        )
        .dressed(Wardrobe::Leotard);
        let (mut world, mut first, mut library, mut meshes) =
            super::super::rogue_tests::spawn_one(&look);
        let positions = |meshes: &Assets<Mesh>| -> std::collections::HashMap<_, Vec<[f32; 3]>> {
            meshes
                .iter()
                .filter_map(
                    |(id, mesh)| match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
                        Some(VertexAttributeValues::Float32x3(p)) => Some((id, p.clone())),
                        _ => None,
                    },
                )
                .collect()
        };
        let before = positions(&meshes);
        let mut equipment = Equipment::default();
        equipment.select("breastplate").unwrap();
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let second = super::super::spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            &look.equipped(equipment),
        );
        queue.apply(&mut world);
        let after = positions(&meshes);
        for (id, points) in &before {
            assert_eq!(
                after.get(id),
                Some(points),
                "composing another wearer mutated an existing mesh"
            );
        }
        let head = world
            .get::<Transform>(first.joint(J::Head).unwrap())
            .unwrap()
            .compute_affine();
        let first_hair = first.hair.as_mut().unwrap();
        let second_hair = second.hair.as_ref().unwrap();
        // Independently protect the authored crown, rather than defining scalp
        // solely as whichever vertices the mobility calculation happens to pin.
        let crown = first_hair
            .controls
            .iter()
            .map(|c| c.points[0].0.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let mut crown_vertices = 0;
        for part in &first_hair.meshes {
            for (point, &mobility) in part.rest.iter().zip(&part.influence) {
                if point.y >= crown {
                    assert_eq!(mobility, 0.0, "authored crown must stay attached");
                    crown_vertices += 1;
                }
            }
        }
        assert!(
            crown_vertices > 20,
            "crown witness must cover real source geometry"
        );

        let mut rigid = 0;
        for a in &first_hair.meshes {
            assert!(
                !meshes
                    .get(&a.source)
                    .unwrap()
                    .contains_attribute(crate::surface::REST_POSITION),
                "cached hair and rigid locks need no duplicate rest stream"
            );
            if a.influence.iter().all(|&weight| weight == 0.0) {
                rigid += 1;
                assert_eq!(a.handle, a.source, "rigid lock must reuse its source mesh");
                assert!(second_hair.meshes.iter().any(|b| a.handle == b.handle));
            } else {
                assert_ne!(a.handle, a.source, "deforming lock must own its mesh");
                assert!(second_hair.meshes.iter().all(|b| a.handle != b.handle));
            }
        }
        assert!(rigid > 0, "fixture must exercise a fully attached lock");
        let drape = world
            .get::<Transform>(first_hair.entity)
            .unwrap()
            .compute_affine();
        place(
            first_hair,
            head * drape * Affine3A::from_quat(Quat::from_rotation_x(0.15)),
            0.016,
            &mut meshes,
        );
        let fixed_frame = head * drape * Affine3A::from_quat(Quat::from_rotation_x(0.15));
        let displaced = first_hair.fitted.clone();
        place(first_hair, fixed_frame, 0.016, &mut meshes);
        assert!(
            first_hair.fitted != displaced,
            "stationary attachment must allow free controls to settle"
        );
        let paused = first_hair.fitted.clone();
        place(first_hair, fixed_frame, 0.0, &mut meshes);
        assert_eq!(
            first_hair.fitted, paused,
            "paused presentation must preserve controls"
        );
        let animated = positions(&meshes);
        for part in first_hair.meshes.iter().filter(|part| part.deforming) {
            assert_eq!(
                meshes
                    .get(&part.handle)
                    .unwrap()
                    .attribute(crate::surface::REST_POSITION)
                    .and_then(VertexAttributeValues::as_float3),
                Some(after[&part.source.id()].as_slice()),
                "contact must not displace the surface pattern"
            );
        }
        let mut changed = 0;
        for (id, points) in &after {
            if first_hair
                .meshes
                .iter()
                .any(|part| part.handle.id() == *id && part.influence.iter().any(|&w| w > 0.0))
            {
                changed += usize::from(animated.get(id) != Some(points));
            } else {
                assert_eq!(
                    animated.get(id),
                    Some(points),
                    "animation mutated a cached source or other wearer"
                );
            }
        }
        assert!(changed > 0, "the isolation check must exercise deformation");
    }

    // Opt-in evidence for the preserved failure fixture. Ordinary runs keep
    // their bounded output; this report does not change fitting or assertions.
    fn report_fit_stages(hair: &HairRig, frame: Affine3A, meshes: &Assets<Mesh>) {
        if std::env::var_os("TOR_HAIR_DIAGNOSTICS").is_none() {
            return;
        }
        let arrays = |points: &[Vec3]| points.iter().map(|p| p.to_array()).collect::<Vec<_>>();
        let curves: Vec<_> = hair.controls.iter().enumerate().map(|(index, source)| {
            let pinned = &source.attached;
            let authored: Vec<_> = source.points.iter().map(|(p, _)| frame.transform_point3(*p * hair.scale) / anatomy::HIP_SCALE).collect();
            let radii = &hair.radii[index];
            let rest = drape_rest(source, &authored, radii, &hair.support);
            let body = chain::fit(&rest, radii, pinned, |p| hair.support.body.distance(p));
            let full = fit_lock(source, &rest, radii, |p| hair_distance(&hair.support, p));
            serde_json::json!({"index":index,"authored":arrays(&authored),"surface_fit":arrays(&rest),"support_side":format!("{:?}",source.support_side),"radii":radii,"pinned":pinned,"body_only":arrays(&body),"full_contact":arrays(&full),"current":arrays(&hair.fitted[index])})
        }).collect();
        let surfaces: Vec<_> = hair.meshes.iter().map(|part| {
            let authored: Vec<_> = part.rest.iter().map(|p| frame.transform_point3(*p * hair.scale) / anatomy::HIP_SCALE).collect();
            let mesh = meshes.get(&part.handle).unwrap();
            let Some(VertexAttributeValues::Float32x3(vertices)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("diagnostic mesh positions") };
            let final_points: Vec<_> = vertices.iter().map(|p| frame.transform_point3(Vec3::from_array(*p) * hair.scale) / anatomy::HIP_SCALE).collect();
            serde_json::json!({"authored":arrays(&authored),"final":arrays(&final_points),"influence":part.influence})
        }).collect();
        eprintln!(
            "HAIR_FIT_STAGES {}",
            serde_json::json!({"version":2,"frame":"normalized torso support","curves":curves,"surfaces":surfaces})
        );
    }

    #[test]
    fn contact_survives_jump_head_pose() {
        let mut equipment = Equipment::default();
        equipment.select("breastplate").unwrap();
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        )
        .dressed(Wardrobe::Leotard)
        .equipped(equipment);
        assert_jump_contact(look);
    }

    #[test]
    fn contact_survives_nymph_gown_and_cloak_jump() {
        let mut equipment = Equipment::default();
        equipment.select("cloak").unwrap();
        let look = Look::with_choice(
            CreatureModel::Nymph,
            7,
            Some(Variant {
                woman: true,
                build: 2,
                bust: 4,
                ..default()
            }),
        )
        .dressed(Wardrobe::RoyalPrincess)
        .equipped(equipment);
        assert_jump_contact(look);
    }

    fn assert_jump_contact(look: Look) {
        let (mut app, root) = super::super::rogue_tests::animate_look(look, 1, |_| Vec3::ZERO);
        {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let hair = rig.hair.as_ref().unwrap();
            let frame = world
                .get::<Transform>(rig.joint(J::Head).unwrap())
                .unwrap()
                .compute_affine()
                * world
                    .get::<Transform>(hair.entity)
                    .unwrap()
                    .compute_affine();
            report_fit_stages(hair, frame, world.resource::<Assets<Mesh>>());
        }
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Jump);
        let mut previous_controls: Vec<Vec3> = Vec::new();
        let mut previous_vertices: Vec<Vec3> = Vec::new();
        for tick in 0..30 {
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let hair = rig.hair.as_ref().unwrap();
            let frame = world
                .get::<Transform>(rig.joint(J::Head).unwrap())
                .unwrap()
                .compute_affine()
                * world
                    .get::<Transform>(hair.entity)
                    .unwrap()
                    .compute_affine();
            let meshes = world.resource::<Assets<Mesh>>();
            let mut checked = 0;
            let mut vertices = Vec::new();
            for part in &hair.meshes {
                let mesh = meshes.get(&part.handle).unwrap();
                assert!(
                    mesh.asset_usage.contains(RenderAssetUsages::MAIN_WORLD),
                    "contact meshes must survive render extraction"
                );
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("hair positions")
                };
                vertices.extend(points.iter().map(|p| {
                    frame.transform_point3(Vec3::from_array(*p) * hair.scale) / anatomy::HIP_SCALE
                }));
                for &[a, b] in &part.edges {
                    let rest_length = (part.rest[b] - part.rest[a]).length();
                    let length = Vec3::from_array(points[b]).distance(Vec3::from_array(points[a]));
                    if length > rest_length * 2.0 + 0.004 {
                        for i in [a, b] {
                            let rest = frame.transform_point3(part.rest[i] * hair.scale)
                                / anatomy::HIP_SCALE;
                            let fitted = frame
                                .transform_point3(Vec3::from_array(points[i]) * hair.scale)
                                / anatomy::HIP_SCALE;
                            eprintln!("edge vertex={i} influence={} binding={:?} rest={rest:?} fitted={fitted:?} rest_gap={} fitted_gap={}",part.influence[i],part.bindings[i],hair.support.distance(rest),hair.support.distance(fitted));
                        }
                    }
                    assert!(
                        length <= rest_length * 2.0 + 0.004,
                        "tick={tick}: hair edge stretched from {rest_length} to {length}"
                    );
                }
                let arms = super::super::visual_contact::posed(&rig.visual_contacts, |j| {
                    rig.joint(j)
                        .and_then(|entity| world.get::<Transform>(entity))
                        .map(Transform::compute_affine)
                });
                for p in points {
                    let at = frame.transform_point3(Vec3::from_array(*p) * hair.scale)
                        / anatomy::HIP_SCALE;
                    if (0.12..0.50).contains(&at.y) {
                        assert!(
                            arms.iter().all(|c| c.distance(at) >= -0.003),
                            "tick={tick}: hair crosses posed arm at {at:?}"
                        );
                    }
                }
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                for tri in indices.as_chunks::<3>().0 {
                    let v = tri.map(|i| {
                        frame.transform_point3(Vec3::from_array(points[i]) * hair.scale)
                            / anatomy::HIP_SCALE
                    });
                    let center = (v[0] + v[1] + v[2]) / 3.0;
                    if (0.12..0.50).contains(&center.y) {
                        assert!(
                            hair.support.distance(center) > 0.001,
                            "tick={tick}: hair face crosses torso at {center:?}, gap={}",
                            hair.support.distance(center)
                        );
                    }
                }
                for (i, p) in points.iter().enumerate() {
                    if part.influence[i] == 0.0 {
                        assert!(
                            Vec3::from_array(*p).distance(part.rest[i]) < 1e-5,
                            "scalp attachment must stay fixed"
                        );
                        continue;
                    }
                    let at = frame.transform_point3(Vec3::from_array(*p) * hair.scale)
                        / anatomy::HIP_SCALE;
                    let uncached: &crate::sdf::Sculpt = &hair.support.body;
                    assert_eq!(
                        hair.support.body.distance(at).to_bits(),
                        uncached.distance(at).to_bits(),
                        "regional cache changed composed body contact at {at:?}"
                    );
                    if (0.12..0.40).contains(&at.y) && at.z > 0.0 {
                        if let Some(surface) =
                            geometry::torso_surface_hit(&hair.support, at.x, at.y, true)
                        {
                            assert!(
                                at.z > surface.z + 0.005,
                                "tick={tick} hair at {at:?}, support={surface:?}"
                            );
                            checked += 1;
                        }
                    }
                }
            }
            let controls: Vec<Vec3> = hair.fitted.iter().flatten().copied().collect();
            if !previous_controls.is_empty() {
                assert_eq!(controls.len(), previous_controls.len());
                assert_eq!(vertices.len(), previous_vertices.len());
                let max_move = |old: &[Vec3], new: &[Vec3]| {
                    old.iter()
                        .zip(new)
                        .enumerate()
                        .map(|(i, (a, b))| (i, a.distance(*b)))
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .unwrap()
                };
                let (control, control_delta) = max_move(&previous_controls, &controls);
                let (vertex, vertex_delta) = max_move(&previous_vertices, &vertices);
                eprintln!("tick={tick} front={checked} control_delta={control_delta} control={control} {:?}->{:?} vertex_delta={vertex_delta} vertex={vertex} {:?}->{:?}",previous_controls[control],controls[control],previous_vertices[vertex],vertices[vertex]);
            }
            previous_controls = controls;
            previous_vertices = vertices;
            assert!(checked > 20, "tick={tick}: front witnesses={checked}");
        }
    }
}

#[cfg(test)]
fn constrain_test_faces(
    points: &mut [Vec3],
    triangles: &[[usize; 3]],
    edges: &[(usize, usize, f32)],
    influence: &[f32],
    distance: &impl Fn(Vec3) -> f32,
) {
    let contacts = FaceContact::prepare(triangles, influence);
    constrain_faces(points, &contacts, edges, influence, distance);
}

#[cfg(test)]
mod face_constraint_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn blocked_stretch_does_not_repeat_identical_initial_sweeps() {
        // Both endpoints touch opposite sides of a solid slab. Their desired
        // shortening enters the slab, so neither endpoint can move. The stable
        // field must not be queried eight times for identical pre-sweeps.
        let mut points = [Vec3::new(-0.02, 0.2, 0.0), Vec3::new(0.02, 0.2, 0.0)];
        let original = points;
        let calls = Cell::new(0usize);
        let field = |p: Vec3| {
            calls.set(calls.get() + 1);
            p.x.abs() - 0.02
        };
        constrain_test_faces(&mut points, &[], &[(0, 1, 0.001)], &[1.0; 2], &field);
        assert_eq!(points, original, "contact blocks inward shortening");
        assert_eq!(
            calls.get(),
            28,
            "one pre-sweep and one post-sweep, two endpoints with seven field queries each"
        );
    }

    #[test]
    fn fixed_face_samples_do_not_query_the_contact_field() {
        let mut points = [
            Vec3::new(-10.0, 0.10, 0.0),
            Vec3::new(-10.0, 0.20, 0.05),
            Vec3::new(-10.0, 0.20, -0.05),
            Vec3::new(-0.01, 0.10, 0.0),
            Vec3::new(-0.01, 0.20, 0.05),
            Vec3::new(-0.01, 0.20, -0.05),
        ];
        let original = points;
        let pinned = Cell::new(0usize);
        let field = |p: Vec3| {
            if p.x < -5.0 {
                pinned.set(pinned.get() + 1);
            }
            p.x
        };
        constrain_test_faces(
            &mut points,
            &[[0, 1, 2], [3, 4, 5]],
            &[],
            &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            &field,
        );
        assert_eq!(points[..3], original[..3]);
        assert!(points[3].x >= 0.0);
        assert_eq!(pinned.get(), 0, "immobile samples cannot be corrected");
    }

    #[test]
    fn mixed_face_skips_its_fixed_edge_but_keeps_movable_samples() {
        let mut points = [
            Vec3::new(0.0, 0.10, 0.0),
            Vec3::new(0.20, 0.10, 0.0),
            Vec3::new(0.10, 0.20, 0.0),
        ];
        let original = points;
        let calls = Cell::new(0usize);
        let field = |p: Vec3| {
            assert_ne!(p, Vec3::new(0.10, 0.10, 0.0), "fixed midpoint");
            calls.set(calls.get() + 1);
            1.0
        };
        constrain_test_faces(&mut points, &[[0, 1, 2]], &[], &[0.0, 0.0, 1.0], &field);
        assert_eq!(points, original);
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn unmoved_far_faces_are_queried_once_while_contact_continues() {
        // One triangle presses into a wall at x = 0; another hangs far away.
        let mut points = vec![
            Vec3::new(-0.01, 0.1, 0.0),
            Vec3::new(-0.01, 0.2, 0.05),
            Vec3::new(-0.01, 0.2, -0.05),
            Vec3::new(10.0, 0.1, 0.0),
            Vec3::new(10.0, 0.2, 0.05),
            Vec3::new(10.0, 0.2, -0.05),
        ];
        let triangles = [[0, 1, 2], [3, 4, 5]];
        let far = Cell::new(0usize);
        let field = |p: Vec3| {
            if p.x > 5.0 {
                far.set(far.get() + 1);
            }
            p.x
        };
        constrain_test_faces(&mut points, &triangles, &[], &[1.0; 6], &field);
        assert!(
            points[0].x >= 0.0,
            "the pressed face is cleared: {points:?}"
        );
        assert_eq!(far.get(), 4, "each unmoved far sample is queried once");
    }
}

#[cfg(test)]
mod shared_sample_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_midpoint_shared_by_two_faces_is_queried_once() {
        // Two clear faces share the edge 1-2; its midpoint is one sample.
        let mut points = vec![
            Vec3::new(0.0, 0.1, 1.0),
            Vec3::new(0.1, 0.1, 1.0),
            Vec3::new(0.0, 0.2, 1.0),
            Vec3::new(0.1, 0.2, 1.0),
        ];
        let shared = points[1] * 0.5 + points[2] * 0.5;
        let hits = Cell::new(0usize);
        let field = |p: Vec3| {
            if p == shared {
                hits.set(hits.get() + 1);
            }
            1.0
        };
        constrain_test_faces(&mut points, &[[0, 1, 2], [3, 2, 1]], &[], &[1.0; 4], &field);
        assert_eq!(hits.get(), 1, "the shared edge midpoint is queried once");
    }
}
