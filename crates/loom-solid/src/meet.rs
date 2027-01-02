use crate::{
    axis::{Axis, each},
    boxes::Bounds,
    fill::sign,
    number,
    plane::cross,
};

/// A place in whole numbers of 2^-24 mm.
pub type Place = [i64; 3];

pub fn way(from: Place, to: Place) -> [i64; 3] {
    each(|axis| axis.of(&to) - axis.of(&from))
}

pub fn normal([a, b, c]: [Place; 3]) -> [i128; 3] {
    cross(way(a, b), way(a, c))
}

/// A triangle with an area. Places keep within 2^34, so each product here stays under 2^112 of an `i128`.
pub struct Triangle {
    corners: [Place; 3],
    normal: [i128; 3],
    steepest: Axis,
}

impl Triangle {
    pub fn new(corners: [Place; 3]) -> Self {
        let normal = normal(corners);
        Self {
            corners,
            normal,
            steepest: Axis::longest(&normal.map(number::float_long)),
        }
    }

    pub fn bounds(&self) -> Bounds {
        Bounds::tight(&self.corners.map(|corner| corner.map(number::float)))
    }

    pub fn is_flat(&self) -> bool {
        self.normal == [0; 3]
    }

    pub fn edges(&self) -> impl Iterator<Item = [Place; 2]> {
        let [a, b, c] = self.corners;
        [[a, b], [b, c], [c, a]].into_iter()
    }

    /// Whether two triangles that share an edge lie on each other.
    pub fn covers(&self, other: &Self) -> bool {
        self.edges().any(|[a, b]| {
            let holds = |end: &Place| other.corners.contains(end);
            let third = other.corners.iter().find(|end| ![a, b].contains(end));
            holds(&a)
                && holds(&b)
                && third
                    .is_some_and(|&end| self.above(end) == 0 && self.turn_as_mine([a, b, end]) > 0)
        })
    }

    /// Whether two triangles that share no edge have more in common than a corner of both.
    pub fn cuts(&self, other: &Self) -> bool {
        self.reaches(other) || other.reaches(self)
    }

    fn reaches(&self, other: &Self) -> bool {
        self.edges().any(|ends| {
            !ends.iter().any(|end| other.corners.contains(end)) && other.is_hit_by(ends)
        })
    }

    fn is_hit_by(&self, [from, to]: [Place; 2]) -> bool {
        match [from, to].map(|end| self.above(end)) {
            [0, 0] => {
                let outside = self.edges().any(|[a, b]| {
                    [from, to]
                        .iter()
                        .all(|&end| self.turn_as_mine([a, b, end]) < 0)
                });
                let sides = self
                    .corners
                    .map(|corner| self.turn_as_mine([from, to, corner]));
                !outside && sides != [1; 3] && sides != [-1; 3]
            }
            [1, 1] | [-1, -1] => false,
            _ => {
                let round = |[a, b]: [Place; 2]| over(normal([from, to, a]), way(from, b));
                let mut sides = [false; 2];
                for side in self.edges().map(round) {
                    sides = [sides[0] || side > 0, sides[1] || side < 0];
                }
                sides != [true; 2]
            }
        }
    }

    fn above(&self, place: Place) -> i32 {
        over(self.normal, way(self.corners[0], place))
    }

    fn turn_as_mine(&self, places: [Place; 3]) -> i32 {
        sign(self.steepest.of(&normal(places))) * sign(self.steepest.of(&self.normal))
    }
}

fn over(normal: [i128; 3], way: [i64; 3]) -> i32 {
    let parts = each(|axis| axis.of(&normal) * i128::from(axis.of(&way)));
    sign(parts.into_iter().sum())
}

#[cfg(test)]
mod tests;
