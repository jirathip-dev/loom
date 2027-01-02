use super::form::Bead;
use super::row::{Line, MOST, Row, Slice, steps};
use super::sheet::{LAID, Sheet};
use super::{Bound, Grip, POINTS};
use crate::rod::Rod;
use crate::turn::Turn;
use crate::world::{index, number};
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_1_SQRT_2;
use std::ops::RangeInclusive;

const NARROW: f32 = 0.25;
const HALF: f32 = 0.5;
const ROUND: f32 = 0.02;
const ROUGH: usize = 4;
const RAILS: u8 = 5;
const FINE: f32 = 0.0005;
const SMALL: f32 = 0.1;

#[derive(Clone, Copy)]
struct Flat {
    aside: Vec2,
    radius: f32,
}

impl Flat {
    fn of(slice: &Slice) -> Self {
        let radius = slice.wide.min(slice.thick) * 0.5;
        let far = slice.wide.max(slice.thick) * 0.5 - radius;
        let way = if slice.wide < slice.thick {
            Vec2::Y
        } else {
            Vec2::X
        };
        Self {
            aside: way * far,
            radius,
        }
    }

    fn aside(&self, lies: Quat) -> Vec3 {
        lies.turns(Vec3::X) * self.aside.x + lies.turns(Vec3::Z) * self.aside.y
    }

    fn out(&self, lies: Quat) -> Vec3 {
        let across = if self.aside.y > 0.0 { Vec3::X } else { Vec3::Z };
        lies.turns(across) * self.radius
    }

    fn off(&self, other: &Self) -> f32 {
        let aside = self.aside.distance(other.aside);
        let turned = self.aside.distance(-other.aside);
        (self.radius - other.radius).abs() + aside.min(turned)
    }
}

/// A cut across a bendy thing where its outside is told of: at one of its places, or so far on from there to the next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub place: usize,
    pub share: f32,
}

impl Cut {
    /// The places that it goes along with.
    pub fn places(self) -> RangeInclusive<usize> {
        self.place..=self.place + usize::from(self.share > 0.0)
    }
}

type Told = (f32, Slice);

fn off([from, to]: [Told; 2], own: Told) -> f32 {
    let share = (own.0 - from.0) / (to.0 - from.0).max(f32::MIN_POSITIVE);
    let share = share.clamp(0.0, 1.0);
    let [one, other] = [from.1, to.1].map(|slice| Flat::of(&slice));
    let even = Flat {
        aside: one.aside.lerp(other.aside, share),
        radius: one.radius + (other.radius - one.radius) * share,
    };
    let middle = from.1.at.lerp(to.1.at, share);
    Flat::of(&own.1).off(&even) + own.1.at.distance(middle)
}

fn round_between(one: &Slice, next: &Slice) -> Option<f32> {
    let [before, after] = [one, next].map(|slice| slice.wide - slice.thick);
    (before * after < 0.0).then_some(before / (before - after))
}

fn needed(ends: [Told; 2], inner: &[Told], least: f32) -> Vec<Told> {
    let mut needed = Vec::new();
    let mut left = vec![(ends, inner)];
    while let Some((ends, inner)) = left.pop() {
        let each = inner.iter().map(|own| off(ends, *own)).enumerate();
        let worst = each.max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        let Some((at, _)) = worst.filter(|(_, off)| *off > least) else {
            continue;
        };
        let (before, after) = inner.split_at(at);
        if let Some((own, after)) = after.split_first() {
            needed.push(*own);
            left.push(([ends[0], *own], before));
            left.push(([*own, ends[1]], after));
        }
    }
    needed.sort_by(|a, b| a.0.total_cmp(&b.0));
    needed
}

