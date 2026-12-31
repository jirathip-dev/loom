use super::knit::{Knit, Push};
use crate::drops::{Before, Motion, short};
use crate::shape::{Placed, at_most};
use crate::soft::Bound;
use crate::solve::{Both, Six};
use crate::{Piece, PieceId, Soft, SoftId, Thing, World};
use glam::{DMat3, DVec3, Quat, Vec3, Vec4};

/// How many grains what stands weighs against what is pushed into it.
pub const STANDS: f32 = 50.0;

const SPINS: f32 = 2.0;
const GIVES: f32 = 0.5;
const MARKS: usize = 16;
const TIGHT: f32 = 1e-3;

enum Way {
    Hard((Vec3, Quat), Option<Motion>),
    Soft([Vec<Vec3>; 2]),
}

/// How much is needed to move a thing: how heavy it is and how hard to turn, or how heavy each of its places is, which is none where it is held.
pub enum Weight {
    None,
    Hard(f32, DMat3),
    Soft(Vec<Option<f32>>, Knit),
}

/// A place on the outside of a thing: how far from its middle in its own space, or what it is bound to.
#[derive(Clone, Copy, Debug)]
pub enum Hold {
    Hard(Vec3),
    Soft(Bound),
}

/// One such place, how thick the thing is about it, where it was at the start of the step, and where at its end with what the water did in the tick and without.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub hold: Hold,
    pub radius: f32,
    pub was: DVec3,
    pub now: DVec3,
    pub own: DVec3,
}

struct Leash {
    to: Vec<Vec3>,
    gives: f32,
}

/// A thing that moves or may be pushed, on its way through a tick. What is kept of it is by how much it goes another way than it did without the water: twice for a hard one, how far and how far round, and for each place of a soft one.
pub struct Goer {
    pub on: Thing,
    way: Way,
    leash: Option<Leash>,
    pub weight: Weight,
    pub off: Vec<Vec3>,
    pub fast: Vec<Vec3>,
    pulls: Vec<Vec3>,
    pub leans: Vec<Vec3>,
    pub pushed: Vec<Vec3>,
    sum: Six,
    lacks: [Vec3; 2],
    pushes: Vec<Push>,
    /// By how much it goes on for what was asked last, in grains.
    pub more: Vec<Vec3>,
    /// Where the middle of a hard one was at the start of the step and where it is at its end, and how it was turned.
    pub middle: [DVec3; 2],
    pub turned: Quat,
    pub turns: Quat,
    /// Where each place of a soft one is by now.
    pub now: Vec<Vec3>,
    /// The same with how fast each goes, as `draws` noted it.
    pub drawn: Vec<[Vec4; 2]>,
    pub marks: Vec<Mark>,
    /// How fast the world has it go in the tick, and each of its places if it is soft.
    pub goes: Vec<Vec3>,
    /// How fast the fastest is of what touches it in the step, itself among it.
    pub seen: f32,
    /// How much energy there is in how fast it goes at the start of the step, in joules, or no end of it if it is moved whatever stands in its way.
    pub moves: f32,
    holds: f32,
    /// What is left of that by the end of the step, with what the water gave it.
    pub left: f32,
}

fn even(at: &[Vec3], masses: &[Option<f32>], of: &mut [Vec3]) {
    let each = || {
        let own = at.iter().zip(masses);
        own.map(|(at, mass)| (*at, mass.unwrap_or(0.0)))
    };
    let all: f32 = each().map(|own| own.1).sum();
    if all <= 0.0 {
        return;
    }
    let mean = |by: &mut dyn Iterator<Item = Vec3>| by.sum::<Vec3>() / all;
    let middle = mean(&mut each().map(|(at, mass)| at * mass));
    let goes = mean(&mut each().zip(&*of).map(|((_, mass), of)| *of * mass));
    let (mut turns, mut lies) = (DVec3::ZERO, DMat3::ZERO);
    for ((at, mass), of) in each().zip(&*of) {
        let arm = (at - middle).as_dvec3();
        let mass = f64::from(mass);
        turns += arm.cross((*of - goes).as_dvec3()) * mass;
        let round = DMat3::from_cols(arm * arm.x, arm * arm.y, arm * arm.z);
        lies += (DMat3::from_diagonal(DVec3::splat(arm.length_squared())) - round) * mass;
    }
    let turn = if lies.determinant() > 0.0 {
        (lies.inverse() * turns).as_vec3()
    } else {
        Vec3::ZERO
    };
    for ((at, mass), of) in at.iter().zip(masses).zip(of) {
        if mass.is_some() && turn.is_finite() {
            let whole = goes + turn.cross(*at - middle);
            *of = whole + (*of - whole) * GIVES;
        }
    }
}

