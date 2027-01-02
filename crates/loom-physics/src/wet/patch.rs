use super::form::{Cast, Column, Form, Spot};
use super::{COAT, KEEPS, Soak};
use crate::ground::Height;
use crate::soft::Bound;
use crate::turn::Turn;
use crate::{Quat, Thing, World};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const WAYS: [Vec2; 4] = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y];
const LEAST: f32 = 0.1;
const SCANT: f32 = 0.01;
const MOVED: f32 = 1e-3;
const SPREADS: f32 = 0.1;
const RUNS: f32 = 0.25;

/// A place that is or was wet: how deep the water stands in it and on it, in metres. What came in the step that is not over yet is `fresh`: it lies there and does nothing until the next.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    at: Vec3,
    out: Vec3,
    pub soaked: f32,
    pub film: f32,
    pub fresh: f32,
    #[serde(skip)]
    under: f32,
    ways: [Way; 4],
    #[serde(skip)]
    binds: Option<Box<[Bound; 3]>>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
enum Way {
    #[default]
    New,
    Nowhere,
    To(usize),
}

/// How a thing lies in the world.
pub enum Pose<'a> {
    Still,
    Hard(Quat),
    Soft(&'a crate::Soft),
}

impl<'a> Pose<'a> {
    pub fn of(on: Option<Thing>, world: &'a World) -> Self {
        let pose = on.and_then(|on| {
            Some(match on {
                Thing::Piece(id) => Self::Hard(world.piece(id)?.turn),
                Thing::Soft(id) => Self::Soft(world.soft(id)?),
            })
        });
        pose.unwrap_or(Self::Still)
    }
}

/// How water goes on in a step: for how long, how fast a film runs down where it hangs straight, and which way is down.
pub struct Going {
    pub h: f32,
    pub film: f32,
    pub down: Vec3,
}

#[derive(Clone, Debug)]
struct Known {
    cast: Cast,
    form: Form,
    index: BTreeMap<Column, Vec<usize>>,
}

/// All that is wet of one thing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Patch {
    pub on: Option<Thing>,
    asked: f32,
    pub grain: f32,
    mark: u64,
    sheet: bool,
    pub each: Vec<Place>,
    #[serde(skip)]
    known: Option<Known>,
}

impl Place {
    fn new(Spot { at, out }: Spot) -> Self {
        Self {
            at,
            out,
            soaked: 0.0,
            film: 0.0,
            fresh: 0.0,
            under: 0.0,
            ways: [Way::New; 4],
            binds: None,
        }
    }

    pub const fn spot(&self) -> Spot {
        Spot {
            at: self.at,
            out: self.out,
        }
    }

    /// How deep all the water on it is.
    pub fn lies(&self) -> f32 {
        self.film + self.fresh
    }

    pub fn is_wet(&self) -> bool {
        self.soaked + self.lies() > 0.0
    }

    fn slopes(&mut self, pose: &Pose, grain: f32, down: Vec3) -> [f32; 4] {
        let spot = self.spot();
        let sides = [Vec2::X, Vec2::Y].map(|by| spot.along(by));
        let goes = match pose {
            Pose::Still => sides,
            Pose::Hard(turn) => sides.map(|by| turn.turns(by)),
            Pose::Soft(soft) => {
                let binds = self.binds.get_or_insert_with(|| {
                    let near = |by: Vec3| spot.at.lerp(spot.at + by, grain);
                    let [x, y] = sides.map(|by| soft.bind(near(by)));
                    Box::new([soft.bind(spot.at), x, y])
                });
                let [here, x, y] = binds.each_ref().map(|on| soft.at(on));
                [x - here, y - here]
            }
        };
        let [x, y] = goes.map(|by| by.normalize_or_zero().dot(down));
        [x, -x, y, -y]
    }

    fn settle(&mut self, soak: &Soak, h: f32) {
        let goes = soak.soaks * h * (self.film / COAT).clamp(SCANT, 1.0);
        let goes = goes.min(self.film).min(soak.holds - self.soaked).max(0.0);
        self.film -= goes;
        self.soaked += goes;
    }

    fn dry(&mut self, soak: &Soak, h: f32) {
        let full = (soak.holds * KEEPS).max(f32::MIN_POSITIVE);
        let share = (self.film / COAT).max(self.soaked / full);
        let by = soak.dries * h * share.clamp(LEAST, 1.0);
        let left = (by - self.film).max(0.0);
        self.film = (self.film - by).max(0.0);
        self.soaked = (self.soaked - left).max(0.0);
    }

    fn take(&mut self, [soaked, film]: [f32; 2], holds: f32) {
        let soaked = self.soaked + soaked;
        self.soaked = soaked.clamp(0.0, holds);
        self.film = (self.film + film).max(0.0) + (soaked - holds).max(0.0);
    }

