mod brace;
mod find;
mod form;
mod give;
mod near;
mod press;
mod sew;
mod stretch;
mod view;
mod world;

pub use find::{Against, Dab, Dabs, Load};
pub use give::Made;
pub use press::Press;
pub use sew::{Seam, SeamId, Thing};
pub use world::Softs;

use crate::shape::{FURTHEST, at_most, finite_or, held_in, sound_part, unit};
use crate::solve::FASTEST;
use crate::world::index;
use crate::{Part, Shape, Surface};
use form::{Bead, Cell, corners};
use give::Give;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use stretch::{Firm, strain, swelling, turned};

const SOFTEST: f32 = 100.0;
const FIRMEST: f32 = 1e7;
const LIMPEST: f32 = 1e4;
const FITS: u8 = 32;
const SLOW: f32 = 0.06;

/// Names one soft piece of one world; it names nothing once the piece is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SoftId {
    pub(crate) slot: u32,
    pub(crate) born: u32,
}

/// A place in a soft piece that goes where the piece goes, such as a corner of the mesh it is drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bound {
    pub(crate) nodes: [u32; 8],
    pub(crate) shares: [f32; 8],
}

impl Bound {
    pub(crate) fn blend(&self, all: &[Vec3]) -> Vec3 {
        let each = self.nodes.iter().zip(self.shares);
        each.map(|(node, share)| pick(all, *node) * share).sum()
    }
}

fn pick(all: &[Vec3], node: u32) -> Vec3 {
    all.get(index(node)).copied().unwrap_or(Vec3::ZERO)
}

/// The pose a caller leads a soft piece along, a step at a time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Led {
    pub from: Vec<Vec3>,
    pub to: Vec<Vec3>,
    pub speeds: Vec<Vec3>,
    pub gives: f32,
    pub asked: bool,
}

/// What bears on how a soft piece holds up what lies on it: its surface, its firmness, and how far it gives if it is led.
pub type Feel = (Surface, f32, Option<f32>);

/// One stuffed thing: it gives where it is pressed, keeps its volume and springs back.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Soft {
    pub surface: Surface,
    /// What resists a stretch or a squeeze, in newtons a square metre: 5,000 is a pillow, 50,000 a tight ball of cloth.
    pub firmness: f32,
    /// The share of its wobble it loses a second.
    pub damping: f32,
    /// The share of its speed it loses to the air a second.
    pub drag: f32,
    grain: f32,
    thin: f32,
    wide: f32,
    brace: f32,
    whole: f32,
    origin: Vec3,
    middle: Vec3,
    rest: Vec<Vec3>,
    masses: Vec<f32>,
    cells: Vec<Cell>,
    beads: Vec<Bead>,
    pub(crate) at: Vec<Vec3>,
    pub(crate) speeds: Vec<Vec3>,
    turn: Quat,
    pub(crate) led: Option<Led>,
    pub(crate) still: f32,
    pub(crate) asleep: Option<u32>,
    pub(crate) put: bool,
    pub(crate) felt: Feel,
    #[serde(skip)]
    give: Give,
    #[serde(skip)]
    lies: Option<[Vec3; 2]>,
}

impl Soft {
    /// A stuffed thing in the form of `parts` taken together, at rest where its own space is the world's. `grain` is how fine it gives, in metres: a dent narrower than that is not seen. It is made coarser where the form would need more than 240 places to follow. Parts further apart than `grain` are not held together.
    #[must_use]
    pub fn stuffed<P: Into<Part>>(parts: impl IntoIterator<Item = P>, grain: f32) -> Self {
        let parts = parts.into_iter().map(|part| sound_part(part.into()));
        let mut parts: Vec<Part> = parts.collect();
        if parts.is_empty() {
            parts.push(sound_part(Shape::Ball { radius: 0.05 }.into()));
        }
        let origin = parts.first().map_or(Vec3::ZERO, |part| part.at);
        for part in &mut parts {
            part.at -= origin;
        }
        let form = form::form(&parts, finite_or(grain, 0.1));
        let whole: f32 = form.masses.iter().sum();
        let each = || form.nodes.iter().zip(&form.masses);
        let middle = each().map(|(at, mass)| *at * *mass).sum::<Vec3>() / whole;
        let thin = parts.iter().map(|part| form::thinnest(part.shape));
        let wide = form.nodes.iter().map(|at| at.distance_squared(middle));
        let mut soft = Self {
            surface: Surface::default(),
            firmness: 10_000.0,
            damping: 6.0,
            drag: 0.1,
            grain: form.grain,
            thin: thin.fold(f32::MAX, f32::min),
            wide: wide.fold(0.0, f32::max).sqrt(),
            brace: 1.0,
            whole,
            origin,
            middle,
            at: form.nodes.iter().map(|own| origin + *own).collect(),
            speeds: vec![Vec3::ZERO; form.nodes.len()],
            rest: form.nodes,
            masses: form.masses,
            cells: form.cells,
            beads: Vec::new(),
            turn: Quat::IDENTITY,
            led: None,
            still: 0.0,
            asleep: None,
            put: true,
            felt: Feel::default(),
            give: Give::default(),
            lies: None,
        };
        let places = form::beads(&parts, soft.grain).into_iter();
        soft.beads = places.map(|place| soft.bead_at(place)).collect();
        soft
    }

