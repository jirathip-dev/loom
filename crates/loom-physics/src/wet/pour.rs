use super::form::{SUNK, Spot};
use super::{Wetness, World};
use crate::Thing;
use crate::drops::{Bed, Deed, One, Rest, Shared, Told};
use crate::ground::Height;
use glam::{DVec3, Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::PI;
use std::iter::Peekable;
use std::slice::Iter;

const GOLDEN: f32 = 2.399_963;
const PARTS: u16 = 64;
const STIRS: f32 = 0.25;

type Points = Vec<(Vec3, f32)>;

pub fn round_of(at: Vec3, out: Vec3, wide: f32, grain: f32) -> Points {
    let area = PI * wide * wide;
    let enough = (2.0 * wide / grain) * (2.0 * wide / grain);
    let count = (1..PARTS).find(|count| f32::from(*count) >= enough);
    let count = count.unwrap_or(PARTS);
    let (x, y) = out.any_orthonormal_pair();
    let each = (0..count).map(|own| {
        let share = f32::from(count).recip();
        let far = wide * (f32::from(own) * share).sqrt();
        let way = Vec2::from_angle(f32::from(own) * GOLDEN) * far;
        (at + x * way.x + y * way.y, area * share)
    });
    each.collect()
}

pub fn track([from, to]: [Vec3; 2], wide: f32, grain: f32) -> Points {
    let far = from.distance(to);
    let count = (1..PARTS).find(|count| f32::from(*count) * grain * 0.5 >= far);
    let share = f32::from(count.unwrap_or(PARTS)).recip();
    let each = (0..count.unwrap_or(PARTS)).map(|own| {
        let at = from.lerp(to, (f32::from(own) + 0.5) * share);
        (at, 2.0 * wide * far * share)
    });
    each.collect()
}

#[derive(Clone, Copy)]
struct Lie {
    on: Option<Thing>,
    at: Vec3,
    wide: f32,
}

enum Wets {
    Round(f32),
    From(Vec3),
    All,
}

/// Where each drop lay last, by its number.
pub type Last = BTreeMap<u32, (Option<Thing>, Vec3)>;

/// Leaves the water of the drops of one tick on what they came to, in the order they did.
pub struct Pour<'a> {
    each: &'a mut [One],
    shared: &'a Shared<'a>,
    told: Peekable<Iter<'a, Told>>,
    world: &'a World,
    height: Height<'a>,
    index: BTreeMap<u32, usize>,
    joined: BTreeMap<u32, u32>,
    gone: BTreeMap<u32, One>,
    lie: BTreeMap<u32, Lie>,
    room: usize,
    pub took: bool,
}

impl<'a> Pour<'a> {
    pub fn new(
        each: &'a mut [One],
        last: Last,
        shared: &'a Shared<'a>,
        (world, height): (&'a World, Height<'a>),
    ) -> Self {
        let told = shared.trail.each();
        let went: BTreeSet<u32> = told.iter().map(|own| own.name).collect();
        let joined = told.iter().filter_map(|own| match own.deed {
            Deed::Joins(other) => Some((own.name, other)),
            _ => None,
        });
        let index = each.iter().enumerate().map(|(at, one)| (one.name, at));
        let mut pour = Self {
            index: index.collect(),
            joined: joined.collect(),
            gone: BTreeMap::new(),
            lie: BTreeMap::new(),
            told: told.iter().peekable(),
            took: false,
            room: 0,
            each,
            shared,
            world,
            height,
        };
        for (name, (on, at)) in last {
            if went.contains(&name) {
                let one = pour.index.get(&name).and_then(|at| pour.each.get(*at));
                let wide = one.map_or(0.0, |one| pour.wide(one));
                pour.lie.insert(name, Lie { on, at, wide });
            }
        }
        for one in pour.each.iter() {
            let rests = one.bed.filter(|_| !went.contains(&one.name));
            if let Some(bed) = rests
                && let Some(at) = pour.own(&bed, one.at())
            {
                let (on, wide) = (bed.on, pour.wide(one));
                pour.lie.insert(one.name, Lie { on, at, wide });
            }
        }
        pour
    }

    fn wide(&self, one: &One) -> f32 {
        self.shared.liquid.lies(one.radius)[0]
    }

    fn own(&self, bed: &Bed, at: DVec3) -> Option<Vec3> {
        match bed.on {
            None => Some(at.as_vec3()),
            Some(Thing::Piece(id)) => {
                let (from, turn) = self.world.piece(id)?.place();
                Some(turn.inverse() * (at - from.as_dvec3()).as_vec3())
            }
            Some(Thing::Soft(id)) => {
                let soft = self.world.soft(id)?;
                let mut shells = self.shared.before.shells_of(id);
                let rest = shells.find_map(|shell| shell.goes(at, bed.out, soft.rest()))?;
                Some(rest + soft.origin())
            }
        }
    }

    /// Goes through what the drops did up to so many seconds after the start of the tick.
    pub fn follow(&mut self, until: f32, wetness: &mut Wetness) {
        self.room = wetness.room();
        while let Some(told) = self.told.next_if(|own| own.when <= until) {
            match &told.deed {
                Deed::Leaves | Deed::Joins(_) => {
                    self.lie.remove(&told.name);
                }
                Deed::Lands(rest, splash) => self.comes(told.name, rest, Some(*splash), wetness),
                Deed::Runs(rest) => self.comes(told.name, rest, None, wetness),
            }
        }
        wetness.uncover();
    }

