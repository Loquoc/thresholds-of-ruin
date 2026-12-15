//! Stream surface nets in z, then y, then x order. A crossing edge can
//! be joined as soon as the last of its four adjacent cells is visited.

// Adjacent words overlap by one sample so each cell fits in a single word.
const CELLS: usize = u64::BITS as usize - 1;

#[derive(Default, Clone, Copy)]
struct Signs {
    positive: u64,
    nonpositive: u64,
}

impl Signs {
    fn pack(row: &[f32]) -> Self {
        let mut signs = Self::default();
        // Unordered samples belong to neither class. They cannot be culled.
        for (i, &d) in row.iter().enumerate() {
            signs.positive |= u64::from(d > 0.) << i;
            signs.nonpositive |= u64::from(d <= 0.) << i;
        }
        signs
    }

    fn active(rows: [Self; 4], count: usize) -> u64 {
        let positive = rows.iter().fold(u64::MAX, |bits, r| bits & r.positive);
        let nonpositive = rows.iter().fold(u64::MAX, |bits, r| bits & r.nonpositive);
        let uniform = (positive & (positive >> 1)) | (nonpositive & (nonpositive >> 1));
        !uniform & ((1 << count) - 1)
    }
}

pub(super) struct Layers {
    width: usize,
    height: usize,
    words: usize,
    signs: Vec<Signs>,
}

impl Layers {
    pub(super) fn new(width: usize, height: usize) -> Self {
        let words = width.div_ceil(CELLS);
        Self {
            width,
            height,
            words,
            signs: vec![Signs::default(); 2 * (height + 1) * words],
        }
    }

    pub(super) fn load(&mut self, field: &[f32], z: usize) {
        let stride = self.width + 1;
        let size = stride * (self.height + 1);
        let plane = &field[z * size..][..size];
        let start = (z % 2) * (self.height + 1) * self.words;
        for (j, row) in plane.chunks_exact(stride).enumerate() {
            for w in 0..self.words {
                let x = w * CELLS;
                self.signs[start + j * self.words + w] =
                    Signs::pack(&row[x..=self.width.min(x + CELLS)]);
            }
        }
    }

    pub(super) fn active(&self, j: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.words).flat_map(move |w| {
            // Both planes participate symmetrically, irrespective of z parity.
            let a = j * self.words + w;
            let b = a + (self.height + 1) * self.words;
            let x = w * CELLS;
            let mut bits = Signs::active(
                [a, a + self.words, b, b + self.words].map(|r| self.signs[r]),
                (self.width - x).min(CELLS),
            );
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let i = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(x + i)
            })
        })
    }
}

pub(super) struct Topology {
    width: usize,
    height: usize,
    history: Vec<usize>,
    faces: [Vec<[usize; 3]>; 3],
}

