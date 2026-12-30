mod catch;
mod dense;
mod fill;
mod flow;
mod give;
mod goer;
mod goers;
mod knit;
mod leave;
mod near;
mod skin;
mod told;
mod walls;

pub use fill::Tap;
pub(crate) use near::Pool;
pub use skin::Skin;
pub use told::{Splash, Touch};

use crate::drops::{Around, Before, exact, short};
use crate::shape::{at_most, finite_or, held_in};
use crate::solve::FASTEST;
use crate::world::LONGEST;
use crate::{Liquid, Part, Thing, World};
use flow::Stream;
use glam::{DVec3, Vec2, Vec3};
use goers::Goers;
use leave::Forces;
use near::Bit;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;
use told::{LOUD, Telling, Told};

const FINE: f32 = 0.003;
const COARSE: f32 = 0.006;
const FINEST: f32 = 5e-4;
const COARSEST: f32 = 0.1;
const PACE: f32 = 480.0;
const BEAT: f32 = 120.0;
const ROUGH: f32 = 0.5;
const PAN: f32 = 1.6e-3;
const CUP: f32 = 2e-4;
const DRAWS: f32 = 5.0;
const STICKS: f32 = 13.0;
const DRAGS: f32 = 0.1;
const BESIDE: f32 = 0.05;
const ASIDE: f32 = 8.0;
const WIDE: f32 = 200.0;
const NEW: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Mote {
    at: Vec3,
    velocity: Vec3,
    press: f32,
    flies: f32,
    age: f32,
    lies: f32,
    landed: Vec3,
    fell: bool,
    calm: bool,
    waits: bool,
}

impl Mote {
    fn is_near(&self) -> bool {
        self.at.length_squared() <= WIDE * WIDE
    }

    fn settles(&self) -> bool {
        self.calm && self.age < NEW
    }

    fn new(at: Vec3, velocity: Vec3) -> Self {
        Self {
            at,
            velocity,
            press: 0.0,
            flies: 0.0,
            age: 0.0,
            lies: 0.0,
            landed: Vec3::ZERO,
            fell: false,
            calm: velocity.length_squared() < LOUD * LOUD,
            waits: false,
        }
    }
}

/// A small body of water that splashes, pours and fills: a cup, a puddle or a pan, and no river or sea. What gets 200 metres from the middle of it is gone. It pushes what floats or falls in it, and is pushed. The caller keeps it beside its `World` and saves it with that. It moves only when stepped, and the same calls give the same bits.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Water {
    pub liquid: Liquid,
    /// Where water keeps coming from.
    pub taps: Vec<Tap>,
    /// The most there is at once, in cubic metres: no more than that is filled in or comes from a tap. A step takes as long as there is water in it.
    pub most: f32,
    /// How many seconds water may fall before it is gone. 0 lets it fall until it lands.
    pub falls: f32,
    /// For a live frame: half as many steps.
    pub rough: bool,
    grain: f32,
    from: Vec3,
    each: Vec<Mote>,
    forces: Forces,
    before: Before,
    owes: f32,
    last: f32,
    spare: f32,
    #[serde(skip)]
    told: Told,
    #[serde(skip)]
    pool: Option<Arc<Pool>>,
}

impl Default for Water {
    fn default() -> Self {
        Self::new(FINE)
    }
}

/// The water of one frame of a film as plain values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub skin: Skin,
    pub splashes: Vec<Splash>,
}

impl Water {
    /// None yet, for a film if it is as fine as 0.003: `grain` is how far apart the places are that it is followed by, in metres. What is thinner or narrower than two of those is not seen as it is. Half of that is eight times as much work for as much water, and more than that, since it takes more steps.
    #[must_use]
    pub fn new(grain: f32) -> Self {
        Self {
            liquid: Liquid::default(),
            taps: Vec::new(),
            most: PAN,
            falls: 10.0,
            rough: false,
            grain: finite_or(grain, FINE).clamp(FINEST, COARSEST),
            from: Vec3::ZERO,
            each: Vec::new(),
            forces: Vec::new(),
            before: Before::default(),
            owes: 0.0,
            last: 0.0,
            spare: 0.0,
            told: Told::default(),
            pool: None,
        }
    }

    /// Water for a live frame: no more than a cup of it, 0.006 fine, and `rough`.
    #[must_use]
    pub fn live() -> Self {
        Self {
            most: CUP,
            rough: true,
            falls: 3.0,
            ..Self::new(COARSE)
        }
    }

    /// Fills a form in the world with water that goes at `velocity`, wherever there is nothing else and no water yet, and gives how many cubic metres came: less than the form holds where something stands in it, or where that would be more than `most`. For a cup, give a form that is as wide as the room in it.
    pub fn fill(
        &mut self,
        form: impl Into<Part>,
        velocity: Vec3,
        world: &World,
        ground: &dyn Fn(Vec2) -> f32,
    ) -> f32 {
        let form = form.into();
        if self.each.is_empty() && form.at.is_finite() {
            self.from = held_in(form.at).round();
        }
        let whole = self.grain * self.grain * self.grain;
        let mut before = Before::default();
        before.follow_those(world, 0.0, &|_| true);
        let around = Around::new(world, ground, &before, 0.0);
        let size = (self.grain, self.room(), self.from);
        let mut new = fill::filled(form, size, &around.view(1.0), &self.each);
        let velocity = at_most(velocity, FASTEST);
        for mote in &mut new {
            *mote = Mote::new(mote.at, velocity);
        }
        new.retain(Mote::is_near);
        let count = short(new.iter().fold(0.0, |all, _| all + f64::from(whole)));
        self.each.extend(new);
        count
    }

