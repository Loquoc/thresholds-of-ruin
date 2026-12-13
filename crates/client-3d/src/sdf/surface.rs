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
    pub faces: Box<[[usize; 3]]>,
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
        let bytes =
            size_of_val(&*key.0) + size_of_val(&*surface.vertices) + size_of_val(&*surface.faces);
        if bytes > limit || surface.faces.is_empty() {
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