    fn bead_at(&self, place: form::Place) -> Bead {
        let rest = place.core + place.out * place.radius;
        Bead {
            on: self.bound(rest),
            core: self.bound(place.core),
            rest,
            radius: place.radius,
        }
    }

    /// Puts it at `at`, turned by `turn`, in the form it has at rest.
    #[must_use]
    pub fn placed(mut self, at: Vec3, turn: Quat) -> Self {
        self.put(at, turn);
        self
    }

    /// Puts it somewhere else at once, still and in the form it has at rest.
    pub fn put(&mut self, at: Vec3, turn: Quat) {
        let Some(turn) = unit(turn).filter(|_| at.is_finite()) else {
            return;
        };
        let from = held_in(at + turn * self.origin);
        self.at = self.rest.iter().map(|own| from + turn * *own).collect();
        self.speeds.fill(Vec3::ZERO);
        self.turn = turn;
        for cell in &mut self.cells {
            cell.turn = turn;
        }
        self.led = None;
        self.put = true;
    }

    /// Gives all of it this speed, and this spin about its middle.
    pub fn throw(&mut self, velocity: Vec3, spin: Vec3) {
        let (velocity, spin) = (at_most(velocity, FASTEST), at_most(spin, FASTEST));
        let middle = self.centre();
        for (own, at) in self.speeds.iter_mut().zip(&self.at) {
            *own = at_most(velocity + spin.cross(*at - middle), FASTEST);
        }
    }

    /// Finds the place `at` of its own space, at rest, in it. Do it once for each corner of a mesh; one a little outside is bound to what is nearest.
    #[must_use]
    pub fn bind(&self, at: Vec3) -> Bound {
        self.bound(at - self.origin)
    }

    fn bound(&self, at: Vec3) -> Bound {
        let near = |cell: &&Cell| {
            let from = cell
                .nodes
                .first()
                .map_or(Vec3::ZERO, |n| pick(&self.rest, *n));
            let within = at.clamp(from, from + self.grain);
            within.distance_squared(at)
        };
        let nearest = self
            .cells
            .iter()
            .min_by(|one, other| near(one).total_cmp(&near(other)));
        nearest.map_or_else(Bound::default, |cell| {
            let from = cell
                .nodes
                .first()
                .map_or(Vec3::ZERO, |n| pick(&self.rest, *n));
            shared(cell, (at - from) / self.grain)
        })
    }

    /// Where a bound place is now.
    #[must_use]
    pub fn at(&self, bound: &Bound) -> Vec3 {
        bound.blend(&self.at)
    }

    pub(crate) fn under(&self, at: Vec3) -> Bound {
        let within = |cell: &Cell| {
            let own = cell.nodes.map(|node| pick(&self.at, node));
            let middle = own.iter().sum::<Vec3>() * 0.125;
            let mut form = [Vec3::ZERO; 3];
            for (at, corner) in own.iter().zip(corners()) {
                let way = corner - 0.5;
                for (axis, way) in form.iter_mut().zip(way.to_array()) {
                    *axis += *at * (way * 0.5);
                }
            }
            let form = Mat3::from_cols(form[0], form[1], form[2]);
            let flat = form.determinant().abs() <= f32::MIN_POSITIVE;
            let off = form.inverse() * (at - middle);
            let off = if flat || !off.is_finite() {
                Vec3::ZERO
            } else {
                off
            };
            off + 0.5
        };
        let out = |cell: &Cell| {
            let at = within(cell);
            at.distance_squared(at.clamp(Vec3::ZERO, Vec3::ONE))
        };
        let nearest = self
            .cells
            .iter()
            .min_by(|one, other| out(one).total_cmp(&out(other)));
        nearest.map_or_else(Bound::default, |cell| {
            shared(cell, within(cell).clamp(Vec3::ZERO, Vec3::ONE))
        })
    }

