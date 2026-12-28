use glam::{Mat3, Quat, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

const LIGHTEST: f32 = 0.001;
const HEAVIEST: f32 = 1e6;
const LYING: f32 = 0.35;
const ROUND: f32 = 0.99;
const LEAST: f32 = 0.005;
const MOST: f32 = 1000.0;
/// The furthest anything is from the middle of the world or of its piece, in metres.
pub const FURTHEST: f32 = 1e6;
/// The most newtons or newton metres anything is given: ten times what lifts the heaviest piece.
pub const FIRMEST: f32 = 1e18;
const HALF_ROOT_3: f32 = 0.866_025_4;
const RIM: [(f32, f32); 12] = [
    (1.0, 0.0),
    (HALF_ROOT_3, 0.5),
    (0.5, HALF_ROOT_3),
    (0.0, 1.0),
    (-0.5, HALF_ROOT_3),
    (-HALF_ROOT_3, 0.5),
    (-1.0, 0.0),
    (-HALF_ROOT_3, -0.5),
    (-0.5, -HALF_ROOT_3),
    (0.0, -1.0),
    (0.5, -HALF_ROOT_3),
    (HALF_ROOT_3, -0.5),
];

/// A convex shape about its own middle, in metres; a capsule and a drum stand along y, and a capsule's `half` leaves out its round ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Ball { radius: f32 },
    Capsule { half: f32, radius: f32 },
    Block { half: Vec3 },
    Drum { half: f32, radius: f32 },
}

/// One shape of a piece: where it is, how it is turned and how many kilograms a cubic metre of it weighs, from 0.001 to a million.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub shape: Shape,
    pub at: Vec3,
    pub turn: Quat,
    pub density: f32,
}

impl From<Shape> for Part {
    fn from(shape: Shape) -> Self {
        Self {
            shape,
            at: Vec3::ZERO,
            turn: Quat::IDENTITY,
            density: 500.0,
        }
    }
}

pub fn finite_or(value: f32, other: f32) -> f32 {
    if value.is_finite() { value } else { other }
}

/// `of`, no longer than `most`, without the overflow a square of its length may meet; nothing if it is not finite.
pub fn at_most(of: Vec3, most: f32) -> Vec3 {
    if !of.is_finite() {
        return Vec3::ZERO;
    }
    let big = of.abs().max_element();
    let of = if big > most { of / big * most } else { of };
    of.clamp_length_max(most)
}

/// `turn` made one long, without the overflow its square may meet; none if it is no turn.
pub fn unit(turn: Quat) -> Option<Quat> {
    let big = Vec4::from(turn).abs().max_element();
    let turn = Quat::from_vec4(Vec4::from(turn) / big).normalize();
    turn.is_normalized().then_some(turn)
}

pub fn held_in(at: Vec3) -> Vec3 {
    at.clamp(Vec3::splat(-FURTHEST), Vec3::splat(FURTHEST))
}

/// A part whose numbers are all of use.
pub fn sound_part(part: Part) -> Part {
    Part {
        shape: part.shape.sound(),
        at: if part.at.is_finite() {
            held_in(part.at)
        } else {
            Vec3::ZERO
        },
        turn: unit(part.turn).unwrap_or(Quat::IDENTITY),
        density: finite_or(part.density, 500.0).clamp(LIGHTEST, HEAVIEST),
    }
}

fn size(value: f32) -> f32 {
    finite_or(value, LEAST).clamp(LEAST, MOST)
}

impl Shape {
    pub(crate) fn sound(self) -> Self {
        match self {
            Self::Ball { radius } => Self::Ball {
                radius: size(radius),
            },
            Self::Capsule { half, radius } => Self::Capsule {
                half: size(half),
                radius: size(radius),
            },
            Self::Block { half } => Self::Block {
                half: Vec3::new(size(half.x), size(half.y), size(half.z)),
            },
            Self::Drum { half, radius } => Self::Drum {
                half: size(half),
                radius: size(radius),
            },
        }
    }

    pub(crate) fn volume_and_spread(self) -> (f32, Vec3) {
        match self {
            Self::Ball { radius: r } => (4.0 / 3.0 * PI * r * r * r, Vec3::splat(0.4 * r * r)),
            Self::Capsule { half: h, radius: r } => {
                let (tube, ends) = (PI * r * r * 2.0 * h, 4.0 / 3.0 * PI * r * r * r);
                let along = tube * r * r / 2.0 + ends * 0.4 * r * r;
                let across = tube * (r * r / 4.0 + h * h / 3.0)
                    + ends * (0.4 * r * r + h * h + 0.75 * h * r);
                let all = tube + ends;
                (all, Vec3::new(across, along, across) / all)
            }
            Self::Block { half } => {
                let square = half * half;
                let spread = Vec3::new(
                    square.y + square.z,
                    square.x + square.z,
                    square.x + square.y,
                );
                (8.0 * half.x * half.y * half.z, spread / 3.0)
            }
            Self::Drum { half: h, radius: r } => {
                let across = r * r / 4.0 + h * h / 3.0;
                (PI * r * r * 2.0 * h, Vec3::new(across, r * r / 2.0, across))
            }
        }
    }

