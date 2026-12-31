use super::before::Before;
use super::one::One;
use super::view::Landing;
use crate::soft::Bound;
use crate::{PieceId, SoftId, Thing, World};
use glam::Vec3;
use std::collections::BTreeMap;

const LEAST: f32 = 0.01;
const TURNS: u8 = 16;

/// What is left of a hit of `impulse` newton seconds by a drop of `mass` kilograms on what sets off as fast as `gives` says for each newton second: such a drop takes what is light along and does not bounce off it.
pub fn felt(impulse: f32, mass: f32, gives: f32) -> f32 {
    impulse / (1.0 + mass * gives)
}

/// Whether it sets off fast enough to be pushed at all.
pub fn stirs(impulse: f32, mass: f32, gives: f32) -> bool {
    felt(impulse, mass, gives) * gives >= LEAST
}

enum Spot {
    Hard(PieceId, Vec3),
    Soft(SoftId, Bound),
}

impl Spot {
    fn new(on: Thing, at: Vec3, world: &World) -> Option<Self> {
        Some(match on {
            Thing::Piece(id) => Self::Hard(id, at),
            Thing::Soft(id) => Self::Soft(id, world.soft(id)?.under(at)),
        })
    }

    fn gives(&self, out: Vec3, world: &World) -> Option<f32> {
        match self {
            Self::Hard(id, at) => Some(world.piece(*id)?.gives(*at, out)),
            Self::Soft(id, on) => Some(world.soft(*id)?.sets_off(on)),
        }
    }

    fn goes(&self, world: &World) -> Option<Vec3> {
        match self {
            Self::Hard(id, at) => Some(world.piece(*id)?.velocity_at(*at)),
            Self::Soft(id, on) => Some(on.blend(&world.soft(*id)?.speeds)),
        }
    }

    fn push(&self, push: Vec3, world: &mut World) {
        match self {
            Self::Hard(id, at) => world.push(*id, push, *at),
            Self::Soft(id, on) => {
                if let Some(soft) = world.woken_soft(*id) {
                    soft.tap(on, push);
                }
            }
        }
    }
}

struct Hit {
    spot: Spot,
    out: Vec3,
    speed: f32,
    mass: f32,
    gives: f32,
    was: Vec3,
    given: f32,
}

impl Hit {
    fn new(landing: &Landing, on: Thing, world: &World) -> Option<Self> {
        let [at, out] = landing.held.unwrap_or([landing.at, landing.normal]);
        let spot = Spot::new(on, at, world)?;
        let gives = spot.gives(out, world)?;
        let mass = landing.impulse / landing.speed.max(f32::MIN_POSITIVE);
        stirs(landing.impulse, mass, gives).then_some(Self {
            was: spot.goes(world)?,
            spot,
            out,
            speed: landing.speed,
            mass,
            gives,
            given: 0.0,
        })
    }

    fn push(&mut self, world: &mut World) {
        let Some(goes) = self.spot.goes(world) else {
            return;
        };
        let over = self.speed + (goes - self.was).dot(self.out);
        let more = felt(over * self.mass - self.given, self.mass, self.gives);
        let given = (self.given + more).max(0.0);
        self.spot.push(self.out * (self.given - given), world);
        self.given = given;
    }
}

/// Pushes what the drops of `landings` hit, and lets each drop that lies on it go on as fast as its own place goes once all have hit.
pub fn push(landings: &[Landing], each: &mut [One], before: &Before, world: &mut World) {
    let mut struck: BTreeMap<Thing, (Vec<Hit>, Vec<&mut One>)> = BTreeMap::new();
    for landing in landings {
        if let Some(on) = landing.on
            && let Some(hit) = Hit::new(landing, on, world)
        {
            struck.entry(on).or_default().0.push(hit);
        }
    }
    for one in each {
        let on = one.bed.and_then(|bed| bed.on);
        if let Some((_, lie)) = on.and_then(|on| struck.get_mut(&on)) {
            lie.push(one);
        }
    }
    for (hits, lie) in struck.values_mut() {
        for one in lie.iter_mut() {
            one.ride -= before.goes(one, world);
        }
        for _ in 0..TURNS {
            for hit in hits.iter_mut() {
                hit.push(world);
            }
        }
        for one in lie {
            one.ride += before.goes(one, world);
        }
    }
}
