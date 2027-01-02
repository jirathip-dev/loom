use super::flow::Work;
use super::goer::{Goer, Hold, Mark, STANDS, Weight};
use super::knit::Push;
use super::leave::{EASES, Forces, force_on};
use super::walls::Walls;
use crate::drops::{Around, Before, Hung};
use crate::soft::Bound;
use crate::turn::Turn;
use crate::world::index;
use crate::{Kind, Thing, World};
use glam::{DVec3, Quat, Vec3, Vec4};
use std::collections::BTreeSet;
use std::ops::Range;

const BEARS: f32 = 2.0;

/// Where a wall takes hold of what it is the outside of.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    goer: usize,
    pub arm: Vec3,
    from: usize,
    to: usize,
}

impl Grip {
    const fn nodes(&self) -> Range<usize> {
        self.from..self.to
    }
}

struct Stop {
    grip: Grip,
    out: Vec3,
    clear: f32,
}

/// All that moves near the water in a tick, and that it pushes.
pub struct Goers {
    pub(super) each: Vec<Goer>,
    nodes: Vec<(usize, f32)>,
    hits: Vec<(Grip, Vec3, f32, Option<usize>)>,
    stops: Vec<Stop>,
    /// The kilograms of a grain, how wide one is and the seconds of a step.
    pub mass: f32,
    pub grain: f32,
    pub h: f32,
    /// Whether what is pushed lies on matter that bears it, and not in water.
    pub lies: bool,
}

impl Goers {
    /// Those of `world` that `counts` names, which came in `dt` seconds to where they are, pushed as hard as `forces` has it. What holds a soft one together does so for `bonds` seconds in a step.
    pub fn new(
        world: &World,
        (before, forces): (&Before, &Forces),
        [dt, mass, grain, h, bonds]: [f32; 5],
        counts: &dyn Fn(Thing) -> bool,
    ) -> Self {
        let hard = world.pieces().filter(|own| own.1.kind != Kind::Fixed);
        let hard = hard.filter(|own| counts(own.0.into()));
        let hard = hard.map(|(id, own)| Goer::hard(id, own, before, dt));
        let soft = world.softs().filter(|own| counts(own.0.into()));
        let soft = soft.map(|(id, own)| Goer::soft(id, own, before, [dt, mass, grain, bonds]));
        let mut each: Vec<Goer> = hard.chain(soft).collect();
        each.sort_by_key(|own| own.on);
        for goer in &mut each {
            goer.begin(force_on(forces, goer.on));
        }
        Self {
            each,
            nodes: Vec::new(),
            hits: Vec::new(),
            stops: Vec::new(),
            mass,
            grain,
            h,
            lies: false,
        }
    }

    /// Lets each hard one that is free get as fast through the tick as `world` had it do, any other go evenly, and lets what sleeps on the matter do so while that holds it up.
    pub fn lean(&mut self, world: &World, dt: f32) {
        let falls = world.pull().length() * dt;
        self.lies = true;
        let parts = f32::from(world.substeps.max(1));
        for goer in &mut self.each {
            if let Thing::Piece(id) = goer.on
                && let Some(own) = world.piece(id)
            {
                let free = own.kind == Kind::Free;
                let eases = if free { falls * EASES } else { 0.0 };
                let turns = eases / own.reach.max(self.grain);
                let left = [(own.velocity, eases), (own.spin, turns)];
                goer.leans(left, dt, parts);
            }
        }
    }

    /// Puts all where they would be if the water did no more to them, from one share of the tick to another.
    pub fn go(&mut self, [from, share]: [f32; 2], world: &mut World) {
        self.nodes.clear();
        for goer in &mut self.each {
            goer.goes_on([from, share], self.h);
            goer.stand(share, world);
        }
    }