impl Mark {
    const fn new(hold: Hold, radius: f32) -> Self {
        Self {
            hold,
            radius,
            was: DVec3::ZERO,
            now: DVec3::ZERO,
            own: DVec3::ZERO,
        }
    }
}

impl Goer {
    fn new(on: Thing, way: Way, weight: Weight, count: usize) -> Self {
        let none = || vec![Vec3::ZERO; count];
        Self {
            on,
            way,
            leash: None,
            weight,
            off: none(),
            fast: none(),
            pulls: none(),
            leans: Vec::new(),
            pushed: none(),
            sum: Six::ZERO,
            lacks: [Vec3::ZERO; 2],
            pushes: Vec::new(),
            more: none(),
            middle: [DVec3::ZERO; 2],
            turned: Quat::IDENTITY,
            turns: Quat::IDENTITY,
            now: Vec::new(),
            drawn: Vec::new(),
            marks: Vec::new(),
            goes: none(),
            seen: 0.0,
            moves: f32::INFINITY,
            holds: 0.0,
            left: f32::INFINITY,
        }
    }

    pub fn hard(id: PieceId, piece: &Piece, before: &Before, dt: f32) -> Self {
        let motion = before.motion(id, piece, dt);
        let mass = piece.mass();
        let weight = if mass > 0.0 && !piece.asleep() {
            Weight::Hard(mass, piece.eased().as_dmat3().inverse())
        } else {
            Weight::None
        };
        let goes = motion.map_or([Vec3::ZERO; 2], |goes| {
            let by = goes.at(1.0).0 - goes.at(0.0).0;
            [by.as_vec3() / dt, piece.spin]
        });
        let way = Way::Hard((piece.at, piece.turn), motion);
        let mut own = Self::new(id.into(), way, weight, 2);
        own.goes = goes.to_vec();
        if !matches!(own.weight, Weight::None) {
            let each = piece.parts.iter().flat_map(|part| {
                let all = Placed::new(part.shape, part.at, part.turn).points();
                let by = all.len().div_ceil(MARKS);
                all.into_iter().step_by(by.max(1))
            });
            let marks = each.map(|(at, radius)| Mark::new(Hold::Hard(at), radius));
            own.marks = marks.collect();
        }
        own
    }

    pub fn soft(
        id: SoftId,
        soft: &Soft,
        before: &Before,
        [dt, mass, grain, bonds]: [f32; 4],
    ) -> Self {
        let was = before.was(id, soft, dt);
        let count = was.len();
        let masses = soft.whole_masses().enumerate();
        let masses = masses.map(|(node, mass)| (!soft.is_fast(node)).then_some(mass));
        let masses: Vec<Option<f32>> = masses.collect();
        let weight = if soft.asleep() {
            Weight::None
        } else {
            let knit = Knit::new(&masses, &soft.bonds(), [mass, grain, bonds]);
            Weight::Soft(masses, knit)
        };
        let ends = was.iter().zip(&soft.at);
        let goes = ends.map(|(was, at)| (*at - *was) / dt).collect();
        let way = Way::Soft([was, soft.at.clone()]);
        let mut own = Self::new(id.into(), way, weight, count);
        own.goes = goes;
        own.leash = soft.led.as_ref().map(|led| {
            let to = led.to.iter().zip(&soft.at);
            Leash {
                to: to.map(|(to, at)| *to - *at).collect(),
                gives: led.gives,
            }
        });
        own.holds = STANDS * mass;
        if !matches!(own.weight, Weight::None) {
            let marks = soft.marks().into_iter();
            let marks = marks.map(|(on, radius)| Mark::new(Hold::Soft(on), radius));
            own.marks = marks.collect();
        }
        own
    }

    /// Lets it do without the push that the world had it feel through the tick, as the water pushes it now.
    pub fn begin(&mut self, was: Option<&Vec<Vec3>>) {
        let zero = Vec3::ZERO;
        let was = was.into_iter().flatten().chain(std::iter::repeat(&zero));
        match &self.weight {
            Weight::None => {}
            Weight::Hard(mass, turns) => {
                let ease = turns.inverse();
                for (at, (pulls, was)) in self.pulls.iter_mut().zip(was).enumerate() {
                    *pulls = if at == 0 {
                        -*was / *mass
                    } else {
                        -(ease * was.as_dvec3()).as_vec3()
                    };
                }
            }
            Weight::Soft(masses, _) => {
                for ((pulls, was), mass) in self.pulls.iter_mut().zip(was).zip(masses) {
                    *pulls = mass.map_or(zero, |mass| -*was / mass);
                }
            }
        }
    }