impl Line {
    fn cuts(&self, links: u8) -> Vec<(Cut, Slice)> {
        let count = f32::from(links);
        let mut far = 0.0;
        let after = self.slices.iter().skip(1);
        let told = self.slices.iter().zip(after).flat_map(|(one, next)| {
            let (start, long) = (far, one.at.distance(next.at));
            far += long;
            let round = round_between(one, next).map(|share| {
                let slice = one.lerp(*next, share);
                let even = f32::midpoint(slice.wide, slice.thick);
                let slice = Slice {
                    wide: even,
                    thick: even,
                    ..slice
                };
                ((start + long * share) / self.long * count, slice)
            });
            let next = (far / self.long * count, *next);
            round.into_iter().chain([next])
        });
        let told: Vec<Told> = told.collect();
        let sizes = self.slices.iter().map(|slice| slice.wide.max(slice.thick));
        let least = FINE.min(sizes.fold(0.0, f32::max) * SMALL);
        let mut cuts = Vec::new();
        for (link, place) in (0..links).zip(0..) {
            let [from, to] = [link, link + 1].map(f32::from);
            let ends = [from, to].map(|at| (at, self.at(at / count)));
            let after = told.partition_point(|(at, _)| *at <= from);
            let until = told.partition_point(|(at, _)| *at < to);
            let inner = told.get(after..until).unwrap_or(&[]);
            cuts.push((Cut { place, share: 0.0 }, ends[0].1));
            let inner = needed(ends, inner, least).into_iter();
            cuts.extend(inner.map(|(at, slice)| {
                let share = at - from;
                (Cut { place, share }, slice)
            }));
        }
        let place = usize::from(links);
        cuts.push((Cut { place, share: 0.0 }, self.at(1.0)));
        cuts
    }
}

fn more(slice: &Slice, by: f32) -> u8 {
    let thick = slice.wide.min(slice.thick);
    let beside = slice.wide.max(slice.thick) - thick;
    if beside < thick {
        return 0;
    }
    let step = (by * NARROW).max(thick);
    let more = (1..RAILS).take_while(|count| f32::from(count - 1) * step < beside);
    more.last().unwrap_or(1)
}

impl Row {
    fn fixed(&self, cut: Cut, at: Vec3, places: &[Vec3]) -> Bound {
        let ends = (*cut.places().start(), *cut.places().end());
        let off = [ends.0, ends.1].map(|place| at - places.get(place).copied().unwrap_or(at));
        self.shared(ends, cut.share, off)
    }

    fn lies(&self, cut: Cut) -> Quat {
        let lies = |place: usize| self.sails.get(place).map(|sail| sail.lies);
        let own = lies(cut.place).unwrap_or(Quat::IDENTITY);
        let next = lies(cut.place + 1).filter(|_| cut.share > 0.0);
        next.map_or(own, |next| own.mixed(next, cut.share))
    }

    pub fn lay_rails(&mut self, line: &Line, places: &[Vec3]) {
        let links = u8::try_from(self.links.len()).unwrap_or(MOST);
        let by = line.long / f32::from(links);
        let cuts = line.cuts(links);
        let beside = |slice: &Slice| (slice.wide - slice.thick).abs();
        let widest = cuts.iter().map(|(_, slice)| beside(slice));
        let widest = widest.fold(0.0, f32::max);
        let rough = self.links.len() <= ROUGH && widest < by * NARROW;
        let more = cuts.iter().map(|(_, slice)| more(slice, by)).max();
        let offs: Vec<f32> = match more.filter(|_| !rough) {
            None | Some(0) => vec![0.0],
            Some(more) => steps(more).map(|share| share * 2.0 - 1.0).collect(),
        };
        let broad = cuts.iter().any(|(_, slice)| {
            let thick = slice.wide.min(slice.thick);
            beside(slice) > (thick * ROUND).min(FINE)
        });
        for (cut, slice) in &cuts {
            let lies = self.lies(*cut);
            let flat = Flat::of(slice);
            let (side, out) = (flat.aside(lies), flat.out(lies));
            let fixed = |off: Vec3| self.fixed(*cut, slice.at + off, places);
            let marks = offs.iter().map(|off| {
                let aside = side * *off;
                Bead {
                    on: fixed(aside + out),
                    core: fixed(aside),
                    rest: slice.at + aside + out,
                    radius: flat.radius,
                }
            });
            let marks: Vec<Bead> = marks.collect();
            let sizes = [Vec3::ZERO, Vec3::X * slice.wide, Vec3::Z * slice.thick];
            let rim = sizes.map(|size| fixed(lies.turns(size) * 0.5));
            let edges = [-1.0, 1.0].map(|end| fixed(side * end));
            self.marks.extend(marks);
            self.rims.push(rim);
            if broad {
                self.edges.push(edges);
            }
        }
        self.cuts = cuts.iter().map(|(cut, _)| *cut).collect();
        self.rails = u32::try_from(offs.len()).unwrap_or(1);
        self.beside = if offs.len() < 2 { widest * 0.5 } else { 0.0 };
        self.asides = offs.iter().map(|off| (off + 1.0) * 0.5).collect();
    }

