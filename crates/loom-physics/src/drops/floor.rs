use super::around::Met;
use super::clock::short;
use super::path::Path;
use super::rim::{Rim, Round};
use crate::ground::{Height, STEEP, STEP, outward, upward};
use glam::{DVec3, Vec2, Vec3};

const COARSE: f32 = 0.02;
const FINE: f32 = 0.002;
const LEAST: f32 = 1e-4;
const DIP: f32 = 2e-6;
const TRIES: u16 = 4096;
const HALVINGS: u8 = 22;
pub const FLUSH: f32 = 1e-4;
const BREAKS: f32 = 0.5;
/// Ground that rises by no more than this at once does not break off.
pub const GAP: f32 = 1e-3;
const NARROW: f32 = 0.005;
const ROUNDING: f64 = 5e-7;
const STEEPEST: f32 = 8.0;
const SLANTS: f32 = 2.0;
const ROUNDS: u8 = 24;
const JUST: f32 = 3e-6;
const LITTLE: f32 = 0.05;
const PIECE: f32 = 0.5;
const LEAST_PART: f32 = 0.05;
const LEAST_PIECE: f32 = 2e-5;
const WHOLE: f32 = 0.6;

/// Where a ball first touches the ground: after which share of its way, where, and the way out.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub share: f32,
    pub at: DVec3,
    pub out: Vec3,
}

pub fn flat(at: DVec3) -> Vec2 {
    let at = at.as_vec3();
    Vec2::new(at.x, at.z)
}

/// How far `at` is over the ground, or none where there is no ground.
pub fn over(height: Height, at: DVec3) -> Option<f32> {
    above(height(flat(at)), at)
}

fn above(high: f32, at: DVec3) -> Option<f32> {
    let over = DVec3::new(0.0, at.y - f64::from(high), 0.0);
    high.is_finite().then(|| over.as_vec3().y)
}

pub fn within(height: Height, at: DVec3) -> bool {
    over(height, at).is_some_and(|over| over < 0.0)
}

/// How far something may be from the place where the ground is found to break off, by how finely that can be told so far out.
pub fn slack(at: DVec3) -> f32 {
    FLUSH + coarse(at)
}

pub fn coarse(at: DVec3) -> f32 {
    short(at.abs().max_element() * ROUNDING)
}

/// The place on the ground straight over or under `at`.
pub fn onto(height: Height, at: DVec3) -> DVec3 {
    DVec3::new(at.x, f64::from(height(flat(at))), at.z)
}

/// The way out of the ground under or over `at`. Where it ends or breaks off close by, it is taken to go on as it does on the side that does not.
pub fn upright(height: Height, at: DVec3) -> Option<Vec3> {
    slopes(height, flat(at), height(flat(at)))
}

fn slopes(height: Height, own: Vec2, here: f32) -> Option<Vec3> {
    if !here.is_finite() {
        return None;
    }
    let sides = |way: Vec2, by: f32| {
        let [ahead, behind] = [by, -by].map(|by| height(own + way * by));
        [ahead - here, here - behind]
    };
    let rises = |way: Vec2| {
        let [on, back] = sides(way, STEP);
        match (on.is_finite(), back.is_finite()) {
            (true, true) if (on - back).abs() > STEP => {
                let near = sides(way, NARROW).map(|rise| rise * STEP / NARROW);
                evens(near).unwrap_or(0.0)
            }
            _ => evens([on, back]).unwrap_or(0.0),
        }
    };
    let normal = Vec3::new(-rises(Vec2::X), 2.0 * STEP, -rises(Vec2::Y));
    normal.try_normalize()
}

/// Whether what has `out` as the way out is too steep to be asked for from over it.
pub fn is_wall(out: Vec3) -> bool {
    out.y < STEEP
}

fn evens([on, back]: [f32; 2]) -> Option<f32> {
    let less = match (on.is_finite(), back.is_finite()) {
        (true, true) => {
            let [less, more] = if on.abs() < back.abs() {
                [on, back]
            } else {
                [back, on]
            };
            let breaks = (on - back).abs() > STEP && less.abs() < more.abs() * 0.5;
            if !breaks {
                return Some(on + back);
            }
            less
        }
        (true, false) => on,
        (false, true) => back,
        (false, false) => return None,
    };
    Some(less * 2.0)
}

fn level(way: Vec3) -> Vec3 {
    Vec3::new(way.x, 0.0, way.z)
}

fn sideways(height: Height, at: DVec3, lean: Vec3) -> Vec3 {
    let at = at.as_vec3();
    let up = upward(height, at).filter(|up| level(*up).length() > LEAST);
    let out = outward(height, at, up.unwrap_or(lean));
    let flat = level(lean).try_normalize().unwrap_or(Vec3::Y);
    out.filter(|out| out.dot(lean) > 0.0 && is_wall(*out))
        .unwrap_or(flat)
}

