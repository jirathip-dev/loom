use super::uniform::{SceneUniform, sunward};
use crate::scene::BLINK_REACH;
use crate::{Instance, Vertex};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};
use std::f32::consts::SQRT_2;
use std::ops::Range;

const JOINED: u32 = 8;
const HELD: f32 = 0.96;

/// One face of the cube a point light sees: the light's place and radius, and the axis the face looks along.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub at: Vec3,
    pub radius: f32,
    pub along: Vec3,
}

/// The middle and half the sides of the box around a mesh, how far from the middle its vertices reach, and how far they reach from its origin.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bound {
    middle: Vec3,
    half: Vec3,
    radius: f32,
    pub reach: f32,
}

/// The ball in the world that an instance stays inside, however it sways and blinks, and the height that no part of it is above.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ball {
    pub centre: Vec3,
    pub radius: f32,
    pub top: f32,
}

/// The six planes of a matrix's clip volume, facing in.
#[derive(Clone, Copy, Debug)]
pub struct Planes([Vec4; 6]);

/// What a pass sees: a lamp's cube face, a matrix's clip volume or one cascade of the sun.
#[derive(Clone, Debug)]
pub enum Sight {
    Face(Face),
    Through(Planes),
    Sun(Sun),
}

/// One cascade: what its map covers, what the eye sees, the way the light goes, and the cascades every pixel tries before it.
#[derive(Clone, Debug)]
pub struct Sun {
    own: Planes,
    eye: Planes,
    along: Vec3,
    tried: Vec<Planes>,
}

pub fn longest_stretch(place: Mat4) -> f32 {
    let axes = [place.x_axis, place.y_axis, place.z_axis].map(Vec4::truncate);
    axes.map(|axis| axes.map(|other| axis.dot(other).abs()).iter().sum::<f32>())
        .into_iter()
        .fold(0.0, f32::max)
        .sqrt()
}

/// How far sway and blink may take a vertex that is within `reach` of its mesh's origin, in the mesh's own space.
pub fn roam(reach: f32, one: &Instance) -> f32 {
    let blink = BLINK_REACH * one.blink.abs();
    let still = reach + blink;
    blink + one.sway.abs() * still * still
}

/// `instances` as a range of the frame's instance list.
pub fn whole(instances: &Range<u32>) -> Range<usize> {
    let bound = |n| usize::try_from(n).unwrap_or(usize::MAX);
    bound(instances.start)..bound(instances.end)
}

impl Bound {
    pub fn of(vertices: &[Vertex]) -> Self {
        let places = || vertices.iter().map(|corner| Vec3::from_array(corner.at));
        let furthest = |from| places().map(|at| at.distance(from)).fold(0.0, f32::max);
        let low = places().reduce(Vec3::min).unwrap_or_default();
        let high = places().reduce(Vec3::max).unwrap_or_default();
        let middle = low.midpoint(high);
        Self {
            middle,
            half: (high - low) * 0.5,
            radius: furthest(middle),
            reach: furthest(Vec3::ZERO),
        }
    }

    pub fn about_origin(reach: f32) -> Self {
        Self {
            middle: Vec3::ZERO,
            half: Vec3::splat(reach),
            radius: reach,
            reach,
        }
    }

    pub fn placed(self, one: &Instance) -> Ball {
        let centre = one.place.transform_point3(self.middle);
        let stretch = longest_stretch(one.place);
        let roam = stretch * roam(self.reach, one);
        let up = one.place.row(1).truncate().abs();
        Ball {
            centre,
            radius: stretch * self.radius + roam,
            top: centre.y + up.dot(self.half) + roam,
        }
    }
}

impl Face {
    fn misses(self, ball: Ball) -> bool {
        let away = ball.centre - self.at;
        let ahead = away.dot(self.along);
        let aside = (away - self.along * ahead).abs().max_element();
        away.length() > self.radius + ball.radius || aside > ahead + ball.radius * SQRT_2
    }
}

impl Planes {
    fn of(matrix: Mat4, side: f32) -> Self {
        let [x, y, z, w] = [0, 1, 2, 3].map(|row| matrix.row(row));
        let edge = w * side;
        Self([edge + x, edge - x, edge + y, edge - y, z, w - z])
    }

    fn miss(self, ball: Ball) -> bool {
        self.0
            .iter()
            .any(|plane| ahead(*plane, ball) < -ball.radius * plane.xyz().length())
    }

    fn miss_along(self, ball: Ball, way: Vec3) -> bool {
        self.0.iter().any(|plane| {
            let away = plane.xyz().dot(way) <= 0.0;
            away && ahead(*plane, ball) < -ball.radius * plane.xyz().length()
        })
    }

    fn hold(self, ball: Ball) -> bool {
        self.0
            .iter()
            .all(|plane| ahead(*plane, ball) > ball.radius * plane.xyz().length())
    }
}

fn ahead(plane: Vec4, ball: Ball) -> f32 {
    plane.dot(ball.centre.extend(1.0))
}

impl Sun {
    fn misses(&self, ball: Ball) -> bool {
        self.own.miss(ball)
            || self.eye.miss_along(ball, self.along)
            || self.tried.iter().any(|nearer| nearer.hold(ball))
    }
}

impl Sight {
    pub fn through(matrix: Mat4) -> Self {
        Self::Through(Planes::of(matrix, 1.0))
    }

    /// Cascade `at` of the scene's sun: a caster an earlier cascade holds is left out, as no pixel in its shadow looks here.
    pub fn sun(scene: &SceneUniform, at: usize) -> Option<Self> {
        let matrix = *scene.cascades.get(at)?;
        let own = Planes::of(matrix, 1.0);
        let tried = scene.cascades.iter().take(at);
        Some(Self::Sun(Sun {
            own,
            eye: Planes::of(scene.view_proj, 1.0),
            along: -sunward(Vec4::from_array(scene.towards).truncate()),
            tried: tried.map(|near| Planes::of(*near, HELD)).collect(),
        }))
    }

    fn misses(&self, ball: Ball) -> bool {
        match self {
            Self::Face(face) => face.misses(ball),
            Self::Through(planes) => planes.miss(ball),
            Self::Sun(sun) => sun.misses(ball),
        }
    }

    /// The runs of `instances` it may see, given every instance's ball; a short unseen gap is drawn rather than split.
    pub fn seen(&self, balls: &[Ball], instances: Range<u32>) -> Vec<Range<u32>> {
        let own = balls.get(whole(&instances)).unwrap_or_default();
        let mut runs: Vec<Range<u32>> = Vec::new();
        for (index, ball) in instances.zip(own) {
            if self.misses(*ball) {
                continue;
            }
            match runs.last_mut() {
                Some(run) if index - run.end <= JOINED => run.end = index + 1,
                _ => runs.push(index..index + 1),
            }
        }
        runs
    }
}

#[cfg(test)]
mod tests;
