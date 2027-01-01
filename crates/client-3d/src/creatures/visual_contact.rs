//! Visual contact profiles derived from composed geometry, in joint-local space.
use super::*;
use bevy::mesh::{Indices, VertexAttributeValues};
use std::sync::{Arc, OnceLock};

mod topology;

/// The nearer of two signed distances, keeping `best` on a tie. Unlike
/// `f32::min`, whose choice between -0 and +0 is unspecified, the result is
/// the same bits on every build: the hair solver stops on exact fixed points.
fn nearer(best: f32, candidate: f32) -> f32 {
    if candidate < best {
        candidate
    } else {
        best
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cylinder {
    center: Vec3,
    direction: Vec3,
    half_length: f32,
    radius: f32,
    half_extent: Vec3,
    to_local: Affine3A,
    distance_scale: f32,
}
impl Cylinder {
    // Geometry is immutable under posing. Prepare its invariant values once;
    // only the query-space transform and distance scale change with the joints.
    fn new(a: Vec3, b: Vec3, radius: f32) -> Self {
        let axis = b - a;
        let direction = axis.normalize_or(Vec3::Y);
        let half_length = axis.length() * 0.5;
        Self {
            center: (a + b) * 0.5,
            direction,
            half_length,
            radius,
            half_extent: direction.abs() * half_length + Vec3::splat(radius),
            to_local: Affine3A::IDENTITY,
            distance_scale: 1.0,
        }
    }
    /// Far intersection of a ray with this finite local-space cylinder.
    /// Used by surrounding cloth to clear the composed, posed silhouette.
    fn ray_exit(&self, point: Vec3, ray: Vec3) -> f32 {
        let point = point - self.center;
        let height = point.dot(self.direction);
        let along = ray.dot(self.direction);
        let radial = point - self.direction * height;
        let heading = ray - self.direction * along;
        let a = heading.length_squared();
        let b = radial.dot(heading);
        let c = radial.length_squared() - self.radius.powi(2);
        let mut lo = 0.0_f32;
        let mut hi = f32::INFINITY;
        if a > 1e-12 {
            let disc = b * b - a * c;
            if disc < 0.0 {
                return 0.0;
            }
            let root = disc.sqrt();
            lo = lo.max((-b - root) / a);
            hi = hi.min((-b + root) / a);
        } else if c > 0.0 {
            return 0.0;
        }
        if along.abs() > 1e-6 {
            let bottom = (-self.half_length - height) / along;
            let top = (self.half_length - height) / along;
            lo = lo.max(bottom.min(top));
            hi = hi.min(bottom.max(top));
        } else if height.abs() > self.half_length {
            return 0.0;
        }
        if hi >= lo && hi.is_finite() {
            hi.max(0.0)
        } else {
            0.0
        }
    }

    #[cfg(test)]
    pub fn distance(&self, p: Vec3) -> f32 {
        let p = self.to_local.transform_point3(p);
        self.local_distance(p - self.center)
    }
    fn local_distance(&self, offset: Vec3) -> f32 {
        let along = offset.dot(self.direction);
        let radial = (offset - self.direction * along).length();
        let q = Vec2::new(radial - self.radius, along.abs() - self.half_length);
        (q.max(Vec2::ZERO).length() + q.max_element().min(0.0)) * self.distance_scale
    }
    // The enclosing box's largest signed slab distance is a lower bound,
    // including inside the box. Rounding margin keeps near ties on the exact path.
    fn may_improve(&self, offset: Vec3, best: f32) -> bool {
        let lower = (offset.abs() - self.half_extent).max_element();
        let margin = (offset.abs().max_element() + self.half_extent.max_element() + 1.0)
            * (32.0 * f32::EPSILON);
        let bound = (lower - margin) * self.distance_scale;
        bound.partial_cmp(&best) != Some(std::cmp::Ordering::Greater)
    }
    #[cfg(test)]
    fn nearest(&self, p: Vec3, best: f32) -> f32 {
        self.nearest_local(self.to_local.transform_point3(p), best)
    }
    fn nearest_local(&self, p: Vec3, best: f32) -> f32 {
        let offset = p - self.center;
        if self.may_improve(offset, best) {
            nearer(best, self.local_distance(offset))
        } else {
            best
        }
    }
}

pub(super) struct Part {
    /// Local transforms from the torso to the mesh's joint.
    path: Vec<J>,
    cylinders: Vec<Cylinder>,
    triangles: Arc<Vec<[Vec3; 3]>>,
    topology: Arc<OnceLock<topology::Topology>>,
}

/// Immutable rendered geometry and its complete current joint chain. Vertices
/// already contain the model-child scale; the pose maps directly into scaled
/// torso coordinates, unlike the legacy cylinder query coordinate transform.
#[derive(Clone)]
pub(super) struct PosedTriangles {
    pub triangles: Arc<Vec<[Vec3; 3]>>,
    pub transform: Affine3A,
    topology: Arc<OnceLock<topology::Topology>>,
}
impl PosedTriangles {
    /// Fixtures construct immutable local geometry; production snapshots share
    /// the owning Part's cache rather than allocating per pose.
    #[cfg(test)]
    pub(super) fn new(triangles: Arc<Vec<[Vec3; 3]>>, transform: Affine3A) -> Self {
        Self {
            triangles,
            transform,
            topology: Arc::new(OnceLock::new()),
        }
    }

    /// Rigid joint motion preserves the local mesh partition. Cache only the
    /// index permutation, never a world-space box or a transformed position.
    pub(super) fn spatial_order(&self) -> &[usize] {
        self.topology
            .get_or_init(|| topology::Topology::new(&self.triangles))
            .spatial_order
            .get_or_init(|| spatial_order(&self.triangles))
    }

    /// Dense component IDs only for closed, consistently oriented components.
    /// Open/degenerate faces remain None and still participate in proximity.
    pub(super) fn closed_components(&self) -> &[Option<usize>] {
        &self
            .topology
            .get_or_init(|| topology::Topology::new(&self.triangles))
            .faces
    }

    pub(super) fn closed_component_count(&self) -> usize {
        self.topology
            .get_or_init(|| topology::Topology::new(&self.triangles))
            .count
    }
}

pub(super) const LEAF_SIZE: usize = 8;

/// Recursive median splits give a balanced binary tree. The leaf ranges can
/// be recovered from the length alone, including for non-power-of-two meshes.
pub(super) fn spatial_order(triangles: &[[Vec3; 3]]) -> Vec<usize> {
    fn partition(triangles: &[[Vec3; 3]], ids: &mut [usize]) {
        if ids.len() <= LEAF_SIZE {
            return;
        }
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for &i in ids.iter() {
            for p in triangles[i] {
                low = low.min(p);
                high = high.max(p);
            }
        }
        let span = high - low;
        let axis = if span.x >= span.y && span.x >= span.z {
            0
        } else if span.y >= span.z {
            1
        } else {
            2
        };
        let middle = ids.len() / 2;
        ids.select_nth_unstable_by(middle, |&a, &b| {
            let center = |i: usize| triangles[i].iter().map(|p| p[axis]).sum::<f32>();
            center(a).total_cmp(&center(b))
        });
        let (left, right) = ids.split_at_mut(middle);
        partition(triangles, left);
        partition(triangles, right);
    }
    let mut ids: Vec<_> = (0..triangles.len()).collect();
    partition(triangles, &mut ids);
    ids
}

/// Classify immutable fixture/local geometry without treating open patches as solids.
pub(super) fn closed_components(triangles: &[[Vec3; 3]]) -> Vec<Option<usize>> {
    topology::Topology::new(triangles).faces
}

impl PartialEq for PosedTriangles {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.triangles, &other.triangles) && self.transform == other.transform
    }
}

