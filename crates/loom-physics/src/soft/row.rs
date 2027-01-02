use super::form::Bead;
use super::rail::Cut;
use super::stretch::turned;
use super::{Bound, FITS, Feel, Give, Laden, Soft};
use crate::Surface;
use crate::puts;
use crate::shape::{at_most, finite_or, held_in, unit};
use crate::turn::Turn;
use crate::world::number;
use glam::{Mat3, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// How many points stand for one place of a bendy thing: corners of a cube of which no two share an edge, so that four equal weights in them turn as a ball does.
pub const POINTS: usize = 4;
const CORNERS: [Vec3; POINTS] = [
    Vec3::new(1.0, 1.0, 1.0),
    Vec3::new(1.0, -1.0, -1.0),
    Vec3::new(-1.0, 1.0, -1.0),
    Vec3::new(-1.0, -1.0, 1.0),
];
pub const MOST: u8 = 64;
const LOOKS: u8 = 4;
const THINNEST: f32 = 1e-4;
const WIDEST: f32 = 10.0;
const LIGHTEST: f32 = 0.001;
const HEAVIEST: f32 = 1e6;
const FAINT: f32 = 0.02;

/// A cut across a bendy thing: where its middle is, how wide it is and how thick, in metres. It is an ellipse, so one as wide as it is thick is round.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    pub at: Vec3,
    pub wide: f32,
    pub thick: f32,
}

impl Slice {
    fn sound(self) -> Option<Self> {
        let size = |of: f32| finite_or(of, 0.0).clamp(THINNEST, WIDEST);
        self.at.is_finite().then(|| Self {
            at: held_in(self.at),
            wide: size(self.wide),
            thick: size(self.thick),
        })
    }

    pub(super) fn lerp(self, other: Self, share: f32) -> Self {
        let sizes = Vec2::new(self.wide, self.thick);
        let sizes = sizes.lerp_monotonic(Vec2::new(other.wide, other.thick), share);
        Self {
            at: self.at.lerp(other.at, share),
            wide: sizes.x,
            thick: sizes.y,
        }
    }

    fn broad(self) -> f32 {
        self.wide.max(self.thick)
    }

    fn area(self) -> f32 {
        PI * 0.25 * self.wide * self.thick
    }

    fn bends(self) -> Vec3 {
        let (wide, thick) = (self.wide * self.wide, self.thick * self.thick);
        let even = self.area() / 16.0;
        let twist = 4.0 * even * wide * thick / (wide + thick) / 3.0;
        Vec3::new(even * thick, twist, even * wide)
    }
}

/// What holds one place of a bendy thing to the next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// From each of the two places to where they are joined.
    pub arms: [Vec3; 2],
    /// How its width, its length and its flat side lie.
    pub lies: Quat,
    /// What resists being pulled apart, and being bent or twisted, for a stiffness of one.
    pub pulls: f32,
    pub bends: Vec3,
}

/// How a place of a bendy thing catches the air: the way its width lies, and how much of its broad side and of its edge there is.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sail {
    pub lies: Quat,
    pub broad: f32,
    pub edge: f32,
}

/// What a soft piece is if it is long or thin: a row of places that bend against each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub size: f32,
    pub turns: Vec<Quat>,
    pub held: Vec<bool>,
    pub links: Vec<Link>,
    pub sails: Vec<Sail>,
    /// Half the box, lying as its sail does, that holds all of the thing that goes by each place: up to the places next to it.
    pub rooms: Vec<Vec3>,
    /// Where along it its outside is told of, from one end to the other: at each place, and wherever between two its size is another than theirs.
    pub cuts: Vec<Cut>,
    /// Of each cut its middle, the end of its width and the end of its thickness.
    pub rims: Vec<[Bound; 3]>,
    /// Lines along it that it is met by, side by side: `rails` of them at each cut, one cut after another.
    pub rails: u32,
    pub marks: Vec<Bead>,
    /// How far across each of those lines lies, from one edge to the other.
    pub asides: Vec<f32>,
    /// The two edges at each cut, unless it is about as wide as it is thick at all of them.
    pub edges: Vec<[Bound; 2]>,
    /// How far the edges are at most from a line in its middle, if that is the only one.
    pub beside: f32,
}

pub fn steps(count: u8) -> impl Iterator<Item = f32> + Clone {
    (0..=count).map(move |i| f32::from(i) / f32::from(count.max(1)))
}

pub struct Line {
    pub slices: Vec<Slice>,
    pub long: f32,
}