    fn over(&self, holds: f32) -> [f32; 2] {
        let over = |own: f32, full: f32| (own - full * KEEPS).max(0.0);
        [over(self.soaked, holds), over(self.film, COAT)]
    }
}

impl Patch {
    /// Nothing wet yet on a thing, or none if there is no such thing.
    pub fn new(on: Option<Thing>, grain: f32, world: &World) -> Option<Self> {
        let mut patch = Self {
            on,
            asked: grain,
            grain,
            mark: 0,
            sheet: false,
            each: Vec::new(),
            known: None,
        };
        patch.know(Cast::of(on, world)?, world);
        Some(patch)
    }

    fn know(&mut self, cast: Cast, world: &World) {
        let form = Form::new(&cast, self.on, world);
        self.mark = form.mark();
        self.sheet = matches!(form, Form::Faces { sheet: true, .. });
        let index = BTreeMap::new();
        self.known = Some(Known { cast, form, index });
        for place in &mut self.each {
            place.binds = None;
        }
        self.count();
    }

    fn count(&mut self) {
        let Some(known) = &mut self.known else {
            return;
        };
        known.index.clear();
        for (at, place) in self.each.iter().enumerate() {
            let column = place.spot().column(self.grain);
            known.index.entry(column).or_default().push(at);
        }
    }

    /// Follows the thing if it has another form by now, or is to have another grain. False if it is gone.
    pub fn fit(&mut self, grain: f32, world: &World, height: Height) -> bool {
        let Some(cast) = Cast::of(self.on, world) else {
            return false;
        };
        let mark = self.mark;
        if self.known.as_ref().is_none_or(|known| known.cast != cast) {
            self.know(cast, world);
        }
        if self.asked.to_bits() != grain.to_bits() {
            self.asked = grain;
            self.lay(grain, height);
        } else if mark != self.mark {
            self.lay(self.grain, height);
        }
        true
    }

    /// Follows ground that is another by now.
    pub fn follow(&mut self, height: Height) {
        let moved = |place: &Place| {
            let high = height(Vec2::new(place.at.x, place.at.z));
            (high - place.at.y).abs() <= MOVED
        };
        if self.on.is_some() {
            return;
        }
        if self.each.iter().all(moved) {
            for place in &mut self.each {
                place.ways = [Way::New; 4];
            }
        } else {
            self.lay(self.grain, height);
        }
    }

    /// Lays all the water it has out anew, with places as far apart as `grain`.
    pub fn lay(&mut self, grain: f32, height: Height) {
        let was = std::mem::take(&mut self.each);
        let old = std::mem::replace(&mut self.grain, grain);
        self.count();
        let mut room = usize::MAX;
        for place in was.into_iter().filter(Place::is_wet) {
            let holds = place.spot().area(old);
            let spot = self.nearest(place.at, f32::INFINITY, height);
            let to = spot.and_then(|spot| self.place(spot, &mut room, height));
            if let Some(own) = to.and_then(|to| self.each.get_mut(to)) {
                let share = holds / own.spot().area(grain);
                own.soaked += place.soaked * share;
                own.film += place.film * share;
                own.fresh += place.fresh * share;
                own.under = (own.under + place.under * share).min(1.0);
            }
        }
    }

    /// Forgets the places that are dry.
    pub fn tidy(&mut self) {
        let mut left = 0..;
        let mut stays = |own: &Place| own.is_wet().then(|| left.next()).flatten();
        let stays: Vec<Option<usize>> = self.each.iter().map(&mut stays).collect();
        self.each.retain(Place::is_wet);
        for way in self.each.iter_mut().flat_map(|own| &mut own.ways) {
            if let Way::To(to) = way {
                let to = stays.get(*to).copied().flatten();
                *way = to.map_or(Way::New, Way::To);
            }
        }
        self.count();
    }

    fn find(&self, spot: Spot, height: Height) -> Option<usize> {
        let known = self.known.as_ref()?;
        let each = known.index.get(&spot.column(self.grain))?;
        let same = |at: &&usize| {
            let own = self.each.get(**at);
            own.is_some_and(|own| known.form.joins(&own.spot(), &spot, height))
        };
        each.iter().find(same).copied()
    }

    fn place(&mut self, spot: Spot, room: &mut usize, height: Height) -> Option<usize> {
        if let Some(found) = self.find(spot, height) {
            return Some(found);
        }
        *room = room.checked_sub(1)?;
        let known = self.known.as_mut()?;
        let spot = known.form.centred(spot, self.grain, height);
        let at = self.each.len();
        let column = spot.column(self.grain);
        known.index.entry(column).or_default().push(at);
        self.each.push(Place::new(spot));
        Some(at)
    }

    /// The outside nearest to `at`, which is in the thing's own space.
    pub fn nearest(&self, at: Vec3, reach: f32, height: Height) -> Option<Spot> {
        self.known.as_ref()?.form.nearest(at, reach, height)
    }