pub(super) fn posed_triangles(
    parts: &[Part],
    frame: impl Fn(J) -> Option<Affine3A>,
) -> Vec<PosedTriangles> {
    parts
        .iter()
        .filter_map(|part| {
            let transform = part
                .path
                .iter()
                .try_fold(Affine3A::IDENTITY, |pose, &joint| {
                    frame(joint).map(|local| pose * local)
                })?;
            Some(PosedTriangles {
                triangles: part.triangles.clone(),
                transform,
                topology: part.topology.clone(),
            })
        })
        .collect()
}

/// Append the triangles of a CPU-readable rendered mesh, without allocating
/// an intermediate index buffer. The mapping owns the contact coordinate frame.
pub(super) fn append_mesh_faces(
    mesh: &Mesh,
    map: impl Fn(Vec3) -> Vec3,
    faces: &mut Vec<[Vec3; 3]>,
) {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let mut append = |indices: [usize; 3]| {
        faces.push(indices.map(|i| map(Vec3::from_array(points[i]))));
    };
    match mesh.indices() {
        Some(Indices::U16(indices)) => {
            for tri in indices.as_chunks::<3>().0 {
                append(tri.map(usize::from));
            }
        }
        Some(Indices::U32(indices)) => {
            for tri in indices.as_chunks::<3>().0 {
                append(tri.map(|i| i as usize));
            }
        }
        None => {
            for i in (0..points.len() / 3).map(|i| i * 3) {
                append([i, i + 1, i + 2]);
            }
        }
    }
}

impl Part {
    pub fn from_model(
        path: Vec<J>,
        model: &Model,
        meshes: &mut Assets<Mesh>,
        scale: Vec3,
        retain_triangles: bool,
    ) -> Self {
        let mut triangles = Vec::new();
        for part in &model.parts {
            let mesh = retained_mesh(meshes, &part.mesh);
            append_mesh_faces(mesh, |point| point * scale, &mut triangles);
        }
        Self {
            path,
            cylinders: profile(&triangles),
            topology: Arc::new(OnceLock::new()),
            triangles: Arc::new(if retain_triangles {
                triangles
            } else {
                Vec::new()
            }),
        }
    }
    pub(super) fn compact_cylinders(&self) -> Vec<Cylinder> {
        self.cylinders.clone()
    }

    #[cfg(test)]
    pub(super) fn retained_triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn posed(
        &self,
        frame: impl Fn(J) -> Option<Affine3A>,
    ) -> impl Iterator<Item = Cylinder> + '_ {
        // Resolve the complete chain before yielding anything. An absent joint
        // suppresses this contributor, not the other parts in the scene.
        let transform = self
            .path
            .iter()
            .try_fold(Affine3A::IDENTITY, |pose, &joint| {
                frame(joint).map(|local| pose * local)
            });
        let to_local =
            transform.map(|pose| pose.inverse() * Affine3A::from_scale(anatomy::HIP_SCALE));
        let distance_scale = 1.0 / anatomy::HIP_SCALE.max_element();
        self.cylinders.iter().filter_map(move |c| {
            Some(Cylinder {
                to_local: to_local?,
                distance_scale,
                ..*c
            })
        })
    }
}

fn profile(triangles: &[[Vec3; 3]]) -> Vec<Cylinder> {
    if triangles.is_empty() {
        return Vec::new();
    }
    let (low, high) = triangles
        .iter()
        .flatten()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    (0..6)
        .filter_map(|i| {
            let a = low + (high - low) * i as f32 / 6.0;
            let b = low + (high - low) * (i + 1) as f32 / 6.0;
            // Clip crossing faces to the slab before measuring its radial envelope.
            // Counting a distant triangle vertex here inflates shoulder contact.
            let mut points = Vec::new();
            for tri in triangles {
                for &p in tri {
                    if p.y >= a && p.y <= b {
                        points.push(p);
                    }
                }
                for edge in [[0, 1], [1, 2], [2, 0]] {
                    let p = tri[edge[0]];
                    let q = tri[edge[1]];
                    for y in [a, b] {
                        if (q.y - p.y).abs() > 1e-8 {
                            let t = (y - p.y) / (q.y - p.y);
                            if (0.0..=1.0).contains(&t) {
                                points.push(p.lerp(q, t));
                            }
                        }
                    }
                }
            }
            if points.is_empty() {
                return None;
            }
            let lo = points.iter().copied().reduce(Vec3::min)?;
            let hi = points.iter().copied().reduce(Vec3::max)?;
            let center = (lo + hi) * 0.5;
            let radius = points
                .iter()
                .map(|p| Vec2::new(p.x - center.x, p.z - center.z).length())
                .reduce(f32::max)?;
            Some(Cylinder::new(
                Vec3::new(center.x, a - 0.003, center.z),
                Vec3::new(center.x, b + 0.003, center.z),
                radius + 0.003,
            ))
        })
        .collect()
}