    fn room(&self) -> usize {
        let most = finite_or(self.most, 0.0).max(0.0);
        let whole = f64::from(self.grain) * f64::from(self.grain) * f64::from(self.grain);
        let most = (f64::from(most) + f64::from(self.owes)) / whole + 0.01;
        give::count(most).saturating_sub(self.each.len())
    }

    /// Takes all of it away, out of the `world` it was stepped in too, whatever copies of it are kept. `taps` go on.
    pub fn clear(&mut self, world: &mut World) {
        self.each.clear();
        self.forces.clear();
        self.told = Told::default();
        self.leaves(world);
        self.owes = 0.0;
    }

    fn leaves(&mut self, world: &mut World) {
        if let Some(pool) = self.pool.take() {
            world.drains(&pool);
        }
    }

    /// How many cubic metres there are.
    #[must_use]
    pub fn volume(&self) -> f32 {
        let whole = self.grain * self.grain * self.grain;
        let all = self.each.iter().fold(0.0, |all, _| all + f64::from(whole));
        short(all - f64::from(self.owes))
    }

    /// How fine it is, in metres.
    #[must_use]
    pub const fn grain(&self) -> f32 {
        self.grain
    }

    fn pace(&self) -> f32 {
        let own = PACE * (FINE / self.grain).sqrt();
        let own = if self.rough { own * ROUGH } else { own };
        (own / BEAT - 0.01).ceil().max(1.0) * BEAT
    }

    /// Moves the water on by `dt` seconds, at most a twentieth, and pushes what it meets in `world`, over the same ground as `World::step` was given. Call it after that, with the same `dt`: a thing is taken to have gone evenly from where it was at the last call to where it is, and is put where the water lets it be. What it pushed goes on being pushed as hard through the next step of the world.
    pub fn step(&mut self, dt: f32, world: &mut World, ground: &dyn Fn(Vec2) -> f32) {
        let dt = finite_or(dt, 0.0).clamp(0.0, LONGEST);
        self.told = Told::default();
        self.sane();
        if dt <= 0.0 {
            return;
        }
        if self.each.is_empty() && self.taps.is_empty() {
            self.leaves(world);
            self.forces.clear();
            self.before.note(world);
            return;
        }
        self.tick(dt, world, ground);
        self.before.note(world);
    }

    fn drags(&self) -> f32 {
        let thin = self.liquid.viscosity / self.liquid.density;
        let near = (thin * DRAGS).sqrt().min(self.grain * 0.5);
        thin / (self.grain * near.max(f32::MIN_POSITIVE))
    }

    fn sane(&mut self) {
        self.liquid = self.liquid.sound();
        self.falls = finite_or(self.falls, 0.0).max(0.0);
        self.taps.iter_mut().for_each(Tap::sane);
        let all = self.each.iter().map(|own| own.at.as_dvec3());
        let [sum, count] = all.fold([DVec3::ZERO; 2], |[sum, count], at| {
            [sum + at, count + DVec3::ONE]
        });
        let middle = (sum / count.max(DVec3::ONE)).as_vec3();
        if self.each.is_empty() {
            let first = self.taps.first();
            self.from = first.map_or(self.from, |tap| tap.at.round());
        } else if middle.length() > ASIDE && middle.is_finite() {
            let by = middle.round();
            self.from += by;
            for mote in &mut self.each {
                mote.at -= by;
            }
        }
    }

