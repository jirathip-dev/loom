use super::poise::Poise;
use super::{Against, Bound, Dab, Dabs, Grip, Soft, SoftId, Softs, Thing};
use crate::World;
use crate::solve::over;
use crate::world::index;
use glam::Vec3;
use std::collections::BTreeMap;

/// How a soft piece was pressed in the last step, by one thing or by the ground: enough to draw the dent and to make the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub soft: SoftId,
    /// None is the ground.
    pub other: Option<Thing>,
    /// The middle of where they press, by how hard each place does.
    pub at: Vec3,
    /// The way into the soft piece there.
    pub normal: Vec3,
    /// How far it has given or bent at its deepest, in metres; of two soft pieces, both together.
    pub depth: f32,
    /// How fast they came together, and how fast the one slid along the other, in metres a second.
    pub speed: f32,
    pub slide: f32,
    /// What it takes to stop the one against the other at that speed, in newton seconds: how hard they meet, known at once, while the push of a soft thing takes some steps to grow.
    pub impulse: f32,
    /// The push between them over the step, in newtons.
    pub force: f32,
    /// Whether they did not touch before; what only lifts by a hair and comes back is not new.
    pub new: bool,
}

/// A soft piece and what it met, for the next step to know what is new.
pub type Pair = (u32, Option<Thing>);

type Poises = BTreeMap<u32, Option<Poise>>;

#[derive(Default)]
struct Sum {
    at: Vec3,
    normal: Vec3,
    depth: f32,
    speed: f32,
    slide: Vec3,
    spent: f32,
    yields: [f32; 2],
    lights: [f32; 2],
}

impl Softs {
    fn depth(&self, dabs: &Dabs, dab: &Dab, poises: &mut Poises) -> f32 {
        let mut dent = |slot: u32, own: &Grip, way: Vec3| {
            let soft = self.each.get(index(slot)).and_then(Option::as_ref);
            soft.map_or(0.0, |soft| {
                let poise = poises.entry(slot).or_insert_with(|| Poise::of(soft));
                soft.dent(&own.on, poise.as_ref()).dot(way).max(0.0)
            })
        };
        let [beside, on] = &dab.on;
        let own = dent(dabs.soft, on, dab.normal);
        match dabs.other {
            Against::Soft(slot) => own + dent(slot, beside, -dab.normal),
            Against::Ground | Against::Piece(..) => own,
        }
    }
}

impl Softs {
    /// How light what is soft on either side is, for as much of it as gives way.
    pub fn lights(&self, dabs: &Dabs) -> [f32; 2] {
        let light = |slot: u32| {
            let soft = self.each.get(index(slot)).and_then(Option::as_ref);
            soft.map_or(0.0, Soft::lightness)
        };
        let beside = match dabs.other {
            Against::Soft(slot) => light(slot),
            Against::Ground | Against::Piece(..) => 0.0,
        };
        [beside, light(dabs.soft)]
    }

    /// How much of what is soft on either side gives way to the push between them: 0 to 1.
    pub fn yields(&self, dabs: &Dabs, dab: &Dab) -> [f32; 2] {
        let share = |slot: u32, own: &Grip, way: Vec3| {
            let soft = self.each.get(index(slot)).and_then(Option::as_ref);
            soft.map_or(0.0, |soft| soft.yields(&own.on, way))
        };
        let [beside, on] = &dab.on;
        let beside = match dabs.other {
            Against::Soft(slot) => share(slot, beside, -dab.normal),
            Against::Ground | Against::Piece(..) => 0.0,
        };
        [beside, share(dabs.soft, on, dab.normal)]
    }
}

impl Soft {
    fn lightness(&self) -> f32 {
        let Some(web) = self.web() else {
            return if self.free() { 1.0 / self.mass() } else { 0.0 };
        };
        let loose = self.masses().iter().zip(&web.held);
        let loose = loose.filter(|(_, held)| !**held);
        over(loose.map(|(mass, _)| mass).sum())
    }

    fn yields(&self, on: &Bound, way: Vec3) -> f32 {
        let Some(web) = self.web() else {
            return 1.0;
        };
        let (mut all, mut moves) = (0.0, 0.0);
        for (node, share) in on.nodes.iter().zip(on.shares) {
            all += share * share;
            if !web.holds(*node) && !self.at_limit(*node, way) {
                moves += share * share;
            }
        }
        moves * over(all)
    }
}

impl World {
    pub(crate) fn feel(&mut self, dt: f32) {
        let mut sums: BTreeMap<Pair, Sum> = BTreeMap::new();
        let mut poises = Poises::new();
        let others = |dabs: &&Dabs| dabs.other != Against::Soft(dabs.soft);
        for dabs in self.softs.touching.iter().filter(others) {
            let other = match dabs.other {
                Against::Ground => None,
                Against::Piece(slot, _) => self.name(slot).map(Thing::Piece),
                Against::Soft(slot) => self.softs.name(index(slot)).map(Thing::Soft),
            };
            let pair = (dabs.soft, other);
            let pushes = |dab: &&Dab| !dabs.idle && dab.live.spent > 0.0;
            let lights = self.softs.lights(dabs);
            for dab in dabs.each.iter().filter(pushes) {
                let sum = sums.entry(pair).or_default();
                sum.lights = lights;
                let spent = dab.live.spent;
                sum.spent += spent;
                sum.at += dab.live.met;
                sum.normal += dab.normal * spent;
                sum.slide = sum.slide.lerp(dab.live.slides, spent / sum.spent);
                sum.speed = sum.speed.max(dab.live.coming);
                sum.depth = sum.depth.max(self.softs.depth(dabs, dab, &mut poises));
                for (sum, share) in sum.yields.iter_mut().zip(self.softs.yields(dabs, dab)) {
                    *sum += share * spent;
                }
            }
        }
        let press = |((slot, other), sum): (&Pair, &Sum)| {
            Some(Press {
                soft: self.softs.name(index(*slot))?,
                other: *other,
                at: sum.at / sum.spent,
                normal: sum.normal.normalize_or_zero(),
                depth: sum.depth,
                speed: sum.speed,
                impulse: sum.speed * self.together(sum, *other),
                slide: sum.slide.length(),
                force: sum.normal.length() / dt,
                new: !self.touched(&(*slot, *other)),
            })
        };
        self.softs.presses = sums.iter().filter_map(press).collect();
        let before = std::mem::take(&mut self.softs.pressed);
        let mut touched: Vec<Pair> = sums.into_keys().chain(before).collect();
        touched.sort_unstable();
        touched.dedup();
        self.softs.pressed = touched;
    }

    fn together(&self, sum: &Sum, other: Option<Thing>) -> f32 {
        let [beside, own] = sum.yields.map(|share| share / sum.spent);
        let (beside, own) = (beside * sum.lights[0], own * sum.lights[1]);
        let beside = match other {
            Some(Thing::Piece(id)) => self.piece(id).map_or(0.0, crate::Piece::lightness),
            Some(Thing::Soft(_)) | None => beside,
        };
        over(own + beside)
    }

    fn touched(&self, pair: &Pair) -> bool {
        self.softs.pressed.binary_search(pair).is_ok()
    }

    /// How each soft piece that is awake was pressed in the last step, whether it had touched before or not. Two soft pieces are told of once.
    #[must_use]
    pub fn presses(&self) -> &[Press] {
        &self.softs.presses
    }
}