    /// The same for a step of matter that takes so many of them that nothing is looked for in most: what stands in the way of each is as `meet` found it.
    pub fn goes_on(&mut self, shares: [f32; 2]) {
        for goer in &mut self.each {
            goer.goes_on(shares, self.h);
            goer.set(shares[1]);
            goer.strains(self.grain, self.h);
            goer.draws();
        }
        let mut stops = std::mem::take(&mut self.stops);
        for stop in &mut stops {
            stop.clear += self.speed(&stop.grip).dot(stop.out) * self.h / self.grain;
        }
        self.stops = stops;
    }

    /// Puts all where they are by now, held together, after a share of the tick.
    pub fn stand_by(&mut self, share: f32, world: &mut World) {
        for goer in &mut self.each {
            goer.set(share);
            goer.stand(share, world);
            goer.stiffen(world);
        }
    }

    /// Lets nothing be faster than what touched it in the step.
    pub fn calm(&mut self, bears: f32) {
        for goer in &mut self.each {
            goer.calm(bears * BEARS, self.h);
        }
    }

    /// Where the place is by now, and how what it is on is turned. Of a soft thing that is where all that holds it up is.
    pub fn place(&self, grip: &Grip) -> (DVec3, Quat) {
        let Some(goer) = self.each.get(grip.goer) else {
            return (DVec3::ZERO, Quat::IDENTITY);
        };
        if let Thing::Piece(_) = goer.on {
            return (goer.middle[1], goer.turns);
        }
        let nodes = self.nodes.get(grip.nodes()).unwrap_or_default();
        let each = nodes.iter();
        let each = each.filter_map(|(node, share)| Some(*goer.now.get(*node)? * *share));
        (each.sum::<Vec3>().as_dvec3(), Quat::IDENTITY)
    }

    /// Where a place of something soft is by now, by where all is that holds it up, and how fast it goes.
    pub fn drawn(&self, grip: &Grip) -> (Vec3, Vec3) {
        let Some(goer) = self.each.get(grip.goer) else {
            return (Vec3::ZERO, Vec3::ZERO);
        };
        let nodes = self.nodes.get(grip.nodes()).unwrap_or_default();
        let both = nodes.iter().fold([Vec4::ZERO; 2], |all, (node, share)| {
            let own = goer.drawn.get(*node).copied().unwrap_or_default();
            [all[0] + own[0] * *share, all[1] + own[1] * *share]
        });
        both.map(Vec4::truncate).into()
    }

    /// Takes what the walls were pushed by in this step into account.
    pub fn stand(&mut self, share: f32, world: &mut World) {
        let bears = BEARS * world.pull().length() * self.h;
        for goer in &mut self.each {
            goer.calm(bears, self.h);
            goer.stand(share, world);
            goer.stiffen(world);
        }
    }

    /// Notes how fast a grain is that may push something.
    pub fn sees(&mut self, grip: &Grip, speed: f32) {
        if let Some(goer) = self.each.get_mut(grip.goer) {
            goer.seen = goer.seen.max(speed);
        }
    }

    /// Whether anything soft may be pushed.
    pub fn any_soft(&self) -> bool {
        self.each.iter().any(Goer::is_soft)
    }

    fn goer(&self, on: Thing) -> Option<usize> {
        self.each.binary_search_by_key(&on, |own| own.on).ok()
    }

    fn hang(&mut self, from: usize, on: &Bound, share: f32) {
        for (node, own) in on.nodes.iter().zip(on.shares) {
            let (node, own) = (index(*node), own * share);
            let mut known = self.nodes.iter_mut().skip(from);
            if let Some(known) = known.find(|known| known.0 == node) {
                known.1 += own;
            } else if own != 0.0 {
                self.nodes.push((node, own));
            }
        }
    }

    /// How a place of something soft hangs on it, if that may be pushed.
    pub fn hold(&mut self, on: Option<Thing>, hung: &Hung) -> Option<Grip> {
        let goer = self.goer(on?)?;
        let from = self.nodes.len();
        hung.bears(|on, share| self.hang(from, on, share));
        Some(Grip {
            goer,
            arm: Vec3::ZERO,
            from,
            to: self.nodes.len(),
        })
    }

