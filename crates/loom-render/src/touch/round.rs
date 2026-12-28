use super::cover::{Ball, Cover};
use super::near::{On, Open};
use super::noise;
use super::pose::Layer;
use super::way::leaving;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

const TURNS: u16 = 512;
const SIDES: u8 = 16;
const HALVINGS: u8 = 40;
const LEAST_STEP: f64 = 1e-3;
const CLOSE: f64 = 1e-7;
const SURE: f64 = 1e-5;
const START: On = On {
    triangle: 0,
    share: [0.0; 2],
};

/// A place on the outside of a thing: the place of its core, the way out from there, and where that is.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub on: On,
    pub out: DVec3,
    pub at: DVec3,
}

struct Near {
    on: On,
    far: f64,
    out: DVec3,
    inside: bool,
}

fn beside(way: DVec3) -> Vec<DVec3> {
    let Some(way) = way.try_normalize() else {
        return Vec::new();
    };
    let (one, other) = way.any_orthonormal_pair();
    let turns = (0..SIDES).map(|side| f64::from(side) * TAU / f64::from(SIDES));
    let turns = turns.map(DVec2::from_angle);
    turns.map(|turn| one * turn.x + other * turn.y).collect()
}

impl Layer {
    /// Whether `p` is inside the core, for one that has an inside.
    pub fn holds(&self, p: DVec3) -> bool {
        self.solid && self.body().around(p, &mut Open::new())
    }

    /// How far `p` is from the core.
    pub fn off_core(&self, p: DVec3) -> f64 {
        let core = self.body().nearest(p, 0.0, 0, &mut Open::new());
        core.map_or(0.0, |(_, far)| far)
    }

    /// Whether `p` is no further in than the outside.
    pub fn clear(&self, p: DVec3) -> bool {
        let round = f64::from(self.round);
        round <= 0.0 || (self.off_core(p) >= round * (1.0 - CLOSE) - noise(p) && !self.holds(p))
    }

    fn out_from(&self, on: On, out: DVec3) -> Place {
        Place {
            on,
            out,
            at: self.point(on) + out * f64::from(self.round),
        }
    }

    fn near(&self, at: DVec3, way: DVec3) -> Near {
        let near = self.body().nearest(at, 0.0, 0, &mut Open::new());
        let (on, far) = near.unwrap_or((START, 0.0));
        let core = self.point(on);
        let bare = far <= noise(core);
        let inside = !bare && self.holds(at);
        let side = if inside { -1.0 } else { 1.0 };
        let out = if bare {
            leaving(self, on, way)
        } else {
            (at - core) * side / far
        };
        Near {
            on,
            far,
            out,
            inside,
        }
    }

    fn straight(&self, from: DVec3, to: DVec3) -> Option<(f64, DVec3)> {
        let way = (to - from).try_normalize()?;
        let whole = self.body().whole().copied();
        let wide = whole.map_or(0.0, |whole| f64::from(whole.min.distance(whole.max)));
        let most = wide + 3.0 * f64::from(self.round);
        let far = self.out_after(|far| from + way * far, 1.0, most)?;
        Some((far, from + way * far))
    }

    /// The place on the outside of a thing with a `round` that is nearest to `from`, or no more than `SURE` of the `round` further off; past `TURNS` balls it is the best that is known. Of ways out that are as short it takes the one along `way`.
    pub fn outside(&self, from: DVec3, way: DVec3) -> Place {
        self.outside_within(from, way, 0.0)
    }

    /// The same, but it may be `slack` further off than the nearest, which is found sooner.
    pub fn outside_within(&self, from: DVec3, way: DVec3, slack: f64) -> Place {
        let round = f64::from(self.round);
        let slack = slack.max(round * SURE);
        let mut near = self.near(from, way);
        let mut cover = Cover::new(from, near.out);
        let (mut at, mut best) = (from, (f64::INFINITY, from));
        for _ in 0..TURNS {
            if !near.inside && near.far >= round * (1.0 - CLOSE) - noise(at) {
                return self.out_from(near.on, near.out);
            }
            let found = self.straight(from, at);
            best = found.filter(|found| found.0 < best.0).unwrap_or(best);
            if best.0 <= from.distance(at) + slack {
                break;
            }
            cover.within(best.0);
            cover.add(Ball {
                at: if near.inside { at } else { self.point(near.on) },
                size: if near.inside { near.far } else { 0.0 } + round,
            });
            let Some(next) = cover.nearest() else {
                break;
            };
            at = next;
            near = self.near(at, near.out);
        }
        let near = self.near(best.1, way);
        self.out_from(near.on, near.out)
    }

    fn out_after(&self, path: impl Fn(f64) -> DVec3, speed: f64, most: f64) -> Option<f64> {
        let (mut low, mut high) = (0.0, 0.0);
        while !self.clear(path(high)) {
            if high >= most {
                return None;
            }
            low = high;
            let left = f64::from(self.round) - self.off_core(path(high));
            high = (high + (left / speed).max(most * LEAST_STEP)).min(most);
        }
        for _ in 0..HALVINGS {
            let part = f64::midpoint(low, high);
            if self.clear(path(part)) {
                high = part;
            } else {
                low = part;
            }
        }
        Some(high)
    }

