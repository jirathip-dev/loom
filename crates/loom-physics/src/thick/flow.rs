use super::grid::{Corners, Grid, Shares};
use super::plane::{Plane, Sides};
use super::strain::{Bearing, Strain};
use super::told::{Load, Telling};
use crate::drops::{Around, Before};
use crate::shape::at_most;
use crate::solve::FASTEST;
use crate::water::Goers;
use crate::{Thing, World};
use glam::{DVec3, Mat3, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How far from a place all is that it may feel, in grains.
pub const REACH: f32 = 5.0;
const BEYOND: f32 = 1.0;
const TURNED: f32 = 0.5;
const EARLY: f32 = 0.5;
const SEEN: f32 = 0.25;
const HELD: f32 = 0.3;
const LIFTS: f32 = 0.1;
const COLUMN: f32 = 1.1;
const NEAR: f32 = 1.0;
const CROSSED: f32 = 2.0;
const RESTS: f32 = 0.5;
const TOUCHES: f32 = 0.25;
const LEAST: f32 = 1e-3;
const LEAVES: f32 = 0.02;

/// Matter at one place: where, how fast it goes there and how that differs round it, and how it is strained.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crumb {
    pub at: Vec3,
    pub velocity: Vec3,
    turns: Mat3,
    strain: Strain,
    sheet: Option<(Thing, f32)>,
}

impl Crumb {
    pub fn new(at: Vec3, velocity: Vec3) -> Self {
        Self {
            at,
            velocity,
            turns: Mat3::ZERO,
            strain: Strain::default(),
            sheet: None,
        }
    }

    /// Forgets which side of a sheet it was on, unless that `stays`.
    pub fn parts(&mut self, stays: &dyn Fn(Thing) -> bool) {
        self.sheet = self.sheet.filter(|own| stays(own.0));
    }

    /// Lets it lie still, strained as it is.
    pub fn stop(&mut self) {
        (self.velocity, self.turns) = (Vec3::ZERO, Mat3::ZERO);
        self.strain.calm();
    }
}

#[derive(Default)]
struct Beside {
    planes: Vec<Plane>,
    left: f32,
    far: f32,
    cell: Option<(u64, usize)>,
}

/// What all of the matter feels alike in one step.
pub struct Sizes {
    pub from: DVec3,
    pub grain: f32,
    pub h: f32,
    pub gravity: Vec3,
    pub bearing: Bearing,
    /// How fast the fastest thing near it goes.
    pub fast: f32,
}

impl Sizes {
    fn whole(&self) -> f32 {
        self.grain * self.grain * self.grain
    }

    /// How many kilograms a place weighs.
    pub fn mass(&self) -> f32 {
        self.bearing.of.density * self.whole()
    }

    /// How far apart the corners of the grid are.
    pub fn wide(&self) -> f32 {
        self.grain * 2.0
    }

    fn far(&self, at: Vec3) -> DVec3 {
        self.from + at.as_dvec3()
    }

    fn clings(&self) -> f32 {
        self.bearing.of.clings * self.h / (COLUMN * self.bearing.of.density * self.grain)
    }
}

struct Went {
    shares: Shares,
    corners: Corners,
}

/// The matter on its way through a tick.
pub struct Flow {
    of: Sizes,
    grid: Grid,
    beside: Vec<Beside>,
    sides: Sides,
    telling: Telling,
}

#[cfg(test)]
mod tests;

/// Whether the `step`, counted from 1, is a second one. Where the points of soft things are gets worked out in those.
pub fn is_second(step: f64) -> bool {
    step % 2.0 < 1.0
}

fn rubs(world: &World, on: Option<Thing>) -> f32 {
    let surface = match on {
        None => Some(world.ground),
        Some(Thing::Piece(id)) => world.piece(id).map(|own| own.surface),
        Some(Thing::Soft(id)) => world.soft(id).map(|own| own.surface),
    };
    surface.map_or(0.0, |own| own.friction)
}

impl Flow {
    pub fn new(of: Sizes, count: usize) -> Self {
        let mut beside = Vec::new();
        beside.resize_with(count, Beside::default);
        Self {
            of,
            grid: Grid::default(),
            beside,
            sides: Sides::default(),
            telling: Telling::default(),
        }
    }

    /// Whether some place has gone so far that what stands beside it is to be looked for again.
    pub fn is_due(&self) -> bool {
        self.beside.iter().any(|own| own.left <= 0.0)
    }

