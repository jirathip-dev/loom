use glam::Vec3;

const STRIDE: u16 = 4;
const FAR: f32 = 3.0;
const NONE: u32 = u32::MAX;

pub struct Grid {
    origin: Vec3,
    cell: f32,
    size: [u16; 3],
    d: Vec<f32>,
}

pub struct Net {
    pub at: Vec<Vec3>,
    pub index: Vec<[u32; 3]>,
}

impl Grid {
    pub fn sample(origin: Vec3, cell: f32, size: [u16; 3], field: &impl Fn(Vec3) -> f32) -> Self {
        let coarse_size = size.map(|n| n.div_ceil(STRIDE) + 1);
        let coarse = Self::every(origin, cell * f32::from(STRIDE), coarse_size, field);
        let reach = FAR * coarse.cell;
        let near = |i: u16, j: u16, k: u16| {
            let round = |n: u16| (n + STRIDE / 2) / STRIDE;
            coarse.get(round(i), round(j), round(k))
        };
        let mut grid = Self::blank(origin, cell, size);
        grid.fill(|grid, i, j, k| {
            let guess = near(i, j, k);
            if guess.abs() > reach {
                guess
            } else {
                field(grid.at(i, j, k))
            }
        });
        grid
    }

    fn every(origin: Vec3, cell: f32, size: [u16; 3], field: &impl Fn(Vec3) -> f32) -> Self {
        let mut grid = Self::blank(origin, cell, size);
        grid.fill(|grid, i, j, k| field(grid.at(i, j, k)));
        grid
    }

    fn blank(origin: Vec3, cell: f32, size: [u16; 3]) -> Self {
        Self {
            origin,
            cell,
            size,
            d: Vec::with_capacity(size.iter().map(|n| usize::from(*n)).product()),
        }
    }

    fn fill(&mut self, value: impl Fn(&Self, u16, u16, u16) -> f32) {
        let [nx, ny, nz] = self.size;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let d = value(self, i, j, k);
                    self.d.push(d);
                }
            }
        }
    }

    fn at(&self, i: u16, j: u16, k: u16) -> Vec3 {
        self.origin + Vec3::new(f32::from(i), f32::from(j), f32::from(k)) * self.cell
    }

    #[cfg(kani)]
    pub(super) fn from_samples(origin: Vec3, cell: f32, size: [u16; 3], d: Vec<f32>) -> Self {
        Self {
            origin,
            cell,
            size,
            d,
        }
    }

    pub(super) fn slot(&self, i: u16, j: u16, k: u16) -> usize {
        let [nx, ny, _] = self.size;
        (usize::from(k) * usize::from(ny) + usize::from(j)) * usize::from(nx) + usize::from(i)
    }

    fn get(&self, i: u16, j: u16, k: u16) -> f32 {
        self.d.get(self.slot(i, j, k)).copied().unwrap_or(f32::MAX)
    }

    /// Whether every sample on the grid's six sides is more than a cell outside the surface.
    pub fn clear(&self) -> bool {
        let [nx, ny, nz] = self.size;
        (0..nz).all(|k| {
            (0..ny).all(|j| {
                (0..nx).all(|i| {
                    let side =
                        i == 0 || j == 0 || k == 0 || i + 1 == nx || j + 1 == ny || k + 1 == nz;
                    !side || self.get(i, j, k) > self.cell
                })
            })
        })
    }

    /// Surface Nets: a vertex in each cell the surface crosses, two triangles on each grid edge it crosses.
    pub fn net(&self) -> Net {
        let [nx, ny, nz] = self.size;
        let mut slots = vec![NONE; self.d.len()];
        let mut at = Vec::new();
        for k in 0..nz.saturating_sub(1) {
            for j in 0..ny.saturating_sub(1) {
                for i in 0..nx.saturating_sub(1) {
                    if let Some(vertex) = self.crossing(i, j, k) {
                        if let Some(slot) = slots.get_mut(self.slot(i, j, k)) {
                            *slot = u32::try_from(at.len()).unwrap_or(NONE);
                        }
                        at.push(vertex);
                    }
                }
            }
        }
        let index = self.emit_quads(&slots);
        Net { at, index }
    }

    pub(super) fn quad_triangles(cells: [Option<u32>; 4], outward: bool) -> Option<[[u32; 3]; 2]> {
        let [Some(a), Some(b), Some(c), Some(d)] = cells else {
            return None;
        };
        Some(if outward {
            [[a, b, c], [a, c, d]]
        } else {
            [[a, c, b], [a, d, c]]
        })
    }

    pub(super) fn emit_quads(&self, slots: &[u32]) -> Vec<[u32; 3]> {
        let [nx, ny, nz] = self.size;
        let vertex = |i: u16, j: u16, k: u16| {
            slots
                .get(self.slot(i, j, k))
                .copied()
                .filter(|v| *v != NONE)
        };
        let mut index = Vec::with_capacity(6);
        let mut quad = |cells: [(u16, u16, u16); 4], outward: bool| {
            let [c0, c1, c2, c3] = cells;
            if let Some([t0, t1]) = Self::quad_triangles(
                [
                    vertex(c0.0, c0.1, c0.2),
                    vertex(c1.0, c1.1, c1.2),
                    vertex(c2.0, c2.1, c2.2),
                    vertex(c3.0, c3.1, c3.2),
                ],
                outward,
            ) {
                index.push(t0);
                index.push(t1);
            }
        };
        for k in 1..nz.saturating_sub(1) {
            for j in 1..ny.saturating_sub(1) {
                for i in 1..nx.saturating_sub(1) {
                    let inside = self.get(i, j, k) < 0.0;
                    if inside != (self.get(i + 1, j, k) < 0.0) {
                        quad(
                            [(i, j - 1, k - 1), (i, j, k - 1), (i, j, k), (i, j - 1, k)],
                            inside,
                        );
                    }
                    if inside != (self.get(i, j + 1, k) < 0.0) {
                        quad(
                            [(i - 1, j, k - 1), (i, j, k - 1), (i, j, k), (i - 1, j, k)],
                            !inside,
                        );
                    }
                    if inside != (self.get(i, j, k + 1) < 0.0) {
                        quad(
                            [(i - 1, j - 1, k), (i, j - 1, k), (i, j, k), (i - 1, j, k)],
                            inside,
                        );
                    }
                }
            }
        }
        index
    }

    pub(super) fn crossing(&self, i: u16, j: u16, k: u16) -> Option<Vec3> {
        let corner = |c: u16| (i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1));
        let mut sum = Vec3::ZERO;
        let mut count = 0.0;
        for (a, b) in [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ] {
            let ((ai, aj, ak), (bi, bj, bk)) = (corner(a), corner(b));
            let (da, db) = (self.get(ai, aj, ak), self.get(bi, bj, bk));
            if da.is_finite() && db.is_finite() && (da < 0.0) != (db < 0.0) {
                let t = (da / (da - db)).clamp(0.0, 1.0);
                sum += self.at(ai, aj, ak).lerp(self.at(bi, bj, bk), t);
                count += 1.0;
            }
        }
        (count > 0.0).then(|| sum / count)
    }
}