impl Line {
    fn of(slices: impl IntoIterator<Item = Slice>) -> Self {
        let mut line: Vec<Slice> = Vec::new();
        for slice in slices.into_iter().filter_map(Slice::sound) {
            let last = line.last_mut();
            if let Some(last) = last.filter(|last| last.at.distance(slice.at) <= THINNEST) {
                last.wide = last.wide.max(slice.wide);
                last.thick = last.thick.max(slice.thick);
            } else {
                line.push(slice);
            }
        }
        if line.len() < 2 {
            let first = line.first().copied().unwrap_or(Slice {
                at: Vec3::ZERO,
                wide: 0.01,
                thick: 0.01,
            });
            let up = first.at + Vec3::Y * 0.1;
            line = vec![first, Slice { at: up, ..first }];
        }
        let long = line.iter().zip(line.iter().skip(1));
        let long = long.map(|(one, next)| one.at.distance(next.at)).sum();
        Self { slices: line, long }
    }

    pub fn at(&self, share: f32) -> Slice {
        let mut left = self.long * share;
        let pairs = || self.slices.iter().zip(self.slices.iter().skip(1));
        for (one, next) in pairs() {
            let long = one.at.distance(next.at);
            if left <= long {
                return one.lerp(*next, left / long);
            }
            left -= long;
        }
        let last = self.slices.last().copied();
        last.unwrap_or(Slice {
            at: Vec3::ZERO,
            wide: THINNEST,
            thick: THINNEST,
        })
    }

    fn room(&self, (from, to): (f32, f32), (middle, lies): (Vec3, Quat)) -> Vec3 {
        let mut far = 0.0;
        let after = self.slices.iter().skip(1);
        let within = self.slices.iter().zip(after).filter_map(|(one, next)| {
            far += one.at.distance(next.at);
            (from * self.long..to * self.long)
                .contains(&far)
                .then_some(*next)
        });
        let ends = [self.at(from), self.at(to)].into_iter();
        ends.chain(within).fold(Vec3::ZERO, |room, slice| {
            let off = (lies.inverse().turns(slice.at - middle)).abs();
            room.max(off + Vec3::new(slice.wide, 0.0, slice.thick) * 0.5)
        })
    }

    fn mean(&self, (from, to): (f32, f32), what: impl Fn(Slice) -> f32) -> f32 {
        let each = (0..LOOKS).map(|i| (f32::from(i) + 0.5) / f32::from(LOOKS));
        let sum: f32 = each.map(|i| what(self.at(from + (to - from) * i))).sum();
        sum / f32::from(LOOKS)
    }
}

fn lying(along: Vec3, across: Vec3) -> Quat {
    let along = along.normalize_or(Vec3::Y);
    let across = across - along * across.dot(along);
    let across = across
        .try_normalize()
        .unwrap_or_else(|| along.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(across, along, across.cross(along))).unit()
}

fn corners(place: usize) -> impl Iterator<Item = (u32, Vec3)> {
    let each = (place * POINTS..).zip(CORNERS);
    each.map(|(node, corner)| (number(node), corner))
}

impl Row {
    fn new(line: &Line, across: Vec3, links: u8) -> (Self, Vec<Vec3>) {
        let by = line.long / f32::from(links);
        let shares: Vec<f32> = steps(links).collect();
        let spans: Vec<(f32, f32)> = shares
            .iter()
            .map(|share| {
                let half = 0.5 / f32::from(links);
                ((share - half).max(0.0), (share + half).min(1.0))
            })
            .collect();
        let places: Vec<Vec3> = shares.iter().map(|share| line.at(*share).at).collect();
        let before = places.iter().take(1).chain(&places);
        let after = places.iter().skip(1).chain(places.last());
        let ways = before.zip(after).map(|(before, after)| *after - *before);
        let sails: Vec<Sail> = ways
            .zip(&spans)
            .map(|(along, span)| {
                let long = (span.1 - span.0) * line.long;
                Sail {
                    lies: lying(along, across),
                    broad: line.mean(*span, |slice| slice.wide) * long,
                    edge: line.mean(*span, |slice| slice.thick) * long,
                }
            })
            .collect();
        let rooms = shares.iter().zip(&places).zip(&sails);
        let rooms = rooms.map(|((share, at), sail)| {
            let by = 1.0 / f32::from(links);
            let span = ((share - by).max(0.0), (share + by).min(1.0));
            line.room(span, (*at, sail.lies))
        });
        let rooms = rooms.collect();
        let pairs = places.iter().zip(places.iter().skip(1)).zip(&spans);
        let joins = pairs.map(|((one, next), span)| {
            let slice = line.at(span.1);
            let half = (*next - *one) * 0.5;
            Link {
                arms: [half, -half],
                lies: lying(half, across),
                pulls: slice.area() / by,
                bends: slice.bends() / by,
            }
        });
        let widest = shares.iter().map(|share| line.at(*share).broad());
        let widest = widest.fold(0.0, f32::max);
        let row = Self {
            size: f32::midpoint(by * by / 12.0, widest * widest / 16.0).sqrt(),
            turns: vec![Quat::IDENTITY; places.len()],
            held: vec![false; places.len()],
            links: joins.collect(),
            sails,
            rooms,
            cuts: Vec::new(),
            rims: Vec::new(),
            rails: 0,
            marks: Vec::new(),
            asides: Vec::new(),
            edges: Vec::new(),
            beside: 0.0,
        };
        (row, places)
    }

