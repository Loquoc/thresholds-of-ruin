//! Columns of known rock between the gameplay camera and the current disclosure.
use super::*;

const WIDTH: i32 = 64;
type Words = [UVec4; 32];

#[derive(PartialEq)]
struct CameraView {
    serial: u64,
    eye: Vec3,
    orientation: Quat,
    clip: Option<Mat4>,
    feet: IVec3,
}

#[derive(Default)]
pub(crate) struct Cutaway {
    origin: IVec4,
    words: Words,
    /// Openings for the disclosed floor and items alone. Creatures move every
    /// frame of a fight; the many sightlines to the room do not.
    still: Words,
    top: f32,
    last: Option<CameraView>,
    actors: Vec<(Vec3, f32)>,
    next_actors: Vec<(Vec3, f32)>,
}

impl Cutaway {
    /// Camera-space occlusion is independent of the character's sight calculation.
    /// Only current disclosed targets can request an opening. Known walls, including
    /// remembered ones, may intervene in the camera's ray to such a target.
    pub(super) fn update(
        &mut self,
        game: &Game,
        eye: &Transform,
        projection: Option<&Projection>,
        bodies: &Query<(&ActorBody, &Transform)>,
    ) -> (IVec4, &Words) {
        let feet = game.feet_world;
        let origin = IVec4::new(
            feet.x.saturating_sub(WIDTH / 2),
            feet.y.saturating_sub(WIDTH / 2),
            feet.z,
            0,
        );
        let ortho =
            matches!(projection, Some(Projection::Orthographic(_))).then(|| eye.rotation * Vec3::Z);
        let clip = projection.map(|p| p.get_clip_from_view());
        let key = CameraView {
            serial: game.view_serial,
            eye: eye.translation,
            orientation: eye.rotation,
            clip,
            feet,
        };
        self.next_actors.clear();
        if let Some(view) = &game.view {
            for actor in &view.actors {
                let pose = game
                    .actors
                    .get(&actor.id)
                    .and_then(|id| bodies.get(*id).ok())
                    .map(|(body, transform)| (transform.translation, body.height))
                    .unwrap_or_else(|| (stand(ivec(actor.position) + game.offset), 1.0));
                self.next_actors.push(pose);
            }
        }
        let settled = self.last.as_ref() == Some(&key);
        if settled && self.actors == self.next_actors {
            return (self.origin, &self.words);
        }
        if self
            .last
            .as_ref()
            .is_none_or(|previous| previous.serial != key.serial || previous.feet != feet)
        {
            // A ray above every drawn cell cannot meet rock. In an open room this
            // leaves just the one or two layers beside the target to traverse.
            let highest = game
                .cave
                .solids
                .keys()
                .chain(game.cave.roof_lips.keys())
                .map(|cell| cell.y)
                .max()
                .unwrap_or(feet.z);
            self.top = highest as f32 + 0.5;
        }
        self.last = Some(key);
        self.origin = origin;
        if settled {
            self.words = self.still;
        } else {
            self.words.fill(UVec4::ZERO);
        }
        std::mem::swap(&mut self.actors, &mut self.next_actors);
        if let Some(view) = &game.view {
            let clip_from_world = clip.map(|p| p * eye.to_matrix().inverse());
            let mut trace = |target: Vec3| {
                trace_target(
                    &mut self.words,
                    origin,
                    self.top,
                    &game.cave,
                    eye.translation,
                    ortho,
                    clip_from_world,
                    target,
                );
            };
            let side = eye.rotation * Vec3::X;
            for cell in view.visible.iter().filter(|_| !settled) {
                // The current observation includes floor shapes sensed in darkness.
                if cell.wall && cell.door.is_none() {
                    continue;
                }
                let at = ivec(cell.position) + game.offset;
                let voxel = IVec3::new(at.x, at.z, at.y);
                if !game.cave.open.contains_key(&voxel) {
                    continue;
                }
                if cell.door.is_none()
                    && !cell.stairs_up
                    && !cell.stairs_down
                    && !game.cave.solids.contains_key(&(voxel - IVec3::Y))
                {
                    continue;
                }
                let floor = stand(at) + Vec3::Y * 0.10;
                // Leave a readable span of each disclosed floor square, including
                // doors and stair landings. A single center ray misses corner peeks.
                trace(floor);
                trace(floor - side * 0.30);
                trace(floor + side * 0.30);
            }
            for item in view.items.iter().filter(|_| !settled) {
                trace(stand(ivec(item.position) + game.offset) + Vec3::Y * 0.18);
            }
            if !settled {
                self.still = self.words;
            }
            let mut trace = |target: Vec3| {
                trace_target(
                    &mut self.words,
                    origin,
                    self.top,
                    &game.cave,
                    eye.translation,
                    ortho,
                    clip_from_world,
                    target,
                );
            };
            for &(base, height) in &self.actors {
                let chest = base + Vec3::Y * (height * 0.5);
                trace(base + Vec3::Y * (height * 0.18));
                trace(chest - side * 0.22);
                trace(chest + side * 0.22);
                trace(base + Vec3::Y * (height * 0.85));
            }
        }
        (self.origin, &self.words)
    }
}

