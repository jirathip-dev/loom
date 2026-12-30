use glam::{DVec2, DVec3, Vec3};

mod carry;
mod cover;
mod deep;
mod ground;
mod near;
mod pose;
mod round;
mod shell;
mod thing;
mod tips;
mod tree;
mod triangle;
mod way;

use deep::{Bare, Slack, deepest};
use near::{Body, Near, On, closest};
use pose::Layer;
pub use pose::{Posed, SpotAt};
use round::{Place, parted};
use shell::covered;
pub use thing::{Spot, Touchable};
use way::{Side, facing};

const FINEST: f64 = 3e-5;
const FINE_SHARE: f64 = 1e-3;
const GRAIN: f64 = 4.8e-7;
const NEAR: f64 = 0.25;
const NOISE: f64 = 1e-13;

fn unsure(from: DVec3, to: DVec3) -> f64 {
    let way = (to - from).normalize_or_zero().abs();
    way.dot(from.abs().max(to.abs()).max(DVec3::splat(NEAR)))
}

fn noise(at: DVec3) -> f64 {
    NOISE * at.abs().max_element().max(1.0)
}

fn narrow(of: f64) -> f32 {
    DVec2::splat(of).as_vec2().x
}

/// How closely `touch` looks. `Exact` is for film: a gap as right as an `f32` holds it, and a depth within a tenth of a millimetre or a thousandth of itself, whichever is more. `Within` is for a live frame: no gap or depth is wrong by more than so many metres, or than what an `f32` cannot hold where the two meet, and the more it may be, the sooner it is found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Exact,
    Within(f32),
}

impl Level {
    /// Half a centimetre: what a live frame does not show.
    pub const LIVE: Self = Self::Within(0.005);

    fn slack(self) -> Slack {
        match self {
            Self::Within(metres) if metres.is_finite() && metres > 0.0 => {
                let most = f64::from(metres);
                Slack {
                    unseen: most / 3.0,
                    deeper: most * 5.0 / 6.0,
                    share: 0.0,
                    nearest: most / 6.0,
                    apart: most / 3.0,
                }
            }
            _ => Slack {
                unseen: FINEST,
                deeper: FINEST,
                share: FINE_SHARE,
                nearest: 0.0,
                apart: 0.0,
            },
        }
    }
}

/// Where two surfaces are nearest or, when one is in the other, where it is deepest. `at[1]` is `at[0] + way * gap`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    /// The place on each, the first thing's first.
    pub spots: [Spot; 2],
    /// The two places in the world; on the tips, for a gap between tips.
    pub at: [Vec3; 2],
    /// The metres between them; below 0 it is how deep the deepest place of either is under the other's surface. Of a ball or a capsule that is the deepest place of its core and its `round` more. Where the core runs on that way, as when it goes right through, the place on the outside is one beside it that is as far off; in a crook too narrow for one, the gap is that to the nearest outside.
    pub gap: f32,
    /// The way from the first thing to the second, one long: along it the second leaves the first.
    pub way: Vec3,
}

/// How two things meet, in one step or in two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// Between the skins, whatever grows on them.
    pub skin: Gap,
    /// Between the tips of the fibres, or the tips and the bare skin of the other; `None` when both are bare.
    pub tips: Option<Gap>,
}

/// Where `one` and `other` meet, the same bits for the same input. `None` when what is outermost of them, tips or skin, is more than `reach` metres apart; at `Level::Within` one a little further may be given. A `reach` below 0 is taken as 0, and what is inside the other is in any reach.
#[must_use]
pub fn touch(one: &Posed, other: &Posed, reach: f32, level: Level) -> Option<Touch> {
    let pair = [one, other];
    if one.tips.is_some() || other.tips.is_some() {
        let (tips, [own, there]) = gap(pair, pair.map(Posed::outside), reach, level, None)?;
        let under = [one.outside().under(own), other.outside().under(there)];
        let (skin, _) = gap(
            pair,
            pair.map(|one| &*one.skin),
            f32::INFINITY,
            level,
            Some(under),
        )?;
        return Some(Touch {
            skin,
            tips: Some(tips),
        });
    }
    let (skin, _) = gap(pair, pair.map(|one| &*one.skin), reach, level, None)?;
    Some(Touch { skin, tips: None })
}

type Pair = [On; 2];