/// The immutable joint-local profiles are shared by all dependent cloth
/// panels. Only the two inverse joint frames vary with the pose.
pub(super) type LimbProfiles = [Vec<Cylinder>; 2];

pub(super) fn shin_clearance(point: Vec3, profiles: &LimbProfiles, frames: [Affine3A; 2]) -> Vec3 {
    let outward = point.with_y(0.0).normalize_or_zero();
    if outward == Vec3::ZERO {
        return point;
    }
    let depth = limb_exit(point, outward, profiles, frames);
    if depth > 0.0 {
        point + outward * (depth + 0.004)
    } else {
        point
    }
}

/// Outward distance to the composed limb envelope in the current pose.
pub(super) fn limb_exit(
    point: Vec3,
    outward: Vec3,
    profiles: &LimbProfiles,
    frames: [Affine3A; 2],
) -> f32 {
    let mut depth = 0.0_f32;
    for (profile, frame) in profiles.iter().zip(frames) {
        let local = frame.transform_point3(point);
        let ray = frame.transform_vector3(outward);
        for section in profile {
            depth = depth.max(section.ray_exit(local, ray));
        }
    }
    depth
}

/// Horizontal rays share a joint frame and conservative projected bounds.
/// The cylindrical narrow phase is identical to `limb_exit`.
pub(super) struct ProjectedProfile<'a> {
    limbs: [ProjectedLimb<'a>; 2],
}

struct ProjectedLimb<'a> {
    frame: Affine3A,
    direction: Vec3,
    sections: Vec<ProjectedSection<'a>>,
}

struct ProjectedSection<'a> {
    cylinder: &'a Cylinder,
    low: Vec3,
    high: Vec3,
}

impl<'a> ProjectedProfile<'a> {
    pub fn new(profiles: &'a LimbProfiles, frames: [Affine3A; 2]) -> Self {
        Self {
            limbs: std::array::from_fn(|i| {
                let frame = frames[i];
                let pose = frame.inverse();
                let sections = profiles[i]
                    .iter()
                    .map(|cylinder| {
                        let center = pose.transform_point3(cylinder.center);
                        // A finite cylinder is an axis segment plus a disk.
                        // Project each onto the query axis, including scale:
                        // support(segment) + support(perpendicular disk).
                        // Unlike a transformed local box this does not add
                        // the cylinder's radius along its own axis.
                        let rows = pose.matrix3.transpose();
                        let axis = Vec3A::from(cylinder.direction);
                        let support = |q: Vec3A| {
                            cylinder.half_length * q.dot(axis).abs()
                                + cylinder.radius * q.cross(axis).length()
                        };
                        let extent = Vec3::new(
                            support(rows.x_axis),
                            support(rows.y_axis),
                            support(rows.z_axis),
                        );
                        // Round outwards, including the error from inverting
                        // the local query transform. Boundary rays reach the
                        // same narrow phase as uncropped contact.
                        let pad = Vec3::splat(
                            (center.abs().max_element() + extent.max_element() + 1.0)
                                * (64.0 * f32::EPSILON),
                        );
                        ProjectedSection {
                            cylinder,
                            low: center - extent - pad,
                            high: center + extent + pad,
                        }
                    })
                    .collect();
                ProjectedLimb {
                    frame,
                    direction: frame.transform_vector3(Vec3::Z),
                    sections,
                }
            }),
        }
    }

    pub fn forward_exit(&self, point: Vec3) -> f32 {
        let mut depth = 0.0_f32;
        for limb in &self.limbs {
            let mut local = None;
            for section in &limb.sections {
                if point.x < section.low.x
                    || point.x > section.high.x
                    || point.y < section.low.y
                    || point.y > section.high.y
                    || point.z > section.high.z
                {
                    continue;
                }
                let local = *local.get_or_insert_with(|| limb.frame.transform_point3(point));
                depth = depth.max(section.cylinder.ray_exit(local, limb.direction));
            }
        }
        depth
    }

    /// Radial rays originate on the hips' vertical axis. Reject sections
    /// outside the horizontal plane, the ray's perpendicular interval, or
    /// entirely behind its origin before evaluating the exact cylinder.
    pub fn radial_exit(&self, y: f32, outward: Vec3) -> f32 {
        let direction = Vec2::new(outward.x, outward.z);
        let normal = Vec2::new(-direction.y, direction.x);
        let origin = Vec3::Y * y;
        let mut depth = 0.0_f32;
        for limb in &self.limbs {
            let mut ray = None;
            for section in &limb.sections {
                if y < section.low.y || y > section.high.y {
                    continue;
                }
                let low = Vec2::new(section.low.x, section.low.z);
                let high = Vec2::new(section.high.x, section.high.z);
                let corner = |axis: Vec2| {
                    Vec2::new(
                        if axis.x < 0.0 { low.x } else { high.x },
                        if axis.y < 0.0 { low.y } else { high.y },
                    )
                };
                if corner(normal).dot(normal) < 0.0
                    || corner(-normal).dot(-normal) < 0.0
                    || corner(direction).dot(direction) < depth
                {
                    continue;
                }
                let (local, heading) = *ray.get_or_insert_with(|| {
                    (
                        limb.frame.transform_point3(origin),
                        limb.frame.transform_vector3(outward),
                    )
                });
                depth = depth.max(section.cylinder.ray_exit(local, heading));
            }
        }
        depth
    }
}

pub(super) fn posed(parts: &[Part], frame: impl Fn(J) -> Option<Affine3A>) -> Vec<Cylinder> {
    parts.iter().flat_map(|part| part.posed(&frame)).collect()
}

