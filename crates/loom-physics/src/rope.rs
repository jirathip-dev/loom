use crate::shape::finite_or;
use crate::{Hold, Kind, Part, Piece, PieceId, Shape, World};
use glam::{Quat, Vec3};

const LONGEST: f32 = 1000.0;

/// What a rope is made of: links of `thick` metres' radius, held end to end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rope {
    pub length: f32,
    pub links: u16,
    pub thick: f32,
    pub density: f32,
    /// How far one link bends from the last, in radians, and what resists it, in newton metres.
    pub bend: f32,
    pub stiffness: f32,
}

impl Default for Rope {
    fn default() -> Self {
        Self {
            length: 2.0,
            links: 16,
            thick: 0.02,
            density: 900.0,
            bend: 1.2,
            stiffness: 0.002,
        }
    }
}

impl Rope {
    fn way(&self, [from, to]: [Vec3; 2]) -> impl Fn(f32) -> Vec3 {
        let far = to - from;
        let length = finite_or(self.length, 0.0).max(far.length());
        let deep = 0.5 * (length * length - far.length_squared()).max(0.0).sqrt();
        let low = from + far * 0.5 - Vec3::Y * deep;
        move |share| {
            if share < 0.5 {
                from.lerp(low, share * 2.0)
            } else {
                low.lerp(to, share * 2.0 - 1.0)
            }
        }
    }

    fn links(&self, ends: [Vec3; 2]) -> Option<Vec<(Piece, Vec3, Vec3)>> {
        let count = self.links.max(1);
        let way = self.way(ends);
        let thick = finite_or(self.thick, 0.0).max(0.0);
        let link = |i: u16| {
            let [from, to] = [i, i + 1].map(|at| way(f32::from(at) / f32::from(count)));
            let long = from.distance(to);
            if !from.is_finite() || !to.is_finite() || long > LONGEST {
                return None;
            }
            let along = (to - from).try_normalize().unwrap_or(Vec3::NEG_Y);
            let shape = Shape::Capsule {
                half: (long * 0.5 - thick).max(0.001),
                radius: thick,
            };
            let part = Part {
                density: self.density,
                ..Part::from(shape)
            };
            let turn = Quat::from_rotation_arc(Vec3::Y, along);
            let piece = Piece::new(Kind::Free, [part]).placed((from + to) * 0.5, turn);
            Some((piece, from, along))
        };
        (0..count).map(link).collect()
    }

    /// Hangs the rope between two pieces, between two points of one, or from the first alone, and gives its links in order; what it is longer than the way there hangs down. The two pieces are tied as well, by `World::tie`, and still push each other away. None, and nothing is added, if a piece is gone or a number is no good.
    pub fn hang(
        &self,
        world: &mut World,
        pieces: (PieceId, Option<PieceId>),
        ends: [Vec3; 2],
    ) -> Option<Vec<PieceId>> {
        let (first, last) = pieces;
        world.piece(first)?;
        if let Some(last) = last {
            world.piece(last)?;
        }
        let planned = self.links(ends)?;
        let hold = Hold::Ball {
            swing: self.bend,
            twist: 0.3,
            stiffness: self.stiffness,
        };
        let free = Hold::Ball {
            swing: f32::MAX,
            twist: f32::MAX,
            stiffness: self.stiffness,
        };
        let long = finite_or(self.length, 0.0).max(ends[0].distance(ends[1]));
        let mut links = Vec::with_capacity(planned.len());
        let mut before = first;
        for (link, from, along) in planned {
            let link = world.add(link);
            let bent = if links.is_empty() { free } else { hold };
            world.join([before, link], from, along, bent)?;
            links.push(link);
            before = link;
        }
        if let Some(last) = last {
            world.join([before, last], ends[1], Vec3::Y, free)?;
            if first != last {
                world.tie([first, last], ends, long)?;
            }
        }
        Some(links)
    }
}