fn nearest(
    bodies: [Body<'_>; 2],
    reach: f64,
    touching: f64,
    slack: f64,
    guess: Option<Pair>,
) -> Option<Near> {
    let near = closest(bodies, reach, slack, guess)?;
    let unsure = slack > 0.0 && near.apart <= touching + slack;
    let closer = unsure.then(|| closest(bodies, near.apart, 0.0, Some(near.on)));
    Some(closer.flatten().unwrap_or(near))
}

fn sunken(
    [one, other]: [&Posed; 2],
    layers: [&Layer; 2],
    crossing: bool,
    slack: Slack,
    guesses: [Option<Pair>; 2],
) -> Option<(Pair, bool)> {
    let [first, second] = layers.map(Layer::body);
    let into = other.skin.solid.then(|| {
        let guesses = guesses.map(|on| on.map(|[own, _]| own));
        let there = Bare::new(second, slack.nearest)?;
        deepest(first, there, crossing, 0.0, slack, guesses)
    });
    let into = into.flatten();
    let out = one.skin.solid.then(|| {
        let guesses = guesses.map(|on| on.map(|[_, own]| own));
        let floor = into.map_or(0.0, |found| found.under);
        let there = Bare::new(first, slack.nearest)?;
        deepest(second, there, crossing, floor, slack, guesses)
    });
    let out = out.flatten().map(|found| ([found.other, found.own], false));
    out.or_else(|| into.map(|found| ([found.own, found.other], true)))
}

fn gap(
    pair: [&Posed; 2],
    layers: [&Layer; 2],
    reach: f32,
    level: Level,
    guess: Option<Pair>,
) -> Option<(Gap, Pair)> {
    let [one, other] = pair;
    let [a, b] = layers;
    let [first, second] = layers.map(Layer::body);
    let [round, back] = layers.map(|layer| f64::from(layer.round));
    let slack = level.slack();
    let reach = f64::from(reach.max(0.0)) + round + back;
    let near = nearest([first, second], reach, round + back, slack.apart, guess);
    let crossing = near.is_some_and(|near| near.apart <= slack.unseen);
    let nearest = near.map(|near| near.on);
    let deep = sunken(pair, layers, crossing, slack, [guess, nearest]);
    let on = deep.map(|(on, _)| on).or(nearest)?;
    let [own, there] = on;
    let (from, to) = (a.point(own), b.point(there));
    let side = if deep.is_some() { -1.0 } else { 1.0 };
    let apart = from.distance(to);
    let way = if apart > GRAIN * unsure(from, to) {
        (to - from) * side / apart
    } else {
        let sides = [(b, there, -1.0), (a, own, 1.0)];
        let sides = sides.map(|(layer, on, out)| Side { layer, on, out });
        facing(sides, (to - from) * side)
    };
    let ends = [from + way * round, to - way * back];
    let far = apart * side - round - back;
    let deeper = covered(layers, on, -far, slack);
    let clear = a.clear(ends[0]) && b.clear(ends[1]);
    if deeper.is_none() && (clear || (far > 0.0 && level == Level::Exact)) {
        let gap = Gap {
            spots: [
                one.spot(a.under(own), way)?,
                other.spot(b.under(there), -way)?,
            ],
            at: ends.map(DVec3::as_vec3),
            gap: narrow(far),
            way: way.as_vec3(),
        };
        return Some((gap, on));
    }
    if deeper.is_none() && deep.is_none() && level != Level::Exact {
        return gap(pair, layers, f32::INFINITY, Level::Exact, guess);
    }
    let on = deeper.map_or(on, |(on, _)| on);
    let inside = deeper.or(deep).map(|(_, first)| first);
    let (places, sure) = parted(layers, on, way, inside);
    if sure || level == Level::Exact {
        return buried(pair, layers, places, way);
    }
    gap(pair, layers, f32::INFINITY, Level::Exact, Some(on))
}

fn buried(
    [one, other]: [&Posed; 2],
    [a, b]: [&Layer; 2],
    [own, there]: [Place; 2],
    way: DVec3,
) -> Option<(Gap, Pair)> {
    let back = own.at - there.at;
    let far = back.length();
    let told = far > GRAIN * unsure(own.at, there.at);
    let gap = Gap {
        spots: [
            one.spot(a.under(own.on), own.out)?,
            other.spot(b.under(there.on), there.out)?,
        ],
        at: [own.at, there.at].map(DVec3::as_vec3),
        gap: narrow(-far),
        way: if told { back / far } else { way }.as_vec3(),
    };
    Some((gap, [own.on, there.on]))
}

#[cfg(test)]
mod tests;