    /// Looks for what stands beside each place that has gone far enough since that was done. One that is just across a sheet by then stays on the side of that where it was.
    pub fn look(
        &mut self,
        crumbs: &mut [Crumb],
        around: &Around,
        world: &World,
        goers: &mut Goers,
    ) {
        let view = around.view(1.0);
        let grain = self.of.grain;
        for (crumb, own) in crumbs.iter_mut().zip(&mut self.beside) {
            if own.left > EARLY {
                continue;
            }
            let at = self.of.far(crumb.at);
            let was = std::mem::take(&mut own.planes);
            for plane in &was {
                if plane.push != Vec3::ZERO {
                    let place = self.of.far(plane.met(crumb.at));
                    self.telling.touches((plane, place), (goers, world));
                }
            }
            view.sides_of(
                at,
                [REACH, NEAR].map(|own| own * grain),
                |_| true,
                |side, hung| {
                    let foot = (side.at - self.of.from).as_vec3();
                    let grip = match &hung {
                        Some(hung) => goers.hold(side.on, hung),
                        None => goers.grip(side.on, (side.at, 1.0), around),
                    };
                    let mut plane = Plane::new(side.on, [side.out, foot], rubs(world, side.on));
                    plane.front = hung.and_then(|hung| hung.front());
                    let off = plane.off(crumb.at);
                    if off < CROSSED * grain && plane.is_behind(crumb.sheet) {
                        plane.turn();
                        crumb.at = foot + plane.out * (HELD * grain);
                    }
                    own.planes.push(plane.tied(grip, goers, self.of.from));
                },
            );
            let sheets = own.planes.iter().filter_map(|plane| {
                let own = (plane.on?, plane.front?);
                Some((plane.off(crumb.at), own))
            });
            let sheet = sheets.min_by(|a, b| a.0.total_cmp(&b.0));
            crumb.sheet = sheet.map(|own| own.1);
            let offs = own.planes.iter().map(|plane| plane.off(crumb.at));
            let far = offs.fold(f32::INFINITY, f32::min) - RESTS * grain;
            own.far = (far * SEEN).clamp(TURNED * grain, BEYOND * grain);
            own.left = 1.0;
        }
    }

    fn come(&mut self, crumbs: &[Crumb], goers: &mut Goers) -> Vec<Went> {
        let of = &self.of;
        let wide = of.wide();
        let mass = of.mass();
        let steep = of.h * of.whole() * 4.0 / (wide * wide);
        self.grid.clear();
        self.sides.clear();
        let each = crumbs.iter().zip(&mut self.beside).map(|(crumb, beside)| {
            let shares = Shares::new(crumb.at, wide);
            let known = beside.cell.filter(|own| own.0 == shares.key);
            let cell = known.map_or_else(|| self.grid.cell(&shares), |own| own.1);
            beside.cell = Some((shares.key, cell));
            let corners = self.grid.corners(cell);
            Went { shares, corners }
        });
        let mut all: Vec<Went> = each.collect();
        let each = crumbs.iter().zip(&mut self.beside).zip(&mut all);
        for (place, ((crumb, beside), Went { shares, corners })) in each.enumerate() {
            let speed = crumb.velocity.length();
            for plane in &mut beside.planes {
                plane.follow(goers, of.from);
                if let Some(grip) = &plane.grip {
                    goers.sees(grip, speed);
                }
            }
            let known = (beside.planes.as_slice(), NEAR * of.grain);
            let own = (place, crumb.at, &*shares);
            self.sides.part(known, own, (corners, &mut self.grid));
            let turns = crumb.turns * mass - crumb.strain.stress(&of.bearing) * steep;
            let push = crumb.velocity * mass;
            self.grid.add(corners, shares, (push, mass, turns));
        }
        all
    }