    /// Lets it go faster and faster through the tick, as the world had it, to be as fast in the end as that `left` it, and not all through as fast as it went on the whole. What is more than is told with that came from a hit and all at once. What went nowhere in the tick, as it was put there after it, leans nowhere. The world did so in so many `parts`, in each at the speed it had by the end of that.
    pub fn leans(&mut self, left: [(Vec3, f32); 2], dt: f32, parts: f32) {
        let (Some(spin), [_, own]) = (self.spins(dt), self.goes.as_mut_slice()) else {
            return;
        };
        *own = spin;
        let each = left.into_iter().zip(&self.goes);
        self.leans = each
            .map(|((left, eases), goes)| at_most(left - *goes, eases))
            .collect();
        let by = if parts > 1.0 {
            2.0 * parts / (parts - 1.0)
        } else {
            2.0
        };
        let each = self.fast.iter_mut().zip(&mut self.pulls);
        for ((fast, pulls), lean) in each.zip(&self.leans) {
            *fast -= *lean * (by - 1.0);
            *pulls += *lean * (by / dt);
        }
    }

    /// Has it be as fast by the end of the tick as the world left it, but for what was done to it since: nothing of that if nothing touched it.
    pub fn settles(&mut self) {
        self.tugs();
        let touched = self.pushed.iter().any(|own| *own != Vec3::ZERO);
        for (fast, lean) in self.fast.iter_mut().zip(&self.leans) {
            *fast = if touched { *fast - *lean } else { Vec3::ZERO };
        }
        if !touched && !self.leans.is_empty() {
            self.off.fill(Vec3::ZERO);
        }
    }

    /// Where it is after a share of the tick.
    pub fn stand(&self, share: f32, world: &mut World) {
        match (&self.way, self.on) {
            (Way::Hard((at, turn), goes), Thing::Piece(id)) => {
                let Some(own) = world.own(id) else {
                    return;
                };
                let (at, turn) = match goes {
                    Some(goes) if share < 1.0 => {
                        let (at, turn) = goes.at(share);
                        (at.as_vec3(), turn)
                    }
                    _ => (*at, *turn),
                };
                (own.at, own.turn) = (at, turn);
                if let ([off, by], Weight::Hard(..)) = (self.off.as_slice(), &self.weight) {
                    own.at += *off;
                    if *by != Vec3::ZERO {
                        own.turn = (Quat::from_scaled_axis(*by) * turn).normalize();
                    }
                }
            }
            (Way::Soft([was, to]), Thing::Soft(id)) => {
                let Some(own) = world.own_soft(id) else {
                    return;
                };
                let ends = was.iter().zip(to).zip(&self.off);
                for (at, ((was, to), off)) in own.at.iter_mut().zip(ends) {
                    *at = if share < 1.0 {
                        was.lerp(*to, share)
                    } else {
                        *to
                    } + *off;
                }
            }
            _ => {}
        }
    }

    fn fastest(&self) -> f32 {
        let goes = self.goes.iter().zip(&self.fast);
        let goes = goes.take(if self.is_hard() { 1 } else { usize::MAX });
        let all = goes.map(|(goes, fast)| (*goes + *fast).length_squared());
        all.fold(0.0, f32::max).sqrt()
    }

    fn energy(&self) -> f32 {
        let each = self.goes.iter().zip(&self.fast);
        let mut speeds = each.map(|(goes, fast)| *goes + *fast);
        let twice = match &self.weight {
            Weight::None => f32::INFINITY,
            Weight::Hard(mass, turns) => {
                let [goes, spin] = [speeds.next(), speeds.next()].map(Option::unwrap_or_default);
                let turns = spin.as_dvec3().dot(*turns * spin.as_dvec3());
                goes.length_squared() * mass + short(turns.max(0.0))
            }
            Weight::Soft(masses, _) => {
                let each = speeds.zip(masses).map(|(speed, mass)| match mass {
                    Some(mass) => speed.length_squared() * mass,
                    None => speed.length_squared() * self.holds,
                });
                each.sum()
            }
        };
        twice * 0.5
    }

    /// How fast a hard one turned in the tick as the world has it.
    pub fn spins(&self, dt: f32) -> Option<Vec3> {
        match &self.way {
            Way::Hard(_, Some(goes)) => Some(goes.turns() / dt),
            _ => None,
        }
    }

    pub const fn is_soft(&self) -> bool {
        matches!(self.weight, Weight::Soft(..))
    }

    const fn is_hard(&self) -> bool {
        matches!(self.way, Way::Hard(..))
    }