impl Topology {
    pub(super) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            history: vec![usize::MAX; 2 * width * height],
            faces: Default::default(),
        }
    }

    pub(super) fn record(&mut self, [i, j, k]: [usize; 3], id: usize, d: &[f32; 8]) {
        let width = self.width;
        let plane = width * self.height;
        let here = (k % 2) * plane + j * width + i;
        let below = (1 - k % 2) * plane + j * width + i;
        self.history[here] = id;
        // Every cell sharing a crossing edge is active. Its slot has already
        // been written this sweep, so inactive slots never need clearing.
        let positive = d[0] > 0.;
        let mut join = |axis: usize, slots: [usize; 4]| {
            let mut q = slots.map(|s| self.history[s]);
            debug_assert!(!q.contains(&usize::MAX));
            if positive {
                q.reverse();
            }
            self.faces[axis].extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
        };
        if j > 0 && k > 0 && positive != (d[1] > 0.) {
            join(0, [below - width, below, here, here - width]);
        }
        if i > 0 && k > 0 && positive != (d[2] > 0.) {
            join(1, [below - 1, here - 1, here, below]);
        }
        if i > 0 && j > 0 && positive != (d[4] > 0.) {
            join(2, [here - width - 1, here - width, here, here - 1]);
        }
    }

    pub(super) fn finish(self) -> Vec<[usize; 3]> {
        // Refinement and painting consume faces in the original axis order.
        let [mut x, y, z] = self.faces;
        x.reserve(y.len() + z.len());
        x.extend(y);
        x.extend(z);
        x
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_bounded_by_two_layers() {
        assert!(Topology::new(73, 35).history.len() <= 2 * 73 * 35);
    }

    #[test]
    fn packed_uniform_classification_matches_original_for_all_sign_classes() {
        // Every combination of positive, negative, zero and unordered corners.
        // A second pass uses infinities, negative zero and a distinct NaN payload.
        for values in [
            [1.0, -1.0, 0.0, f32::NAN],
            [
                f32::INFINITY,
                f32::NEG_INFINITY,
                -0.0,
                f32::from_bits(0xffc0_0123),
            ],
        ] {
            for bits in 0u32..65_536 {
                let d: [f32; 8] = std::array::from_fn(|i| values[((bits >> (2 * i)) & 3) as usize]);
                let expected = d.iter().all(|v| *v > 0.0) || d.iter().all(|v| *v <= 0.0);
                let rows = std::array::from_fn(|i| Signs::pack(&d[2 * i..2 * i + 2]));
                assert_eq!(Signs::active(rows, 1) == 0, expected, "{d:?}");
            }
        }
    }

    #[test]
    fn streamed_vertices_and_triangles_match_dense_sweeps() {
        for width in [1, 2, 3, 62, 63, 64, 65, 126, 127, 130] {
            let height = 6;
            let depth = 9;
            let stride = width + 1;
            let plane = stride * (height + 1);
            let mut seed = 7u32;
            let field: Vec<_> = (0..plane * (depth + 1))
                .map(|n| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    if (3..6).contains(&(n / plane)) {
                        1.0
                    } else {
                        [1., -1., -0., 0., f32::NAN, 1., 1., 1.][(seed >> 29) as usize]
                    }
                })
                .collect();
            let mut layers = Layers::new(width, height);
            let mut topology = Topology::new(width, height);
            layers.load(&field, 0);
            let mut grid = vec![usize::MAX; width * height * depth];
            let mut id = 0;
            for k in 0..depth {
                layers.load(&field, k + 1);
                for j in 0..height {
                    let corners = |i: usize| {
                        [
                            0,
                            1,
                            stride,
                            stride + 1,
                            plane,
                            plane + 1,
                            plane + stride,
                            plane + stride + 1,
                        ]
                        .map(|offset| field[k * plane + j * stride + i + offset])
                    };
                    let expected: Vec<_> = (0..width)
                        .filter(|&i| {
                            let d = corners(i);
                            !d.iter().all(|v| *v > 0.) && !d.iter().all(|v| *v <= 0.)
                        })
                        .collect();
                    let actual: Vec<_> = layers.active(j).collect();
                    assert_eq!(actual, expected);
                    for i in actual {
                        topology.record([i, j, k], id, &corners(i));
                        grid[(k * height + j) * width + i] = id;
                        id += 1;
                    }
                }
            }
            assert_eq!(
                topology.finish(),
                dense_faces(&field, (width, height, depth), &grid)
            );
        }
    }
    // Independent reference using the original three edge sweeps.
    fn dense_faces(
        field: &[f32],
        cells: (usize, usize, usize),
        grid_vertex: &[usize],
    ) -> Vec<[usize; 3]> {
        let index = |i: usize, j: usize, k: usize| (k * (cells.1 + 1) + j) * (cells.0 + 1) + i;
        let cell = |i: usize, j: usize, k: usize| (k * cells.1 + j) * cells.0 + i;
        let mut faces = Vec::new();
        let mut quad = |cs: [(usize, usize, usize); 4], flip: bool| {
            let indices = cs.map(|(i, j, k)| grid_vertex[cell(i, j, k)]);
            if indices.contains(&usize::MAX) {
                return;
            }
            let mut indices = indices;
            if flip {
                indices.reverse();
            }
            faces.extend([
                [indices[0], indices[1], indices[2]],
                [indices[0], indices[2], indices[3]],
            ]);
        };
        for k in 1..cells.2 {
            for j in 1..cells.1 {
                for i in 0..cells.0 {
                    // Edge along x from (i, j, k).
                    let (a, c) = (field[index(i, j, k)], field[index(i + 1, j, k)]);
                    if (a > 0.0) != (c > 0.0) {
                        quad(
                            [(i, j - 1, k - 1), (i, j, k - 1), (i, j, k), (i, j - 1, k)],
                            a > 0.0,
                        );
                    }
                }
            }
        }
        for k in 1..cells.2 {
            for j in 0..cells.1 {
                for i in 1..cells.0 {
                    let (a, c) = (field[index(i, j, k)], field[index(i, j + 1, k)]);
                    if (a > 0.0) != (c > 0.0) {
                        quad(
                            [(i - 1, j, k - 1), (i - 1, j, k), (i, j, k), (i, j, k - 1)],
                            a > 0.0,
                        );
                    }
                }
            }
        }
        for k in 0..cells.2 {
            for j in 1..cells.1 {
                for i in 1..cells.0 {
                    let (a, c) = (field[index(i, j, k)], field[index(i, j, k + 1)]);
                    if (a > 0.0) != (c > 0.0) {
                        quad(
                            [(i - 1, j - 1, k), (i, j - 1, k), (i, j, k), (i - 1, j, k)],
                            a > 0.0,
                        );
                    }
                }
            }
        }
        faces
    }
}