    pub(crate) fn reach(self) -> f32 {
        match self {
            Self::Ball { radius } => radius,
            Self::Capsule { half, radius } => half + radius,
            Self::Block { half } => half.length(),
            Self::Drum { half, radius } => (half * half + radius * radius).sqrt(),
        }
    }

    pub(crate) fn rolls_on(self) -> f32 {
        match self {
            Self::Ball { radius } | Self::Capsule { radius, .. } | Self::Drum { radius, .. } => {
                radius
            }
            Self::Block { .. } => 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Face {
    pub normal: Vec3,
    pub corners: Vec<Vec3>,
}

impl Face {
    pub fn sides(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let next = self.corners.iter().cycle().skip(1);
        self.corners.iter().copied().zip(next.copied())
    }

    pub fn middle(&self) -> Vec3 {
        let count = self.corners.iter().map(|_| 1.0).sum::<f32>();
        self.corners.iter().sum::<Vec3>() / f32::max(count, 1.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tube {
    pub along: Vec3,
    pub half: f32,
    pub radius: f32,
}

#[derive(Clone, Debug)]
pub struct Hull {
    pub centre: Vec3,
    pub corners: Vec<Vec3>,
    pub faces: Vec<Face>,
    pub edges: Vec<(Vec3, Vec3)>,
    pub ways: Vec<Vec3>,
    pub tube: Option<Tube>,
}

#[derive(Clone, Debug)]
pub enum Placed {
    Round { from: Vec3, to: Vec3, radius: f32 },
    Hull(Hull),
}

impl Tube {
    pub fn lies_on(&self, normal: Vec3) -> bool {
        self.along.dot(normal).abs() < LYING
    }

    pub fn rim(&self, centre: Vec3, way: Vec3) -> [Vec3; 2] {
        let out = way - self.along * way.dot(self.along);
        let level = out.length_squared() < 1e-6 * way.length_squared();
        let out = if level {
            Vec3::ZERO
        } else {
            out.normalize_or_zero() * self.radius
        };
        [1.0, -1.0].map(|end| centre + self.along * (self.half * end) + out)
    }
}

impl Hull {
    fn block(centre: Vec3, axes: Mat3, half: Vec3) -> Self {
        let (x, y, z) = (
            axes.x_axis * half.x,
            axes.y_axis * half.y,
            axes.z_axis * half.z,
        );
        let mut corners = Vec::with_capacity(8);
        for (i, j) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            corners.extend([1.0, -1.0].map(|k| centre + x * i + y * j + z * k));
        }
        let ways = [axes.x_axis, axes.y_axis, axes.z_axis];
        let mut faces = Vec::with_capacity(6);
        for (normal, out, u, v) in [
            (axes.x_axis, x, y, z),
            (axes.y_axis, y, z, x),
            (axes.z_axis, z, x, y),
        ] {
            faces.push(Face {
                normal,
                corners: [u + v, v - u, -u - v, u - v]
                    .map(|c| centre + out + c)
                    .to_vec(),
            });
            faces.push(Face {
                normal: -normal,
                corners: [u + v, u - v, -u - v, v - u]
                    .map(|c| centre - out + c)
                    .to_vec(),
            });
        }
        let mut edges = Vec::with_capacity(12);
        for (along, u, v) in [(x, y, z), (y, z, x), (z, x, y)] {
            edges.extend([u + v, v - u, -u - v, u - v].map(|c| {
                let middle = centre + c;
                (middle - along, middle + along)
            }));
        }
        Self {
            centre,
            corners,
            faces,
            edges,
            ways: ways.to_vec(),
            tube: None,
        }
    }

    fn drum(centre: Vec3, axes: Mat3, half: f32, radius: f32) -> Self {
        let along = axes.y_axis;
        let up = along * half;
        let rim = RIM.map(|(c, s)| (axes.x_axis * c + axes.z_axis * s) * radius);
        let next = || rim.iter().cycle().skip(1);
        let mut faces: Vec<Face> = rim
            .iter()
            .zip(next())
            .map(|(&a, &b)| Face {
                normal: (a + b).normalize_or_zero(),
                corners: [a - up, a + up, b + up, b - up]
                    .map(|c| centre + c)
                    .to_vec(),
            })
            .collect();
        let cap = |up: Vec3, normal| Face {
            normal,
            corners: rim.iter().map(|c| centre + up + *c).collect(),
        };
        let mut top = cap(up, along);
        top.corners.reverse();
        faces.extend([top, cap(-up, -along)]);
        let mut edges: Vec<_> = rim
            .iter()
            .map(|c| (centre + *c - up, centre + *c + up))
            .collect();
        for end in [up, -up] {
            let round = rim.iter().zip(next());
            edges.extend(round.map(|(a, b)| (centre + end + *a, centre + end + *b)));
        }
        let chords = rim.iter().zip(next()).take(6);
        let mut ways = vec![along];
        ways.extend(chords.map(|(a, b)| (*b - *a).normalize_or_zero()));
        Self {
            centre,
            corners: rim
                .iter()
                .flat_map(|c| [centre + *c + up, centre + *c - up])
                .collect(),
            faces,
            edges,
            ways,
            tube: Some(Tube {
                along,
                half,
                radius,
            }),
        }
    }

    pub fn moved(&self, by: Vec3) -> Self {
        let mut moved = self.clone();
        moved.centre += by;
        for corner in &mut moved.corners {
            *corner += by;
        }
        for corner in moved.faces.iter_mut().flat_map(|face| &mut face.corners) {
            *corner += by;
        }
        for (from, to) in &mut moved.edges {
            *from += by;
            *to += by;
        }
        moved
    }

    pub fn support(&self, way: Vec3) -> Vec3 {
        if let Some(tube) = &self.tube {
            let [a, b] = tube.rim(self.centre, way);
            return if way.dot(tube.along) >= 0.0 { a } else { b };
        }
        let (mut best, mut far) = (self.centre, f32::NEG_INFINITY);
        for corner in &self.corners {
            let along = corner.dot(way);
            if along > far {
                (best, far) = (*corner, along);
            }
        }
        best
    }
}

impl Placed {
    pub fn new(shape: Shape, at: Vec3, turn: Quat) -> Self {
        let axes = Mat3::from_quat(turn);
        match shape {
            Shape::Ball { radius } => Self::Round {
                from: at,
                to: at,
                radius,
            },
            Shape::Capsule { half, radius } => Self::Round {
                from: at - axes.y_axis * half,
                to: at + axes.y_axis * half,
                radius,
            },
            Shape::Block { half } => Self::Hull(Hull::block(at, axes, half)),
            Shape::Drum { half, radius } => Self::Hull(Hull::drum(at, axes, half, radius)),
        }
    }

    /// The same shape, further on by `by`.
    pub fn moved(&self, by: Vec3) -> Self {
        match self {
            Self::Round { from, to, radius } => Self::Round {
                from: *from + by,
                to: *to + by,
                radius: *radius,
            },
            Self::Hull(hull) => Self::Hull(hull.moved(by)),
        }
    }

    /// From its core to its outside at `at`, met along `way` out of it, where it is round there; none where it is not.
    pub fn round(&self, at: Vec3, way: Vec3) -> Vec3 {
        match self {
            Self::Round { radius, .. } => way * *radius,
            Self::Hull(hull) => hull.tube.map_or(Vec3::ZERO, |tube| {
                let off = at - hull.centre;
                let out = (off - tube.along * off.dot(tube.along)).normalize_or_zero();
                let round = out.dot(way) > ROUND && off.dot(tube.along).abs() <= tube.half * 1.01;
                if round { out * tube.radius } else { Vec3::ZERO }
            }),
        }
    }

    /// How far turning by `turn` about `centre` takes any side of it at most: a round thing may roll and stay where it is.
    pub fn swing(&self, centre: Vec3, turn: Vec3) -> f32 {
        let far = |at: Vec3| turn.cross(at - centre).length();
        match self {
            Self::Round { from, to, .. } => far(*from).max(far(*to)),
            Self::Hull(hull) => hull.tube.map_or_else(
                || hull.corners.iter().copied().map(far).fold(0.0, f32::max),
                |tube| {
                    let [one, other] = tube.rim(hull.centre, tube.along).map(far);
                    one.max(other) + turn.cross(tube.along).length() * tube.radius
                },
            ),
        }
    }

    /// The points it is the hull of, and how thick it is about them.
    pub fn points(&self) -> (Vec<Vec3>, f32) {
        match self {
            Self::Round { from, to, radius } if from == to => (vec![*from], *radius),
            Self::Round { from, to, radius } => (vec![*from, *to], *radius),
            Self::Hull(hull) => (hull.corners.clone(), 0.0),
        }
    }

    /// How far out it goes along `way`.
    pub fn level(&self, way: Vec3) -> f32 {
        match self {
            Self::Round { from, to, radius } => from.dot(way).max(to.dot(way)) + radius,
            Self::Hull(hull) => hull.support(way).dot(way),
        }
    }

    pub fn bounds(&self) -> [Vec3; 2] {
        match self {
            Self::Round { from, to, radius } => {
                let round = Vec3::splat(*radius);
                [from.min(*to) - round, from.max(*to) + round]
            }
            Self::Hull(hull) => {
                let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
                hull.corners
                    .iter()
                    .fold(start, |[low, high], c| [low.min(*c), high.max(*c)])
            }
        }
    }
}
