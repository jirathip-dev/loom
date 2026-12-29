use super::clock::short;
use super::floor::{FLUSH, GAP, coarse, face, flat, slack, upright};
use super::form::first;
use super::path::Path;
use crate::Shape;
use crate::ground::Height;
use glam::{DVec3, Vec2, Vec3};
use std::f32::consts::{FRAC_1_SQRT_2 as SLANT, FRAC_PI_4};

const HALVINGS: u8 = 22;
const FEW: u8 = 6;
const TURNS: u8 = 24;
const GOLDEN: f32 = 0.381_966;
const WAYS: [Vec2; 8] = [
    Vec2::X,
    Vec2::splat(SLANT),
    Vec2::Y,
    Vec2::new(-SLANT, SLANT),
    Vec2::NEG_X,
    Vec2::splat(-SLANT),
    Vec2::NEG_Y,
    Vec2::new(SLANT, -SLANT),
];
const RING: f32 = 1.848;
const BESIDE: f32 = 0.25;
const PAST: f32 = 1e-5;
const TRUE: f32 = 0.004;

/// An edge where the ground breaks off: the place on it that is nearest to a ball, and the level way from there to that.
#[derive(Clone, Copy, Debug)]
pub struct Rim {
    at: DVec3,
    out: Vec3,
}

fn rise(from: f32, to: f32) -> f32 {
    match (from.is_finite(), to.is_finite()) {
        (true, true) => to - from,
        (false, true) => f32::MAX,
        (true, false) => f32::MIN,
        (false, false) => 0.0,
    }
}

fn jump(height: Height, [mut from, mut to]: [Vec2; 2], halvings: u8) -> Option<Vec2> {
    let (mut low, mut high) = (height(from), height(to));
    for _ in 0..halvings {
        if rise(low, high) <= GAP {
            return None;
        }
        let middle = from.midpoint(to);
        let here = height(middle);
        if rise(low, here) >= rise(here, high) {
            (to, high) = (middle, here);
        } else {
            (from, low) = (middle, here);
        }
    }
    (rise(low, high) > GAP).then_some(to)
}

/// The ground round a ball, by eight ways out from its middle: where it breaks off to something higher, and how steeply it goes up or down at the most.
pub struct Round<'a> {
    height: Height<'a>,
    from: Vec2,
    radius: f32,
    sure: f32,
    own: f32,
    low: f64,
    tops: [f32; 8],
    pub steep: f32,
}

impl<'a> Round<'a> {
    /// What is as high as `low` or higher counts.
    pub fn new(height: Height<'a>, middle: DVec3, radius: f32, low: f64) -> Self {
        let from = flat(middle);
        let mut round = Self {
            height,
            from,
            radius,
            sure: radius * TRUE + coarse(middle),
            own: height(from),
            low,
            tops: WAYS.map(|way| height(from + way * radius * RING)),
            steep: 0.0,
        };
        let rises = round.tops.map(|top| (top - round.own).abs());
        let rises = rises.into_iter().filter(|rise| rise.is_finite());
        round.steep = rises.fold(0.0, f32::max) / (radius * RING);
        round
    }

    fn high(&self, top: f32) -> bool {
        f64::from(top) >= self.low && rise(self.own, top) > GAP
    }

    /// Whether it breaks off anywhere, up or down, as far as a few halvings tell.
    pub fn breaks(&self) -> bool {
        let mut each = WAYS.into_iter().zip(self.tops);
        each.any(|(way, top)| {
            let end = self.from + way * self.radius * RING;
            let down = f64::from(self.own) >= self.low && rise(top, self.own) > GAP;
            (self.high(top) && jump(self.height, [self.from, end], FEW).is_some())
                || (down && jump(self.height, [end, self.from], FEW).is_some())
        })
    }

    /// The nearest edges of what is higher. Where that goes away to both sides of a place, there is one for it.
    pub fn rims(&self) -> Vec<Rim> {
        let mut tops = self.tops.into_iter();
        let edges = WAYS.map(|way| {
            let high = tops.next().filter(|top| self.high(*top));
            high.and_then(|_| self.along(way))
        });
        let far = edges.map(|edge| edge.map_or(f32::INFINITY, |edge| self.far(edge)));
        let [mut before, _, _, _, _, _, _, mut own] = far;
        std::mem::swap(&mut before, &mut own);
        let mut after = far.into_iter().cycle().skip(1);
        let mut rims = Vec::new();
        for (way, edge) in WAYS.into_iter().zip(edges) {
            let next = after.next().unwrap_or(f32::INFINITY);
            if let Some(edge) = edge.filter(|_| own <= before && own < next) {
                rims.push(self.rim(edge, way));
            }
            (before, own) = (own, next);
        }
        rims
    }