    fn near(&self, dt: f32, world: &World) -> (BTreeSet<Thing>, f32) {
        let gravity = world.pull().length();
        let fastest = self.each.iter().map(|own| own.velocity.length());
        let taps = self.taps.iter();
        let fastest = fastest.chain(taps.clone().map(|tap| tap.velocity.length()));
        let fastest = fastest.fold(0.0, f32::max) + gravity * dt;
        let ends = self.each.iter().map(|own| self.from + own.at);
        let ends = ends.chain(taps.flat_map(|tap| [tap.at - tap.radius, tap.at + tap.radius]));
        let [low, high] = ends.fold([Vec3::INFINITY, Vec3::NEG_INFINITY], |[low, high], at| {
            [low.min(at), high.max(at)]
        });
        let round = fastest * dt + BESIDE + 3.0 * self.grain;
        let within = |at: Vec3, far: f32| {
            let off = at - at.clamp(low, high);
            off.length() <= round + far
        };
        let mut near = BTreeSet::new();
        let mut fast = 0.0_f32;
        for (id, own) in world.pieces() {
            let went = self.before.motion(id, own, dt).map_or(0.0, |goes| {
                let [(from, was), (to, now)] = [0.0, 1.0].map(|when| goes.at(when));
                let turns = was.angle_between(now) * own.reach;
                ((to - from).as_vec3().length() + turns) / dt
            });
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
            let was = self.before.was(id, own, dt);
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

    fn tick(&mut self, dt: f32, world: &mut World, ground: &dyn Fn(Vec2) -> f32) {
        let steps = (exact(dt) * f64::from(self.pace()) - 1e-3).ceil().max(1.0);
        let h = short(exact(dt) / steps);
        let grain = self.grain;
        let mass = self.liquid.density * grain * grain * grain;
        let (near, fast) = self.near(dt, world);
        let counts = |own: Thing| near.contains(&own);
        let gravity = world.pull();
        if self.last > 0.0 {
            let by = h * h / (self.last * self.last);
            self.each.iter_mut().for_each(|own| own.press *= by);
        }
        self.last = h;
        let mut before = std::mem::take(&mut self.before);
        let sizes = [dt, mass, grain, h];
        let mut goers = Goers::new(world, (&before, &self.forces), sizes, &counts);
        let from = self.from.as_dvec3();
        let mut telling = Telling::new(grain, mass, from);
        let heavy = self.liquid.density * grain * grain;
        let mut step = 0.0;
        while step < steps {
            let shares = [short(step / steps), short((step + 1.0) / steps)];
            step += 1.0;
            goers.go(shares, world);
            let soft = |own| counts(Thing::Soft(own));
            before.follow_those(world, h, &soft);
            let around = Around::of(world, ground, (&before, h), &counts);
            self.pour(h, &around);
            let stream = Stream {
                around: &around,
                world,
                from,
                grain,
                h,
                gravity,
                fast,
                draws: DRAWS * self.liquid.tension / heavy,
                thick: self.liquid.viscosity * h / heavy,
                drags: self.drags(),
                sticks: STICKS * self.liquid.cling,
            };
            near::sort(&mut self.each, dense::REACH * grain);
            telling.sorted();
            let was: Vec<Vec3> = self.each.iter().map(|own| own.at).collect();
            telling.last = step >= steps;
            stream.go(&mut self.each, &mut self.spare, &mut goers, &mut telling);
            goers.stand(shares[1], world);
            if goers.any_soft() {
                before.follow_those(world, h, &soft);
                let around = Around::of(world, ground, (&before, h), &counts);
                catch::catch(&mut self.each, &was, &around, (from, grain, h));
            }
            before.note_those(world, &near);
            telling.after += h;
        }
        self.before = before;
        goers.end(short(steps), dt, world, &mut self.forces);
        let ways = std::mem::take(&mut telling.ways);
        self.told = telling.told();
        self.floods(&ways, world);
        self.part();
    }

    fn floods(&mut self, ways: &[Vec3], world: &mut World) {
        let each = self.each.iter().zip(ways);
        let each = each.filter(|(own, _)| own.is_near() && own.velocity.is_finite());
        let each = each.map(|(own, way)| Bit {
            at: own.at,
            velocity: own.velocity,
            way: *way,
        });
        let most = finite_or(self.most, 0.0).max(0.0);
        let sizes = [self.grain, most - self.volume()];
        let now = Pool::new(self.from.as_dvec3(), sizes, each);
        self.leaves(world);
        self.pool = Some(world.floods(now));
    }

    fn part(&mut self) {
        let falls = self.falls;
        let sound = |own: &Mote| own.is_near() && own.velocity.is_finite();
        let stays = |own: &Mote| sound(own) && (falls <= 0.0 || own.flies <= falls);
        let each = self.each.iter().enumerate();
        let gone = each.filter(|(_, own)| !stays(own)).map(|own| own.0);
        self.lose(&gone.collect());
        if self.each.is_empty() {
            self.owes = 0.0;
        }
    }

    fn pour(&mut self, h: f32, around: &Around) {
        let view = around.view(0.0);
        let mut room = self.room();
        for tap in &mut self.taps {
            let new = tap.pour((h, self.grain), (self.from, room), &view);
            room = room.saturating_sub(new.len());
            self.each.extend(new);
        }
    }

    /// Every place on the outside of things that the water touched in the last step, for what gets wet or is to look so.
    #[must_use]
    pub fn touches(&self) -> &[Touch] {
        &self.told.touches
    }

    /// Where water hit something or fell into water in the last step, for sounds and for spray, in the order it did. What hits close by in one step is told of as one.
    #[must_use]
    pub fn splashes(&self) -> &[Splash] {
        &self.told.splashes
    }

    /// The outside of the water as it is now, to draw it. It is made when asked for, which takes about as long as a step or two.
    #[must_use]
    pub fn skin(&self) -> Skin {
        let places = self.each.iter().map(|own| own.at);
        skin::skin(&places.collect::<Vec<_>>(), self.grain, self.from)
    }

    /// The outside of the water and the splashes of the last step as plain values: save one beside each frame of a film, and draw the film from those.
    #[must_use]
    pub fn frame(&self) -> Flow {
        Flow {
            skin: self.skin(),
            splashes: self.told.splashes.clone(),
        }
    }
}