    /// Lets no part of it be faster than all that touched it in the step, but for what bears its weight: nothing that is pushed gets faster than what pushes it.
    pub fn calm(&mut self, bears: f32, h: f32) {
        self.save(h);
        let most = self.seen + bears;
        let hard = self.is_hard();
        let count = if hard { 1 } else { usize::MAX };
        let each = self.goes.iter().zip(&mut self.fast).zip(&mut self.off);
        for ((goes, fast), off) in each.take(count) {
            let speed = *goes + *fast;
            let over = speed - at_most(speed, most);
            *fast -= over;
            *off -= over * h;
        }
        if let ([_, spin], [_, goes], true) = (self.fast.as_mut_slice(), self.goes.as_slice(), hard)
        {
            let far = self.marks.iter().map(|mark| match mark.hold {
                Hold::Hard(arm) => arm.length() + mark.radius,
                Hold::Soft(_) => 0.0,
            });
            let far = far.fold(0.0, f32::max).max(f32::MIN_POSITIVE);
            let most = (SPINS * most / far).max(goes.length());
            let whole = *goes + *spin;
            if whole.length() > most {
                *spin = at_most(whole, most) - *goes;
            }
        }
    }

    fn save(&mut self, h: f32) {
        let Weight::Soft(masses, _) = &self.weight else {
            return;
        };
        let has = self.energy();
        if has <= self.left || !has.is_finite() {
            return;
        }
        let lost = 1.0 - (self.left / has).sqrt();
        let each = self.goes.iter().zip(&mut self.fast).zip(&mut self.off);
        for (((goes, fast), off), mass) in each.zip(masses) {
            if mass.is_some() {
                let over = (*goes + *fast) * lost;
                *fast -= over;
                *off -= over * h;
            }
        }
    }

    /// Puts back into its form what turned so far that its places are further apart than they were.
    pub fn stiffen(&mut self, world: &mut World) {
        let pushed = self.off.iter().chain(&self.fast);
        if pushed.into_iter().all(|own| *own == Vec3::ZERO) {
            return;
        }
        let (Thing::Soft(id), Weight::Soft(masses, knit), Way::Soft([_, whole])) =
            (self.on, &mut self.weight, &self.way)
        else {
            return;
        };
        let Some(own) = world.own_soft(id) else {
            return;
        };
        if !own.is_thin() {
            for of in [&mut self.off, &mut self.fast] {
                even(&own.at, masses, of);
            }
            return;
        }
        let was = own.at.clone();
        own.stiffen(&mut self.fast);
        for ((off, at), was) in self.off.iter_mut().zip(&own.at).zip(was) {
            *off += *at - was;
        }
        knit.bind(&own.drawn_bonds(whole));
    }

    fn stands(&self, share: f32) -> (DVec3, Quat) {
        let Way::Hard((at, turn), goes) = &self.way else {
            return (DVec3::ZERO, Quat::IDENTITY);
        };
        let goes = goes.filter(|_| share < 1.0);
        let (at, turn) = goes.map_or((at.as_dvec3(), *turn), |goes| goes.at(share));
        let ([off, by, ..], Weight::Hard(..)) = (self.off.as_slice(), &self.weight) else {
            return (at, turn);
        };
        let turn = Quat::from_scaled_axis(*by) * turn;
        (at + off.as_dvec3(), turn.normalize())
    }

    fn tugs(&mut self) {
        let (Some(leash), Weight::Soft(_, knit)) = (&self.leash, &mut self.weight) else {
            return;
        };
        let each = self.off.iter_mut().zip(&mut self.fast).zip(&leash.to);
        for (node, ((off, fast), to)) in each.enumerate() {
            let by = *off - *to;
            if by.length() > leash.gives - TIGHT {
                *off = *to + by.clamp_length_max(leash.gives);
                *fast -= by.normalize_or_zero() * fast.dot(by.normalize_or_zero()).max(0.0);
                knit.stop(node);
            }
        }
    }

    /// Lets it go on from one share of the tick to another as fast as it is by now.
    pub fn goes_on(&mut self, [from, to]: [f32; 2], h: f32) {
        let was = self.stands(from);
        self.seen = self.fastest();
        for ((off, fast), pulls) in self.off.iter_mut().zip(&mut self.fast).zip(&self.pulls) {
            *fast += *pulls * h;
            *off += *fast * h;
        }
        self.tugs();
        self.moves = self.energy();
        let now = self.stands(to);
        self.middle = [was.0, now.0];
        (self.turned, self.turns) = (was.1, now.1);
        self.mark([from, to]);
    }

