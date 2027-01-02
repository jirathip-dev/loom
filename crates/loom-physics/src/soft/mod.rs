mod ahead;
mod apart;
mod bind;
mod blow;
mod bond;
mod brace;
mod cover;
mod cross;
mod drape;
mod find;
mod form;
mod give;
mod layer;
mod lead;
mod met;
mod near;
mod panel;
mod poise;
mod press;
mod rail;
mod row;
mod sew;
mod sheet;
mod stretch;
mod strip;
mod sweep;
mod tap;
mod tear;
#[cfg(test)]
mod tests;
mod tile;
mod view;
mod web;
mod world;

use crate::turn::Turn;
pub use ahead::{Ahead, Gust};
pub use apart::{Cross, On, crosses};
pub use bind::{Bound, Grip};
pub use bond::Bond;
pub use cover::{Cover, Mould};
pub use find::{Against, Dab, Dabs, Load};
pub use give::Made;
pub use lead::{Led, paced};
pub use panel::Panel;
pub use press::Press;
pub use row::{POINTS, Row, Sail, Slice};
pub use sew::{Seam, SeamId, Thing};
pub use strip::{SWIFT, Strip};
pub use tear::{Tear, Tearing};
pub use web::{Cloth, Fold, Tie, Web, nearest, shares};
pub use world::Softs;

use crate::puts;
use crate::shape::{at_most, finite_or, held_in, sound_part, unit};
use crate::solve::FASTEST;
use crate::world::index;
use crate::{Part, Shape, Surface};
use bind::pick;
use blow::Air;
use form::{Bead, Cell};
use give::Give;
use glam::{Mat3, Quat, Vec3};
use poise::Poise;
use serde::{Deserialize, Serialize};
use stretch::{Firm, strain, swelling, turned};

const SOFTEST: f32 = 100.0;
const FIRMEST: f32 = 1e7;
const STIFFEST: f32 = 1e10;
const LIMPEST: f32 = 1e4;
const FITS: u8 = 32;
const SLOW: f32 = 0.06;
const CREEP: f32 = 0.1;

/// Names one soft piece of one world; it names nothing once the piece is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SoftId {
    pub(crate) slot: u32,
    pub(crate) born: u32,
}

/// What bears on how a soft piece holds up what lies on it: its surface, its firmness, and how far it gives if it is led.
pub type Feel = (Surface, f32, Option<f32>);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Laden {
    pub each: Vec<f32>,
    pub told: bool,
}