/// Open the camera's sightline to one point, if that point is on screen.
#[allow(clippy::too_many_arguments)]
fn trace_target(
    words: &mut Words,
    origin: IVec4,
    top: f32,
    cave: &CaveWorld,
    eye: Vec3,
    ortho: Option<Vec3>,
    clip_from_world: Option<Mat4>,
    target: Vec3,
) {
    if clip_from_world.is_some_and(|m| {
        let p = m * target.extend(1.0);
        p.w <= 0.0 || p.x.abs() > p.w || p.y.abs() > p.w || p.z < 0.0 || p.z > p.w
    }) {
        return;
    }
    // Parallel rays for an orthographic camera, convergent rays for perspective.
    let end = ortho.map_or(eye, |axis| {
        target + axis * (eye - target).dot(axis).max(0.0)
    });
    trace_solids(words, origin, top, target, end, cave);
}

/// Traverse the part of a sightline inside the displayed grid. A shared corner
/// alone has no area on screen, so axes crossed at the same time advance together.
fn trace_solids(
    words: &mut Words,
    origin: IVec4,
    top: f32,
    target: Vec3,
    eye: Vec3,
    cave: &CaveWorld,
) {
    let delta = eye - target;
    if !target.is_finite() || !delta.is_finite() || delta.length_squared() < 1e-8 {
        return;
    }
    // The actor-centered window bounds traversal even during a large view relocation.
    let lower = Vec3::new(
        origin.x as f32 - 0.5,
        origin.z as f32 - 0.5,
        origin.y as f32 - 0.5,
    );
    let upper = Vec3::new(
        lower.x + WIDTH as f32,
        top.min(lower.y + WIDTH as f32),
        lower.z + WIDTH as f32,
    );
    let Some((mut enter, leave)) = segment_box(target, delta, lower, upper) else {
        return;
    };
    let start = target + delta * enter;
    let mut voxel = (start + Vec3::splat(0.5)).floor().as_ivec3();
    let mut step = IVec3::ZERO;
    let mut next = Vec3::splat(f32::INFINITY);
    let mut stride = Vec3::splat(f32::INFINITY);
    for axis in 0..3 {
        if delta[axis].abs() >= 1e-7 {
            step[axis] = if delta[axis] > 0.0 { 1 } else { -1 };
            let boundary = voxel[axis] as f32 + 0.5 * step[axis] as f32;
            next[axis] = (boundary - target[axis]) / delta[axis];
            stride[axis] = delta[axis].recip().abs();
        }
    }
    // A segment through a 64-cell cube can cross at most 64 planes on each axis.
    for _ in 0..=(WIDTH * 3) {
        let end = next.min_element().min(leave);
        if end > enter && voxel.y >= origin.z {
            if cave.solids.contains_key(&voxel) {
                mark_column(words, origin, voxel);
            }
            if !cave.roof_lips.is_empty() {
                // Attached teeth can hang into the open voxel below the ceiling.
                for cell in [voxel, voxel + IVec3::Y] {
                    if let Some(lip) = cave.roof_lips.get(&cell) {
                        let (lo, hi) = lip.bounds(cell);
                        if segment_box(target, delta, lo, hi).is_some() {
                            mark_column(words, origin, cell + lip.wall_dir);
                        }
                    }
                }
            }
        }
        if end >= leave {
            break;
        }
        for axis in 0..3 {
            if next[axis] <= end {
                voxel[axis] += step[axis];
                next[axis] += stride[axis];
            }
        }
        enter = end;
    }
}

