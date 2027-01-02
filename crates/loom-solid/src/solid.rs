use std::sync::Arc;

use crate::{
    axis::{Axis, each},
    boxes::Bounds,
    list::List,
    number,
    plane::{Corner, GRID, MOST, Planes, Side, dot},
    wide::Wide,
};

/// A flat piece of a skin without a dent. Edge `i` runs from corner `i`, counter-clockwise from outside, and looks away from the piece.
#[derive(Clone, Debug)]
pub struct Face {
    pub side: Side,
    pub edges: List<Side>,
    pub corners: List<Corner>,
}

impl Face {
    /// The same piece as the other side of the skin.
    pub fn turned(mut self) -> Self {
        self.side = self.side.turned();
        self.corners.all.reverse();
        self.edges.all.reverse();
        self.edges.all.rotate_left(1);
        self
    }
}

/// Why no solid, or no mesh of one, came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolidError {
    TooFar,
    Outline,
    Round,
    TooFine,
}

/// A body with an exact skin, in millimetres. Its corners are made on a grid of 1/65536 mm.
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub(crate) planes: Planes,
    pub(crate) faces: Vec<Arc<Face>>,
}

/// The step of the grid that is nearest to a place.
pub fn snap(mm: f64) -> Result<i32, SolidError> {
    let steps = (mm * GRID).round();
    if steps.abs() <= f64::from(MOST) {
        Ok(number::whole(steps))
    } else {
        Err(SolidError::TooFar)
    }
}

pub fn snap_all(mm: [f64; 3]) -> Result<[i32; 3], SolidError> {
    let [x, y, z] = mm.map(snap);
    Ok([x?, y?, z?])
}

impl Solid {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The low and the high corner of the box round it in millimetres, or nothing of an empty solid.
    #[must_use]
    pub fn bounds(&self) -> Option<[[f64; 3]; 2]> {
        let around = Bounds::tight(
            self.faces
                .iter()
                .flat_map(|face| face.corners.iter())
                .map(|corner| &corner.at),
        );
        (!self.is_empty()).then(|| [around.low, around.high].map(|place| place.map(|x| x / GRID)))
    }

    /// Cubic millimetres.
    #[must_use]
    pub fn volume(&self) -> f64 {
        let Some([low, high]) = self.bounds() else {
            return 0.0;
        };
        let middle = each(|axis| axis.of(&low).midpoint(axis.of(&high)));
        let from = |corner: &Corner| each(|axis| axis.of(&corner.at) / GRID - axis.of(&middle));
        let mut six = 0.0;
        for face in &self.faces {
            let [first, rest @ ..] = face.corners.all.as_slice() else {
                continue;
            };
            for two in rest.windows(2) {
                if let [b, c] = two {
                    six += six_volume([from(first), from(b), from(c)]);
                }
            }
        }
        six / 6.0
    }

    /// The solid moved by millimetres.
    pub fn moved(&self, by: [f64; 3]) -> Result<Self, SolidError> {
        let by = snap_all(by)?;
        for place in self.bounds().into_iter().flatten() {
            snap_all(each(|axis| {
                axis.of(&place) + f64::from(axis.of(&by)) / GRID
            }))?;
        }
        Ok(self.placed([Axis::X, Axis::Y, Axis::Z], [false; 3], by))
    }

    /// The solid turned by a quarter round an axis through the origin, counter-clockwise for an eye that the axis points at.
    #[must_use]
    pub fn turned(&self, round: Axis) -> Self {
        let [right, up] = round.view();
        self.placed(
            round.place([up, right], round),
            round.place([true, false], false),
            [0; 3],
        )
    }

    /// The solid as a mirror across an axis at the origin shows it.
    #[must_use]
    pub fn mirrored(&self, across: Axis) -> Self {
        self.placed(
            [Axis::X, Axis::Y, Axis::Z],
            each(|axis| axis == across),
            [0; 3],
        )
    }

    fn placed(&self, from: [Axis; 3], minus: [bool; 3], by: [i32; 3]) -> Self {
        let mut planes = Planes::default();
        let sides: List<Side> = self
            .planes
            .iter()
            .map(|plane| {
                let normal = each(|axis| {
                    if axis.of(&minus) {
                        -axis.of(&from).of(&plane.normal)
                    } else {
                        axis.of(&from).of(&plane.normal)
                    }
                });
                planes.add(normal, plane.offset - dot(normal, by.map(i64::from)))
            })
            .collect();
        let to = |side: Side| {
            let new = sides[number::index(side.id)];
            Side {
                id: new.id,
                back: new.back != side.back,
            }
        };
        let corner = |old: &Corner| {
            old.placed(
                old.planes.map(|id| sides[number::index(id)].id),
                |place, over| {
                    each(|axis| {
                        let part = axis.of(&from).of(&place);
                        let part = if axis.of(&minus) {
                            part.negated()
                        } else {
                            part
                        };
                        part.plus(over.times(Wide::new(i128::from(axis.of(&by)))))
                    })
                },
            )
        };
        let swapped = from != [Axis::X, Axis::Y, Axis::Z];
        let mirrors = swapped != (minus.iter().filter(|other_way| **other_way).count() % 2 == 1);
        let faces = self.faces.iter().map(|old| {
            let new = Face {
                side: to(old.side),
                edges: old.edges.iter().map(|&edge| to(edge)).collect(),
                corners: old.corners.iter().map(corner).collect(),
            };
            Arc::new(if mirrors {
                Face {
                    side: new.side.turned(),
                    ..new
                }
                .turned()
            } else {
                new
            })
        });
        Self {
            faces: faces.collect(),
            planes,
        }
    }
}

pub fn crossed(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    each(|axis| {
        let [u, v] = axis.view();
        u.of(&a) * v.of(&b) - v.of(&a) * u.of(&b)
    })
}

pub fn length(way: [f64; 3]) -> f64 {
    way.iter().map(|part| part * part).sum::<f64>().sqrt()
}

/// Six times the volume between the origin and a triangle.
pub fn six_volume([a, b, c]: [[f64; 3]; 3]) -> f64 {
    let normal = crossed(b, c);
    each(|axis| axis.of(&a) * axis.of(&normal))
        .into_iter()
        .sum()
}