/// One soft thing: a stuffed one gives where it is pressed, keeps its volume and springs back; a bendy one bends and swings back.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Soft {
    pub surface: Surface,
    /// What resists a stretch or a squeeze, in newtons a square metre: 5,000 is a pillow and 50,000 a tight ball of cloth; 100,000 a floppy ear, 1,000,000,000 a blade of grass.
    pub firmness: f32,
    /// The share of its wobble it loses a second.
    pub damping: f32,
    /// The share of its speed against the air it loses a second.
    pub drag: f32,
    /// For many at once in a live frame. Two that are rough do not meet each other, and a bendy one that nothing touches is solved once a step and not in each part of it, so it is slowed a little more than by its `damping`. A world saved before there were any has none.
    #[serde(default)]
    pub rough: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tearing: Option<Box<tear::Opening>>,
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
    #[serde(default)]
    parts: Vec<Part>,
    beads: Vec<Bead>,
    row: Option<Row>,
    #[serde(default)]
    web: Option<Web>,
    air: Option<Air>,
    pub(crate) at: Vec<Vec3>,
    pub(crate) speeds: Vec<Vec3>,
    turn: Quat,
    pub(crate) led: Option<Led>,
    pub(crate) still: f32,
    pub(crate) asleep: Option<u32>,
    pub(crate) put: bool,
    #[serde(default)]
    pub(crate) puts: u32,
    pub(crate) felt: Feel,
    #[serde(default)]
    pub(crate) borne: Vec3,
    #[serde(default)]
    pub(crate) laden: Laden,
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
            rough: false,
            tearing: None,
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
            parts: Vec::new(),
            row: None,
            web: None,
            air: None,
            turn: Quat::IDENTITY,
            led: None,
            still: 0.0,
            asleep: None,
            put: true,
            puts: puts::NONE,
            felt: Feel::default(),
            borne: Vec3::ZERO,
            laden: Laden::default(),
            give: Give::default(),
            lies: None,
        };
        let places = form::beads(&parts, soft.grain).into_iter();
        soft.beads = places.map(|place| soft.bead_at(place)).collect();
        soft.parts = parts;
        soft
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
        let from = held_in(at + turn.turns(self.origin));
        self.at = self
            .rest
            .iter()
            .map(|own| from + turn.turns(*own))
            .collect();
        self.speeds.fill(Vec3::ZERO);
        self.turn = turn;
        for cell in &mut self.cells {
            cell.turn = turn;
        }
        if let Some(row) = &mut self.row {
            row.turns.fill(turn);
        }
        self.forget_gone();
        self.led = None;
        self.put = true;
        self.puts = puts::NONE;
    }

    /// Gives all of it this speed, and this spin about its middle.
    pub fn throw(&mut self, velocity: Vec3, spin: Vec3) {
        let (velocity, spin) = (at_most(velocity, FASTEST), at_most(spin, FASTEST));
        let middle = self.centre();
        for (own, at) in self.speeds.iter_mut().zip(&self.at) {
            *own = at_most(velocity + spin.cross(*at - middle), FASTEST);
        }
    }

    /// The places on its outside where the others meet it, each with the way out there.
    pub fn skin(&self) -> impl Iterator<Item = (Vec3, Vec3)> {
        let marks = self.row.iter().flat_map(|row| &row.marks);
        let marks = marks.flat_map(|mark| {
            let (core, out) = (self.at(&mark.core), self.out(mark));
            [out, -out].map(|out| (core + out * mark.radius, out))
        });
        let beads = self.beads.iter();
        let beads = beads.map(|bead| (self.at(&bead.on), self.out(bead)));
        beads.chain(marks).chain(self.cloth_skin())
    }

    /// Its middle by weight.
    #[must_use]
    pub fn centre(&self) -> Vec3 {
        let Some(from) = self.at.first().filter(|_| self.web.is_some()) else {
            return self.mean(&self.at);
        };
        let each: Vec<Vec3> = self.at.iter().map(|at| *at - *from).collect();
        *from + self.mean(&each)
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
        (self.centre() - self.turn.turns(middle), self.turn)
    }

    /// Its weight in kilograms.
    #[must_use]
    pub const fn mass(&self) -> f32 {
        self.whole
    }

    /// How many times the volume it has at rest it takes up now; a bendy one and a cloth keep it.
    #[must_use]
    pub fn volume(&self) -> f32 {
        if self.row.is_some() || self.web.is_some() {
            return 1.0;
        }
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

    fn bead(&self, at: u32) -> Option<&Bead> {
        self.beads.get(index(at))
    }

    fn out(&self, bead: &Bead) -> Vec3 {
        (self.at(&bead.on) - self.at(&bead.core)).normalize_or_zero()
    }

    pub(crate) const fn row(&self) -> Option<&Row> {
        self.row.as_ref()
    }

    pub(crate) const fn row_mut(&mut self) -> Option<&mut Row> {
        self.row.as_mut()
    }

    pub(crate) fn grasp(&self, bead: u32, at: Vec3, out: Vec3) -> Option<(Grip, bool)> {
        if self.web.is_some() {
            let (on, held) = self.cloth_grasp(bead, at)?;
            return Some((on.into(), held));
        }
        match &self.row {
            Some(row) => row.on_rail(bead, (at, out), (&self.at, &|place| self.holds(place))),
            None => self.bead(bead).map(|bead| (bead.on.into(), false)),
        }
    }

    pub(crate) fn dent(&self, on: &Bound, poise: Option<&Poise>) -> Vec3 {
        let whole = if let Some(poise) = poise {
            poise.place(on.blend(&self.rest))
        } else if let Some(led) = &self.led {
            on.blend(&led.to)
        } else {
            let rest = on.blend(&self.rest);
            let free = || self.centre() + self.turn.turns(rest - self.middle);
            self.beside_held(rest).unwrap_or_else(free)
        };
        self.at(on) - whole
    }

    pub(crate) fn free(&self) -> bool {
        self.led.is_none()
    }

    pub(crate) fn swiftest(&self) -> f32 {
        let each = self.speeds.iter().map(|speed| speed.length_squared());
        each.fold(0.0, f32::max).sqrt()
    }

    pub(crate) fn whole_masses(&self) -> impl Iterator<Item = f32> {
        let laden = self
            .laden
            .each
            .iter()
            .copied()
            .chain(std::iter::repeat(0.0));
        let each = self.masses().iter().zip(laden);
        each.map(|(mass, laden)| mass + laden)
    }

    pub(crate) fn lade(&mut self, laden: Vec<f32>) {
        let was: Vec<f32> = self.whole_masses().collect();
        if !std::mem::replace(&mut self.laden.told, true) || self.laden.each.is_empty() {
            self.laden.each = laden;
        } else {
            for (own, more) in self.laden.each.iter_mut().zip(laden) {
                *own += more;
            }
        }
        let now: Vec<f32> = self.whole_masses().collect();
        for ((speed, was), now) in self.speeds.iter_mut().zip(was).zip(now) {
            if now > was {
                *speed *= was / now;
            }
        }
    }

    pub(crate) fn creeps(&self) -> f32 {
        if self.row.is_some() {
            1.0 + self.damping * CREEP
        } else {
            1.0
        }
    }

    pub(crate) fn stirs(&self) -> bool {
        let led = |led: &Led| led.speeds.iter().any(|speed| *speed != Vec3::ZERO);
        let moved = self.led.as_ref().is_none_or(led);
        self.put || (!self.asleep() && (moved || self.swiftest() > SLOW))
    }

    pub(crate) fn near(&self, at: Vec3, reach: f32) -> bool {
        if self.row.is_some() {
            return view::View::of(self, &Ahead::default()).reaches(at, reach);
        }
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

    pub(crate) fn unladen(&mut self) {
        self.borne = Vec3::ZERO;
        self.laden = Laden::default();
    }

    pub(crate) fn lie(&mut self) {
        if self.asleep() && self.lies.is_none() {
            self.lies = Some(view::bounds(self));
        }
    }

    pub(crate) fn sane(&mut self) {
        self.surface = self.surface.sound();
        let most = if self.row.is_some() || self.web.is_some() {
            STIFFEST
        } else {
            FIRMEST
        };
        self.firmness = finite_or(self.firmness, 10_000.0).clamp(SOFTEST, most);
        self.damping = finite_or(self.damping, 0.0).clamp(0.0, LIMPEST);
        self.drag = finite_or(self.drag, 0.0).clamp(0.0, LIMPEST);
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
        self.tidy();
    }

    pub(crate) fn tidy(&mut self) {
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
            held: if self.free() { 0.0 } else { self.pull() },
        };
        self.give.fit(&self.masses, &self.cells, made);
    }

    fn pull(&self) -> f32 {
        let volume = self.grain * self.grain * self.grain;
        self.firmness * volume * 0.125 / (self.thin * self.thin)
    }

    pub(crate) const fn gives(&self) -> &Give {
        &self.give
    }

    pub(crate) fn strained(&mut self, now: &[Vec3], share: f32) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; now.len()];
        let firm = Firm::new(self.firmness, self.grain);
        let hold = self.pull();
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
