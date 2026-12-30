use super::Mote;
use super::dense::NEAREST;
use super::flow::{Stream, Struck, ways};
use super::goers::{Goers, Grip};
use super::near::{Pairs, cell};
use super::walls::Walls;
use crate::Thing;
use crate::drops::root;
use glam::{DVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::PI;

/// The least speed at which water that hits something is told of.
pub const LOUD: f32 = 0.3;
const APART: f32 = 0.03;
const ROUND: f32 = 6.0;
/// How near to a thing a grain touches it, in those that it is held off, and to another grain.
pub const TOUCHES: f32 = 1.3;
const SAME: f32 = 0.5;
const ALIKE: f32 = 0.7;
const LEFT: f32 = 1.2;
const EVER: f32 = 1e6;

/// A place on the outside of something that water touched in the last step.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Touch {
    /// What it touched: none is the ground.
    pub on: Option<Thing>,
    /// Where, in the thing's own space as it is at rest, which is where a mesh of it has that place. On the ground it is a place of the world.
    pub at: Vec3,
    /// How many square metres there it touched.
    pub area: f32,
}

/// Water that hit something in the last step, or fell into other water: where, how fast and how much of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Splash {
    /// What it hit: none is the ground, or water if `water` says so.
    pub on: Option<Thing>,
    pub water: bool,
    pub at: Vec3,
    /// The way out of what it hit.
    pub normal: Vec3,
    /// That of a ball that is as much as hit there.
    pub radius: f32,
    /// How fast the fastest of it came straight at that, and how fast along it, in metres a second.
    pub speed: f32,
    pub slide: f32,
    /// How hard it hit all in all, in newton seconds.
    pub impulse: f32,
    /// How many seconds after the start of the step it did.
    pub after: f32,
}

#[derive(Clone, Copy, Default)]
struct Hit {
    count: f32,
    at: DVec3,
    out: Vec3,
    all: f32,
    speed: f32,
    past: Vec3,
    after: f32,
}

/// What water came at.
#[derive(Clone, Copy)]
pub enum Onto {
    Water,
    Outside(Option<Thing>),
}

type Spot = (Option<Thing>, u64);

/// What the water did in a tick, as it is told of afterwards.
#[derive(Clone, Debug, Default)]
pub struct Told {
    pub touches: Vec<Touch>,
    /// The grain that touched each of those last.
    pub by: Vec<Option<usize>>,
    pub splashes: Vec<Splash>,
}

/// The same while it does it.
pub struct Telling {
    grain: f32,
    mass: f32,
    from: DVec3,
    pub after: f32,
    pub apart: f32,
    /// Whether the step is the last of its tick, and the way out of the water at each grain by the end of that.
    pub last: bool,
    pub ways: Vec<Vec3>,
    touched: BTreeMap<Spot, (Vec3, Option<usize>)>,
    hit: BTreeMap<(bool, Spot), Hit>,
}

impl Telling {
    pub const fn new(grain: f32, mass: f32, from: DVec3) -> Self {
        Self {
            grain,
            mass,
            from,
            after: 0.0,
            apart: APART,
            last: false,
            ways: Vec::new(),
            touched: BTreeMap::new(),
            hit: BTreeMap::new(),
        }
    }

    /// Forgets which grain it was that touched each place, as they are put in another order.
    pub fn sorted(&mut self) {
        for (_, by) in self.touched.values_mut() {
            *by = None;
        }
    }

    /// Notes that a grain touches something at a place of that at rest.
    pub fn touches(&mut self, on: Option<Thing>, at: Vec3, by: usize) {
        self.touched
            .insert((on, cell(at, self.grain)), (at, Some(by)));
    }

    /// Notes that a grain came at something, at a place with the way `out` of it, as fast against it as `past` says, if that is worth telling, and gives whether it is.
    pub fn hits(&mut self, on: Onto, (at, out): (DVec3, Vec3), past: Vec3) -> bool {
        let into = -past.dot(out);
        if into < LOUD {
            return false;
        }
        let round = cell((at - self.from).as_vec3(), self.grain * ROUND);
        let key = match on {
            Onto::Water => (true, (None, round)),
            Onto::Outside(on) => (false, (on, round)),
        };
        let after = self.after;
        let hit = self.hit.entry(key).or_insert(Hit {
            after,
            ..Hit::default()
        });
        hit.count += 1.0;
        hit.at += at - self.from;
        hit.out += out;
        hit.all += into;
        if into > hit.speed {
            (hit.speed, hit.past) = (into, past);
        }
        true
    }

