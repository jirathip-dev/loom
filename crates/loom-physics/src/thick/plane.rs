use super::grid::{Corners, Grid, Shares};
use crate::shape::at_most;
use crate::turn::Turn;
use crate::water::{Goers, Grip};
use crate::world::{index, number};
use crate::{Thing, World};
use glam::{DVec3, Vec3, Vec4};

const NONE: u32 = u32::MAX;
const BACK: f32 = 0.1;
const EDGE: f32 = 0.5;

/// The outside of something beside a place in the matter, as a plane that goes where that goes.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub on: Option<Thing>,
    /// The way out of it and a place on it, in metres from where the matter is told from.
    pub out: Vec3,
    pub foot: Vec3,
    /// How fast it goes there, in metres a second.
    pub goes: Vec3,
    /// How much it rubs for how hard it is pressed.
    pub rubs: f32,
    /// Where it takes hold of what may move, and the way out and the place there in the space of that.
    pub grip: Option<Grip>,
    /// Which side of a sheet it is: 1 for its front, -1 for its back, and between those round its edge.
    pub front: Option<f32>,
    /// How hard the matter pushed it since it was found, times how long.
    pub push: Vec3,
    own: [Vec3; 2],
}

impl Plane {
    pub fn new(on: Option<Thing>, [out, foot]: [Vec3; 2], rubs: f32) -> Self {
        Self {
            on,
            out,
            foot,
            goes: Vec3::ZERO,
            rubs,
            grip: None,
            front: None,
            push: Vec3::ZERO,
            own: [out, foot],
        }
    }

    /// Ties it to what it is the outside of, which is where `goers` has it now.
    pub fn tied(mut self, grip: Option<Grip>, goers: &Goers, from: DVec3) -> Self {
        self.grip = grip;
        if let Some(grip) = &grip {
            let (at, turn) = goers.place(grip);
            let back = turn.inverse();
            let arm = (from + self.foot.as_dvec3() - at).as_vec3();
            self.own = [back.turns(self.out), back.turns(arm)];
        }
        self
    }

    /// Makes it the other side of the same sheet.
    pub fn turn(&mut self) {
        self.out = -self.out;
        self.own[0] = self.out;
        self.front = self.front.map(|own| -own);
    }

    /// Takes it where what it is on has come to.
    pub fn follow(&mut self, goers: &Goers, from: DVec3) {
        let Some(grip) = &mut self.grip else {
            return;
        };
        if let Some(Thing::Soft(_)) = self.on {
            let (at, speed) = goers.drawn(grip);
            self.foot = at - from.as_vec3() + self.own[1];
            self.goes = speed;
            return;
        }
        let (at, turn) = goers.place(grip);
        let [out, arm] = self.own.map(|own| turn.turns(own));
        self.out = out;
        self.foot = (at - from).as_vec3() + arm;
        grip.arm = arm / goers.grain;
        self.goes = goers.speed(grip);
    }

    /// Where a place on it is in the space of what it is on, as that is at rest. On what is hard and may move that is where it was found, however that has turned since.
    pub fn rests(&self, at: DVec3, (goers, world): (&Goers, &World)) -> Option<Vec3> {
        if let (Some(Thing::Piece(id)), Some(_)) = (self.on, &self.grip) {
            return world.piece(id).map(|own| own.middle + self.own[1]);
        }
        goers.rests((self.on, &self.grip), at, world)
    }

    /// Whether it is the other side of a `sheet` than the one that is known: matter gets from one side to the other only round the edge.
    pub fn is_behind(&self, sheet: Option<(Thing, f32)>) -> bool {
        let known = sheet.filter(|own| self.on == Some(own.0));
        known.is_some_and(|own| self.front.is_some_and(|now| own.1 * now < -EDGE))
    }

    pub fn off(&self, at: Vec3) -> f32 {
        (at - self.foot).dot(self.out)
    }

    /// The place on it that is straight under another.
    pub fn foot_of(&self, at: Vec3) -> Vec3 {
        at - self.out * self.off(at)
    }

    /// The place on it that matter at `at` touches. That on a thing is where it was found, since the plane goes on where the thing ends or bends away.
    pub fn met(&self, at: Vec3) -> Vec3 {
        if self.on.is_some() {
            self.foot
        } else {
            self.foot_of(at)
        }
    }