/// Static composed layers and current posed contributors share one query.
pub(super) struct Scene {
    pub body: crate::sdf::ContactField,
    posed: Vec<Cylinder>,
    // Consecutive cylinders from one posed mesh share query coordinates.
    // Preserve their original reduction order inside each surviving group.
    groups: Vec<ContactGroup>,
}
impl Scene {
    pub fn new(body: crate::sdf::Sculpt, posed: Vec<Cylinder>) -> Self {
        let mut groups = Vec::new();
        group_frames(&posed, &mut groups);
        Self {
            body: crate::sdf::ContactField::new(body),
            posed,
            groups,
        }
    }
    /// Closed circumscribed hulls in scaled torso coordinates. Build once per
    /// changed pose for study cloth, never once per cell or for legacy hair.
    pub fn cloth_hulls(&self) -> Vec<[Vec3; 3]> {
        const SIDES: usize = 24;
        let mut triangles = Vec::with_capacity(self.posed.len() * SIDES * 4);
        for c in &self.posed {
            let x = c.direction.any_orthonormal_vector();
            let z = c.direction.cross(x);
            let radius = c.radius / (PI / SIDES as f32).cos();
            let pose = c.to_local.inverse();
            let point = |end: f32, i: usize| {
                let angle = TAU * i as f32 / SIDES as f32;
                pose.transform_point3(
                    c.center
                        + c.direction * c.half_length * end
                        + radius * (x * angle.cos() + z * angle.sin()),
                ) * anatomy::HIP_SCALE
            };
            let center = |end: f32| {
                pose.transform_point3(c.center + c.direction * c.half_length * end)
                    * anatomy::HIP_SCALE
            };
            for i in 0..SIDES {
                let [a, b, d, e] = [
                    point(-1.0, i),
                    point(-1.0, i + 1),
                    point(1.0, i),
                    point(1.0, i + 1),
                ];
                triangles.extend([
                    [a, b, e],
                    [a, e, d],
                    [center(-1.0), b, a],
                    [center(1.0), d, e],
                ]);
            }
        }
        triangles
    }

    pub fn set_pose(&mut self, posed: Vec<Cylinder>) -> bool {
        if self.posed == posed {
            return false;
        }
        group_frames(&posed, &mut self.groups);
        self.posed = posed;
        true
    }
    pub fn distance(&self, p: Vec3) -> f32 {
        self.nearest_posed(p, self.body.distance(p))
    }

    /// Allow soft material to settle into a posed sleeve, never into the torso.
    pub(super) fn distance_with_inset(&self, p: Vec3, inset: f32) -> f32 {
        let body = self.body.distance(p);
        let closest = self.nearest_posed(p, body);
        if closest < body && inset > 0.0 {
            (closest + inset).min(body)
        } else {
            closest
        }
    }

    fn nearest_posed(&self, p: Vec3, mut best: f32) -> f32 {
        for group in &self.groups {
            let cylinders = &self.posed[group.range.clone()];
            let local = cylinders[0].to_local.transform_point3(p);
            if cylinders.len() > 1 && !group.may_improve(local, best) {
                continue;
            }
            for cylinder in cylinders {
                best = cylinder.nearest_local(local, best);
            }
        }
        best
    }
}

/// A limb's six profile slices share a joint-local box. Most probes near
/// the head can reject the entire forearm or opposite sleeve in one test.
struct ContactGroup {
    range: std::ops::Range<usize>,
    low: Vec3,
    high: Vec3,
    min_scale: f32,
    max_scale: f32,
}

impl ContactGroup {
    fn new(cylinders: &[Cylinder], range: std::ops::Range<usize>) -> Self {
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        let mut min_scale = f32::INFINITY;
        let mut max_scale = 0.0_f32;
        for c in &cylinders[range.clone()] {
            low = low.min(c.center - c.half_extent);
            high = high.max(c.center + c.half_extent);
            min_scale = min_scale.min(c.distance_scale);
            max_scale = max_scale.max(c.distance_scale);
        }
        let pad =
            Vec3::splat((low.abs().max(high.abs()).max_element() + 1.0) * (64.0 * f32::EPSILON));
        Self {
            range,
            low: low - pad,
            high: high + pad,
            min_scale,
            max_scale,
        }
    }

    fn may_improve(&self, local: Vec3, best: f32) -> bool {
        let outside = (self.low - local).max(local - self.high);
        // Pad both box construction and the query. Inside the box the
        // largest positive scale gives the most negative possible distance.
        let margin = local.abs().max_element() * (64.0 * f32::EPSILON);
        let lower = outside.max_element() - margin;
        let scale = if lower < 0.0 {
            self.max_scale
        } else {
            self.min_scale
        };
        (lower * scale).partial_cmp(&best) != Some(std::cmp::Ordering::Greater)
    }
}

// Retain allocation across pose changes. Groups never outlive their posed list.
fn group_frames(cylinders: &[Cylinder], groups: &mut Vec<ContactGroup>) {
    groups.clear();
    let mut start = 0;
    for index in 1..cylinders.len() {
        if cylinders[index].to_local != cylinders[start].to_local {
            groups.push(ContactGroup::new(cylinders, start..index));
            start = index;
        }
    }
    if start < cylinders.len() {
        groups.push(ContactGroup::new(cylinders, start..cylinders.len()));
    }
}

impl std::ops::Deref for Scene {
    type Target = crate::sdf::ContactField;
    fn deref(&self) -> &Self::Target {
        &self.body
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finite_cylinder_ray_exit_in_local_space() {
        use super::*;
        let cylinder = Cylinder::new(
            Vec3::new(0.02, -0.4, 0.03),
            Vec3::new(0.02, -0.2, 0.03),
            0.08,
        );
        let from = Vec3::new(0.02, -0.3, -0.1);
        assert!((cylinder.ray_exit(from, Vec3::Z) - 0.21).abs() < 1e-5);
        assert_eq!(cylinder.ray_exit(from.with_y(-0.12), Vec3::Z), 0.0);
        assert_eq!(cylinder.ray_exit(from.with_x(0.15), Vec3::Z), 0.0);
        let below = Vec3::new(0.02, -0.5, 0.03);
        assert!((cylinder.ray_exit(below, Vec3::Y) - 0.3).abs() < 1e-5);
        // The same profile remains correct under the actual shin rotation.
        let pose = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(0.4) * Quat::from_rotation_x(0.3),
            Vec3::new(0.1, -0.35, 0.15),
        );
        let local = pose.inverse().transform_point3(pose.transform_point3(from));
        let direction = pose
            .inverse()
            .transform_vector3(pose.transform_vector3(Vec3::Z));
        assert!((cylinder.ray_exit(local, direction) - 0.21).abs() < 1e-5);
    }