    /// How a place that is at `at` after a share of the step hangs on what it is on, if that may be pushed.
    pub fn grip(
        &mut self,
        on: Option<Thing>,
        (at, share): (DVec3, f32),
        around: &Around,
    ) -> Option<Grip> {
        let on = on?;
        let goer = self.goer(on)?;
        let from = self.nodes.len();
        let arm = match on {
            Thing::Piece(_) => {
                let [was, now] = self.each.get(goer)?.middle;
                (at - was.lerp(now, share.into())).as_vec3() / self.grain
            }
            Thing::Soft(id) => {
                let shell = around.shells_of(id).find(|shell| {
                    let was = self.nodes.len();
                    shell.bears(at, self.grain, |on, share| self.hang(was, on, share));
                    self.nodes.len() > was
                });
                shell?;
                Vec3::ZERO
            }
        };
        let to = self.nodes.len();
        Some(Grip {
            goer,
            arm,
            from,
            to,
        })
    }

    /// Finds what stands in the way of each thing, before the water pushes it there. What the world itself puts into something else is left to that.
    pub fn meet(&mut self, around: &Around, world: &World) {
        self.stops.clear();
        let view = around.view(1.0);
        for (goer, own) in self.each.iter().enumerate() {
            let heavy = match own.on {
                Thing::Piece(id) => world.piece(id).map(crate::Piece::mass),
                Thing::Soft(id) => world.soft(id).map(crate::Soft::mass),
            };
            let heavy = heavy.unwrap_or(0.0);
            let stands = |on: Option<Thing>| match on {
                None => true,
                Some(Thing::Piece(id)) if Some(own.on) != on => world
                    .piece(id)
                    .is_some_and(|other| other.kind != Kind::Free || other.mass() > heavy),
                Some(_) => false,
            };
            for Mark {
                hold,
                radius,
                was,
                now,
                own,
            } in &own.marks
            {
                let goes = (*now - *was).as_vec3();
                let reach = radius + self.grain + goes.length();
                view.sides_of(*was, [reach; 2], stands, |side, _| {
                    let clear =
                        |at: &DVec3| side.off - radius + (*at - *was).as_vec3().dot(side.out);
                    let from = self.nodes.len();
                    let arm = match hold {
                        Hold::Hard(_) => {
                            let middle = self.each.get(goer).map_or(*now, |own| own.middle[1]);
                            (*now - middle).as_vec3() / self.grain
                        }
                        Hold::Soft(on) => {
                            let each = on.nodes.map(index).into_iter().zip(on.shares);
                            self.nodes.extend(each.filter(|own| own.1 != 0.0));
                            Vec3::ZERO
                        }
                    };
                    let to = self.nodes.len();
                    self.stops.push(Stop {
                        grip: Grip {
                            goer,
                            arm,
                            from,
                            to,
                        },
                        out: side.out,
                        clear: (clear(now) - clear(own).min(0.0)) / self.grain,
                    });
                });
            }
        }
    }

    fn ask_of(&mut self, grip: &Grip, out: Vec3, [ask, firm]: [f32; 2]) {
        if let Some(goer) = self.each.get_mut(grip.goer) {
            let on = grip.nodes();
            goer.ask(grip.arm, Push { on, out, ask, firm });
        }
    }

    /// Notes that a wall is to push its grain by `ask`, before `share` tells how that goes.
    pub fn ask(&mut self, grip: &Grip, out: Vec3, ask: f32) {
        self.ask_of(grip, out, [ask, 1.0]);
    }

    /// Lets each thing give way to all that pushes it at once, as far as its weight and that of the grains beside it have it, and no further than to what stands there.
    pub fn share(&mut self) {
        let mut stops = std::mem::take(&mut self.stops);
        for Stop { grip, out, clear } in stops.iter().filter(|own| own.clear < 0.0) {
            self.ask_of(grip, *out, [*clear, STANDS]);
        }
        let sizes = [self.mass, self.grain, self.h];
        for goer in &mut self.each {
            goer.gives(sizes, &self.nodes);
        }
        for stop in &mut stops {
            stop.clear += self.gave(&stop.grip, stop.out);
        }
        self.stops = stops;
    }