fn settled(height: Height, at: DVec3, lean: Vec3) -> Option<(DVec3, Vec3)> {
    if over(height, at).is_some_and(|over| over <= FLUSH) {
        return Some((onto(height, at), upright(height, at)?));
    }
    Some((at, sideways(height, at, lean)))
}

/// The place on the ground that is no further than `reach` from `at`, for what lies on it with `lean` as its way out where that is a wall, and the way out there. Where there is no ground, a wall is as free as over it.
pub fn face(height: Height, at: DVec3, lean: Vec3, reach: f32) -> Option<(DVec3, Vec3)> {
    if !is_wall(lean) {
        return None;
    }
    let along = |far: f32| at + (lean * far).as_dvec3();
    if within(height, along(reach)) || !within(height, along(-reach)) {
        return None;
    }
    let [far, _] = halve(reach, -reach, |far| within(height, along(far)));
    settled(height, along(far), lean)
}

/// The place on the ground beside `at` where that is a wall, no further than `reach` along `lean`, the way that the wall may face, and the way out there.
pub fn wall(height: Height, at: DVec3, lean: Vec3, reach: f32) -> Option<(DVec3, Vec3)> {
    let along = |far: f32| at + (lean * far).as_dvec3();
    let from = if within(height, at) { reach } else { 0.0 };
    if within(height, along(from)) || !within(height, along(-reach)) {
        return None;
    }
    let [far, _] = halve(from, -reach, |far| within(height, along(far)));
    let at = along(far);
    let near = at.as_vec3();
    let out = upward(height, near).and_then(|up| outward(height, near, up));
    let out = out.filter(|out| is_wall(*out) && out.dot(lean) > 0.0)?;
    Some((at, out))
}

/// The way out of the ground that something at `at` lies on, if it still does and no further than `slack` from it. It was `lean` when it was last asked for.
pub fn holds(height: Height, at: DVec3, lean: Vec3, slack: f32) -> Option<Vec3> {
    let here = height(flat(at));
    if above(here, at).is_some_and(|over| over.abs() <= slack) {
        return slopes(height, flat(at), here);
    }
    let reach = slack * 2.0 + coarse(at) * 0.5;
    face(height, at, lean, reach).map(|_| sideways(height, at, lean))
}

/// How far `at` is off the ground under it, and the way out of that, if it may be no further than `reach`.
pub fn off(height: Height, at: DVec3, reach: f32) -> Option<(f32, Vec3)> {
    let over = over(height, at).filter(|over| *over <= 0.0 || reach > 0.0)?;
    let out = upright(height, at)?;
    Some((over * out.y, out))
}

pub fn halve(mut clear: f32, mut deep: f32, within: impl Fn(f32) -> bool) -> [f32; 2] {
    for _ in 0..HALVINGS {
        let middle = f32::midpoint(clear, deep);
        if within(middle) {
            deep = middle;
        } else {
            clear = middle;
        }
    }
    [clear, deep]
}

struct On {
    share: f32,
    own: Option<f32>,
    off: bool,
}

struct Way<'a> {
    height: Height<'a>,
    path: Path,
    radius: f32,
}