    /// The share of how deep the matter is in it that it is pushed back by in a step, if it is hard, may move and lies on the matter, as `pull` has it. What is soft gives way by itself.
    pub fn back(&self, pull: Vec3) -> f32 {
        let hard = matches!((&self.grip, self.on), (Some(_), Some(Thing::Piece(_))));
        if hard && self.out.dot(pull) > 0.0 {
            BACK
        } else {
            0.0
        }
    }

    /// By how much it changes the speed of matter that `goes` at it, and may come at it as fast as `comes` until it is there. What sticks to it gets slower by `clings` for that.
    pub fn stops(&self, goes: Vec3, comes: f32, clings: f32) -> Vec3 {
        let past = goes - self.goes;
        let into = -past.dot(self.out);
        let along = past + self.out * into;
        let by = (into - comes).max(-clings);
        let rubs = self.rubs * by.max(0.0) + clings;
        self.out * by - at_most(along, rubs)
    }
}

/// A corner of the grid as the matter on one side of a wall has it, which is behind that wall or close before it.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    /// Which corner of the grid it is.
    pub corner: u32,
    /// By how much the wall changed its speed in the step.
    pub push: Vec3,
    on: Option<Thing>,
    out: Vec3,
    /// How far the nearest of what comes to it is from the wall, and which of its place that is and of the planes beside it.
    pub off: f32,
    pub by: [usize; 2],
    next: u32,
}

/// The sides of walls that each corner has.
#[derive(Default)]
pub struct Sides {
    pub each: Vec<Side>,
    first: Vec<u32>,
    behind: Vec<(usize, f32, u32)>,
}

impl Sides {
    pub fn clear(&mut self) {
        self.each.clear();
        self.first.clear();
    }

    fn side(
        &mut self,
        (corner, grid): (u32, &mut Grid),
        plane: &Plane,
        (off, by): (f32, [usize; 2]),
    ) -> u32 {
        let corner = index(corner);
        if self.first.len() <= corner {
            self.first.resize(corner + 1, NONE);
        }
        let first = self.first.get(corner).copied().unwrap_or(NONE);
        let mut own = index(first);
        while let Some(side) = self.each.get_mut(own) {
            if side.on == plane.on && side.out.dot(plane.out) > 0.0 {
                if off < side.off {
                    (side.off, side.by) = (off, by);
                }
                return side.corner;
            }
            own = index(side.next);
        }
        let last = self.each.len();
        let own = grid.more();
        self.each.push(Side {
            corner: own,
            push: Vec3::ZERO,
            on: plane.on,
            out: plane.out,
            off,
            by,
            next: first,
        });
        if let Some(first) = self.first.get_mut(corner) {
            *first = number(last);
        }
        own
    }

    /// Gives the place that of each of its `corners` which the matter on its side of the walls has. One that is behind more than one of the planes is behind that which it is deepest in.
    pub fn part(
        &mut self,
        (walls, near): (&[Plane], f32),
        (place, at, shares): (usize, Vec3, &Shares),
        (corners, grid): (&mut Corners, &mut Grid),
    ) {
        let mut behind = std::mem::take(&mut self.behind);
        behind.clear();
        let mut deepest = [Vec4::splat(near); 9];
        for (own, plane) in walls.iter().enumerate() {
            let far = shares.off.map(|off| off * plane.out);
            let off = plane.off(at);
            let its = deeper(&mut deepest, off, far);
            if its != 0 {
                for (_, _, others) in &mut behind {
                    *others &= !its;
                }
                behind.push((own, off, its));
            }
        }
        for (number, far, its) in &behind {
            let Some(wall) = walls.get(*number) else {
                continue;
            };
            let mut left = *its;
            while left != 0 {
                if let Some(corner) = corners.get_mut(index(left.trailing_zeros())) {
                    *corner = self.side((*corner, grid), wall, (*far, [place, *number]));
                }
                left &= left - 1;
            }
        }
        self.behind = behind;
    }
}

fn deeper(deepest: &mut [Vec4; 9], off: f32, [low, middle, high]: [Vec3; 3]) -> u32 {
    let deep = Vec4::new(low.z, middle.z, high.z, f32::INFINITY);
    let mut its = 0;
    let mut bit = 0;
    let mut rows = deepest.iter_mut();
    for x in [low.x, middle.x, high.x] {
        for (y, row) in [low.y, middle.y, high.y].into_iter().zip(rows.by_ref()) {
            let gap = deep + (off + x + y);
            its |= gap.cmplt(*row).bitmask() << bit;
            *row = row.min(gap);
            bit += 3;
        }
    }
    its
}
