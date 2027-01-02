use super::Mote;
use super::near::cell;
use crate::drops::{Side, View, off};
use crate::shape::{at_most, finite_or, held_in, sound_part};
use crate::solve::FASTEST;
use crate::turn::Turn;
use crate::{Part, Shape};
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::PI;

const WIDEST: f32 = 1.0;
const LOOKS: usize = 500_000;
const ROOM: f32 = 0.4;
const APART: f32 = 0.8;
const LAYERS: u8 = 200;
const FLUSH: f32 = 1e-4;
const LEAVES: f32 = 0.7;

/// Where water keeps coming from, evenly over a round opening.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tap {
    /// The middle of the opening, and how wide it is from there. None is a tap that is shut. The water that comes is never narrower than it is fine, but no more of it comes for that.
    pub at: Vec3,
    pub radius: f32,
    /// The way and how fast the water comes out: `PI * radius * radius` times that is how many cubic metres a second. If the middle of the opening is in something hard, it comes out where that ends. What would only find room behind something else does not come. None is a tap that is shut.
    pub velocity: Vec3,
    gone: f32,
}

impl Tap {
    #[must_use]
    pub const fn new(at: Vec3, radius: f32, velocity: Vec3) -> Self {
        Self {
            at,
            radius,
            velocity,
            gone: 0.0,
        }
    }

    pub(super) fn sane(&mut self) {
        self.at = if self.at.is_finite() {
            held_in(self.at)
        } else {
            Vec3::ZERO
        };
        self.radius = finite_or(self.radius, 0.0).clamp(0.0, WIDEST);
        self.velocity = at_most(self.velocity, FASTEST);
        self.gone = finite_or(self.gone, 0.0).max(0.0);
    }

    pub(super) fn pour(
        &mut self,
        (h, grain): (f32, f32),
        (from, most): (Vec3, usize),
        view: &View,
    ) -> Vec<Mote> {
        let speed = self.velocity.length();
        let mut new = Vec::new();
        if speed <= 0.0 || self.radius <= 0.0 {
            return new;
        }
        let way = self.velocity / speed;
        let radius = self.radius;
        let (x, y) = way.any_orthonormal_pair();
        let round = across(radius, grain).into_iter().flat_map(|a| {
            let row = across(radius, grain).into_iter();
            row.map(move |b| (a, b))
        });
        let round = round.filter(|(a, b)| a * a + b * b <= radius * radius);
        let round: Vec<Vec3> = round.map(|(a, b)| x * a + y * b).collect();
        let count = round.iter().fold(0.0, |count, _| count + 1.0);
        let layer = count * grain * grain * grain / (PI * radius * radius);
        self.gone = self.gone.min(layer) + speed * h;
        let mouth = view.leaves(self.at.as_dvec3(), way);
        for _ in 0..LAYERS {
            if self.gone < layer || new.len() >= most {
                break;
            }
            self.gone -= layer;
            let gone = (way * self.gone).as_dvec3();
            let each = round.iter().filter_map(|off| {
                let start = mouth + off.as_dvec3();
                let at = start + gone;
                let own = Mote::new((at - from.as_dvec3()).as_vec3(), self.velocity);
                let free = || is_free(view, at, way, grain) && view.leads([mouth, start, at]);
                (own.is_near() && free()).then_some(own)
            });
            let left = most - new.len();
            new.extend(each.take(left));
        }
        self.gone = self.gone.min(layer);
        new
    }
}

fn across(half: f32, grain: f32) -> Vec<f32> {
    let count = (2.0 * half / grain + 0.01).floor().max(1.0);
    let first = (1.0 - count) * 0.5;
    let mut all = Vec::new();
    let mut own = 0.0;
    while own < count {
        all.push((first + own) * grain);
        own += 1.0;
    }
    all
}

/// Whether there is room for a grain among all that stands there, which may be closer to what it leaves by going `way`.
pub fn is_free(view: &View, at: DVec3, way: Vec3, grain: f32) -> bool {
    let clears = |side: &Side| {
        let leaves = side.off >= -FLUSH && side.out.dot(way) > LEAVES;
        leaves || side.off >= grain * ROOM
    };
    let mut free = true;
    view.sides(at, grain, |side, _| free &= clears(&side));
    free && view.bank(at, grain).as_ref().is_none_or(clears)
}

/// The grains that fill a form in the world, at most so many, wherever there is room for one.
pub fn filled(
    part: Part,
    (grain, most, from): (f32, usize, Vec3),
    view: &View,
    others: impl Iterator<Item = Vec3>,
) -> Vec<Vec3> {
    let part = sound_part(part);
    let half = match part.shape {
        Shape::Ball { radius } => Vec3::splat(radius),
        Shape::Capsule { half, radius } => Vec3::new(radius, half + radius, radius),
        Shape::Block { half } => half,
        Shape::Drum { half, radius } => Vec3::new(radius, half, radius),
    };
    let half = half.min(Vec3::splat(WIDEST));
    let close = APART * grain;
    let mut index: BTreeMap<u64, Vec<Vec3>> = BTreeMap::new();
    for own in others {
        index.entry(cell(own, close)).or_default().push(own);
    }
    let sides = [-close, 0.0, close];
    let near = |at: Vec3| {
        let round = sides.iter().flat_map(|x| {
            let row = move |y: &f32| sides.map(|z| Vec3::new(*x, *y, z));
            sides.iter().flat_map(row)
        });
        let mut beside = round.filter_map(|by| index.get(&cell(at + by, close)));
        beside.any(|all| {
            let mut all = all.iter();
            all.any(|own| own.distance_squared(at) < close * close)
        })
    };
    let [wide, high, deep] = half.to_array().map(|half| across(half, grain));
    let mut new = Vec::new();
    let mut looks = 0..LOOKS;
    for y in &high {
        for x in &wide {
            for z in &deep {
                let own = Vec3::new(*x, *y, *z);
                if new.len() >= most || looks.next().is_none() {
                    return new;
                }
                if off(part.shape, own).0 > 0.0 {
                    continue;
                }
                let at = part.at - from + part.turn.turns(own);
                if is_free(view, from.as_dvec3() + at.as_dvec3(), Vec3::ZERO, grain) && !near(at) {
                    new.push(at);
                }
            }
        }
    }
    new
}
