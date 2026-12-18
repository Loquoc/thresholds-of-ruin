//! Session-local unpainted surfaces. The worker moves between task threads.
//! Builders borrow a handle during construction. No handles enter a rig.
use super::*;
use std::{
    collections::VecDeque,
    mem::size_of_val,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy)]
pub(super) struct SurfaceVertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub shade: f32,
}

pub(super) struct Surface {
    pub vertices: Box<[SurfaceVertex]>,
    faces: Faces,
}

enum Faces {
    Small(Box<[[u16; 3]]>),
    Large(Box<[[usize; 3]]>),
}

impl Faces {
    fn bytes(&self) -> usize {
        match self {
            Self::Small(faces) => size_of_val(&**faces),
            Self::Large(faces) => size_of_val(&**faces),
        }
    }
}

impl Surface {
    // Keep refinement in native indices. Compact only the finished triangles,
    // which can outlive many builders in the shared surface cache.
    pub(super) fn new(vertices: Vec<SurfaceVertex>, faces: Vec<[usize; 3]>) -> Self {
        let faces = if vertices.len() <= usize::from(u16::MAX) + 1 {
            Faces::Small(
                faces
                    .into_iter()
                    .map(|tri| {
                        tri.map(|i| {
                            debug_assert!(i < vertices.len());
                            i as u16
                        })
                    })
                    .collect(),
            )
        } else {
            Faces::Large(faces.into_boxed_slice())
        };
        Self {
            vertices: vertices.into_boxed_slice(),
            faces,
        }
    }

    pub(super) fn triangles(&self) -> impl Iterator<Item = [usize; 3]> + '_ {
        let (small, large): (&[[u16; 3]], &[[usize; 3]]) = match &self.faces {
            Faces::Small(faces) => (faces, &[]),
            Faces::Large(faces) => (&[], faces),
        };
        small
            .iter()
            .map(|tri| tri.map(usize::from))
            .chain(large.iter().copied())
    }
}

// Use complete ordered bit patterns. Neither a part name nor a digest can
// distinguish all modified recipes. Union lengths delimit nested operations.
#[derive(PartialEq, Eq)]
struct Key(Box<[u32]>);

impl Key {
    fn new(form: &Sculpt, min: Vec3, max: Vec3, sampling: Sampling) -> Self {
        fn append(out: &mut Vec<u32>, form: &Sculpt) {
            out.push(form.steps.len() as u32);
            for step in &form.steps {
                match step {
                    Step::Add(shape, k) | Step::Carve(shape, k) => {
                        out.extend([u32::from(matches!(step, Step::Carve(..))), k.to_bits()]);
                        match *shape {
                            Shape::Ellipsoid(p, r) => {
                                out.push(0);
                                out.extend(p.to_array().map(f32::to_bits));
                                out.extend(r.to_array().map(f32::to_bits));
                            }
                            Shape::Capsule(a, b, r, s) => {
                                out.push(1);
                                out.extend(a.to_array().map(f32::to_bits));
                                out.extend(b.to_array().map(f32::to_bits));
                                out.extend([r.to_bits(), s.to_bits()]);
                            }
                            Shape::Torus(p, r, z) => {
                                out.push(2);
                                out.extend(p.to_array().map(f32::to_bits));
                                out.extend(r.to_array().map(f32::to_bits));
                                out.push(z.to_bits());
                            }
                            Shape::Notch { base, side } => {
                                out.push(4);
                                out.extend(base.to_array().map(f32::to_bits));
                                out.extend(side.to_array().map(f32::to_bits));
                            }
                            Shape::Beyond(n, d) => {
                                out.push(3);
                                out.extend(n.to_array().map(f32::to_bits));
                                out.push(d.to_bits());
                            }
                        }
                    }
                    Step::Inflate(d) => out.extend([2, d.to_bits()]),
                    Step::Union(child, k) => {
                        out.extend([3, k.to_bits()]);
                        append(out, child);
                    }
                }
            }
        }
        let mut words = vec![sampling.placement as u32, sampling.step.to_bits()];
        words.extend(min.to_array().map(f32::to_bits));
        words.extend(max.to_array().map(f32::to_bits));
        append(&mut words, form);
        Self(words.into_boxed_slice())
    }
}

struct Entry {
    key: Key,
    surface: Arc<Surface>,
    bytes: usize,
}

