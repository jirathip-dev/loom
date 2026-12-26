use crate::{Brushes, Shape, Surface, tr, units};
use loom_render::{Mat4, Vec3};
use std::f32::consts::TAU;

/// A turn about one axis, in radians.
#[derive(Clone, Copy, Debug)]
pub enum Turn {
    X(f32),
    Y(f32),
    Z(f32),
}

/// One row of a look: a brush put down once or more, or the place where the rows after it are laid.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    what: What<'a>,
    at: [f32; 3],
    turns: [Option<Turn>; 2],
    scale: f32,
    times: Times,
}

#[derive(Clone, Copy, Debug)]
enum What<'a> {
    Put(Surface, Shape, [f32; 3], u32),
    Grow(Shape, [f32; 3], u32, f32),
    All(&'a [Part<'a>]),
    Place,
}

#[derive(Clone, Copy, Debug)]
enum Times {
    Mirrored(&'static [[f32; 2]]),
    Ring(i32, f32),
}

const ONCE: [f32; 2] = [1., 1.];

const fn part(what: What<'_>, at: [f32; 3]) -> Part<'_> {
    Part {
        what,
        at,
        turns: [None; 2],
        scale: 1.,
        times: Times::Mirrored(&[ONCE]),
    }
}

/// A shape of a surface, with its middle at a place.
#[must_use]
pub const fn put(
    of: Surface,
    shape: Shape,
    at: [f32; 3],
    size: [f32; 3],
    tint: u32,
) -> Part<'static> {
    part(What::Put(of, shape, size, tint), at)
}

#[must_use]
pub const fn block(of: Surface, at: [f32; 3], size: [f32; 3], tint: u32) -> Part<'static> {
    put(of, Shape::Block, at, size, tint)
}

#[must_use]
pub const fn ball(of: Surface, at: [f32; 3], size: [f32; 3], tint: u32) -> Part<'static> {
    put(of, Shape::Ball, at, size, tint)
}

#[must_use]
pub const fn post(of: Surface, at: [f32; 3], size: [f32; 3], tint: u32) -> Part<'static> {
    put(of, Shape::Post, at, size, tint)
}

#[must_use]
pub const fn cone(of: Surface, at: [f32; 3], size: [f32; 3], tint: u32) -> Part<'static> {
    put(of, Shape::Cone, at, size, tint)
}

/// Something that grows, and bends in the wind as far as `sway` says.
#[must_use]
pub const fn grow(
    shape: Shape,
    at: [f32; 3],
    size: [f32; 3],
    tint: u32,
    sway: f32,
) -> Part<'static> {
    part(What::Grow(shape, size, tint, sway), at)
}

/// Rows that belong together, as one.
#[must_use]
pub const fn all<'a>(rows: &'a [Part<'a>]) -> Part<'a> {
    part(What::All(rows), [0.; 3])
}

/// Where the rows after this one are laid, until the next such row.
#[must_use]
pub const fn on(at: [f32; 3]) -> Part<'static> {
    part(What::Place, at)
}

impl Part<'_> {
    #[must_use]
    pub const fn turn(mut self, turn: Turn) -> Self {
        self.turns = [Some(turn), None];
        self
    }

    #[must_use]
    pub const fn turns(mut self, first: Turn, then: Turn) -> Self {
        self.turns = [Some(first), Some(then)];
        self
    }

    #[must_use]
    pub const fn sized(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    const fn mirrored(mut self, sides: &'static [[f32; 2]]) -> Self {
        self.times = Times::Mirrored(sides);
        self
    }

    /// On the left as on the right.
    #[must_use]
    pub const fn both(self) -> Self {
        self.mirrored(&[[-1., 1.], [1., 1.]])
    }

    /// Behind as in front.
    #[must_use]
    pub const fn ends(self) -> Self {
        self.mirrored(&[[1., -1.], [1., 1.]])
    }

    /// At all four corners.
    #[must_use]
    pub const fn four(self) -> Self {
        self.mirrored(&[[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]])
    }

    /// So many times round the middle, the first one `from` steps on.
    #[must_use]
    pub const fn ring(mut self, count: i32, from: f32) -> Self {
        self.times = Times::Ring(count, from);
        self
    }

    fn places(&self, at: Mat4, sides: [f32; 2]) -> Vec<(Mat4, [f32; 2])> {
        match self.times {
            Times::Mirrored(all) => {
                let sides = all.iter().map(|[x, z]| [x * sides[0], z * sides[1]]);
                sides.map(|sides| (self.place(at, sides), sides)).collect()
            }
            Times::Ring(count, from) => {
                let turn = |n| (units::scalar(n) + from) * TAU / units::scalar(count);
                let turns = (0..count).map(|n| at * Turn::Y(turn(n)).seen(sides));
                turns.map(|at| (self.place(at, sides), sides)).collect()
            }
        }
    }

    fn place(&self, at: Mat4, sides: [f32; 2]) -> Mat4 {
        let [x, y, z] = self.at;
        let turns = self.turns.iter().flatten().map(|turn| turn.seen(sides));
        let place = at * tr(x * sides[0], y, z * sides[1]);
        turns.fold(place, |at, turn| at * turn) * Mat4::from_scale(Vec3::splat(self.scale))
    }
}

impl Turn {
    fn seen(self, [x, z]: [f32; 2]) -> Mat4 {
        match self {
            Self::X(turn) => Mat4::from_rotation_x(turn * z),
            Self::Y(turn) => Mat4::from_rotation_y(turn * x * z),
            Self::Z(turn) => Mat4::from_rotation_z(turn * x),
        }
    }
}

/// Brushes held at a place.
#[derive(Debug)]
pub struct Held<'a> {
    b: &'a mut Brushes,
    at: Mat4,
}

impl Brushes {
    /// These brushes at a place, ready to lay rows there.
    #[must_use]
    pub const fn at(&mut self, at: Mat4) -> Held<'_> {
        Held { b: self, at }
    }
}

impl Held<'_> {
    /// Puts down all the rows of a look.
    pub fn lay(self, rows: &[Part]) {
        lay(self.b, self.at, ONCE, rows);
    }
}

fn lay(b: &mut Brushes, at: Mat4, sides: [f32; 2], rows: &[Part]) {
    let mut under = vec![(at, sides)];
    for row in rows {
        if matches!(row.what, What::Place) {
            under = row.places(at, sides);
            continue;
        }
        for &(at, sides) in &under {
            for (at, sides) in row.places(at, sides) {
                match row.what {
                    What::Put(of, shape, size, tint) => b.put(of, shape, at, size, tint),
                    What::Grow(shape, size, tint, sway) => b.grow(shape, at, size, tint, sway),
                    What::All(rows) => lay(b, at, sides, rows),
                    What::Place => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