    pub fn shared(&self, (one, next): (usize, usize), share: f32, off: [Vec3; 2]) -> Bound {
        let mut on = Bound::default();
        let own = on.nodes.iter_mut().zip(&mut on.shares);
        let each = [(one, 1.0 - share, off[0]), (next, share, off[1])];
        let each = each.into_iter().flat_map(|(place, share, off)| {
            corners(place)
                .map(move |(node, way)| (node, share * 0.25 * (1.0 + way.dot(off) / self.size)))
        });
        for ((node, own), (at, share)) in own.zip(each) {
            (*node, *own) = (at, share);
        }
        on
    }

    /// A point of which so much, so far off, goes along with each of two places.
    pub fn borne(&self, parts: [(usize, f32, Vec3); 2]) -> Bound {
        let mut on = Bound::default();
        let own = on.nodes.iter_mut().zip(&mut on.shares);
        let each = parts.into_iter().flat_map(|(place, share, off)| {
            corners(place).map(move |(node, way)| (node, 0.25 * (share + way.dot(off) / self.size)))
        });
        for ((node, own), (at, share)) in own.zip(each) {
            (*node, *own) = (at, share);
        }
        on
    }

    pub fn points(&self, at: Vec3, turn: Quat) -> impl Iterator<Item = Vec3> {
        let size = self.size;
        CORNERS
            .into_iter()
            .map(move |corner| at + turn.turns(corner * size))
    }

    /// The middles of its places, when its points are at `all`.
    pub fn middles(all: &[Vec3]) -> impl Iterator<Item = Vec3> {
        all.chunks(POINTS)
            .map(|own| own.iter().sum::<Vec3>() * 0.25)
    }

    /// The place `at` in it when its points are at `all` and its places turned as `turns` says.
    pub fn bound(&self, at: Vec3, (all, turns): (&[Vec3], &[Quat])) -> Bound {
        let middles: Vec<Vec3> = Self::middles(all).collect();
        let pairs = middles.iter().zip(middles.iter().skip(1)).enumerate();
        let near = pairs.map(|(link, (one, next))| {
            let way = *next - *one;
            let share = (at - *one).dot(way) / way.length_squared().max(f32::MIN_POSITIVE);
            let share = share.clamp(0.0, 1.0);
            (at.distance_squared(*one + way * share), link, share)
        });
        let Some((_, link, share)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            return Bound::default();
        };
        let off = [link, link + 1].map(|place| {
            let middle = middles.get(place).copied().unwrap_or(at);
            let turn = turns.get(place).copied().unwrap_or(Quat::IDENTITY);
            turn.inverse().turns(at - middle)
        });
        self.shared((link, link + 1), share, off)
    }

    /// How each of its places is turned when its points are at `all`, looked for from how it is now.
    pub fn turned(&self, all: &[Vec3]) -> Vec<Quat> {
        let each = all.chunks(POINTS).zip(&self.turns);
        each.map(|(own, from)| {
            let form = own.iter().zip(CORNERS).fold(Mat3::ZERO, |form, (at, way)| {
                let at = *at - own.first().copied().unwrap_or(Vec3::ZERO);
                form + Mat3::from_cols(at * way.x, at * way.y, at * way.z)
            });
            unit(turned(form, *from, FITS)).unwrap_or(*from)
        })
        .collect()
    }

    /// Where a pose puts its points: the middle of each place just where the pose has that, and the rest about it, turned as the pose turns what is as far to either side.
    pub fn posed(&self, rest: &[Vec3], pose: &dyn Fn(Vec3) -> Vec3) -> Vec<Vec3> {
        let each = Self::middles(rest).zip(&self.turns);
        let each = each.flat_map(|(middle, from)| {
            let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| axis * self.size);
            let [x, y, z] = axes.map(|off| pose(middle + off) - pose(middle - off));
            let turn = unit(turned(Mat3::from_cols(x, y, z), *from, FITS)).unwrap_or(*from);
            self.points(pose(middle), turn)
        });
        each.collect()
    }

    pub fn face(&mut self, all: &[Vec3]) {
        self.turns = self.turned(all);
    }

    pub fn holds(&self, place: usize) -> bool {
        self.held.get(place).copied().unwrap_or(false)
    }
}