#[derive(Default)]
struct Recent {
    entries: VecDeque<Entry>,
    bytes: usize,
}

impl Recent {
    fn find(&mut self, key: &Key) -> Option<Arc<Surface>> {
        let i = self.entries.iter().rposition(|e| e.key == *key)?;
        let entry = self.entries.remove(i)?;
        let result = Arc::clone(&entry.surface);
        self.entries.push_back(entry);
        Some(result)
    }

    fn store(&mut self, key: Key, surface: Arc<Surface>, limit: usize) {
        let bytes = size_of_val(&*key.0) + size_of_val(&*surface.vertices) + surface.faces.bytes();
        if bytes > limit || surface.faces.bytes() == 0 {
            return;
        }
        while self.bytes + bytes > limit || self.entries.len() >= 128 {
            self.bytes -= self.entries.pop_front().unwrap().bytes;
        }
        self.entries.push_back(Entry {
            key,
            surface,
            bytes,
        });
        self.bytes += bytes;
    }
}

/// One per background generator. Payload is charged to the worker's idle mesh budget.
#[derive(Clone, Default)]
pub(crate) struct SurfaceCache(Arc<Mutex<Recent>>);

impl SurfaceCache {
    const LIMIT: usize = if cfg!(target_os = "android") { 8 } else { 32 } * 1024 * 1024;

    pub(crate) fn bytes(&self) -> usize {
        self.0.lock().unwrap().bytes
    }

    pub(super) fn sample(
        &self,
        form: &Sculpt,
        min: Vec3,
        max: Vec3,
        sampling: Sampling,
    ) -> Arc<Surface> {
        let key = Key::new(form, min, max, sampling);
        let hit = self.0.lock().unwrap().find(&key);
        if let Some(surface) = hit {
            if crate::props::profile_builds() {
                eprintln!(
                    "3d_sdf_reuse projected={} vertices={} bytes={}",
                    sampling.placement != VertexPlacement::Average,
                    surface.vertices.len(),
                    self.bytes()
                );
            }
            return surface;
        }
        // Sampling, refinement retries and caller-provided paint run outside the lock.
        let surface = Arc::new(form.sample_surface(min, max, sampling));
        self.0
            .lock()
            .unwrap()
            .store(key, Arc::clone(&surface), Self::LIMIT);
        surface
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Sculpt {
        let mut sculpt = Sculpt::default();
        sculpt.add(
            Shape::Ellipsoid(Vec3::ZERO, Vec3::new(0.10, 0.12, 0.09)),
            0.0,
        );
        sculpt
    }

    #[test]
    fn uniform_outfits_probe_shared_corners_once_per_wearer() {
        let cache = SurfaceCache::default();
        let sculpt = form();
        let min = Vec3::splat(-0.15);
        let max = -min;
        let sampling = Sampling {
            step: 0.02,
            placement: VertexPlacement::Average,
        };
        let surface = cache.sample(&sculpt, min, max, sampling);
        let expected = surface.vertices.len() + 4 * surface.triangles().count();
        for covered in [true, false] {
            let calls = std::cell::Cell::new(0);
            let mut out = Builder::default();
            out.surfaces = Some(cache.clone());
            sculpt.mesh_region(
                &mut out,
                min,
                max,
                0.02,
                &|_, _| Vec3::X,
                &|_| {
                    calls.set(calls.get() + 1);
                    covered
                },
                true,
            );
            assert_eq!(calls.get(), expected);
            assert_eq!(out.surface_triangles().count() > 0, covered);
        }
    }

    #[test]
    fn warm_surfaces_repaint_each_wearer_and_split_new_coverage() {
        let cache = SurfaceCache::default();
        let sculpt = form();
        let low = Vec3::splat(-0.15);
        let high = -low;
        for projected in [false, true] {
            for tint in [Vec3::X, Vec3::Z] {
                let emit = |surfaces| {
                    let mut out = Builder::default();
                    out.surfaces = surfaces;
                    let paint = |p: Vec3, n: Vec3| tint * (0.8 + p.y + n.x * 0.05);
                    if projected {
                        sculpt.mesh_projected(&mut out, low, high, 0.02, &paint);
                    } else {
                        sculpt.mesh_region(
                            &mut out,
                            low,
                            high,
                            0.02,
                            &paint,
                            &|p| p.y < 0.023 + tint.x * p.x,
                            tint == Vec3::X,
                        );
                    }
                    out
                };
                let expected = emit(None);
                let actual = emit(Some(cache.clone()));
                assert!(actual.surface_triangles().count() > 30);
                expected.assert_same_recipe(&actual);
            }
        }
        assert_eq!(cache.0.lock().unwrap().entries.len(), 2);
    }

    #[test]
    fn exact_inputs_and_nested_order_govern_reuse_across_threads() {
        let cache = SurfaceCache::default();
        let mut sculpt = form();
        sculpt.steps.push(Step::Union(form(), 0.005));
        let min = Vec3::splat(-0.15);
        let max = -min;
        let sampling = Sampling {
            step: 0.025,
            placement: VertexPlacement::Average,
        };
        let first = cache.sample(&sculpt, min, max, sampling);
        let second = std::thread::scope(|scope| {
            scope
                .spawn(|| cache.sample(&sculpt, min, max, sampling))
                .join()
                .unwrap()
        });
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(
            &first,
            &SurfaceCache::default().sample(&sculpt, min, max, sampling)
        ));
        let key = Key::new(&sculpt, min, max, sampling);
        assert!(key != Key::new(&sculpt, min, max + Vec3::X * 0.00001, sampling));
        let notch = |base, side| {
            let mut cut = form();
            cut.carve(Shape::Notch { base, side }, 0.003);
            Key::new(&cut, min, max, sampling)
        };
        assert!(notch(Vec3::ZERO, Vec2::X) != notch(Vec3::X, Vec2::X));
        assert!(notch(Vec3::ZERO, Vec2::X) != notch(Vec3::ZERO, Vec2::Y));
        assert!(
            key != Key::new(
                &sculpt,
                min,
                max,
                Sampling {
                    step: sampling.step.next_up(),
                    ..sampling
                }
            )
        );
        assert!(
            key != Key::new(
                &sculpt,
                min,
                max,
                Sampling {
                    placement: VertexPlacement::Analytic,
                    ..sampling
                }
            )
        );
        sculpt.steps.reverse();
        assert!(key != Key::new(&sculpt, min, max, sampling));
        sculpt.steps.reverse();
        let Step::Union(child, _) = &mut sculpt.steps[1] else {
            unreachable!()
        };
        child.steps.push(Step::Inflate(0.001));
        assert!(key != Key::new(&sculpt, min, max, sampling));
    }