    fn skirts(&self, p: DVec3) -> bool {
        let over = self.off_core(p) - f64::from(self.round);
        over <= CLOSE * f64::from(self.round) + noise(p) && self.clear(p)
    }

    fn exit(&self, from: DVec3, centre: DVec3) -> Option<DVec3> {
        if self.clear(from) {
            return Some(from);
        }
        let arm = from - centre;
        let far = arm.length();
        let mut best: Option<(f64, DVec3)> = None;
        for side in beside(arm) {
            let at = |angle: f64| {
                let turn = DVec2::from_angle(angle);
                centre + arm * turn.x + side * far * turn.y
            };
            let most = best.map_or(PI, |(angle, _)| angle);
            let out = self.out_after(at, far, most).filter(|angle| *angle < most);
            best = out.map(|angle| (angle, at(angle))).or(best);
        }
        best.map(|(_, at)| at)
    }

    fn place_at(&self, on: On, at: DVec3) -> Place {
        let near = self.body().nearest(at, 0.0, on.triangle, &mut Open::new());
        let on = near.map_or(on, |(on, _)| on);
        self.place(on, at, (at - self.point(on)).normalize_or(DVec3::Y))
    }

    fn place(&self, on: On, from: DVec3, way: DVec3) -> Place {
        if self.round > 0.0 {
            self.outside(from, way)
        } else {
            self.out_from(on, way)
        }
    }
}

fn slid(layers: [&Layer; 2], [from, to]: [DVec3; 2]) -> Option<[DVec3; 2]> {
    let mut best: Option<(f64, [DVec3; 2])> = None;
    for (own, other, at, there) in [(0, 1, from, to), (1, 0, to, from)] {
        let [layer, beyond] = [own, other].map(|i: usize| layers.get(i).copied());
        let (layer, beyond) = layer.zip(beyond)?;
        if layer.clear(at) {
            continue;
        }
        for side in beside(from - to) {
            let most = best.map_or(2.0 * f64::from(layer.round), |(far, _)| far);
            let far = layer.out_after(|far| at + side * far, 1.0, most);
            let far = far.filter(|far| *far < most && beyond.skirts(there + side * *far));
            best = far
                .map(|far| (far, [from, to].map(|at| at + side * far)))
                .or(best);
        }
    }
    best.map(|(_, places)| places)
}

fn moved(layers: [&Layer; 2], ends: [DVec3; 2]) -> Option<[DVec3; 2]> {
    slid(layers, ends).or_else(|| {
        let ([one, other], [from, to]) = (layers, ends);
        let own = one.exit(from, to)?;
        let there = other.exit(to, own)?;
        Some([own, there])
    })
}

struct Sunk {
    deep: f64,
    own: DVec3,
    way: DVec3,
    exit: Place,
}

fn sunk([one, other]: [&Layer; 2], [own, there]: [On; 2], way: DVec3, inside: bool) -> Sunk {
    let (at, round) = (one.point(own), f64::from(one.round));
    let exit = other.place(there, at, way);
    let off = exit.at - at;
    let far = off.length();
    let side = if inside || !other.clear(at) {
        1.0
    } else {
        -1.0
    };
    let way = if far > noise(at) {
        off * side / far
    } else {
        exit.out
    };
    Sunk {
        deep: far * side + round,
        own: at - way * round,
        way,
        exit,
    }
}

/// The places on the outsides of two things at `on` where one is deepest in the other, as far from each other as that is deep, and whether they are. `into` says which one is entered, if that is known; `way` leads out of the first. A core that runs on past its deepest place has its outside beside there, so both places are then moved aside together, or else one is taken round the other until it comes out; if all that is so far off is inside, it is the nearest outside there is.
pub fn parted(
    layers: [&Layer; 2],
    on: [On; 2],
    way: DVec3,
    into: Option<bool>,
) -> ([Place; 2], bool) {
    let ([one, other], [own, there]) = (layers, on);
    let deep = into.is_some();
    let first = || (sunk(layers, on, -way, deep), true);
    let second = || (sunk([other, one], [there, own], way, deep), false);
    let (sunk, straight) = match into {
        Some(true) => first(),
        Some(false) => second(),
        None => {
            let (one, other) = (first(), second());
            if one.0.deep >= other.0.deep {
                one
            } else {
                other
            }
        }
    };
    let back = |[own, there]: [Place; 2]| {
        if straight { [own, there] } else { [there, own] }
    };
    let (layer, beyond, on) = if straight {
        (one, other, own)
    } else {
        (other, one, there)
    };
    if layer.clear(sunk.own) {
        let own = Place {
            on,
            out: -sunk.way,
            at: sunk.own,
        };
        return (back([own, sunk.exit]), true);
    }
    if let Some([own, there]) = moved([layer, beyond], [sunk.own, sunk.exit.at]) {
        let there = beyond.place_at(sunk.exit.on, there);
        return (back([layer.place_at(on, own), there]), true);
    }
    let own = layer.place(on, sunk.own, -sunk.way);
    (back([own, sunk.exit]), false)
}