    /// How far the place gave way along `out` the last time, in grains.
    pub fn gave(&self, grip: &Grip, out: Vec3) -> f32 {
        let Some(goer) = self.each.get(grip.goer) else {
            return 0.0;
        };
        self.blend(goer, grip, &goer.more, self.grain).dot(out)
    }

    fn blend(&self, goer: &Goer, grip: &Grip, of: &[Vec3], grain: f32) -> Vec3 {
        if let (Thing::Piece(_), [lin, ang]) = (goer.on, of) {
            return *lin + ang.cross(grip.arm) * grain;
        }
        let nodes = self.nodes.get(grip.nodes()).unwrap_or_default();
        let each = nodes
            .iter()
            .filter_map(|(node, share)| Some(*of.get(*node)? * *share));
        each.sum()
    }

    /// Whether it is on something soft that is free to go where the water does.
    pub fn is_loose(&self, grip: &Grip) -> bool {
        let own = self.each.get(grip.goer);
        own.is_some_and(|own| matches!(own.weight, Weight::Soft(..)))
    }

    /// How fast the place goes by now, in metres a second.
    pub fn speed(&self, grip: &Grip) -> Vec3 {
        let Some(goer) = self.each.get(grip.goer) else {
            return Vec3::ZERO;
        };
        let both = [&goer.goes, &goer.fast];
        both.map(|own| self.blend(goer, grip, own, self.grain))
            .iter()
            .sum()
    }

    /// Notes that a grain was pushed so far by the thing, in grains.
    pub fn pushed(&mut self, grip: &Grip, push: Vec3) {
        let Some(goer) = self.each.get_mut(grip.goer) else {
            return;
        };
        if let (Thing::Piece(_), [lin, ang]) = (goer.on, goer.pushed.as_mut_slice()) {
            *lin -= push;
            *ang -= grip.arm.cross(push) * self.grain;
            return;
        }
        for (node, share) in self.nodes.get(grip.nodes()).unwrap_or_default() {
            if let Some(own) = goer.pushed.get_mut(*node) {
                *own -= push * *share;
            }
        }
    }

    /// Pushes a thing back by what drags or stops a grain, which gives that so many grains in a step, once `settle` is called. What is light goes along and feels less. If it is told which grain that is, so does that.
    pub fn hits(&mut self, grip: &Grip, push: Vec3, by: Option<usize>) {
        self.hits_with(grip, push, (1.0, by));
    }

    /// The same for no more than the share `firm` of a grain.
    pub fn hits_with(&mut self, grip: &Grip, push: Vec3, (firm, by): (f32, Option<usize>)) {
        let way = push.normalize_or_zero();
        if way != Vec3::ZERO {
            self.ask_of(grip, way, [push.length(), firm]);
            self.hits.push((*grip, push, firm, by));
        }
    }

    /// Lets each thing give way to all that hit it at once, and gives by how much each grain that was named is pushed in the end, and by what.
    pub fn settle(&mut self) -> Vec<(usize, Grip, Vec3)> {
        let hits = std::mem::take(&mut self.hits);
        let mut felt = Vec::new();
        if hits.is_empty() {
            return felt;
        }
        self.share();
        for (grip, push, firm, by) in hits {
            let way = push.normalize_or_zero();
            let push = push + way * self.gave(&grip, way);
            self.pushed(&grip, push * firm);
            felt.extend(by.map(|by| (by, grip, push)));
        }
        felt
    }

