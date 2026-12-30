#[cfg(kani)]
mod proofs;

use glam::{Vec2, Vec3};

use crate::noise::{fade, lerp};

const HALVINGS: u32 = 16;

const TILT_READ_AT: f32 = 1.0 / 32.0;

const AXES: [[Vec3; 3]; 3] = [
    [Vec3::X, Vec3::Y, Vec3::Z],
    [Vec3::Y, Vec3::Z, Vec3::X],
    [Vec3::Z, Vec3::X, Vec3::Y],
];

/// The quarter of a square face that lies at a point.
#[derive(Clone, Copy)]
pub struct Quarter {
    /// The way the face looks.
    pub out: Vec3,
    /// The ways its two sides go from the point.
    pub sides: [Vec3; 2],
}

/// A point where eight blocks meet. The surface near it depends on them alone.
#[derive(Clone, Copy)]
pub struct Point {
    /// Which of them are solid, one bit each: x counts 1, y 2 and z 4.
    pub cells: u8,
    pub soft: f32,
}

impl Point {
    /// Where a corner of a square face ends up, both measured from the point.
    pub fn settle(self, start: Vec3) -> Vec3 {
        let (value, slope) = self.slope(start);
        let Some(way) = slope.try_normalize() else {
            return start;
        };
        let far = way * self.soft * 2.0 * (0.5 - value).signum();
        let short = |part: f32| (self.slope(start + far * part).0 < 0.5) == (value < 0.5);
        if (value - 0.5).abs() < 1e-6 || short(1.0) {
            return start;
        }
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..HALVINGS {
            let middle = f32::midpoint(low, high);
            if short(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        start + far * f32::midpoint(low, high) * self.sheets_apart(start)
    }

    /// The way the surface looks where a corner of `face` has settled `at`. Where the slide fades out, the smooth blend is not the surface, so the faces that meet there say it; more than two are sheets that only touch, and each keeps its own.
    pub fn normal(self, start: Vec3, at: Vec3, face: Quarter) -> Vec3 {
        let blend = || -self.slope(at).1;
        let tilt = |face| self.tilt(start, at, face);
        let way = if self.whole() {
            blend()
        } else {
            let slid = self.sheets_apart(start) >= 1.0;
            let mut faces = self.faces(start);
            match (faces.next(), faces.next(), faces.next()) {
                (Some(_), _, None) if slid => blend(),
                (Some(a), Some(b), None) => tilt(a) + tilt(b),
                _ => tilt(face),
            }
        };
        way.normalize_or(face.out)
    }

    fn tilt(self, start: Vec3, at: Vec3, face: Quarter) -> Vec3 {
        let [a, b] = face
            .sides
            .map(|side| self.settle(start + side * self.soft * TILT_READ_AT) - at);
        let way = a.cross(b).normalize_or(face.out);
        if way.dot(face.out) < 0.0 { -way } else { way }
    }

    fn faces(self, start: Vec3) -> impl Iterator<Item = Quarter> {
        let solid = move |at: Vec3| {
            let on = at.cmpgt(Vec3::ZERO).bitmask();
            u32::from(self.cells) >> on & 1 == 1
        };
        AXES.into_iter()
            .filter(move |[axis, ..]| start.dot(*axis) == 0.0)
            .flat_map(|[axis, across, up]| {
                [-1.0, 1.0]
                    .into_iter()
                    .flat_map(move |i| [-1.0, 1.0].map(|j| (axis, [across * i, up * j])))
            })
            .filter_map(move |(axis, sides)| {
                let beside = sides[0] + sides[1];
                let below = solid(beside - axis);
                let holds = (start * beside).min_element() >= 0.0;
                (holds && below != solid(beside + axis)).then_some(Quarter {
                    out: if below { axis } else { -axis },
                    sides,
                })
            })
    }

    fn whole(self) -> bool {
        joined(self.cells) && joined(!self.cells)
    }

    fn sheets_apart(self, start: Vec3) -> f32 {
        if self.whole() {
            return 1.0;
        }
        let far = (start.abs().max_element() / self.soft).min(1.0);
        far * far
    }

    fn slope(self, at: Vec3) -> (f32, Vec3) {
        let part = (at / (2.0 * self.soft) + 0.5).clamp(Vec3::ZERO, Vec3::ONE);
        let blend = part.map(fade);
        let grows = part.map(|t| 6.0 * t * (1.0 - t) / (2.0 * self.soft));
        let of = |cell: u8| f32::from(self.cells >> cell & 1);
        let row = |cell| {
            let (a, b) = (of(cell), of(cell + 1));
            (lerp(a, b, blend.x), (b - a) * grows.x)
        };
        let sheet = |cell| {
            let ((a, ax), (b, bx)) = (row(cell), row(cell + 2));
            let along = Vec2::new(lerp(ax, bx, blend.y), (b - a) * grows.y);
            (lerp(a, b, blend.y), along)
        };
        let ((a, a_slope), (b, b_slope)) = (sheet(0), sheet(4));
        let flat = a_slope.lerp(b_slope, blend.z);
        (lerp(a, b, blend.z), flat.extend((b - a) * grows.z))
    }
}

fn joined(cells: u8) -> bool {
    let mut held = cells.isolate_lowest_one();
    for _ in 0..8 {
        let x = (held & 0x55) << 1 | (held & 0xAA) >> 1;
        let y = (held & 0x33) << 2 | (held & 0xCC) >> 2;
        held |= (x | y | held.rotate_left(4)) & cells;
    }
    held == cells
}