impl Soft {
    /// A long or thin thing that bends and swings back, such as an ear, a leaf or a stem: `slices` along its middle, from one end to the other, at rest where its own space is the world's. Its width lies along `across`. It weighs `density` kilograms a cubic metre, and bends at `links` places between its ends, from 1 to 64: 2 or 3 are enough for grass in a live frame, 12 for what is looked at closely. How far it bends hardly depends on it, but with 2 it swings a tenth slower than with many. It is met as wide and as thick as `slices` say, however few they are.
    #[must_use]
    pub fn bendy(
        slices: impl IntoIterator<Item = Slice>,
        across: Vec3,
        density: f32,
        links: u8,
    ) -> Self {
        let mut line = Line::of(slices);
        let origin = line.slices.first().map_or(Vec3::ZERO, |first| first.at);
        for slice in &mut line.slices {
            slice.at -= origin;
        }
        let (mut row, places) = Row::new(&line, at_most(across, 1.0), links.clamp(1, MOST));
        row.lay_rails(&line, &places);
        let density = finite_or(density, 500.0).clamp(LIGHTEST, HEAVIEST);
        let half = 0.5 / f32::from(links.clamp(1, MOST));
        let weights: Vec<f32> = steps(links.clamp(1, MOST))
            .map(|share| {
                let span = ((share - half).max(0.0), (share + half).min(1.0));
                let long = (span.1 - span.0) * line.long;
                line.mean(span, Slice::area) * long * density
            })
            .collect();
        let count = f32::from(links.clamp(1, MOST)) + 1.0;
        let least = weights.iter().sum::<f32>() / count * FAINT;
        let each = weights.iter().map(|weight| weight.max(least) * 0.25);
        let masses: Vec<f32> = each.flat_map(|weight| [weight; POINTS]).collect();
        let rest = places.iter().flat_map(|at| row.points(*at, Quat::IDENTITY));
        let rest: Vec<Vec3> = rest.collect();
        let whole: f32 = masses.iter().sum();
        let middle = rest.iter().zip(&masses).map(|(at, mass)| *at * *mass);
        Self {
            surface: Surface::default(),
            firmness: 1e6,
            damping: 3.0,
            drag: 0.1,
            rough: false,
            tearing: None,
            grain: line.long / f32::from(links.clamp(1, MOST)),
            thin: 1.0,
            wide: 1.0,
            brace: 1.0,
            whole,
            origin,
            middle: middle.sum::<Vec3>() / whole,
            at: rest.iter().map(|own| origin + *own).collect(),
            speeds: vec![Vec3::ZERO; rest.len()],
            rest,
            masses,
            cells: Vec::new(),
            parts: Vec::new(),
            beads: Vec::new(),
            row: Some(row),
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
        }
    }

    /// Holds a bendy thing or a cloth by the place nearest to `at` of its own space: that stays where the thing was put, or goes just where it is led, and nothing pushes it aside. It may be held in many places. A stuffed thing is not held so; `World::sew` holds either to another.
    pub fn hold(&mut self, at: Vec3) {
        let at = at - self.origin;
        if at.is_finite() {
            self.hold_node(at);
        }
        let Some(row) = self.row.as_mut().filter(|_| at.is_finite()) else {
            return;
        };
        let far = Row::middles(&self.rest).map(|middle| middle.distance_squared(at));
        let near = far.zip(&mut row.held);
        if let Some((_, held)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
            *held = true;
        }
    }

    /// The same, held there.
    #[must_use]
    pub fn held(mut self, at: Vec3) -> Self {
        self.hold(at);
        self
    }

    /// Lets go of every place it was held by.
    pub fn let_go(&mut self) {
        if let Some(row) = &mut self.row {
            row.held.fill(false);
        }
        if let Some(web) = &mut self.web {
            web.held.fill(false);
        }
    }

    pub(crate) fn is_held(&self) -> bool {
        let row = self.row.as_ref().map(|row| &row.held);
        let held = row.or(self.web.as_ref().map(|web| &web.held));
        held.is_some_and(|held| held.contains(&true))
    }

    pub(crate) fn weight_at(&self, place: usize) -> f32 {
        let own = self.masses.get(place * POINTS);
        own.map_or(0.0, |own| own * 4.0)
    }

    pub(super) fn beside_held(&self, rest: Vec3) -> Option<Vec3> {
        let row = self.row.as_ref()?;
        let place = row.held.iter().position(|held| *held)?;
        let [from, at] = [&self.rest, &self.at].map(|all| Row::middles(all).nth(place));
        let turn = row.turns.get(place)?;
        Some(at? + turn.turns(rest - from?))
    }
}