    /// How much work was done on each of `count` grains in the step, for one that weighs one, in grains a step. No thing did more than there was in how fast it went, unless it is moved whatever stands in its way.
    pub fn worked(&mut self, count: usize, walls: &Walls, swept: &[Work]) -> Vec<f32> {
        let each = (0..count).flat_map(|i| {
            let own = walls.beside(i).iter();
            own.map(move |wall| (i, (wall.grip, wall.work)))
        });
        let each = each.chain(swept.iter().copied());
        let mut did = vec![0.0; self.each.len()];
        for (_, (grip, work)) in each.clone() {
            if let Some(did) = grip.and_then(|grip| did.get_mut(grip.goer)) {
                *did += work;
            }
        }
        let per = self.mass * self.grain * self.grain / (self.h * self.h);
        let shares = self.each.iter_mut().zip(&did).map(|(goer, did)| {
            let all = did * per;
            goer.left = (goer.moves - all).max(0.0);
            if all > goer.moves {
                goer.moves / all
            } else {
                1.0
            }
        });
        let shares: Vec<f32> = shares.collect();
        let mut works = vec![0.0; count];
        for (i, (grip, work)) in each {
            let share = grip.and_then(|grip| shares.get(grip.goer));
            if let Some(own) = works.get_mut(i) {
                *own += work * share.unwrap_or(&1.0);
            }
        }
        works
    }

    /// The same of a place on something, whether that may be pushed or not. The ground has no space of its own.
    pub fn rests(
        &self,
        (on, grip): (Option<Thing>, &Option<Grip>),
        place: DVec3,
        world: &World,
    ) -> Option<Vec3> {
        match (grip, on) {
            (Some(grip), _) => self.at_rest(grip, world),
            (None, Some(Thing::Piece(id))) => world.piece(id).map(|own| {
                let (from, turn) = own.place();
                turn.inverse().turns((place - from.as_dvec3()).as_vec3())
            }),
            (None, _) => Some(place.as_vec3()),
        }
    }

    fn at_rest(&self, grip: &Grip, world: &World) -> Option<Vec3> {
        let goer = self.each.get(grip.goer)?;
        match goer.on {
            Thing::Piece(id) => {
                let piece = world.piece(id)?;
                let (origin, turn) = piece.place();
                let middle = turn.inverse().turns(piece.at - origin);
                Some(middle + goer.turned.inverse().turns(grip.arm * self.grain))
            }
            Thing::Soft(id) => {
                let soft = world.soft(id)?;
                let nodes = self.nodes.get(grip.nodes()).unwrap_or_default().iter();
                let each = nodes.map(|(node, share)| {
                    let own = soft.rest().get(*node).copied();
                    own.unwrap_or_default() * *share
                });
                Some(each.sum::<Vec3>() + soft.origin())
            }
        }
    }
}

/// All that may come to one of so many places in `dt` seconds, no further than `round` from them, and how fast the fastest of it goes.
pub fn beside(
    world: &World,
    before: &Before,
    (ends, round): (impl Iterator<Item = Vec3>, f32),
    dt: f32,
) -> (BTreeSet<Thing>, f32) {
    let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    let [low, high] = ends.fold(start, |[low, high], at| [low.min(at), high.max(at)]);
    let within = |at: Vec3, far: f32| {
        let off = at - at.clamp(low, high);
        off.length() <= round + far
    };
    let mut near = BTreeSet::new();
    let mut fast = 0.0_f32;
    for (id, own) in world.pieces() {
        let went = before
            .motion(id, own, dt)
            .map_or(0.0, |goes| goes.most(own.reach) / dt);
        let speed = own.velocity.length() + own.spin.length() * own.reach;
        let speed = speed.max(went);
        if within(own.at, own.reach + speed * dt) {
            near.insert(Thing::Piece(id));
            fast = fast.max(speed);
        }
    }
    for (id, own) in world.softs() {
        let first = own.at.first().copied().unwrap_or(Vec3::ZERO);
        let far = own.at.iter().map(|at| at.distance(first));
        let was = before.was(id, own, dt);
        let went = was.iter().zip(&own.at).map(|(was, at)| was.distance(*at));
        let speed = own.swiftest().max(went.fold(0.0, f32::max) / dt);
        let far = 2.0 * far.fold(0.0, f32::max) + speed * dt;
        if within(first, far) {
            near.insert(Thing::Soft(id));
            fast = fast.max(speed);
        }
    }
    (near, fast)
}