    use super::*;
    fn topology_sphere() -> Vec<[Vec3; 3]> {
        let rings = 8;
        let columns = 16;
        let point = |row: usize, col: usize| {
            let latitude = std::f32::consts::PI * row as f32 / rings as f32;
            let longitude = std::f32::consts::TAU * col as f32 / columns as f32;
            Vec3::new(
                latitude.sin() * longitude.cos(),
                latitude.cos(),
                latitude.sin() * longitude.sin(),
            )
        };
        let mut triangles = Vec::new();
        for row in 0..rings {
            for col in 0..columns {
                let [a, b, c, d] = [
                    point(row, col),
                    point(row, col + 1),
                    point(row + 1, col),
                    point(row + 1, col + 1),
                ];
                triangles.extend([[a, c, b], [b, c, d]]);
            }
        }
        triangles
    }

    #[test]
    fn topology_distinguishes_closed_spheres_open_patches_and_degenerate_faces() {
        let sphere = topology_sphere();
        let closed = PosedTriangles::new(Arc::new(sphere.clone()), Affine3A::IDENTITY);
        assert_eq!(closed.closed_component_count(), 1);
        assert!(
            closed.closed_components().iter().any(Option::is_none),
            "collapsed pole faces must not count as solid faces"
        );
        assert!(closed
            .closed_components()
            .iter()
            .filter(|id| id.is_some())
            .all(|id| *id == Some(0)));
        let sheet = [
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(4.0, 1.0, 0.0),
            Vec3::new(4.0, 0.0, 1.0),
        ];
        assert_eq!(closed_components(&[sheet]), vec![None]);
        let mut mixed = sphere.clone();
        mixed.extend(sphere.iter().map(|tri| tri.map(|p| p + Vec3::X * 7.0)));
        mixed.extend([sheet, [Vec3::ZERO; 3]]);
        let mixed = PosedTriangles::new(Arc::new(mixed), Affine3A::IDENTITY);
        assert_eq!(mixed.closed_component_count(), 2);
        let labels = mixed.closed_components();
        assert_eq!(&labels[labels.len() - 2..], &[None, None]);
        assert!(labels[..sphere.len()].iter().flatten().all(|&id| id == 0));
        assert!(labels[sphere.len()..sphere.len() * 2]
            .iter()
            .flatten()
            .all(|&id| id == 1));
        assert_eq!(
            labels,
            closed_components(&mixed.triangles),
            "component IDs are deterministic and dense"
        );
        // One reversed nondegenerate triangle violates opposite edge pairing.
        let mut reversed = sphere;
        let i = closed
            .closed_components()
            .iter()
            .position(Option::is_some)
            .unwrap();
        reversed[i].swap(1, 2);
        assert!(closed_components(&reversed).iter().all(Option::is_none));
    }