    pub fn told(self) -> Told {
        let area = self.grain * self.grain;
        let each = self.touched.into_iter();
        let (touches, by) = each
            .map(|((on, _), (at, by))| (Touch { on, at, area }, by))
            .unzip();
        let ball = 3.0 / (4.0 * PI);
        let each = self.hit.into_iter();
        let each = each.map(|((water, (on, _)), hit)| {
            let normal = hit.out.normalize_or(Vec3::Y);
            let speed = -hit.past.dot(normal);
            Splash {
                on,
                water,
                at: (self.from + hit.at / f64::from(hit.count)).as_vec3(),
                normal,
                radius: self.grain * root(hit.count * ball, 3.0),
                speed: speed.max(0.0),
                slide: (hit.past + normal * speed).length(),
                impulse: hit.all * self.mass,
                after: hit.after,
            }
        });
        let mut splashes: Vec<Splash> = each.collect();
        splashes.sort_by(|a, b| a.after.total_cmp(&b.after));
        Told {
            touches,
            by,
            splashes,
        }
    }
}

/// The way out of water that is hit by what comes at it as `past` says, where `way` is the way out of it as its grains lie.
pub fn facing(way: Vec3, past: Vec3) -> Vec3 {
    let straight = -past.normalize_or(Vec3::NEG_Y);
    let out = way.normalize_or(straight);
    if out.dot(straight) > 0.0 {
        out
    } else {
        straight
    }
}

type Fell = (f32, Vec3, usize);

fn round(ways: &[Vec3], pairs: &Pairs, sees: impl Fn(usize, usize) -> bool) -> Vec<Vec3> {
    let mut outs = ways.to_vec();
    for (i, beside) in pairs.each() {
        for j in beside {
            for (own, other) in [(i, *j), (*j, i)] {
                if let Some(out) = outs.get_mut(own).filter(|_| sees(own, other)) {
                    *out += ways.get(other).copied().unwrap_or_default();
                }
            }
        }
    }
    outs
}

type Went<'a> = (&'a [Vec3], &'a [Vec3], &'a [Struck]);