    /// How far any of its outside is at most from where it was, once its points have gone `from` here `to` there.
    pub fn gone(&self, from: &[Vec3], to: &[Vec3]) -> f32 {
        let round = [1.0, FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2];
        let each = self.rims.iter().flat_map(|rim| {
            let [middle, wide, thick] = rim.each_ref().map(|on| on.blend(to) - on.blend(from));
            let (wide, thick) = (wide - middle, thick - middle);
            let ways = round.into_iter().zip(round.into_iter().cycle().skip(2));
            ways.flat_map(move |(along, out)| {
                let off = wide * along + thick * out;
                [middle + off, middle - off]
            })
        });
        each.map(Vec3::length).fold(0.0, f32::max)
    }

    /// Each place with the middle and the edges of it, and of the cuts between it and the next to either side.
    pub fn sides(&self) -> impl Iterator<Item = (usize, &Bound)> {
        let edges = self.edges.iter().map(<[Bound; 2]>::as_slice);
        let edges = edges.chain(std::iter::repeat(&[][..]));
        let each = self.cuts.iter().zip(&self.rims).zip(edges);
        each.flat_map(|((cut, [middle, ..]), edges)| {
            let sides = std::iter::once(middle).chain(edges);
            let places = cut.places();
            places.flat_map(move |place| sides.clone().map(move |side| (place, side)))
        })
    }

    /// Whether what `holds` holds, of its places, keeps this cut where it is.
    pub fn keeps(&self, cut: usize, holds: &dyn Fn(usize) -> bool) -> bool {
        let own = self.cuts.get(cut);
        own.is_some_and(|cut| cut.places().all(holds))
    }

    /// Whether what is so far on from one of its places to the next is nearer to one that is held than to any that is free.
    pub fn is_by_held((place, share): (usize, f32), holds: &dyn Fn(usize) -> bool) -> bool {
        (share > HALF || holds(place)) && (share < HALF || holds(place + 1))
    }

    /// How far on from one cut to the next the middle of a link is, if that lies between them and only one end of the link is held.
    pub fn border(&self, cut: usize, holds: &dyn Fn(usize) -> bool) -> Option<f32> {
        let ((place, from), (_, to)) = (self.between(cut, 0.0)?, self.between(cut, 1.0)?);
        let one = holds(place) != holds(place + 1);
        (one && from < HALF && to > HALF).then_some((HALF - from) / (to - from))
    }

    /// Between which of its places a place is that is so far on from one cut to the next, and how far on there.
    pub fn between(&self, cut: usize, share: f32) -> Option<(usize, f32)> {
        let [from, to] = [self.cuts.get(cut)?, self.cuts.get(cut + 1)?];
        let end = if to.place > from.place { 1.0 } else { to.share };
        Some((from.place, from.share + (end - from.share) * share))
    }

