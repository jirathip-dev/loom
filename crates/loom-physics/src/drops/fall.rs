use super::around::{Around, Met, View};
use super::clock::short;
use super::floor::halve;
use super::liquid::{Under, root};
use super::now::Span;
use super::one::{Bed, One, Wet, spread};
use super::path::{Flight, Path};
use super::run::Rider;
use super::trail::{Deed, Rest, Trail};
use super::view::Landing;
use crate::shape::{FURTHEST, at_most};
use crate::solve::FASTEST;
use crate::turn::Turn;
use crate::water::Pool;
use glam::{DVec3, Quat, Vec2, Vec3};
use std::f32::consts::TAU;
use std::sync::Arc;

const FINEST: f32 = 1e-4;
const FEWEST: f32 = 3.0;
const KEPT: f32 = 0.5;

/// What all drops feel alike, and what they are held to.
pub struct Air<'a> {
    pub around: &'a Around<'a>,
    /// The water that drops become part of.
    pub pools: Vec<Arc<Pool>>,
    pub liquid: Under,
    pub gravity: Vec3,
    pub wind: Vec3,
    pub dries: f32,
    pub falls: f64,
    pub most: u32,
    /// The most smaller drops that burst from one.
    pub crown: u8,
    /// How long the tick is, and how many seconds after its start this step ends.
    pub dt: f32,
    pub end: f32,
}

/// What comes next for a drop: it meets something, or is gone, since it has fallen for too long, is too far out or has dried.
pub enum Next {
    Meets(Met),
    Goes,
}

impl Next {
    pub const fn goes(&self) -> bool {
        matches!(self, Self::Goes)
    }
}

/// What a drop leaves where it lands: the report, and what bursts away.
pub struct Landed {
    pub landing: Landing,
    pub burst: Vec<One>,
}