    fn along(&self, way: Vec2) -> Option<Vec2> {
        let end = self.from + way * self.radius * RING;
        jump(self.height, [self.from, end], HALVINGS)
    }

    fn straight(&self, to: Vec2, way: Vec2) -> Option<(Vec2, Vec2)> {
        let beside = self.radius * BESIDE;
        let from = self.from + way.perp() * beside;
        let other = jump(
            self.height,
            [from, from + way * self.radius * RING],
            HALVINGS,
        )?;
        let along = (other - to).try_normalize()?;
        let out = along.perp();
        let out = if out.dot(way) > 0.0 { -out } else { out };
        let foot = self.from - out * (self.from - to).dot(out);
        let breaks = |by: f32| {
            let ends = [self.sure, -self.sure].map(|far| foot + along * by + out * far);
            jump(self.height, ends, HALVINGS)
        };
        let place = breaks(0.0).filter(|_| breaks(beside).is_some())?;
        breaks(-beside).map(|_| (place, out))
    }

    fn corner(&self, to: Vec2, way: Vec2) -> (Vec2, Vec2) {
        let (mut low, mut turn, mut high) = (-FRAC_PI_4, 0.0, FRAC_PI_4);
        let mut best = to;
        for _ in 0..TURNS {
            let up = high - turn > turn - low;
            let other = turn + (if up { high } else { low } - turn) * GOLDEN;
            let place = self.along(Vec2::from_angle(other).rotate(way));
            let place = place.filter(|place| self.far(*place) < self.far(best));
            match (place, up) {
                (Some(_), true) => low = turn,
                (Some(_), false) => high = turn,
                (None, true) => high = other,
                (None, false) => low = other,
            }
            if let Some(place) = place {
                (best, turn) = (place, other);
            }
        }
        let out = (self.from - best).try_normalize();
        (best, out.unwrap_or(-way))
    }

    fn far(&self, place: Vec2) -> f32 {
        place.distance(self.from)
    }

    fn rim(&self, to: Vec2, way: Vec2) -> Rim {
        let (place, out) = self
            .straight(to, way)
            .unwrap_or_else(|| self.corner(to, way));
        let top = (self.height)(place);
        Rim {
            at: DVec3::new(place.x.into(), top.into(), place.y.into()),
            out: Vec3::new(out.x, 0.0, out.y),
        }
    }
}

impl Rim {
    fn near(&self, middle: DVec3) -> DVec3 {
        self.at.with_y(self.at.y.min(middle.y))
    }

    /// How far the ground there is from the middle of a ball.
    pub fn off(&self, middle: DVec3) -> f32 {
        short(middle.distance(self.near(middle)))
    }

    /// How far the middle of a ball is from the ground there, if that went on level to both sides of the edge.
    pub fn over(&self, middle: DVec3) -> f32 {
        let off = (middle - self.at).as_vec3();
        let aside = Vec2::new(off.dot(self.out), off.y);
        aside.max(Vec2::ZERO).length()
    }

    /// After which share of its path a ball is as near to the edge as it may be if the ground went on level to both sides of it. It is no nearer before that. One that is already over it is past it.
    pub fn reached(&self, path: &Path, radius: f32) -> Option<f32> {
        let [low, high] = path.bounds();
        let size = 1.0 + radius * 2.0 + (high - low).as_vec3().length();
        let half = DVec3::splat(size.into());
        let top = self.at.y.min(high.y + half.y);
        let middle = DVec3::new(self.at.x, top - half.y, self.at.z);
        let middle = middle - self.out.as_dvec3() * half;
        let along = self.out.cross(Vec3::Y);
        let own = |of: Vec3| Vec3::new(of.dot(self.out), of.y, of.dot(along));
        let high_side = Shape::Block {
            half: Vec3::splat(size),
        };
        let from = own((path.from - middle).as_vec3());
        if self.over(path.from) < radius - PAST - coarse(path.from) * 2.0 {
            return None;
        }
        let way = Path {
            from: from.as_dvec3(),
            first: own(path.first),
            bend: own(path.bend),
        };
        first(high_side, &way, radius).map(|(share, ..)| share)
    }

    /// Where a ball that has come to the edge with `speed` lies then: on it, or on the face under it.
    pub fn lay(&self, height: Height, middle: DVec3, speed: Vec3) -> Option<(DVec3, Vec3)> {
        let at = self.near(middle);
        if at.y > self.at.y - f64::from(FLUSH) {
            let up = upright(height, self.at)?;
            if speed.dot(up) < 0.0 {
                return Some((self.at, up));
            }
        }
        let under = at - DVec3::Y * f64::from(FLUSH);
        face(height, under, self.out, slack(at)).or(Some((under, self.out)))
    }
}
