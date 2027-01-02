use super::DRY;
use super::around::{Met, View};
use super::fall::Air;
use super::floor::is_wall;
use super::motion::Motion;
use super::now::Span;
use super::one::{Bed, One};
use super::path::{Flight, Path};
use super::shell::{Place, Shell};
use super::trail::{Deed, Trail};
use crate::Thing;
use crate::ground::STEEP;
use crate::turn::Turn;
use glam::{DVec3, Quat, Vec3};

const MOST: f32 = 8.0;
const BLOWS: u8 = 8;
const SKIN: f32 = 1e-5;
const SLACK: f32 = 1e-4;
const RESTS: f32 = 1.2;
const BLOCKED: f32 = 0.02;
const UPPER: f32 = 0.1;

/// What moves under something that lies: a hard piece, or a place of a soft one.
pub enum Ride<'a> {
    Hard(Motion),
    Soft(&'a Shell, Place),
}

impl Ride<'_> {
    /// Where what is at `at` after one share of the tick is after another if it goes along, and how it has turned.
    pub fn carries(&self, at: DVec3, whens: [f32; 2]) -> (DVec3, Quat) {
        match self {
            Self::Hard(goes) => goes.carries(at, whens),
            Self::Soft(shell, place) => shell.carries(place, at, whens),
        }
    }

    /// How far a place of it that is at `at` then would go in the whole tick, and how much that changes by its turning.
    pub fn goes(&self, at: DVec3, when: f32) -> [Vec3; 2] {
        match self {
            Self::Hard(goes) => [goes.speed(at, when), goes.leans(at, when)],
            Self::Soft(shell, place) => [shell.speed(place), Vec3::ZERO],
        }
    }
}

/// What something lies on that things may come at, none for the ground, and whether it goes along with that. One that falls lies on nothing and goes.
#[derive(Clone, Copy)]
pub struct Rider {
    pub on: Option<Thing>,
    pub goes: bool,
}

impl Rider {
    pub const FALLS: Self = Self {
        on: None,
        goes: true,
    };

    pub fn minds(self, thing: Thing, moves: bool) -> bool {
        self.on != Some(thing) && (self.goes || moves)
    }
}

fn went(off: Vec3, gone: Vec3) -> f32 {
    let long = gone.length_squared().max(f32::MIN_POSITIVE);
    ((off + gone).dot(gone) / long).clamp(0.0, 1.0)
}

