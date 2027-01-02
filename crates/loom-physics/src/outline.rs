use crate::shape::{FURTHEST, finite_or, unit};
use crate::turn::Turn;
use crate::{Part, Piece, Shape};
use glam::{Quat, Vec3};

const HALVINGS: u8 = 5;

/// A shape as plain points and triangles, in the space of its piece: all within `round` metres of the triangles, whose fronts are outside. A ball is one triangle with its three corners in one place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub round: f32,
}

fn rim() -> Vec<Vec3> {
    let mut rim = vec![Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z];
    for _ in 0..HALVINGS {
        let next = rim.iter().cycle().skip(1);
        let halved = rim.iter().zip(next);
        rim = halved
            .flat_map(|(a, b)| [*a, (*a + *b).normalize_or_zero()])
            .collect();
    }
    rim
}

fn block(half: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let sides = [-1.0, 1.0];
    let row = |z: f32| sides.map(|y| sides.map(|x| Vec3::new(x, y, z) * half));
    let quads = [
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [2, 6, 7, 3],
        [0, 1, 5, 4],
        [4, 5, 7, 6],
        [0, 2, 3, 1],
    ];
    let halves = quads.map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
    (sides.map(row).concat().concat(), halves.concat())
}

fn drum(half: f32, radius: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let rim = rim();
    let up = Vec3::Y * half;
    let ends = |at: &Vec3| [*at * radius + up, *at * radius - up];
    let mut points: Vec<Vec3> = rim.iter().flat_map(ends).collect();
    let around = u32::try_from(points.len()).unwrap_or_default();
    let (top, foot) = (around, around + 1);
    points.extend([up, -up]);
    let side = |a: u32| {
        let b = (a + 2) % around;
        [
            [a, b, a + 1],
            [a + 1, b, b + 1],
            [top, b, a],
            [foot, a + 1, b + 1],
        ]
    };
    (points, (0..around).step_by(2).flat_map(side).collect())
}

impl From<Part> for Outline {
    fn from(part: Part) -> Self {
        let (points, triangles, round) = match part.shape.sound() {
            Shape::Ball { radius } => (vec![Vec3::ZERO], vec![[0; 3]], radius),
            Shape::Capsule { half, radius } => (
                vec![Vec3::Y * half, Vec3::Y * -half],
                vec![[0, 1, 1]],
                radius,
            ),
            Shape::Block { half } => {
                let (points, triangles) = block(half);
                (points, triangles, 0.0)
            }
            Shape::Drum { half, radius } => {
                let (points, triangles) = drum(half, radius);
                (points, triangles, 0.0)
            }
        };
        let turn = unit(part.turn).unwrap_or(Quat::IDENTITY);
        let near = |at: f32| finite_or(at, 0.0).clamp(-FURTHEST, FURTHEST);
        let at = Vec3::from_array(part.at.to_array().map(near));
        Self {
            points: points
                .into_iter()
                .map(|point| at + turn.turns(point))
                .collect(),
            triangles,
            round,
        }
    }
}

impl Piece {
    /// The outline of each of its parts, for a caller that finds where the piece meets what is no piece. `matrix` puts them where the piece is.
    pub fn outlines(&self) -> impl Iterator<Item = Outline> {
        self.parts.iter().map(|part| {
            let at = part.at + self.middle;
            Outline::from(Part { at, ..*part })
        })
    }
}
