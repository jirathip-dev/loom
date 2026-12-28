use super::{Against, Dab, Dabs, Grip, Soft, SoftId, Softs, Thing};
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

#[derive(Default)]
struct Sum {
    at: Vec3,
    normal: Vec3,
    depth: f32,
    speed: f32,
    slide: Vec3,
    spent: f32,
}

impl Softs {
    fn depth(&self, dabs: &Dabs, dab: &Dab) -> f32 {
        let dent = |slot: u32, own: &Grip, way: Vec3| {
            let soft = self.each.get(index(slot)).and_then(Option::as_ref);
            soft.map_or(0.0, |soft| soft.dent(&own.on).dot(way).max(0.0))
        };
        let [beside, on] = &dab.on;
        let own = dent(dabs.soft, on, dab.normal);
        match dabs.other {
            Against::Soft(slot) => own + dent(slot, beside, -dab.normal),
            Against::Ground | Against::Piece(..) => own,
        }
    }
}

impl World {
    pub(crate) fn feel(&mut self, dt: f32) {
        let mut sums: BTreeMap<Pair, Sum> = BTreeMap::new();
        let mut kept = Vec::new();
        for dabs in &self.softs.touching {
            let other = match dabs.other {
                Against::Ground => None,
                Against::Piece(slot, _) => self.name(slot).map(Thing::Piece),
                Against::Soft(slot) => self.softs.name(index(slot)).map(Thing::Soft),
            };
            let pair = (dabs.soft, other);
            kept.extend(Some(pair).filter(|pair| self.touched(pair)));
            let pushes = |dab: &&Dab| !dabs.idle && dab.live.spent > 0.0;
            for dab in dabs.each.iter().filter(pushes) {
                let sum = sums.entry(pair).or_default();
                let spent = dab.live.spent;
                sum.spent += spent;
                sum.at += dab.live.met;
                sum.normal += dab.normal * spent;
                sum.slide += dab.live.slides * spent;
                sum.speed = sum.speed.max(dab.live.coming);
                sum.depth = sum.depth.max(self.softs.depth(dabs, dab));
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
                impulse: sum.speed * self.together(*slot, *other),
                slide: (sum.slide / sum.spent).length(),
                force: sum.normal.length() / dt,
                new: !self.touched(&(*slot, *other)),
            })
        };
        self.softs.presses = sums.iter().filter_map(press).collect();
        let mut touched: Vec<Pair> = sums.into_keys().chain(kept).collect();
        touched.sort_unstable();
        touched.dedup();
        self.softs.pressed = touched;
    }

    fn together(&self, slot: u32, other: Option<Thing>) -> f32 {
        let light = |soft: &Soft| if soft.free() { 1.0 / soft.mass() } else { 0.0 };
        let own = self.softs.each.get(index(slot)).and_then(Option::as_ref);
        let other = match other {
            None => 0.0,
            Some(Thing::Piece(id)) => self.piece(id).map_or(0.0, crate::Piece::lightness),
            Some(Thing::Soft(id)) => self.soft(id).map_or(0.0, light),
        };
        over(own.map_or(0.0, light) + other)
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