    fn comes(&mut self, name: u32, rest: &Rest, splash: Option<f32>, wetness: &mut Wetness) {
        let was = self.lie.remove(&name);
        let Some(at) = self.own(&rest.bed, rest.at) else {
            return;
        };
        if !self.index.contains_key(&name) {
            let one = One::new(name, rest.at, rest.radius, Vec3::ZERO);
            self.gone.entry(name).or_insert(one);
        }
        let (on, wide) = (rest.bed.on, rest.wide);
        let lie = Lie { on, at, wide };
        let was = was.filter(|own| own.on == on);
        let wets = match (splash, was) {
            (Some(splash), _) => Wets::Round(splash),
            (None, Some(was)) => {
                let grain = wetness.patch(on, self.world).map_or(0.0, |own| own.grain);
                if was.at.distance(at) < grain * STIRS {
                    self.lie.insert(name, Lie { at: was.at, ..lie });
                    return;
                }
                Wets::From(was.at)
            }
            (None, None) => Wets::Round(0.0),
        };
        self.wets(name, &lie, &wets, wetness);
        self.lie.insert(name, lie);
    }

    /// Lets each drop wet what it lies on now.
    pub fn covers(&mut self, wetness: &mut Wetness) {
        self.room = wetness.room();
        for (name, lie) in std::mem::take(&mut self.lie) {
            self.wets(name, &lie, &Wets::Round(0.0), wetness);
            self.lie.insert(name, lie);
        }
        wetness.uncover();
    }

    fn owner(&self, name: u32) -> u32 {
        let mut name = name;
        while let Some(next) = self.joined.get(&name) {
            name = *next;
        }
        name
    }

    fn purses(&mut self, name: u32) -> [Option<&mut One>; 2] {
        let owner = self.index.get(&self.owner(name));
        let one = owner.and_then(|at| self.each.get_mut(*at));
        [one, self.gone.get_mut(&name)]
    }

    fn cover(
        &mut self,
        (on, spot): (Option<Thing>, Spot),
        area: f32,
        most: f32,
        wetness: &mut Wetness,
    ) -> f32 {
        let (world, height) = (self.world, self.height);
        if self.room == 0 {
            wetness.bound(height);
            self.room = wetness.room();
        }
        wetness.patch(on, world).map_or(0.0, |own| {
            own.cover(spot, area, most, (&mut self.room, height))
        })
    }

    fn wets(&mut self, name: u32, lie: &Lie, wets: &Wets, wetness: &mut Wetness) {
        let (world, height) = (self.world, self.height);
        let each = self.purses(name).into_iter().flatten().map(|one| *one);
        let least = each.min_by(|a, b| a.radius.total_cmp(&b.radius));
        let Some(least) = least.filter(|one| one.radius > 0.0) else {
            return;
        };
        let Some(patch) = wetness.patch(lie.on, world) else {
            return;
        };
        let (whole, grain) = (least.volume(), patch.grain);
        let wide = lie.wide.min(self.wide(&least));
        let round = match *wets {
            Wets::Round(splash) => wide.max(splash),
            Wets::From(_) | Wets::All => wide,
        };
        let reach = grain.max(round);
        let Some(spot) = patch.nearest(lie.at, reach, height) else {
            return;
        };
        let points = match *wets {
            Wets::Round(_) => round_of(spot.at, spot.out, round, grain),
            Wets::From(from) => track([from, lie.at], wide, grain),
            Wets::All => vec![(spot.at, 0.0)],
        };
        let held = matches!(wets, Wets::Round(_)) && lie.on.is_some();
        let most = if held { round + SUNK } else { f32::INFINITY };
        let mut took = 0.0;
        for (at, area) in points {
            let near = if at == spot.at {
                Some(spot)
            } else {
                let patch = wetness.patch(lie.on, world);
                patch.and_then(|own| own.nearest(at, reach, height))
            };
            if let Some(near) = near.filter(|near| near.at.distance(spot.at) <= most) {
                took += self.cover((lie.on, near), area, whole - took, wetness);
            }
        }
        let gives = match *wets {
            Wets::All => whole,
            _ => least.gives(took),
        };
        let patch = wetness.patch(lie.on, world);
        took += patch.map_or(0.0, |own| own.leave(spot, gives - took, height));
        if took > 0.0 {
            for one in self.purses(name).into_iter().flatten() {
                one.loses(took);
            }
            self.took = true;
        }
    }

    /// Leaves all of what dried or gave way since it came where it lay, and gives where each drop lies.
    pub fn end(&mut self, wetness: &mut Wetness) -> Last {
        self.room = wetness.room();
        let gone = self
            .gone
            .keys()
            .filter(|name| !self.joined.contains_key(name));
        let gone: Vec<(u32, Lie)> = gone
            .filter_map(|name| Some((*name, *self.lie.get(name)?)))
            .collect();
        for (name, lie) in gone {
            self.wets(name, &lie, &Wets::All, wetness);
        }
        let each = self.lie.iter();
        each.map(|(name, own)| (*name, (own.on, own.at))).collect()
    }
}