    fn wall(&mut self, goers: &mut Goers) {
        let of = &self.of;
        let (mass, clings) = (of.mass(), of.clings());
        let speeds = of.grain / of.h;
        for (number, side) in self.sides.each.iter_mut().enumerate() {
            let Some(there) = self.grid.one(side.corner) else {
                continue;
            };
            let own = there.w;
            let [at, plane] = side.by;
            let plane = self.beside.get(at).and_then(|own| own.planes.get(plane));
            let Some(plane) = plane else {
                continue;
            };
            let speed = there.truncate();
            let gap = side.off - RESTS * of.grain;
            let clings = if gap <= TOUCHES * of.grain {
                clings
            } else {
                0.0
            };
            let back = plane.back(of.gravity);
            let comes = (gap * back / of.h).max(-LEAVES).max(gap / of.h);
            let by = plane.stops(speed, comes, clings);
            if let Some(grip) = plane.grip.as_ref().filter(|_| own > LEAST * mass) {
                let into = plane.out * by.dot(plane.out);
                for by in [into, by - into] {
                    goers.hits_with(grip, by / speeds, (own / mass, Some(number)));
                }
            } else {
                *there += by.extend(0.0);
                side.push = by;
            }
        }
        for (number, _, push) in goers.settle() {
            if let Some(side) = self.sides.each.get_mut(number) {
                side.push += push * speeds;
                if let Some(goes) = self.grid.one(side.corner) {
                    *goes += (push * speeds).extend(0.0);
                }
            }
        }
        for side in &self.sides.each {
            let [at, plane] = side.by;
            let beside = self.beside.get_mut(at);
            if let Some(plane) = beside.and_then(|own| own.planes.get_mut(plane)) {
                let own = self.grid.one(side.corner).map_or(0.0, |own| own.w);
                plane.push -= side.push * own;
            }
        }
    }

    /// Moves the matter on by one step.
    pub fn go(&mut self, crumbs: &mut [Crumb], goers: &mut Goers) {
        let went = self.come(crumbs, goers);
        self.grid.even(self.of.gravity * self.of.h);
        self.wall(goers);
        let of = &self.of;
        let steep = 1.0 / (of.grain * of.grain);
        let each = crumbs.iter_mut().zip(&mut self.beside).zip(&went);
        for ((crumb, beside), Went { shares, corners }) in each {
            let (speed, turns) = self.grid.at(corners, shares);
            crumb.turns = turns * steep;
            crumb.velocity = at_most(speed, FASTEST);
            crumb.strain.go(crumb.turns, of.h, &of.bearing);
            of.hold(crumb, &mut beside.planes, goers);
            let past = beside.planes.iter();
            let past = past.map(|own| own.goes.distance_squared(crumb.velocity));
            let past = past.fold(0.0, f32::max).sqrt() / beside.far;
            let own = (crumb.velocity.length() + of.fast) / (BEYOND * of.grain);
            beside.left -= past.max(own) * of.h;
            crumb.at += crumb.velocity * of.h;
        }
        goers.settle();
        goers.calm(of.gravity.length() * of.h);
    }

    /// Tells what the matter touches by the end of the tick, which took `dt` seconds, and how hard it pushed all that it touched.
    pub fn told(
        mut self,
        crumbs: &[Crumb],
        goers: &Goers,
        (world, dt): (&World, f32),
    ) -> Vec<Load> {
        let near = (RESTS + TOUCHES) * self.of.grain;
        for (crumb, beside) in crumbs.iter().zip(&self.beside) {
            for plane in &beside.planes {
                if plane.off(crumb.at) <= near || plane.push != Vec3::ZERO {
                    let place = self.of.far(plane.met(crumb.at));
                    self.telling.touches((plane, place), (goers, world));
                }
            }
        }
        self.telling.told(self.of.grain, dt)
    }
}

impl Sizes {
    fn hold(&self, crumb: &mut Crumb, planes: &mut [Plane], goers: &mut Goers) {
        for plane in planes {
            let gap = plane.off(crumb.at) - HELD * self.grain;
            let past = (crumb.velocity - plane.goes).dot(plane.out);
            let by = -past - gap.max(0.0) / self.h;
            crumb.at += plane.out * (-gap).clamp(0.0, LIFTS * self.grain);
            if by <= 0.0 {
                continue;
            }
            let by = plane.out * by;
            crumb.velocity += by;
            plane.push -= by * self.mass();
            if let Some(grip) = &plane.grip {
                goers.hits_with(grip, by * (self.h / self.grain), (1.0, None));
            }
        }
    }
}

/// Finds all that stands near the matter as it is now.
pub fn found<'a>(
    world: &World,
    ground: &'a dyn Fn(Vec2) -> f32,
    (before, h): (&'a mut Before, f32),
    near: &BTreeSet<Thing>,
) -> Around<'a> {
    let counts = |own: Thing| near.contains(&own);
    before.note_those(world, near);
    before.follow_those(world, h, &|own| counts(own.into()));
    Around::of(world, ground, (before, h), &counts)
}