impl Air<'_> {
    /// Which share of the tick is over `left` seconds before the end of the step.
    pub fn when(&self, left: f32) -> f32 {
        ((self.end - left) / self.dt).clamp(0.0, 1.0)
    }

    /// The world as it is then.
    pub fn view(&self, left: f32) -> View<'_> {
        self.around.view(self.when(left))
    }

    /// How many seconds of the tick are left then.
    pub fn rest(&self, left: f32) -> f32 {
        self.dt * (1.0 - self.when(left))
    }

    /// A drop on `bed` `left` seconds before the end of the step, as `Trail` tells of it.
    pub fn rests(&self, one: &One, bed: &Bed, left: f32) -> Rest {
        let ride = self.view(left).under(bed, one.at());
        let held = ride.map(|ride| ride.carries(one.at(), [self.when(left), 1.0]));
        let (at, turn) = held.unwrap_or((one.at(), Quat::IDENTITY));
        Rest {
            bed: Bed {
                out: turn.turns(bed.out),
                ..*bed
            },
            at,
            wide: self.liquid.lies(one.radius)[0],
            radius: one.radius,
        }
    }

    fn sped(&self, one: &One, h: f32) -> Vec3 {
        let past = one.velocity + self.gravity * h - self.wind;
        let slows = self.liquid.air(one.radius) * past.length() * h;
        at_most(self.wind + past / (1.0 + slows), FASTEST)
    }

    /// Moves a drop on, pushed aside by `aside` if it has landed, up to the next thing that comes. Gives what that is and the seconds left then.
    pub fn moves(
        &self,
        one: &mut One,
        aside: Vec3,
        span: Span,
        trail: &mut Trail,
    ) -> Option<(f32, Next)> {
        let mut span = span;
        if matches!(one.wet, Wet::Comes(..)) {
            return None;
        }
        if one.bed.is_some() {
            let (left, dried) = self.run(one, aside, span, trail)?;
            if dried {
                return Some((left, Next::Goes));
            }
            span.h = Some(left).filter(|left| *left > 0.0)?;
        }
        self.fall(one, span)
    }

    /// Whether a drop that lay at the start of a step lies still where `span` is broken off, and has neither run nor let go.
    pub fn lies(&self, mut one: One, aside: Vec3, span: Span) -> bool {
        self.moves(&mut one, aside, span, &mut Trail::default());
        one.lies()
    }

    fn ends(&self, one: &One, path: &Path, h: f32) -> Option<f32> {
        let whole = f64::from(h);
        let after = self.falls - one.since;
        let late = self.falls > 0.0 && after < whole;
        let late = late.then(|| short(whole - after.max(0.0)));
        let out = |share: f32| path.at(share).abs().max_element() > f64::from(FURTHEST);
        let out = out(1.0).then(|| h * (1.0 - halve(0.0, 1.0, out)[1]));
        late.into_iter().chain(out).max_by(f32::total_cmp)
    }

    fn fall(&self, one: &mut One, span: Span) -> Option<(f32, Next)> {
        let h = span.h;
        let by = self.sped(one, h) - one.velocity;
        let path = Path {
            from: one.at(),
            first: one.velocity * h,
            bend: by * (h * 0.5),
        };
        let until = if span.stop > 0.0 {
            (h - span.stop) / h
        } else {
            1.0
        };
        let flight = Flight {
            path,
            radius: one.radius,
            whens: [h, span.stop].map(|left| self.when(left)),
            until,
        };
        let met = self.around.meets(&flight, Rider::FALLS);
        let met = met.map(|met| (h * (1.0 - met.share), met.share, Next::Meets(met)));
        let first = met.as_ref().map_or(0.0, |(left, ..)| *left);
        let ends = self.ends(one, &path, h).filter(|left| *left > first);
        let ends = ends.map(|left| (left, 1.0 - left / h, Next::Goes));
        let next = ends.or(met).filter(|(left, ..)| *left >= span.stop);
        let share = next.as_ref().map_or(until, |(_, share, _)| *share);
        let wets = self.wets(one, &path, h, share);
        let (share, next) = wets.map_or((share, next), |(share, into)| {
            one.wet = Wet::Comes((self.end - h * (1.0 - share)).max(0.0), into);
            (share, None)
        });
        one.put(path.at(share));
        one.velocity += by * share;
        one.since += f64::from(h * share);
        next.map(|(left, _, next)| (left, next))
    }

    fn is_open(&self, left: f32, [from, to]: [DVec3; 2]) -> bool {
        self.view(left).is_open(from, to)
    }

    fn wets(&self, one: &One, path: &Path, h: f32, until: f32) -> Option<(f32, u32)> {
        let open = |share: f32, ends: [DVec3; 2]| self.is_open(h * (1.0 - share), ends);
        let size = (one.radius, one.volume());
        let pools = self.pools.iter().filter(|_| one.wet == Wet::Dry);
        let each = pools.filter_map(|own| {
            let share = own.meets(path, size, until, &open)?;
            Some((share, own.name))
        });
        each.min_by(|one, other| one.0.total_cmp(&other.0))
    }

    /// Finds out whether each drop is in water at the end of the step, but for those that came there and wait.
    pub fn soak(&self, each: &mut [One], left: f32) {
        let view = self.view(left);
        for one in each {
            if self.pools.is_empty() {
                one.wet = Wet::Dry;
                continue;
            }
            if matches!(one.wet, Wet::Comes(..)) {
                continue;
            }
            let at = one.bed.map_or(one.at(), |bed| {
                one.at() + view.free(one.at(), bed.out * one.radius).as_dvec3()
            });
            let open = |_: f32, ends: [DVec3; 2]| self.is_open(left, ends);
            let each = self.pools.iter();
            let within = each.filter(|own| own.holds(at, one.radius, 1.0, &open));
            let best = within.min_by_key(|own| !own.fits(one.volume()));
            one.wet = best.map_or(Wet::Dry, |own| Wet::Within(own.name));
        }
    }

    /// How many smaller drops burst from one that has met something, if there is room for all.
    pub fn sheds(&self, one: &One, met: &Met) -> u8 {
        let speed = -(one.velocity - met.speed).dot(met.out);
        let Some([hard, share]) = self.liquid.bursts(one.radius, speed) else {
            return 0;
        };
        let fine = one.radius / FINEST;
        let all = (share * fine * fine * fine).min(FEWEST + hard);
        let count = (1..=self.crown).take_while(|i| f32::from(*i) <= all);
        count.last().unwrap_or(0)
    }

    /// Lays down a drop that has met something `left` seconds before the end of the step. `count` smaller ones burst from it.
    pub fn land(
        &self,
        one: &mut One,
        met: &Met,
        (count, left): (u8, f32),
        (named, trail): (&mut dyn FnMut() -> u32, &mut Trail),
    ) -> Landed {
        one.velocity -= met.speed;
        let speed = (-one.velocity.dot(met.out)).max(0.0);
        let along = one.velocity + met.out * speed;
        let along = along - met.out * along.dot(met.out);
        let whens = [self.when(left), 1.0];
        let view = self.view(left);
        let ride = view.under(&met.bed(), met.at);
        let held = ride.map(|ride| ride.carries(met.at, whens));
        let mut landing = Landing {
            drop: one.name,
            on: met.on,
            at: met.at.as_vec3(),
            normal: met.out,
            radius: one.radius,
            wide: self.liquid.spreads(one.radius, speed),
            speed,
            slide: along.length(),
            impulse: self.liquid.mass(one.radius) * speed,
            burst: 0.0,
            after: left,
            held: held.map(|(at, turn)| [at.as_vec3(), turn.turns(met.out)]),
        };
        let mut burst = Vec::new();
        if let Some([_, share]) = self.liquid.bursts(one.radius, speed) {
            burst = shed(one, met, (share, count), named);
            let middle = met.at + view.free(met.at, met.out * one.radius).as_dvec3();
            for new in &mut burst {
                let off = (new.at() - met.at).as_vec3() - met.out * one.radius;
                new.put(middle + view.free(middle, off).as_dvec3());
                new.velocity = new.velocity * speed + along * KEPT + met.speed;
            }
            if !burst.is_empty() {
                landing.burst = share;
                one.radius *= root(1.0 - share, 3.0);
            }
        }
        one.put(met.at);
        one.velocity = along * KEPT;
        (one.ride, one.pull) = (met.speed, Vec3::ZERO);
        one.bed = Some(met.bed());
        one.since = 0.0;
        let rest = self.rests(one, &met.bed(), left);
        trail.tell(one.name, left, Deed::Lands(rest, landing.wide));
        Landed { landing, burst }
    }
}

fn shed(
    one: &One,
    met: &Met,
    (share, count): (f32, u8),
    named: &mut dyn FnMut() -> u32,
) -> Vec<One> {
    let new: Vec<(u32, [f32; 3])> = (0..count)
        .map(|_| named())
        .map(|name| (name, spread(name)))
        .collect();
    let all: f32 = new.iter().map(|(_, [size, ..])| 0.5 + size).sum();
    let aside = met.out.any_orthonormal_vector();
    let across = met.out.cross(aside);
    let each = new.into_iter().zip(0_u8..);
    each.map(|((name, [size, up, out]), i)| {
        let radius = one.radius * root(share * (0.5 + size) / all, 3.0);
        let turn = Vec2::from_angle((f32::from(i) + up * 0.8) / f32::from(count) * TAU);
        let way = aside * turn.x + across * turn.y;
        let from = met.out * one.radius + way * (one.radius - radius);
        let speed = way * (0.2 + 0.25 * out) + met.out * (0.1 + 0.12 * up);
        One::new(name, met.at + from.as_dvec3(), radius, speed)
    })
    .collect()
}