    /// The places on its outside where the others meet it, each with the way out there.
    pub fn skin(&self) -> impl Iterator<Item = (Vec3, Vec3)> {
        self.beads
            .iter()
            .map(|bead| (self.at(&bead.on), self.out(bead)))
    }

    /// Its middle by weight.
    #[must_use]
    pub fn centre(&self) -> Vec3 {
        self.mean(&self.at)
    }

    /// How fast its middle goes.
    #[must_use]
    pub fn velocity(&self) -> Vec3 {
        self.mean(&self.speeds)
    }

    /// Where its own origin is and how it is turned, as near as a thing that has given comes to either.
    #[must_use]
    pub fn place(&self) -> (Vec3, Quat) {
        let middle = self.origin + self.middle;
        (self.centre() - self.turn * middle, self.turn)
    }

    /// Its weight in kilograms.
    #[must_use]
    pub const fn mass(&self) -> f32 {
        self.whole
    }

    /// How many times the volume it has at rest it takes up now.
    #[must_use]
    pub fn volume(&self) -> f32 {
        let each = self
            .cells
            .iter()
            .map(|cell| (swelling(cell, &self.rest, &self.at) * cell.full, cell.full));
        let (now, rest) = each.fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
        now / rest
    }

    /// The energy of its motion, in joules.
    #[must_use]
    pub fn energy(&self) -> f32 {
        let each = self.speeds.iter().zip(&self.masses);
        each.map(|(speed, mass)| 0.5 * mass * speed.length_squared())
            .sum()
    }

    /// Whether it lies still and costs nothing until something touches it.
    #[must_use]
    pub const fn asleep(&self) -> bool {
        self.asleep.is_some()
    }

    fn mean(&self, of: &[Vec3]) -> Vec3 {
        let each = of.iter().zip(&self.masses);
        each.map(|(own, mass)| *own * *mass).sum::<Vec3>() / self.whole
    }

    pub(crate) fn masses(&self) -> &[f32] {
        &self.masses
    }

    pub(crate) fn bead(&self, at: u32) -> Option<&Bead> {
        self.beads.get(index(at))
    }

    pub(crate) fn out(&self, bead: &Bead) -> Vec3 {
        (self.at(&bead.on) - self.at(&bead.core)).normalize_or_zero()
    }

    pub(crate) fn dent(&self, at: u32) -> Vec3 {
        let Some(bead) = self.bead(at) else {
            return Vec3::ZERO;
        };
        let whole = match &self.led {
            Some(led) => bead.on.blend(&led.to),
            None => self.centre() + self.turn * (bead.rest - self.middle),
        };
        self.at(&bead.on) - whole
    }

    pub(crate) fn free(&self) -> bool {
        self.led.is_none()
    }

    pub(crate) fn swiftest(&self) -> f32 {
        let each = self.speeds.iter().map(|speed| speed.length_squared());
        each.fold(0.0, f32::max).sqrt()
    }

    pub(crate) fn stirs(&self) -> bool {
        let led = |led: &Led| led.speeds.iter().any(|speed| *speed != Vec3::ZERO);
        let moved = self.led.as_ref().is_none_or(led);
        self.put || (!self.asleep() && (moved || self.swiftest() > SLOW))
    }

    pub(crate) fn near(&self, at: Vec3, reach: f32) -> bool {
        self.skin()
            .any(|(place, _)| place.distance(at) <= reach + self.grain)
    }

    pub(crate) fn feels(&self) -> Feel {
        let gives = self.led.as_ref().map(|led| led.gives);
        (self.surface, self.firmness, gives)
    }

    pub(crate) fn wake(&mut self) {
        self.asleep = None;
        self.still = 0.0;
        self.lies = None;
    }

    pub(crate) fn lie(&mut self) {
        if self.asleep() && self.lies.is_none() {
            self.lies = Some(view::bounds(self));
        }
    }

    pub(crate) fn sane(&mut self) {
        self.surface = self.surface.sound();
        self.firmness = finite_or(self.firmness, 10_000.0).clamp(SOFTEST, FIRMEST);
        self.damping = finite_or(self.damping, 0.0).clamp(0.0, LIMPEST);
        self.drag = finite_or(self.drag, 0.0).clamp(0.0, LIMPEST);
    }