    /// Forgets which places were covered, before the drops are told of again.
    pub fn uncover(&mut self) {
        for place in &mut self.each {
            place.under = 0.0;
        }
    }

    /// Lets what is fresh go on with the rest from now on, as the step it came in is over.
    pub fn land(&mut self) {
        for place in &mut self.each {
            place.film += std::mem::take(&mut place.fresh);
        }
    }

    /// Covers so many square metres at `spot` with a film, and gives how much water that took, at most `most` cubic metres.
    pub fn cover(
        &mut self,
        spot: Spot,
        wide: f32,
        most: f32,
        (room, height): (&mut usize, Height),
    ) -> f32 {
        let grain = self.grain;
        let to = self.place(spot, room, height);
        to.and_then(|to| self.each.get_mut(to))
            .map_or(0.0, |place| {
                let area = place.spot().area(grain);
                place.under = (place.under + wide / area).min(1.0);
                let lacks = (COAT * place.under - place.lies()).max(0.0) * area;
                let takes = lacks.min(most);
                place.fresh += takes / area;
                takes
            })
    }

    /// Leaves so many cubic metres on the place at `spot`, and gives how much of them it took.
    pub fn leave(&mut self, spot: Spot, cubic: f32, height: Height) -> f32 {
        let grain = self.grain;
        let to = self.find(spot, height).and_then(|to| self.each.get_mut(to));
        to.map_or(0.0, |place| {
            place.fresh += cubic / place.spot().area(grain);
            cubic
        })
    }

    fn beside(&mut self, at: usize, way: usize, room: &mut usize, height: Height) -> Option<usize> {
        let place = self.each.get(at)?;
        let by = *WAYS.get(way)? * self.grain;
        let to = match place.ways.get(way)? {
            Way::To(to) => return Some(*to),
            Way::Nowhere => return None,
            Way::New => {
                let next = self.known.as_ref()?.form.beside(place.spot(), by, height);
                match next {
                    Some(next) => self
                        .place(next, room, height)
                        .map(|to| (to != at).then_some(to))?,
                    None => None,
                }
            }
        };
        *self.each.get_mut(at)?.ways.get_mut(way)? = to.map_or(Way::Nowhere, Way::To);
        to
    }

    /// Lets what was given to it soak in, spread, run down and dry.
    pub fn go(
        &mut self,
        soak: &Soak,
        going: &Going,
        pose: &Pose,
        (room, height): (&mut usize, Height),
    ) {
        let Going { h, film, down } = *going;
        for place in &mut self.each {
            place.settle(soak, h);
        }
        let grain = self.grain;
        let spreads = (soak.spreads * h / (grain * grain)).min(SPREADS);
        let runs = [soak.runs, film].map(|speed| (speed * h / grain).min(RUNS));
        let mut gains = vec![[0.0; 2]; self.each.len()];
        let mut give = |to: usize, by: [f32; 2], area: f32| {
            if gains.len() <= to {
                gains.resize(to + 1, [0.0; 2]);
            }
            if let Some(own) = gains.get_mut(to) {
                *own = [own[0] + by[0] * area, own[1] + by[1] * area];
            }
        };
        for at in 0..self.each.len() {
            let Some(place) = self.each.get_mut(at) else {
                break;
            };
            let over = place.over(soak.holds);
            if over.iter().all(|&one| one == 0.0) {
                continue;
            }
            let area = place.spot().area(grain);
            for (way, slope) in place.slopes(pose, grain, down).into_iter().enumerate() {
                let slope = slope.max(0.0);
                let draws = spreads * over[0];
                let falls = [runs[0] * slope * over[0], runs[1] * slope * over[1]];
                if draws + falls[0] + falls[1] <= 0.0 {
                    continue;
                }
                let Some(to) = self.beside(at, way, room, height) else {
                    continue;
                };
                let there = self.each.get(to).map_or(0.0, |own| own.over(soak.holds)[0]);
                let draws = (draws - spreads * there).max(0.0);
                let goes = [draws + falls[0], falls[1]];
                give(at, goes.map(|own| -own), area);
                give(to, goes, area);
            }
        }
        for (place, gain) in self.each.iter_mut().zip(gains) {
            let area = place.spot().area(grain);
            place.take(gain.map(|own| own / area), soak.holds);
            place.dry(soak, h);
        }
    }

    /// Whether it is wet right through.
    pub const fn is_sheet(&self) -> bool {
        self.sheet
    }

    /// The cubic metres of water in it and on it.
    pub fn volume(&self) -> f32 {
        let each = self.each.iter();
        each.map(|own| (own.soaked + own.lies()) * own.spot().area(self.grain))
            .fold(0.0, |all, own| all + own)
    }
}