    /// Notes how far what holds it together is drawn by how it goes in a step.
    pub fn strains(&mut self, grain: f32, h: f32) {
        if let Weight::Soft(_, knit) = &mut self.weight {
            knit.goes(&self.fast, h / grain);
        }
    }

    /// Notes where each place of a soft one is by now and how fast it goes there.
    pub fn draws(&mut self) {
        let each = self.now.iter().zip(self.goes.iter().zip(&self.fast));
        let each = each.map(|(at, (goes, fast))| [*at, *goes + *fast].map(|own| own.extend(0.0)));
        self.drawn.clear();
        self.drawn.extend(each);
    }

    /// Takes where it is after a share of the tick for where it is now.
    pub fn set(&mut self, share: f32) {
        (self.middle[1], self.turns) = self.stands(share);
        if let Way::Soft([was, to]) = &self.way {
            let ends = was.iter().zip(to).zip(&self.off);
            let now = ends.map(|((was, to), off)| was.lerp(*to, share) + *off);
            self.now.clear();
            self.now.extend(now);
        }
    }

    fn mark(&mut self, [from, to]: [f32; 2]) {
        let mut marks = std::mem::take(&mut self.marks);
        let now = self.stands(to);
        let plain = match &self.way {
            Way::Hard((at, turn), goes) => {
                let goes = goes.filter(|_| to < 1.0);
                goes.map_or((at.as_dvec3(), *turn), |goes| goes.at(to))
            }
            Way::Soft(_) => now,
        };
        for mark in &mut marks {
            match (&mark.hold, &self.way) {
                (Hold::Hard(arm), _) => {
                    let place = |(at, turn): (DVec3, Quat)| at + (turn * *arm).as_dvec3();
                    let was = place((self.middle[0], self.turned));
                    (mark.was, mark.now, mark.own) = (was, place(now), place(plain));
                }
                (Hold::Soft(on), Way::Soft([was, ends])) => {
                    let start = on.blend(was).as_dvec3();
                    let by = on.blend(ends).as_dvec3() - start;
                    if from <= 0.0 {
                        mark.now = start;
                    }
                    mark.was = mark.now;
                    mark.own = start + by * f64::from(to);
                    mark.now = mark.own + on.blend(&self.off).as_dvec3();
                }
                (Hold::Soft(_), Way::Hard(..)) => {}
            }
        }
        self.marks = marks;
    }

    /// Notes that something pushes it at an `arm` from its middle, or at some of its places, and is to go `push.ask` from it.
    pub fn ask(&mut self, arm: Vec3, push: Push) {
        match self.weight {
            Weight::None => return,
            Weight::Hard(..) => {
                let (out, arm) = (push.out.as_dvec3(), arm.as_dvec3());
                let turn = arm.cross(out);
                let firm = f64::from(push.firm);
                let of = |a: DVec3, b: DVec3| DMat3::from_cols(a * b.x, a * b.y, a * b.z) * firm;
                self.sum = self.sum
                    + Six {
                        goes: [of(out, out), of(out, turn)],
                        turns: [of(turn, out), of(turn, turn)],
                    };
                self.lacks[0] -= out.as_vec3() * (push.ask * push.firm);
                self.lacks[1] -= turn.as_vec3() * (push.ask * push.firm);
            }
            Weight::Soft(..) => {}
        }
        self.pushes.push(push);
    }

    /// Lets it give way to all that was asked at once, as far as its weight and that of the grains beside it have it.
    pub fn gives(&mut self, [mass, grain, h]: [f32; 3], nodes: &[(usize, f32)]) {
        self.more.fill(Vec3::ZERO);
        let sum = std::mem::replace(&mut self.sum, Six::ZERO);
        let [goes, spins] = std::mem::take(&mut self.lacks);
        if self.pushes.is_empty() {
            return;
        }
        match &mut self.weight {
            Weight::None => {}
            Weight::Hard(own, turns) => {
                let round = f64::from(mass) * f64::from(grain * grain);
                let own = Six {
                    goes: [DMat3::IDENTITY * f64::from(*own / mass), DMat3::ZERO],
                    turns: [DMat3::ZERO, *turns * round.recip()],
                };
                let lacks = Both {
                    goes: goes.as_dvec3(),
                    turns: spins.as_dvec3(),
                };
                let more = (own + sum).inverse() * lacks;
                self.more = vec![more.goes.as_vec3(), more.turns.as_vec3() / grain];
            }
            Weight::Soft(_, knit) => self.more = knit.gives(&self.pushes, nodes),
        }
        self.pushes.clear();
        for ((off, fast), more) in self.off.iter_mut().zip(&mut self.fast).zip(&self.more) {
            *off += *more * grain;
            *fast += *more * (grain / h);
        }
    }
}