    pub(crate) fn lead(&mut self, pose: &dyn Fn(Vec3) -> Vec3, gives: f32) {
        let to: Vec<Vec3> = self
            .rest
            .iter()
            .map(|own| pose(self.origin + *own))
            .collect();
        if gives.is_nan() || !to.iter().all(|at| at.is_finite()) {
            return;
        }
        let to: Vec<Vec3> = to.into_iter().map(held_in).collect();
        let gives = gives.clamp(0.0, FURTHEST);
        if let Some(led) = &mut self.led {
            (led.to, led.gives, led.asked) = (to, gives, true);
            return;
        }
        let far = self.at.iter().zip(&to).any(|(a, b)| a.distance(*b) > gives);
        if far {
            self.at.clone_from(&to);
            self.speeds.fill(Vec3::ZERO);
            self.put = true;
        }
        for cell in &mut self.cells {
            cell.turn = Quat::IDENTITY;
        }
        self.led = Some(Led {
            from: to.clone(),
            to,
            speeds: vec![Vec3::ZERO; self.rest.len()],
            gives,
            asked: true,
        });
    }

    pub(crate) fn follow(&mut self, dt: f32) {
        let Some(led) = &mut self.led else {
            return;
        };
        if !std::mem::take(&mut led.asked) {
            self.led = None;
            for cell in &mut self.cells {
                cell.turn = self.turn;
            }
            return;
        }
        let ways = led.from.iter().zip(&led.to);
        let to = ways.map(|(from, to)| (*to - *from) / dt);
        for ((own, last), to) in self.speeds.iter_mut().zip(&mut led.speeds).zip(to) {
            *own += to - *last;
            *last = to;
        }
    }

    pub(crate) fn settle(&mut self, before: Vec<Vec3>) {
        let sound = |of: &[Vec3]| of.iter().all(|own| own.is_finite());
        let turns = self.cells.iter().all(|cell| cell.turn.is_finite());
        if !turns || !sound(&self.at) || !sound(&self.speeds) {
            self.at = before;
            self.speeds.fill(Vec3::ZERO);
            let turn = if self.free() {
                self.turn
            } else {
                Quat::IDENTITY
            };
            for cell in &mut self.cells {
                cell.turn = turn;
            }
        }
        for at in &mut self.at {
            *at = held_in(*at);
        }
        let middle = self.centre();
        let each = self.at.iter().zip(&self.rest).zip(&self.masses);
        let mut form = Mat3::ZERO;
        for ((at, rest), mass) in each {
            let (now, own) = ((*at - middle) * *mass, *rest - self.middle);
            form += Mat3::from_cols(now * own.x, now * own.y, now * own.z);
        }
        self.turn = unit(turned(form, self.turn, FITS)).unwrap_or(self.turn);
        if let Some(led) = &mut self.led {
            led.from.clone_from(&led.to);
        }
    }

    pub(crate) fn fit(&mut self, h: f32) {
        let firm = Firm::new(self.firmness, self.grain);
        let made = Made {
            h,
            most: firm.most() * self.brace,
            held: if self.free() { 0.0 } else { self.hold() },
        };
        self.give.fit(&self.masses, &self.cells, made);
    }

    fn hold(&self) -> f32 {
        let volume = self.grain * self.grain * self.grain;
        self.firmness * volume * 0.125 / (self.thin * self.thin)
    }

    pub(crate) const fn gives(&self) -> &Give {
        &self.give
    }

    pub(crate) fn strained(&mut self, now: &[Vec3], share: f32) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; now.len()];
        let firm = Firm::new(self.firmness, self.grain);
        let hold = self.hold();
        let Some(led) = &self.led else {
            strain(&mut self.cells, firm, (&self.rest, now), &mut out);
            return out;
        };
        let ways = led.from.iter().zip(&led.to);
        let pose: Vec<Vec3> = ways.map(|(from, to)| from.lerp(*to, share)).collect();
        strain(&mut self.cells, firm, (&pose, now), &mut out);
        for cell in &self.cells {
            for node in cell.nodes {
                if let Some(own) = out.get_mut(index(node)) {
                    *own += (pick(&pose, node) - pick(now, node)) * (hold * cell.full);
                }
            }
        }
        out
    }
}

fn shared(cell: &Cell, at: Vec3) -> Bound {
    let mut shares = [0.0; 8];
    for (share, corner) in shares.iter_mut().zip(corners()) {
        let each = Vec3::ONE - corner + (corner * 2.0 - 1.0) * at;
        *share = each.x * each.y * each.z;
    }
    Bound {
        nodes: cell.nodes,
        shares,
    }
}