impl Air<'_> {
    /// Lets a drop that has landed run, pushed aside by `aside`, and dry. If what it lies on ends or does not hold it, it lets go. This gives the seconds left when it does or has dried, and whether it has.
    pub fn run(
        &self,
        one: &mut One,
        aside: Vec3,
        span: Span,
        trail: &mut Trail,
    ) -> Option<(f32, bool)> {
        let wide = self.liquid.lies(one.radius)[0];
        let pushed = aside.length() > wide * RESTS * span.h;
        let aside = if pushed { aside } else { Vec3::ZERO };
        let far = one.velocity.length() * span.h + aside.length();
        let parts = (far / (wide * 0.5)).ceil().clamp(1.0, MOST);
        let (h, aside) = (span.h / parts, aside / parts);
        let ends = (span.h - span.stop) / h;
        let left = |gone: f32| span.h * ((parts - gone) / parts);
        let comes = |gone: f32| gone < parts && left(gone) >= span.stop;
        let mut gone = 0.0;
        let mut lets = None;
        let mut stays = true;
        while let Some(bed) = one.bed.filter(|_| comes(gone)) {
            let whole = left(gone + 1.0) >= span.stop;
            let part = if whole {
                1.0
            } else {
                (ends - gone).clamp(0.0, 1.0)
            };
            let was = bed.on;
            let bounds = [left(gone), left(gone + part)];
            let (share, rode) = self.slide(one, &bed, (aside, bounds), [h, part]);
            let slid = one.at() != rode;
            stays &= !slid;
            gone += share;
            match one.bed.map(|bed| (bed, slid || bed.on != was)) {
                Some((bed, true)) => {
                    let rest = self.rests(one, &bed, left(gone));
                    trail.tell(one.name, left(gone), Deed::Runs(rest));
                }
                Some(_) => {}
                None => trail.tell(one.name, left(gone), Deed::Leaves),
            }
            let now = one.bed.is_none() && (whole || share <= 0.0);
            lets = now.then(|| left(gone));
            if !whole {
                break;
            }
        }
        if !stays {
            one.since = 0.0;
        }
        let after = (one.radius - DRY) / self.dries.max(f32::MIN_POSITIVE);
        let dried = span.h - after.max(0.0);
        if self.dries > 0.0 && dried >= lets.unwrap_or(span.stop) {
            return Some((dried, true));
        }
        one.radius -= self.dries * h * gone;
        lets.map(|left| (left, false))
    }

    fn drop(&self, one: &mut One, (middle, by): (Vec3, Vec3), out: Vec3, left: f32) {
        one.put(one.at() + (middle + by).as_dvec3());
        let rest = out * one.radius - middle;
        one.fall(self.view(left).free(one.at(), rest), self.rest(left));
    }

    /// From where a drop lies to the middle of its height.
    pub fn middle(&self, view: &View, one: &One, bed: &Bed) -> Vec3 {
        let high = self.liquid.lies(one.radius)[1];
        let level = bed.on.is_none() && !is_wall(bed.out);
        let out = if level { Vec3::Y } else { bed.out };
        view.free(one.at(), out * high * 0.5)
    }

    fn felt(&self, one: &One, ride: Option<&Ride>, left: f32) -> Vec3 {
        let leans = ride.map_or(Vec3::ZERO, |ride| ride.goes(one.at(), self.when(left))[1]);
        self.gravity - one.pull - leans / self.dt / self.dt
    }

    fn rides(&self, one: &mut One, bed: &Bed, ride: &Ride, [from, to]: [f32; 2]) {
        let whens = [from, to].map(|left| self.when(left));
        let (at, turn) = ride.carries(one.at(), whens);
        one.put(at);
        one.velocity = turn.turns(one.velocity);
        one.ride = ride.goes(at, whens[1])[0] / self.dt;
        one.bed = Some(Bed {
            out: turn.turns(bed.out).normalize(),
            ..*bed
        });
        one.asks = true;
    }

    fn carry(
        &self,
        one: &mut One,
        (bed, ride): (&Bed, Option<Ride>),
        [from, to]: [f32; 2],
    ) -> Vec3 {
        let (mut bed, mut under, mut from) = (*bed, ride, from);
        for blow in 0..=BLOWS {
            let ride = under.as_ref();
            let looks = self.around.moves && blow < BLOWS;
            let struck = looks.then(|| self.struck(one, &bed, ride, [from, to]));
            let struck = struck.flatten();
            let until = struck.map_or(to, |(left, _)| left);
            if let Some(ride) = ride {
                self.rides(one, &bed, ride, [from, until]);
            }
            let Some((left, met)) = struck else {
                return self.felt(one, ride, to);
            };
            let view = self.view(left);
            one.put(met.at);
            one.boards(met.bed(), &view);
            one.velocity -= met.out * one.velocity.dot(met.out);
            (one.since, one.asks) = (0.0, true);
            under = view.under(&met.bed(), met.at);
            (bed, from) = (met.bed(), left);
        }
        self.gravity - one.pull
    }

    fn struck(
        &self,
        one: &One,
        bed: &Bed,
        ride: Option<&Ride>,
        [from, to]: [f32; 2],
    ) -> Option<(f32, Met)> {
        let whens = [from, to].map(|left| self.when(left));
        let rider = Rider {
            on: bed.on,
            goes: ride.is_some(),
        };
        let [wide, high] = self.liquid.lies(one.radius);
        let after = |when: f32| ride.map(|ride| ride.carries(one.at(), [whens[0], when]));
        let ends = [one.at(), after(whens[1]).map_or(one.at(), |(at, _)| at)];
        let round = DVec3::splat(f64::from(wide.max(high)));
        let room = [ends[0].min(ends[1]) - round, ends[0].max(ends[1]) + round];
        let nears = self.around.nears(room, rider);
        if !nears && !rider.goes {
            return None;
        }
        let middle = if nears {
            self.middle(&self.view(from), one, bed)
        } else {
            bed.out * high * 0.5
        };
        let start = one.at() + middle.as_dvec3();
        let gone = |when: f32| {
            let gone = after(when).map(|(at, turn)| at + turn.turns(middle).as_dvec3() - start);
            gone.unwrap_or(DVec3::ZERO).as_vec3()
        };
        let path = Path::through(
            start,
            gone(f32::midpoint(whens[0], whens[1])),
            gone(whens[1]),
        );
        let flight = Flight {
            path,
            radius: SKIN,
            whens,
            until: 1.0,
        };
        let met = self.around.meets(&flight, rider)?;
        Some((from + (to - from) * met.share, met))
    }

    fn slide(
        &self,
        one: &mut One,
        bed: &Bed,
        (aside, bounds): (Vec3, [f32; 2]),
        [h, part]: [f32; 2],
    ) -> (f32, DVec3) {
        let liquid = &self.liquid;
        let view = self.view(bounds[0]);
        let under = view.under(bed, one.at());
        let away = self.felt(one, under.as_ref(), bounds[0]).dot(bed.out);
        let most = liquid.holds(one.radius) / liquid.mass(one.radius);
        if away > most {
            let from = one.at();
            let middle = self.middle(&view, one, bed);
            self.drop(one, (middle, Vec3::ZERO), bed.out, bounds[0]);
            return (0.0, from);
        }
        let gravity = self.carry(one, (bed, under), bounds);
        let rode = one.at();
        let bed = &one.bed.unwrap_or(*bed);
        let away = gravity.dot(bed.out);
        let speed = one.velocity + (gravity - bed.out * away) * h;
        let fast = speed.length();
        let stuck = liquid.sticks(one.radius) * h;
        let from = one.velocity;
        let (end, lasts) = if fast > stuck {
            let kept = (1.0 - stuck / fast) / (1.0 + liquid.slows(one.radius) * h);
            (speed * kept, 1.0)
        } else {
            let was = from.length().max(f32::MIN_POSITIVE);
            (Vec3::ZERO, was / (was + stuck - fast))
        };
        let runs = part.min(lasts);
        one.velocity = if runs < lasts {
            from + (end - from) * (runs / lasts)
        } else {
            end
        };
        let ran = (from + one.velocity) * (0.5 * h * runs);
        let aside = aside * part;
        if ran + aside == Vec3::ZERO {
            one.since += f64::from(h * part);
        } else {
            let times = [h, h * part, bounds[1]];
            self.go(one, bed, (ran, aside), (most, gravity, times));
        }
        (part, rode)
    }

    fn go(
        &self,
        one: &mut One,
        bed: &Bed,
        (ran, aside): (Vec3, Vec3),
        (most, gravity, [whole, h, left]): (f32, Vec3, [f32; 3]),
    ) {
        let by = ran + aside;
        let view = &self.view(left);
        let middle = self.middle(view, one, bed);
        let gone = view.goes(one.at() + middle.as_dvec3(), by);
        let eye = one.at() + (middle + gone.by).as_dvec3();
        let to = one.at() + gone.by.as_dvec3();
        for wall in &gone.walls {
            one.velocity -= wall * one.velocity.dot(*wall).min(0.0);
        }
        let turned = gone.walls.iter().any(|wall| wall.dot(bed.out) < STEEP);
        let reach = by.length() * 2.0 + SLACK;
        let Some(side) = view.lay(to, eye, reach, bed) else {
            self.drop(one, (middle, gone.by), bed.out, left);
            return;
        };
        let leaves = one.velocity.dot(side.out);
        let round = whole.max(one.radius / one.velocity.length().max(f32::MIN_POSITIVE));
        if leaves > 0.0 && leaves / round + gravity.dot(side.out) > most {
            self.drop(one, (middle, gone.by), side.out, left);
            return;
        }
        let asked = if aside == Vec3::ZERO {
            by.length()
        } else {
            ran.length() + aside.length()
        };
        let moved = (side.at - one.at()).as_vec3();
        let blocked = moved.length() < asked * BLOCKED;
        if blocked && !(turned && self.reach(view, one, bed)) {
            one.velocity = Vec3::ZERO;
            one.since += f64::from(h);
            return;
        }
        if turned || bed.on.is_some() || side.on.is_some() {
            one.velocity *= went(moved - by, ran);
        }
        one.since = 0.0;
        if !blocked {
            one.put(side.at);
            let bed = side.bed();
            one.boards(bed, view);
            self.reach(view, one, &bed);
        }
        let out = one.bed.map_or(side.out, |bed| bed.out);
        one.velocity -= out * one.velocity.dot(out);
    }

    fn reach(&self, view: &View, one: &mut One, bed: &Bed) -> bool {
        let up = -self.gravity.normalize_or_zero();
        let middle = one.at() + self.middle(view, one, bed).as_dvec3();
        let other = view.nearest(middle, middle, SLACK, Some(bed));
        if other.is_some_and(|side| side.out.dot(up) > bed.out.dot(up) + UPPER)
            && let Some(side) = view.lay(middle, middle, SLACK, bed)
        {
            one.put(side.at);
            one.boards(side.bed(), view);
            return true;
        }
        false
    }
}