impl Stream<'_> {
    /// Tells what each grain touched and came at in the step: `was` is where it was before, in grains, `came` how fast it was, and `struck` what stopped it on its way. What it touched before that as well it does not come at again.
    pub fn tell(
        &self,
        motes: &mut [Mote],
        (was, came, struck): Went,
        (walls, pairs): (&Walls, &Pairs),
        goers: &Goers,
        told: &mut Telling,
    ) {
        let near = NEAREST * TOUCHES;
        let went = was.iter().zip(came).zip(struck);
        for ((i, mote), ((was, came), struck)) in motes.iter_mut().enumerate().zip(went) {
            mote.flies += self.h;
            let at = mote.at / self.grain;
            let new = mote.age <= self.h * (1.0 + SAME);
            let mut far = f32::INFINITY;
            for wall in walls.beside(i) {
                let off = wall.off(at);
                far = far.min(off);
                if off >= near {
                    continue;
                }
                mote.flies = 0.0;
                let place = self.far((at - wall.out * off) * self.grain);
                self.touch(goers, (wall.on, &wall.grip), place, i, told);
                let before = wall.off(*was) + wall.goes.dot(wall.out);
                let again = mote.landed.dot(wall.out) > ALIKE || (before < near && !new);
                if wall.counts > SAME && !again {
                    let past = *came - wall.goes * (self.grain / self.h);
                    if told.hits(Onto::Outside(wall.on), (place, wall.out), past) {
                        mote.landed = wall.out;
                    }
                }
            }
            if far > LEFT {
                mote.landed = Vec3::ZERO;
            }
            if let Some((met, grip)) = struck
                && walls.beside(i).iter().all(|wall| wall.on != met.on)
            {
                mote.flies = 0.0;
                self.touch(goers, (met.on, grip), met.at, i, told);
                let past = *came - met.speed;
                if told.hits(Onto::Outside(met.on), (met.at, met.out), past) {
                    mote.landed = met.out;
                }
            }
        }
        self.tell_water(motes, came, (walls, pairs), told);
    }

    fn touch(
        &self,
        goers: &Goers,
        (on, grip): (Option<Thing>, &Option<Grip>),
        place: DVec3,
        by: usize,
        told: &mut Telling,
    ) {
        let rest = match (grip, on) {
            (Some(grip), _) => goers.at_rest(grip, self.world),
            (None, Some(Thing::Piece(id))) => self.world.piece(id).map(|own| {
                let (from, turn) = own.place();
                turn.inverse() * (place - from.as_dvec3()).as_vec3()
            }),
            (None, _) => Some(place.as_vec3()),
        };
        if let Some(rest) = rest {
            told.touches(on, rest, by);
        }
    }

    fn fly(&self, motes: &mut [Mote], apart: f32) -> Vec<f32> {
        let half = self.h * SAME;
        let long = |own: &Mote| {
            let first = own.flies + half >= own.age;
            own.flies + if first { EVER } else { 0.0 }
        };
        let flies: Vec<f32> = motes.iter().map(long).collect();
        for (mote, flies) in motes.iter_mut().zip(&flies) {
            mote.lies = if *flies > apart {
                0.0
            } else {
                (mote.lies + self.h).min(1.0)
            };
        }
        flies
    }

    fn fall(
        &self,
        motes: &mut [Mote],
        came: &[Vec3],
        pairs: &Pairs,
        (flies, apart): (&[f32], f32),
    ) -> Vec<Fell> {
        let mut hits = vec![(0.0_f32, Vec3::ZERO, 0); motes.len()];
        let each = pairs.each();
        let each = each.flat_map(|(i, beside)| beside.iter().map(move |j| (i, *j)));
        for (i, j) in each {
            let Ok([own, off]) = motes.get_disjoint_mut([i, j]) else {
                continue;
            };
            let near = TOUCHES * self.grain;
            if own.at.distance_squared(off.at) > near * near {
                continue;
            }
            let [one, other] = [i, j].map(|i| flies.get(i).copied().unwrap_or(0.0));
            let least = own.flies.min(off.flies) + self.h;
            let (flyer, on, still, lies) = if one > other {
                (own, i, j, off.lies)
            } else {
                (off, j, i, own.lies)
            };
            let [from, to] = [on, still].map(|i| came.get(i).copied().unwrap_or_default());
            let past = from - to;
            if (one - other).abs() > apart && past.length() >= LOUD {
                if let Some(hit) = hits.get_mut(on).filter(|_| !flyer.fell && lies > apart)
                    && past.length_squared() > hit.0
                {
                    *hit = (past.length_squared(), past, still);
                }
                continue;
            }
            flyer.flies = flyer.flies.min(least);
            if (one - other).abs() > apart {
                flyer.fell = false;
            }
        }
        hits
    }

    fn tell_water(
        &self,
        motes: &mut [Mote],
        came: &[Vec3],
        (walls, pairs): (&Walls, &Pairs),
        told: &mut Telling,
    ) {
        let flies = self.fly(motes, told.apart);
        let hits = self.fall(motes, came, pairs, (&flies, told.apart));
        let any = hits.iter().any(|(_, past, _)| *past != Vec3::ZERO);
        if !any && !told.last {
            return;
        }
        let at: Vec<Vec3> = motes.iter().map(|own| own.at / self.grain).collect();
        let long = |i: usize| flies.get(i).copied().unwrap_or(0.0);
        let sees = |own: usize, other: usize| long(other) <= long(own) + told.apart;
        let ways = ways(&at, (pairs, walls), sees);
        if told.last {
            told.ways.clone_from(&ways);
        }
        let outs = round(&ways, pairs, sees);
        for (mote, (_, past, still)) in motes.iter_mut().zip(hits) {
            if past != Vec3::ZERO {
                let own = outs.get(still).copied().unwrap_or_default();
                let out = facing(own, past);
                mote.fell |= told.hits(Onto::Water, (self.far(mote.at), out), past);
            }
        }
    }
}