    /// The two ends of a cut, less how thick it is, and that: both are its middle if it is about as wide as it is thick all along.
    pub fn rim(&self, cut: usize) -> Option<([&Bound; 2], f32)> {
        let mark = self.marks.get(cut * index(self.rails))?;
        let ends = self.edges.get(cut).map(|[one, other]| [one, other]);
        Some((ends.unwrap_or([&mark.core; 2]), mark.radius))
    }

    /// What holds the two ends of a cut that is no cut of its own, but so far on from one to the next, `rest` being where its points are at rest.
    pub fn between_rims(&self, cut: usize, share: f32, rest: &[Vec3]) -> Option<[Bound; 2]> {
        let (place, on) = self.between(cut, share)?;
        let ends = (place, place + 1);
        let middles = [ends.0, ends.1].map(|place| Self::middles(rest).nth(place));
        let [one, next] = [self.rim(cut)?.0, self.rim(cut + 1)?.0];
        let [here, there] = [[one[0], next[0]], [one[1], next[1]]].map(|[from, to]| {
            let at = from.blend(rest).lerp(to.blend(rest), share);
            self.shared(ends, on, middles.map(|middle| at - middle.unwrap_or(at)))
        });
        Some([here, there])
    }

    /// The two marks that a line it is met by goes between.
    pub fn rail(&self, at: u32) -> Option<[&Bead; 2]> {
        let own = self.marks.get(index(at))?;
        Some([own, self.marks.get(index(at + self.rails))?])
    }

    /// The number of the first line that may be laid across it from this cut to the next.
    pub fn laid(&self, cut: usize) -> u32 {
        number(self.marks.len()) + number(cut) * LAID
    }

    fn found(&self, rail: u32) -> (usize, bool) {
        let laid = rail.checked_sub(number(self.marks.len()));
        laid.map_or((index(rail / self.rails.max(1)), false), |laid| {
            (index(laid / LAID), true)
        })
    }

    fn nearest(&self, rail: u32, at: Vec3, all: &[Vec3]) -> Option<(f32, Vec3, f32)> {
        let (cut, laid) = self.found(rail);
        let thick = |[from, to]: [&Bead; 2]| [from.radius, to.radius];
        if laid {
            let [one, other] = self.edges.get(cut)?;
            let [beside, across] = self.edges.get(cut + 1)?;
            let edges = [[one, beside], [other, across]];
            let sheet = Sheet {
                edges: edges.map(|ends| ends.map(|end| end.blend(all))),
                thick: thick(self.rail(number(cut) * self.rails)?),
            };
            return Some(sheet.place(at));
        }
        let marks = self.rail(rail)?;
        let ([from, to], [radius, end]) = (marks.map(|mark| mark.core.blend(all)), thick(marks));
        let rod = Rod {
            from,
            to,
            radius,
            more: end - radius,
        };
        let share = rod.under(at);
        Some((share, rod.at(share), rod.thick(share)))
    }

    /// What is pushed of a line it is met by where that is nearest to `at`, `out` being the way out there, and whether that is beside where it is held, as `holds` says.
    pub fn on_rail(
        &self,
        rail: u32,
        (at, out): (Vec3, Vec3),
        (all, holds): (&[Vec3], &dyn Fn(usize) -> bool),
    ) -> Option<(Grip, bool)> {
        let (cut, _) = self.found(rail);
        let (share, at, thick) = self.nearest(rail, at, all)?;
        let roll = out * thick;
        let (place, share) = self.between(cut, share)?;
        let held = holds(if share < 0.5 { place } else { place + 1 });
        let share = if held { share.round() } else { share };
        let off = [place, place + 1].map(|place| {
            let middle = all.chunks(POINTS).nth(place);
            let middle = middle.map_or(at, |own| own.iter().sum::<Vec3>() * 0.25);
            let turn = self.turns.get(place).copied().unwrap_or(Quat::IDENTITY);
            turn.inverse().turns(at - middle)
        });
        let on = self.shared((place, place + 1), share, off);
        Some((Grip { on, roll }, held))
    }
}