fn segment_box(target: Vec3, delta: Vec3, lower: Vec3, upper: Vec3) -> Option<(f32, f32)> {
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for axis in 0..3 {
        if delta[axis].abs() < 1e-7 {
            if target[axis] < lower[axis] || target[axis] >= upper[axis] {
                return None;
            }
        } else {
            let a = (lower[axis] - target[axis]) / delta[axis];
            let b = (upper[axis] - target[axis]) / delta[axis];
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
    }
    (enter < leave).then_some((enter, leave))
}

fn mark_column(words: &mut Words, origin: IVec4, voxel: IVec3) {
    let x = i64::from(voxel.x) - i64::from(origin.x);
    let z = i64::from(voxel.z) - i64::from(origin.y);
    if (0..i64::from(WIDTH)).contains(&x) && (0..i64::from(WIDTH)).contains(&z) {
        let word = (z * 2 + x / 32) as usize;
        words[word / 4][word % 4] |= 1u32 << (x % 32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_off_axis_pillar_cuts_only_from_the_side_that_hides_the_disclosed_target() {
        let mut cave = CaveWorld::default();
        let solid = crate::cave::Solid {
            seen: true,
            lit: true,
            key: 1,
        };
        for y in [0, 1] {
            cave.solids.insert(IVec3::new(4, y, -2), solid);
            cave.solids.insert(IVec3::new(-4, y, -2), solid);
        }
        // The creature sees the target four east and three north past the pillar.
        // At the normal camera pitch the south camera instead looks through it.
        let target = Vec3::new(4.0, -0.12, -3.0);
        let origin = IVec4::new(-32, -32, 0, 0);
        let mut south = [UVec4::ZERO; 32];
        trace_solids(
            &mut south,
            origin,
            1.5,
            target,
            Vec3::new(0., 11.5, 8.1),
            &cave,
        );
        let mut expected = [UVec4::ZERO; 32];
        // Row 30, second 32-bit word, bit 4. The other pillar stays full height.
        expected[15][1] = 1 << 4;
        assert_eq!(south, expected);
        let mut north = [UVec4::ZERO; 32];
        trace_solids(
            &mut north,
            origin,
            1.5,
            target,
            Vec3::new(0., 11.5, -8.1),
            &cave,
        );
        assert_eq!(north, [UVec4::ZERO; 32]);
    }

    #[test]
    fn supporting_floor_and_rock_beyond_the_camera_never_request_cuts() {
        let mut cave = CaveWorld::default();
        for at in [IVec3::NEG_Y, IVec3::new(0, 3, 2), IVec3::new(1, 1, 0)] {
            cave.solids.insert(
                at,
                crate::cave::Solid {
                    seen: true,
                    lit: true,
                    key: 1,
                },
            );
        }
        let mut words = [UVec4::ZERO; 32];
        trace_solids(
            &mut words,
            IVec4::new(-32, -32, 0, 0),
            3.5,
            Vec3::new(0., -0.4, 0.),
            Vec3::new(0., 2., 1.),
            &cave,
        );
        assert_eq!(words, [UVec4::ZERO; 32]);
    }
}