impl Way<'_> {
    fn foot(&self, share: f32, steep: f32) -> Option<Vec3> {
        self.under(share, over(self.height, self.path.at(share)), steep)
    }

    fn near(&self, own: Option<f32>, steep: f32, far: f32) -> bool {
        let level = self.radius * STEEPEST + far;
        let sloped = (self.radius + far) * (1.0 + steep * SLANTS);
        own.is_some_and(|own| own <= level.max(sloped))
    }

    fn under(&self, share: f32, own: Option<f32>, steep: f32) -> Option<Vec3> {
        let at = self.path.at(share);
        if own.is_some_and(|own| own < 0.0) {
            return Some(Vec3::ZERO);
        }
        if self.radius <= 0.0 {
            return None;
        }
        let lead = self.path.speed(share).normalize_or_zero() * self.radius;
        let near = self.near(own, steep, 0.0);
        if level(lead) == Vec3::ZERO && !near {
            return None;
        }
        let under = |foot: &Vec3| within(self.height, at + foot.as_dvec3());
        let low = || own.is_some_and(|own| own < self.radius);
        let down = || Some(upright(self.height, at)? * -self.radius);
        Some(lead)
            .filter(under)
            .or_else(|| low().then_some(Vec3::NEG_Y * self.radius))
            .or_else(|| near.then(down).flatten().filter(under))
    }

    fn next(&self, share: f32, own: Option<f32>, steep: f32) -> f32 {
        let path = &self.path;
        let speeds = [share, 1.0].map(|share| path.speed(share));
        let fastest = |by: fn(Vec3) -> f32| by(speeds[0]).max(by(speeds[1]));
        let fast = fastest(Vec3::length).max(f32::MIN_POSITIVE);
        let aside = fastest(|speed| level(speed).length()).max(f32::MIN_POSITIVE);
        let clear = own.map_or(COARSE, |own| (own - self.radius).clamp(FINE, COARSE));
        let far = fast * (1.0 - share);
        let touches = || {
            let own = own.filter(|_| self.near(own, steep, far))?;
            let out = upright(self.height, path.at(share))?;
            let gap = own * out.y - self.radius;
            if gap <= 0.0 && path.comes(share, out) {
                return Some(0.0);
            }
            path.reaches(share, out, if gap > 0.0 { gap + DIP } else { gap })
        };
        let after = touches().map_or(1.0, |after| after.max(LEAST / fast));
        (share + after.min(clear / aside)).min(1.0)
    }

    fn edge(&self, clear: f32, next: f32) -> Option<[f32; 2]> {
        let place = |share: f32| flat(self.path.at(share));
        let from = place(clear);
        if from == place(next) {
            return None;
        }
        let high = |share: f32| (self.height)(place(share));
        let start = high(clear);
        let breaks = |one: f32, other: f32, far: f32| {
            let both = one.is_finite() && other.is_finite();
            let same = (one - other).abs() <= far * BREAKS + GAP;
            (both && !same) || one.is_finite() != other.is_finite()
        };
        let off = |share: f32| breaks(start, high(share), from.distance(place(share)));
        let end = high(next);
        let top = |high: f32| if high.is_finite() { high } else { f32::MIN };
        let low = self.path.at(clear).y.min(self.path.at(next).y);
        let passes = low > f64::from(top(start).max(top(end))) + f64::from(self.radius);
        if passes || !breaks(start, end, from.distance(place(next))) {
            return None;
        }
        let [near, far] = halve(clear, next, off);
        breaks(high(near), high(far), 0.0).then_some([near, far])
    }

    fn hit(&self, clear: f32, deep: f32, steep: f32) -> Option<Touch> {
        let foot = self.foot(deep, steep)?;
        let middle = self.path.at(deep);
        let inside = within(self.height, middle);
        let at = if inside {
            self.path.at(clear)
        } else {
            let along = |part: f32| middle + (foot * part).as_dvec3();
            along(halve(0.0, 1.0, |part| within(self.height, along(part)))[0])
        };
        let (at, out) = settled(self.height, at, -self.path.speed(deep))?;
        let passes = inside && clear < deep;
        (passes || self.path.comes(deep, out)).then_some(Touch {
            share: clear,
            at,
            out,
        })
    }

    fn meets(&self, [clear, next]: [f32; 2], off: bool, steep: f32) -> Option<Touch> {
        let sunk = |share: f32| within(self.height, self.path.at(share));
        let any = || {
            let [from, to] = if off {
                halve(clear, next, |share| self.foot(share, steep).is_some())
            } else {
                [next; 2]
            };
            self.hit(from, to, steep)
        };
        let middle = || {
            let [from, to] = halve(clear, next, sunk);
            (sunk(next) && !sunk(clear)).then(|| self.hit(from, to, steep))?
        };
        if off {
            any().or_else(middle)
        } else {
            middle().or_else(any)
        }
    }

    fn far(&self, [clear, next]: [f32; 2]) -> f32 {
        flat(self.path.at(clear)).distance(flat(self.path.at(next)))
    }

    fn round(&self, at: f32, far: f32, [clear, next]: [f32; 2]) -> Round<'_> {
        let low = self.path.part(clear, next).bounds()[0].y - f64::from(self.radius);
        Round::new(self.height, self.path.at(at), self.radius + far, low)
    }

    fn lies(&self, share: f32, rims: &[Rim], by: f32) -> Option<Touch> {
        let (middle, speed) = (self.path.at(share), self.path.speed(share));
        let reach = self.radius + by;
        let mut near = rims.iter().filter(|rim| rim.off(middle) < reach);
        let edge = near.find_map(|rim| rim.lay(self.height, middle, speed));
        let under = || {
            over(self.height, middle).filter(|over| *over < reach)?;
            let up = upright(self.height, middle)?;
            (speed.dot(up) < 0.0).then(|| (onto(self.height, middle), up))
        };
        let (at, out) = edge.or_else(under)?;
        Some(Touch { share, at, out })
    }

    fn rounds(&self, rims: &[Rim], part: [f32; 2]) -> Option<Touch> {
        let [clear, next] = part;
        let near = JUST + coarse(self.path.at(clear));
        let low = |share: f32| {
            let middle = self.path.at(share);
            rims.iter().any(|rim| rim.over(middle) < self.radius - near)
        };
        let ends = low(next);
        let asks = |share: f32| self.round(share, self.far([share, next]), part).rims();
        let deep = |share: f32| self.lies(share, &asks(share), -near).is_some();
        let (mut from, mut rims) = (clear, rims.to_vec());
        for _ in 0..ROUNDS {
            let path = self.path.part(from, next);
            let each = rims
                .iter()
                .filter_map(|rim| rim.reached(&path, self.radius));
            let Some(after) = each.min_by(f32::total_cmp) else {
                break;
            };
            from += (next - from) * after;
            rims = asks(from);
            if rims.is_empty() {
                rims = self.round(from, self.radius * LITTLE, part).rims();
            }
            let touch = self.lies(from, &rims, near);
            if touch.is_some() {
                return touch;
            }
        }
        if !ends || !deep(next) || deep(clear) {
            return None;
        }
        let [_, share] = halve(clear, next, deep);
        self.lies(share, &asks(share), 0.0)
    }

    fn goes(&self, on: &mut On, next: f32, rims: &[Rim], steep: f32) -> Option<Touch> {
        for share in self.edge(on.share, next).unwrap_or([next; 2]) {
            let part = [on.share, share];
            if share <= on.share {
                continue;
            }
            let own = over(self.height, self.path.at(share));
            let off = self.under(share, own, steep).is_none();
            let straight = (!off).then(|| self.meets(part, on.off, steep)).flatten();
            let both = self.rounds(rims, part).into_iter().chain(straight);
            let touch = both.min_by(|a, b| a.share.total_cmp(&b.share));
            if touch.is_some() {
                return touch;
            }
            *on = On { share, own, off };
        }
        None
    }

    fn passes(&self, on: &mut On, next: f32, steep: f32) -> Option<Touch> {
        let part = [on.share, next];
        let far = self.far(part);
        let least = LEAST_PIECE + coarse(self.path.at(next)) * 4.0;
        let middle = on.share.midpoint(next);
        let half = |from: f32| self.far([from, middle]);
        let round = self.round(middle, half(on.share).max(half(next)), part);
        let steep = steep.max(round.steep);
        let short = far <= self.radius * PIECE;
        let seen = short || (self.radius..COARSE * WHOLE).contains(&far);
        if seen && !round.breaks() {
            return self.goes(on, next, &[], steep);
        }
        let rims = if short { round.rims() } else { Vec::new() };
        let least = least.max(self.radius * LEAST_PART);
        if far.is_nan() || far <= least || !rims.is_empty() {
            return self.goes(on, next, &rims, steep);
        }
        let mut ends = [middle, next].into_iter();
        ends.find_map(|end| self.passes(on, end, steep))
    }

    fn touch(&self, own: Option<f32>) -> Option<Touch> {
        let mut on = On {
            share: 0.0,
            own,
            off: true,
        };
        for _ in 0..TRIES {
            let share = on.share;
            let little = self.radius * LITTLE;
            let round = (self.radius > 0.0).then(|| self.round(share, little, [share, 1.0]));
            let steep = round.as_ref().map_or(0.0, |round| round.steep);
            let off = self.under(share, on.own, steep).is_none();
            if on.off
                && !off
                && let Some(touch) = self.hit(share, share, steep)
            {
                return Some(touch);
            }
            on.off = off;
            let next = self.next(share, on.own, steep);
            let touch = match round {
                Some(_) if self.far([share, next]) > little => self.passes(&mut on, next, steep),
                Some(round) => self.goes(&mut on, next, &round.rims(), steep),
                None => self.goes(&mut on, next, &[], steep),
            };
            if touch.is_some() || on.share >= 1.0 {
                return touch;
            }
        }
        None
    }
}

/// Where a ball, its middle `own` over the ground, first touches that on its path.
pub fn touched(height: Height, path: Path, radius: f32, own: Option<f32>) -> Option<Touch> {
    Way {
        height,
        path,
        radius,
    }
    .touch(own)
}

/// Where a ball first touches the ground on its path. A ball whose middle is in it touches it at once.
pub fn lands(height: Height, path: &Path, radius: f32) -> Option<Met> {
    let (on, speed) = (None, Vec3::ZERO);
    let own = over(height, path.from);
    if radius > 0.0 && own.is_some_and(|own| own < 0.0) {
        return Some(Met {
            share: 0.0,
            at: onto(height, path.from),
            on,
            out: upright(height, path.from)?,
            speed,
        });
    }
    let touch = touched(height, *path, radius, own)?;
    Some(Met {
        share: touch.share,
        at: touch.at,
        on,
        out: touch.out,
        speed,
    })
}