    #[test]
    fn surface_budget_tracks_index_width_without_changing_winding() {
        let vertex = SurfaceVertex {
            position: Vec3::ZERO,
            normal: Vec3::Y,
            shade: 1.0,
        };
        for (last, width) in [(65535, 2), (65536, std::mem::size_of::<usize>())] {
            let faces = [[last, 1, 0], [0, last - 1, last]];
            let surface = Arc::new(Surface::new(vec![vertex; last + 1], faces.to_vec()));
            assert!(surface.triangles().eq(faces));
            let mut recent = Recent::default();
            let limit = 4 + size_of_val(&*surface.vertices) + 6 * width;
            recent.store(Key(Box::new([0])), surface.clone(), limit - 1);
            assert_eq!(recent.bytes, 0);
            recent.store(Key(Box::new([0])), surface, limit);
            assert_eq!(recent.bytes, limit);
        }
    }

    #[test]
    fn eviction_keeps_recent_surfaces_and_bypasses_oversize_payloads() {
        let mut recent = Recent::default();
        let key = |id| Key(Box::new([id]));
        let surface = Arc::new(form().sample_surface(
            Vec3::splat(-0.15),
            Vec3::splat(0.15),
            Sampling {
                step: 0.025,
                placement: VertexPlacement::Average,
            },
        ));
        recent.store(key(0), surface.clone(), usize::MAX);
        let bytes = recent.bytes;
        assert!(bytes > 0);
        recent.store(key(1), surface.clone(), bytes * 2);
        assert!(recent.find(&key(0)).is_some());
        recent.store(key(2), surface.clone(), bytes * 2);
        assert!(recent.find(&key(1)).is_none());
        recent.store(key(3), surface, bytes - 1);
        assert!(recent.find(&key(3)).is_none());
        assert!(recent.find(&key(0)).is_some());
        assert!(recent.find(&key(2)).is_some());
        assert_eq!(recent.bytes, bytes * 2);
    }
}