    #[test]
    fn topology_cache_is_shared_across_scaled_poses_and_layer_snapshots() {
        let triangles = Arc::new(topology_sphere());
        let part = Part {
            path: vec![J::ArmR, J::ForeR, J::HandR],
            cylinders: profile(&triangles),
            triangles,
            topology: Arc::new(OnceLock::new()),
        };
        let parts = [part];
        let neutral = posed_triangles(&parts, |_| Some(Affine3A::IDENTITY));
        assert!(parts[0].topology.get().is_none());
        let first = neutral[0].closed_components();
        assert_eq!(neutral[0].closed_component_count(), 1);
        let moved = posed_triangles(&parts, |_| {
            Some(Affine3A::from_scale_rotation_translation(
                Vec3::new(1.22, 0.8, 1.1),
                Quat::from_rotation_z(0.7),
                Vec3::new(0.2, -0.3, 0.1),
            ))
        });
        let mantle = moved[0].clone();
        assert_ne!(neutral[0].transform, moved[0].transform);
        assert!(Arc::ptr_eq(&neutral[0].triangles, &moved[0].triangles));
        assert!(Arc::ptr_eq(&neutral[0].topology, &moved[0].topology));
        assert!(Arc::ptr_eq(&moved[0].topology, &mantle.topology));
        assert!(std::ptr::eq(first, moved[0].closed_components()));
        assert!(std::ptr::eq(first, mantle.closed_components()));
        let order = neutral[0].spatial_order();
        assert!(std::ptr::eq(order, moved[0].spatial_order()));
        assert!(std::ptr::eq(order, mantle.spatial_order()));
        let mut sorted = order.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..neutral[0].triangles.len()).collect::<Vec<_>>());
        assert!(posed_triangles(&parts, |joint| (joint != J::ForeR)
            .then_some(Affine3A::IDENTITY))
        .is_empty());
    }

    #[test]
    fn retaining_rendered_triangles_does_not_change_legacy_cylinder_profiles() {
        let mut meshes = Assets::<Mesh>::default();
        let mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [0.1, -0.2, 0.0], [0.0, -0.2, 0.1]],
        );
        let model = Model::rigid_for_test(vec![(meshes.add(mesh), Handle::default())]);
        let scale = Vec3::new(1.1, 0.9, 1.2);
        let legacy = Part::from_model(vec![J::ArmL], &model, &mut meshes, scale, false);
        let study = Part::from_model(vec![J::ArmL], &model, &mut meshes, scale, true);
        assert_eq!(legacy.cylinders, study.cylinders);
        assert!(legacy.triangles.is_empty());
        let legacy_pose = posed_triangles(&[legacy], |_| Some(Affine3A::IDENTITY));
        assert!(legacy_pose[0].closed_components().is_empty());
        assert_eq!(legacy_pose[0].closed_component_count(), 0);
        assert_eq!(study.triangles.len(), 1);
        assert_eq!(study.triangles[0][1], Vec3::new(0.1, -0.2, 0.0) * scale);
    }

    #[test]
    fn rendered_mesh_face_extraction_preserves_index_order_and_mapping() {
        let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let make = || {
            Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points.clone())
        };
        let map = |point: Vec3| point * Vec3::new(2.0, 3.0, 4.0) + Vec3::Z;
        for indices in [Indices::U16(vec![2, 0, 1]), Indices::U32(vec![2, 0, 1])] {
            let mesh = make().with_inserted_indices(indices);
            let mut faces = Vec::new();
            append_mesh_faces(&mesh, map, &mut faces);
            assert_eq!(
                faces,
                vec![[2, 0, 1].map(|i| map(Vec3::from_array(points[i])))]
            );
        }
        let mut faces = Vec::new();
        append_mesh_faces(&make(), map, &mut faces);
        assert_eq!(
            faces,
            vec![[0, 1, 2].map(|i| map(Vec3::from_array(points[i])))]
        );
    }

    #[test]
    fn rendered_triangles_follow_scaled_complete_hand_chain_without_hip_rescaling() {
        let local = Arc::new(vec![[Vec3::ZERO, Vec3::X * 0.04, Vec3::Y * -0.06]]);
        let part = Part {
            path: vec![J::ArmR, J::ForeR, J::HandR],
            cylinders: profile(&local),
            triangles: local.clone(),
            topology: Arc::new(OnceLock::new()),
        };
        let arm = Affine3A::from_rotation_translation(
            Quat::from_rotation_x(-1.1),
            Vec3::new(-0.25, 0.45, 0.0),
        );
        let fore = Affine3A::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::Y * -0.3);
        let hand = Affine3A::from_scale_rotation_translation(
            Vec3::splat(1.22),
            Quat::from_rotation_x(0.3),
            Vec3::Y * -0.24,
        );
        let frame = |joint| {
            Some(match joint {
                J::ArmR => arm,
                J::ForeR => fore,
                _ => hand,
            })
        };
        let parts = [part];
        let surfaces = posed_triangles(&parts, frame);
        assert_eq!(surfaces.len(), 1);
        assert!(Arc::ptr_eq(&surfaces[0].triangles, &local));
        for p in local[0] {
            let expected = arm.transform_point3(fore.transform_point3(hand.transform_point3(p)));
            assert!(surfaces[0].transform.transform_point3(p).distance(expected) < 1e-6);
        }
        let again = posed_triangles(&parts, frame);
        assert!(
            surfaces == again,
            "same joint frames reuse immutable geometry identity"
        );
        assert!(
            posed_triangles(&parts, |j| if j == J::ForeR { None } else { frame(j) }).is_empty()
        );
    }

    #[test]
    fn cloth_hulls_enclose_transformed_contact_cylinders() {
        let mut cylinder = Cylinder::new(Vec3::ZERO, Vec3::Y * 0.2, 0.09);
        cylinder.to_local = Affine3A::from_scale_rotation_translation(
            Vec3::splat(1.22),
            Quat::from_rotation_x(1.1),
            Vec3::new(0.3, 0.4, 0.1),
        )
        .inverse()
            * Affine3A::from_scale(anatomy::HIP_SCALE);
        let scene = Scene::new(crate::sdf::Sculpt::default(), vec![cylinder]);
        let hull = scene.cloth_hulls();
        assert_eq!(hull.len(), 24 * 4);
        for face in hull {
            for a in 0..=4 {
                for b in 0..=4 - a {
                    let p =
                        (face[0] * a as f32 + face[1] * b as f32 + face[2] * (4 - a - b) as f32)
                            / 4.0
                            / anatomy::HIP_SCALE;
                    assert!(
                        cylinder.distance(p) >= -0.000001,
                        "circumscribed contact hull, including scaled hands"
                    );
                }
            }
        }
    }

    #[test]
    fn grouped_scene_queries_match_exhaustive_contacts_across_pose_changes() {
        let mut body = crate::sdf::Sculpt::default();
        body.add(
            crate::sdf::Shape::Ellipsoid(Vec3::new(-0.7, 0.2, 0.0), Vec3::splat(0.05)),
            0.0,
        );
        let mut scene = Scene::new(body, Vec::new());
        let frames = [
            Affine3A::IDENTITY,
            Affine3A::from_scale_rotation_translation(
                Vec3::new(0.8, 1.2, 0.9),
                Quat::from_rotation_z(0.7),
                Vec3::new(0.2, -0.3, 0.1),
            ),
        ];
        let contacts: Vec<_> = [0, 0, 0, 1, 1, 0]
            .into_iter()
            .enumerate()
            .map(|(i, frame)| {
                let y = i as f32 * 0.08;
                Cylinder {
                    to_local: frames[frame],
                    distance_scale: if i % 2 == 0 { 0.75 } else { 1.25 },
                    ..Cylinder::new(Vec3::Y * y, Vec3::Y * (y + 0.15), 0.12)
                }
            })
            .collect();
        let mut reversed = contacts.clone();
        reversed.reverse();
        for (posed, group_count) in [(contacts, 3), (reversed, 3), (Vec::new(), 0)] {
            assert!(scene.set_pose(posed.clone()));
            assert!(
                !scene.set_pose(posed.clone()),
                "unchanged pose must not invalidate fitting"
            );
            assert_eq!(
                scene.groups.len(),
                group_count,
                "one transform per consecutive shared frame"
            );
            for x in -4..=4 {
                for y in -4..=4 {
                    for z in -4..=4 {
                        let point = Vec3::new(x as f32, y as f32, z as f32) * 0.11;
                        let expected = posed.iter().fold(scene.body.distance(point), |d, c| {
                            nearer(d, c.distance(point))
                        });
                        assert_eq!(
                            scene.distance(point).to_bits(),
                            expected.to_bits(),
                            "point {point:?}"
                        );
                        let body = scene.body.distance(point);
                        assert_eq!(
                            scene.distance_with_inset(point, 0.035),
                            (expected + 0.035).min(body)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn whole_limb_bounds_keep_ties_and_cull_distant_probes() {
        let mut limb: Vec<_> = (0..6)
            .map(|i| {
                let p = Vec3::Y * (i as f32 * 0.1);
                Cylinder::new(p, p + Vec3::Y * 0.1, 0.08)
            })
            .collect();
        // Even when a shared frame contains different distance scales,
        // the bound must cover the closest exterior and deepest interior.
        for mixed in [false, true] {
            if mixed {
                limb[2].distance_scale = 0.25;
                limb[3].distance_scale = 2.0;
            }
            let mut groups = Vec::new();
            group_frames(&limb, &mut groups);
            let group = &groups[0];
            assert!(!group.may_improve(Vec3::X, 0.1));
            for y in -2..=14 {
                for x in 0..=18 {
                    let p = Vec3::new(x as f32 * 0.05, y as f32 * 0.05, 0.);
                    let best = limb
                        .iter()
                        .fold(f32::INFINITY, |d, c| nearer(d, c.distance(p)));
                    assert!(group.may_improve(p, best), "missed tie at {p:?}");
                }
            }
        }
    }

    #[test]
    fn nearer_keeps_the_current_best_on_ties_including_signed_zero() {
        assert_eq!(nearer(-0.0, 0.0).to_bits(), (-0.0f32).to_bits());
        assert_eq!(nearer(0.0, -0.0).to_bits(), 0.0f32.to_bits());
        assert_eq!(nearer(0.5, 0.25), 0.25);
        assert_eq!(nearer(0.25, 0.5), 0.25);
        assert_eq!(nearer(f32::INFINITY, -1.0), -1.0);
    }

    #[test]
    fn cylinder_queries_preserve_endpoint_distance_under_pose() {
        // Endpoint formula is the pre-refactor reference. Check signed distances,
        // including degenerate axes, caps, interiors and nonuniform pose scales.
        for (a, b) in [
            (Vec3::ZERO, Vec3::Y),
            (Vec3::new(-0.2, 0.1, 0.3), Vec3::new(0.4, 0.7, -0.1)),
            (Vec3::splat(0.2), Vec3::splat(0.2)),
        ] {
            for to_local in [
                Affine3A::IDENTITY,
                Affine3A::from_scale_rotation_translation(
                    Vec3::new(0.8, 1.2, 0.9),
                    Quat::from_rotation_z(0.7),
                    Vec3::new(0.2, -0.3, 0.1),
                ),
            ] {
                let cylinder = Cylinder {
                    to_local,
                    distance_scale: 0.7,
                    ..Cylinder::new(a, b, 0.12)
                };
                for x in -5..=5 {
                    for y in -5..=5 {
                        for z in -5..=5 {
                            let p = Vec3::new(x as f32, y as f32, z as f32) * 0.13;
                            let local = to_local.transform_point3(p);
                            let axis = b - a;
                            let direction = axis.normalize_or(Vec3::Y);
                            let offset = local - (a + b) * 0.5;
                            let along = offset.dot(direction);
                            let radial = (offset - direction * along).length();
                            let q = Vec2::new(radial - 0.12, along.abs() - axis.length() * 0.5);
                            let expected =
                                (q.max(Vec2::ZERO).length() + q.max_element().min(0.0)) * 0.7;
                            assert_eq!(cylinder.distance(p).to_bits(), expected.to_bits(), "{p:?}");
                            for best in [
                                f32::NEG_INFINITY,
                                -0.3,
                                -0.0,
                                0.0,
                                0.01,
                                0.4,
                                f32::INFINITY,
                                expected,
                                expected - 1e-6,
                                expected + 1e-6,
                            ] {
                                assert_eq!(
                                    cylinder.nearest(p, best).to_bits(),
                                    nearer(best, expected).to_bits(),
                                    "nearest at {p:?}, best {best}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn distant_contact_is_culled_but_boundary_and_interior_are_evaluated() {
        let c = Cylinder::new(Vec3::ZERO, Vec3::Y, 0.1);
        assert!(!c.may_improve(Vec3::splat(10.0), 0.01));
        assert!(!c.may_improve(Vec3::splat(10.0), -0.1));
        assert!(c.may_improve(Vec3::ZERO, -0.1));
        assert!(c.may_improve(Vec3::X * 0.1, 0.0));
        assert!(c.may_improve(Vec3::splat(10.0), f32::INFINITY));
        assert!(c.may_improve(Vec3::splat(f32::INFINITY), 0.0));
        for magnitude in [1e3, 1e6, 1e10] {
            let p = Vec3::splat(magnitude);
            let expected = c.distance(p);
            for best in [0.0, expected, expected * 0.99, expected * 1.01] {
                assert_eq!(
                    c.nearest(p, best).to_bits(),
                    nearer(best, expected).to_bits()
                );
            }
        }
    }

    #[test]
    fn missing_joint_omits_only_its_complete_contact_chain() {
        let cylinder = Cylinder::new(Vec3::ZERO, Vec3::Y, 0.1);
        let parts = [
            Part {
                path: vec![J::ArmL, J::ForeL],
                cylinders: vec![cylinder; 2],
                triangles: Arc::new(Vec::new()),
                topology: Arc::new(OnceLock::new()),
            },
            Part {
                path: vec![J::ArmR],
                cylinders: vec![cylinder],
                triangles: Arc::new(Vec::new()),
                topology: Arc::new(OnceLock::new()),
            },
        ];
        let frame = |j| (j != J::ForeL).then_some(Affine3A::from_translation(Vec3::X));
        let contacts = posed(&parts, frame);
        assert_eq!(
            contacts.len(),
            1,
            "incomplete chain must not emit partial contacts"
        );
        assert_eq!(contacts, parts[1].posed(frame).collect::<Vec<_>>());
        assert_eq!(posed(&parts, |_| None), Vec::<Cylinder>::new());
        let all = posed(&parts, |_| Some(Affine3A::IDENTITY));
        assert_eq!(all.len(), 3);
        assert_eq!(all, posed(&parts, |_| Some(Affine3A::IDENTITY)));
    }

    #[test]
    fn forward_profile_matches_uncropped_limb_queries() {
        let profiles: LimbProfiles = std::array::from_fn(|side| {
            (0..6)
                .map(|i| {
                    let y = -0.06 * i as f32;
                    Cylinder::new(
                        Vec3::new(0.006 * side as f32, y - 0.04, -0.01),
                        Vec3::new(-0.004, y + 0.04, 0.01),
                        0.10 - 0.009 * i as f32,
                    )
                })
                .collect()
        });
        let mut positive = 0;
        let mut empty = 0;
        for bend in [-0.9_f32, -0.5, -0.02, 0.0, 0.5, 1.1] {
            let frames = std::array::from_fn(|i| {
                Affine3A::from_rotation_translation(
                    Quat::from_rotation_x(bend * if i == 0 { 1.0 } else { -0.8 }),
                    Vec3::new(if i == 0 { 0.1 } else { -0.1 }, -0.02, 0.02),
                )
                .inverse()
            });
            let profile = ProjectedProfile::new(&profiles, frames);
            for x in -20..=20 {
                for y in -18..=6 {
                    for z in [-0.03, 0.04, 0.13, 0.27] {
                        let point = Vec3::new(x as f32 * 0.01, y as f32 * 0.01, z);
                        let exact = limb_exit(point, Vec3::Z, &profiles, frames);
                        assert_eq!(
                            profile.forward_exit(point).to_bits(),
                            exact.to_bits(),
                            "{bend} {point:?}"
                        );
                        positive += usize::from(exact > 0.0);
                        empty += usize::from(exact == 0.0);
                    }
                }
            }
        }
        assert!(positive > 100 && empty > 100);
    }

    #[test]
    fn radial_profile_matches_uncropped_limb_queries() {
        let profiles: LimbProfiles = std::array::from_fn(|side| {
            (0..6)
                .map(|i| {
                    let y = -0.08 * i as f32;
                    Cylinder::new(
                        Vec3::new(0.006 * side as f32, y - 0.04, -0.01),
                        Vec3::new(-0.004, y + 0.04, 0.01),
                        0.10 - 0.009 * i as f32,
                    )
                })
                .collect()
        });
        let mut positive = 0;
        let mut empty = 0;
        for bend in [-1.2_f32, -0.5, -0.02, 0.0, 0.5, 1.1] {
            for yaw in [-0.8, 0.0, 0.6] {
                let frames = std::array::from_fn(|i| {
                    Affine3A::from_scale_rotation_translation(
                        Vec3::new(0.92, 1.08, 1.1),
                        Quat::from_euler(EulerRot::YXZ, yaw, bend, 0.2 * (i as f32 - 0.5)),
                        Vec3::new(if i == 0 { 0.1 } else { -0.1 }, -0.02, 0.02),
                    )
                    .inverse()
                });
                let profile = ProjectedProfile::new(&profiles, frames);
                for angle in 0..360 {
                    let (sin, cos) = (angle as f32).to_radians().sin_cos();
                    let ray = Vec3::new(cos, 0.0, sin).normalize();
                    for row in -50..=10 {
                        let y = row as f32 * 0.01;
                        let exact = limb_exit(Vec3::Y * y, ray, &profiles, frames);
                        assert_eq!(
                            profile.radial_exit(y, ray).to_bits(),
                            exact.to_bits(),
                            "{bend} {yaw} {y} {ray:?}"
                        );
                        positive += usize::from(exact > 0.0);
                        empty += usize::from(exact == 0.0);
                    }
                }
            }
        }
        assert!(positive > 100 && empty > 100);
    }

    #[test]
    fn projected_cylinder_keeps_near_tangent_and_cap_rays_on_exact_path() {
        let radius = 0.10_f32;
        let cap = 0.20_f32;
        let profiles: LimbProfiles = [
            vec![Cylinder::new(
                Vec3::new(radius, 0.0, 0.13),
                Vec3::new(radius, cap, 0.13),
                radius,
            )],
            vec![Cylinder::new(
                Vec3::new(-radius, 0.0, 0.12),
                Vec3::new(-radius, 0.0, 0.12 + cap),
                radius,
            )],
        ];
        let frames = [Affine3A::IDENTITY; 2];
        let profile = ProjectedProfile::new(&profiles, frames);
        for y in [
            0.0_f32.next_down(),
            0.0,
            0.0_f32.next_up(),
            cap.next_down(),
            cap,
            cap.next_up(),
            radius.next_down(),
            radius,
            radius.next_up(),
        ] {
            for x in [-1e-5, -1e-6, -f32::EPSILON, 0.0, f32::EPSILON, 1e-6, 1e-5] {
                let ray = Vec3::new(x, 0.0, 1.0).normalize();
                assert_eq!(
                    profile.radial_exit(y, ray).to_bits(),
                    limb_exit(Vec3::Y * y, ray, &profiles, frames).to_bits(),
                    "{y} {ray:?}"
                );
                let point = Vec3::new(x, y, 0.0);
                assert_eq!(
                    profile.forward_exit(point).to_bits(),
                    limb_exit(point, Vec3::Z, &profiles, frames).to_bits(),
                    "{point:?}"
                );
            }
        }
    }

    #[test]
    fn profile_covers_long_faces_between_sparse_vertices() {
        let triangles = [[
            Vec3::new(-0.1, 0.1, 0.08),
            Vec3::new(0.15, -0.5, 0.05),
            Vec3::new(-0.1, -0.5, -0.1),
        ]];
        let caps = profile(&triangles);
        for i in 0..=20 {
            for j in 0..=20 - i {
                let a = i as f32 / 20.0;
                let b = j as f32 / 20.0;
                let p = triangles[0][0] * a + triangles[0][1] * b + triangles[0][2] * (1.0 - a - b);
                assert!(
                    caps.iter().any(|c| c.distance(p) <= 0.0),
                    "uncovered face at {p:?}"
                );
            }
        }
        let part = Part {
            path: vec![J::ArmL, J::ForeL],
            cylinders: caps,
            triangles: Arc::new(triangles.to_vec()),
            topology: Arc::new(OnceLock::new()),
        };
        let upper = Affine3A::from_rotation_z(0.7);
        let lower = Affine3A::from_translation(Vec3::Y * -0.3);
        let posed: Vec<_> = part
            .posed(|j| Some(if j == J::ArmL { upper } else { lower }))
            .collect();
        for tri in triangles {
            for p in tri {
                let p = (upper * lower).transform_point3(p) / anatomy::HIP_SCALE;
                assert!(posed.iter().any(|c| c.distance(p) <= 0.0));
            }
        }
    }
}
