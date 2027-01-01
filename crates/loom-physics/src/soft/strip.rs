use super::apart::{Corner, Edge, On, Patch, Rim, crosses};
use super::met::{Met, SPOTS, Sides};
use super::rail::Cut;
use super::view::{NEAR, View};
use super::{Bound, Dab, Row, Soft};
use crate::meet::{STEPS, Spot};
use crate::world::{index, number};
use glam::{DVec3, Vec3};
use std::collections::BTreeMap;

const FINE: u8 = 3;
const KINDS: u32 = 8;
const ACROSS: u32 = 2;
const ALONG: u32 = 4;
const OFF: f64 = 0.25;
const LEAST: usize = 8;
const BENDS: f64 = 0.05;
const LATE: u8 = 4;
/// How far one may come in a step without the other bending much before the step is over.
pub const SWIFT: f32 = 0.1;

/// A cut across a strip: its number, what holds its two ends, where these are and how far they go in the time that is looked at, how thick it is, whether it is met there at all, and whether that starts there.
#[derive(Clone, Copy, Debug)]
pub struct Rib {
    pub name: u32,
    pub on: [Bound; 2],
    pub ends: [DVec3; 2],
    pub goes: [DVec3; 2],
    pub thick: f64,
    pub met: bool,
    pub starts: bool,
}

/// A bendy thing as another one meets it: flat from each cut across it that is told of to the next, in as many `parts` from link to link as it bends there and in the `least` at any rate. It is met by the two edges along it and by the faces between them, or by its middle alone if it is as wide as it is thick.
#[derive(Clone, Debug, Default)]
pub struct Strip {
    pub ribs: Vec<Rib>,
    pub parts: Vec<u8>,
    pub round: bool,
    pub least: usize,
}

fn parts(far: f64, most: f64, least: usize) -> u8 {
    let few = |halves: &u8| {
        let count = 1_u32 << halves;
        far > most * f64::from(count * count) || index(count) < least
    };
    1 << (0..FINE).take_while(few).count()
}

fn shares(count: u8, border: Option<f32>) -> BTreeMap<u8, f32> {
    let most = 1_u8 << FINE;
    let even = (1..count).map(|part| (part * (most / count), f32::from(part) / f32::from(count)));
    let after = |border: f32| (1..most).find(|own| f32::from(*own) >= border * f32::from(most));
    let border = border.map(|border| (after(border).unwrap_or(most - 1), border));
    even.chain(border).collect()
}

/// Which way what is held so goes in the time that is looked at, told whether it is held fast.
pub type Ways<'a> = &'a dyn Fn(&Bound, bool) -> Vec3;

impl On {
    /// What the two ends of either cut have, as much of each as this place is near it.
    pub fn blend(self, of: &dyn Fn(usize) -> Option<[DVec3; 2]>) -> DVec3 {
        let cut = |at: usize, aside: f64| {
            let own = of(at);
            own.map_or(DVec3::ZERO, |[one, other]| one.lerp(other, aside))
        };
        let [one, next] = self.cuts;
        cut(one, self.asides[0]).lerp(cut(next, self.asides[1]), self.along)
    }
}

impl Rib {
    fn rims(&self, round: bool) -> Vec<Corner> {
        let [one, other] = self.ends;
        let [from, to] = self.goes;
        let asides: &[f64] = if round { &[0.5] } else { &[0.0, 1.0] };
        let corner = |aside: &f64| Corner {
            at: one.lerp(other, *aside),
            by: from.lerp(to, *aside),
            rim: Rim {
                aside: *aside,
                thick: self.thick,
            },
        };
        asides.iter().map(corner).collect()
    }
}

impl Strip {
    /// How `soft` lies. What bends much from one of its cuts to the next is told of between them too, so that it is met where it is.
    pub fn of(soft: &Soft, row: &Row, ways: Ways) -> Self {
        Self::struck(soft, row, (ways, 0.0))
    }

    /// The same for one that is met by what comes so `far` in a step: if that is much, it may bend before the step is over, and is told of between its cuts as if it had.
    pub fn struck(soft: &Soft, row: &Row, (ways, far): (Ways, f64)) -> Self {
        let bends = (far - f64::from(SWIFT)).max(0.0) * BENDS;
        let holds = |place: usize| soft.holds(place);
        let rib = |name: u32, on: [Bound; 2], thick: f64, (place, share): (usize, f32)| {
            let held = holds(place) && (share <= 0.0 || holds(place + 1));
            Rib {
                name,
                on,
                ends: on.each_ref().map(|on| soft.at(on).as_dvec3()),
                goes: on.each_ref().map(|on| ways(on, held).as_dvec3()),
                thick,
                met: !(soft.rough && Row::is_by_held((place, share), &holds)),
                starts: false,
            }
        };
        let own = |cut: usize| {
            let (on, thick) = row.rim(cut)?;
            let Cut { place, share } = *row.cuts.get(cut)?;
            let name = number(cut) << FINE;
            Some(rib(
                name,
                on.map(|on| *on),
                f64::from(thick),
                (place, share),
            ))
        };
        let least = LEAST.div_ceil(row.cuts.len().saturating_sub(1).max(1));
        let (mut ribs, mut told): (Vec<Rib>, Vec<u8>) = Default::default();
        for (cut, next) in (0..row.cuts.len()).filter_map(own).enumerate() {
            if let Some(last) = ribs.last().copied() {
                let cut = cut - 1;
                let on = |share: f32| row.between_rims(cut, share, &soft.rest);
                let middle = on(0.5).map(|on| on.map(|on| soft.at(&on).as_dvec3()));
                let straight = last.ends.iter().zip(next.ends);
                let each = straight.zip(middle.into_iter().flatten());
                let far = each.map(|((one, next), at)| at.distance(one.midpoint(next)));
                let far = far.fold(bends, f64::max);
                told.push(parts(far, last.thick.min(next.thick) * OFF, least));
                let border = row.border(cut, &holds).filter(|_| soft.rough);
                for (part, share) in shares(1 << FINE, border) {
                    let thick = last.thick + (next.thick - last.thick) * f64::from(share);
                    let there = on(share).zip(row.between(cut, share));
                    ribs.extend(there.map(|(on, at)| {
                        let own = rib(last.name + u32::from(part), on, thick, at);
                        let starts = border == Some(share);
                        let met = own.met || starts;
                        Rib { met, starts, ..own }
                    }));
                }
            }
            ribs.push(next);
        }
        Self {
            ribs,
            parts: told,
            round: row.edges.is_empty(),
            least,
        }
    }

    /// Tells of what has bent much since, or is about to, in as many parts as it takes by now.
    pub fn refine(&mut self) {
        let links = self
            .ribs
            .chunk_by(|one, next| one.name >> FINE == next.name >> FINE);
        let links: Vec<&[Rib]> = links.collect();
        for (told, two) in self.parts.iter_mut().zip(links.windows(2)) {
            let [own, next] = two else { continue };
            let (Some(from), Some(to)) = (own.first(), next.first()) else {
                continue;
            };
            let lies = |rib: &Rib| {
                let ([one, other], [by, beside]) = (rib.ends, rib.goes);
                [one, other, one + by, other + beside]
            };
            let off = |rib: &Rib| {
                let share = f64::from(rib.name - from.name) / f64::from(1_u8 << FINE);
                let each = lies(from).into_iter().zip(lies(to)).zip(lies(rib));
                let each = each.map(|((one, next), at)| at.distance(one.lerp(next, share)));
                each.fold(0.0, f64::max)
            };
            let far = own.iter().filter(|rib| !rib.starts).map(off);
            let most = from.thick.min(to.thick) * OFF;
            let count = parts(far.fold(0.0, f64::max), most, self.least);
            if count >= *told * LATE {
                *told = count;
            }
        }
    }

    fn told(&self) -> impl Iterator<Item = (usize, &Rib)> {
        self.ribs.iter().enumerate().filter(|(_, rib)| {
            let (link, part) = (index(rib.name >> FINE), rib.name % (1 << FINE));
            let parts = self.parts.get(link).copied().map_or(1, u32::from);
            rib.starts || part * parts % (1 << FINE) == 0
        })
    }

    pub fn at(&self, on: On) -> DVec3 {
        on.blend(&|cut| Some(self.ribs.get(cut)?.ends))
    }

    pub fn by(&self, on: On) -> DVec3 {
        on.blend(&|cut| Some(self.ribs.get(cut)?.goes))
    }

    fn pairs(&self) -> impl Iterator<Item = ([usize; 2], [&Rib; 2])> {
        let each = self.told().zip(self.told().skip(1));
        let each = each.filter(|((_, one), (_, next))| one.met && next.met);
        each.map(|((at, one), (after, next))| ([at, after], [one, next]))
    }

    pub fn patches(&self) -> impl Iterator<Item = Patch> {
        self.pairs().filter_map(|(cuts, ribs)| {
            let [one, next] = ribs.map(|rib| {
                let own = rib.rims(self.round);
                Some([*own.first()?, *own.last()?])
            });
            let corners = [one?, next?];
            Some(Patch { cuts, corners })
        })
    }

    fn met(&self) -> impl Iterator<Item = (&Rib, [usize; 2], f64)> {
        let after = self.told().skip(1).map(Some).chain([None]);
        let mut last = 0;
        let each = self.told().zip(after).map(move |((at, rib), after)| {
            let before = std::mem::replace(&mut last, at);
            let end = (rib, [before, at], 1.0);
            after.map_or(end, |(after, _)| (rib, [at, after], 0.0))
        });
        each.filter(|(rib, ..)| rib.met)
    }

    pub fn corners(&self) -> impl Iterator<Item = (u32, On, Corner)> {
        self.met().flat_map(|(rib, cuts, along)| {
            let each = (0..).zip(rib.rims(self.round));
            each.map(move |(side, own)| {
                let on = On {
                    cuts,
                    along,
                    asides: [own.rim.aside; 2],
                    thick: own.rim.thick,
                };
                (rib.name * KINDS + side, on, own)
            })
        })
    }

    pub fn edges(&self) -> impl Iterator<Item = Edge> {
        let across = self.met().filter_map(|(rib, cuts, along)| {
            let own = rib.rims(self.round);
            Some(Edge {
                name: rib.name * KINDS + ACROSS,
                ends: [(*own.first()?, along), (*own.get(1)?, along)],
                cuts,
                across: true,
            })
        });
        let along = self.pairs().flat_map(|(cuts, [one, next])| {
            let both = one.rims(self.round).into_iter().zip(next.rims(self.round));
            (0..).zip(both).map(move |(side, (from, to))| Edge {
                name: one.name * KINDS + ALONG + side,
                ends: [(from, 0.0), (to, 1.0)],
                cuts,
                across: false,
            })
        });
        across.chain(along)
    }
}

/// Where the numbers of what meets on a strip start in the world, so that none is taken for one that a world saved before had.
pub const NAMES: u32 = 1 << 20;

impl Dab {
    /// One of two bendy things, by the numbers of what meets on the other and on its own.
    pub fn named([over, bead]: [u32; 2]) -> Self {
        Self {
            bead: bead + NAMES,
            over: (over + NAMES) * SPOTS,
            ..Self::default()
        }
    }

    pub fn names(&self) -> [u32; 2] {
        [self.over / SPOTS, self.bead].map(|own| own.wrapping_sub(NAMES))
    }
}

/// Where two bendy things meet or may come to in a step or two.
pub fn on_strip([one, other]: [&View; 2], known: Sides) -> Vec<Met> {
    let known = |[one, other]: [u32; 2]| Some(known(other + NAMES, one + NAMES)?.as_dvec3());
    let far = [one, other].map(|view| {
        let far = view.balls.iter().map(|ball| ball.far() + ball.swings());
        far.fold(0.0, f32::max)
    });
    let margin = NEAR + (far[0] + far[1]) * STEPS;
    let ways = [one, other].map(|view| [0, 1].map(|way| view.strip(way)));
    let [[first, _], [second, _]] = &ways;
    let found = crosses([first, second], f64::from(margin), &known).into_iter();
    let met = found.map(|cross| {
        let [here, there] = cross.on;
        let (from, to) = (first.at(here), second.at(there));
        let [goes, comes] = [(&ways[0], here), (&ways[1], there)]
            .map(|(ways, on)| ways.each_ref().map(|strip| strip.by(on)));
        let each = goes.iter().flat_map(|go| comes.map(|come| come - *go));
        let nearer = |a: &DVec3, b: &DVec3| a.dot(cross.normal).total_cmp(&b.dot(cross.normal));
        let by = each.min_by(nearer).unwrap_or(DVec3::ZERO);
        let normal = cross.normal.as_vec3();
        let [over, bead] = cross.names.map(|own| own + NAMES);
        Met {
            bead,
            over: over * SPOTS,
            beside: over,
            spot: Spot::here(((from + to) * 0.5).as_vec3(), normal, short(cross.gap)),
            by: by.as_vec3(),
        }
    });
    met.collect()
}

fn short(of: f64) -> f32 {
    DVec3::splat(of).as_vec3().x
}

#[cfg(test)]
mod tests {
    use super::super::met::SPOTS;
    use super::{Dab, FINE, On, Rib, SWIFT, Strip, parts, shares};
    use crate::{Bound, Quat, Slice, Soft, Vec3};
    use glam::DVec3;

    fn band(wide: f32, thick: f32, links: u8) -> Soft {
        let ends = [0.0, 0.3].map(|up| Slice {
            at: Vec3::Y * up,
            wide,
            thick,
        });
        Soft::bendy(ends, Vec3::X, 300.0, links)
    }

    fn curled(mut soft: Soft, round: f32) -> Soft {
        let pose = |at: Vec3| {
            let turn = Quat::from_rotation_x(at.y * round);
            let from = if round > 0.0 {
                Vec3::Z / round
            } else {
                Vec3::ZERO
            };
            let along = if round > 0.0 { at.with_y(0.0) } else { at };
            turn * (along - from) + from
        };
        soft.lead(&pose, 9.0);
        let led = soft.led.as_ref().unwrap();
        let (to, turns) = (led.to.clone(), soft.row().unwrap().turned(&led.to));
        soft.at = to;
        soft.row_mut().unwrap().turns = turns;
        soft
    }

    fn lain(soft: &Soft) -> Strip {
        Strip::of(soft, soft.row().unwrap(), &|_, _| Vec3::Z)
    }

    #[test]
    fn what_bends_further_goes_in_more_parts_and_none_is_too_far_off() {
        for (far, least, wanted) in [
            (0.0, 1, 1),
            (0.0, 2, 2),
            (0.0, 3, 4),
            (1.0, 1, 1),
            (1.1, 1, 2),
            (4.0, 1, 2),
            (4.1, 1, 4),
            (16.1, 1, 8),
            (900.0, 1, 8),
            (0.0, 99, 8),
        ] {
            assert_eq!(parts(far, 1.0, least), wanted, "{far} in {least}");
        }
    }

    #[test]
    fn between_two_cuts_it_is_told_of_evenly_and_just_at_the_border() {
        for (count, border, wanted) in [
            (1, None, vec![]),
            (2, None, vec![(4, 0.5)]),
            (4, None, vec![(2, 0.25), (4, 0.5), (6, 0.75)]),
            (1, Some(0.5), vec![(4, 0.5)]),
            (2, Some(0.3), vec![(3, 0.3), (4, 0.5)]),
            (1, Some(0.99), vec![(7, 0.99)]),
            (1, Some(0.01), vec![(1, 0.01)]),
        ] {
            let told: Vec<(u8, f32)> = shares(count, border).into_iter().collect();
            assert_eq!(told, wanted, "{count} {border:?}");
        }
    }

    #[test]
    fn what_comes_from_far_in_a_step_meets_one_that_may_have_bent_by_then() {
        let soft = band(0.05, 0.004, 8);
        let told = |far: f64| {
            let row = soft.row().unwrap();
            let own = Strip::struck(&soft, row, (&|_, _| Vec3::ZERO, far));
            own.told().count()
        };
        for (far, wanted) in [(0.0, 9), (f64::from(SWIFT), 9), (0.16, 33), (9.0, 65)] {
            assert_eq!(told(far), wanted, "{far}");
        }
    }

    #[test]
    fn what_bends_while_it_is_met_is_told_of_as_it_bends_and_never_in_fewer_parts_again() {
        let flat = band(0.05, 0.004, 8);
        for (round, goes, parts) in [
            (0.5, [false; 2], 1),
            (20.0, [false; 2], 4),
            (20.0, [true; 2], 4),
            (20.0, [true, false], 4),
            (20.0, [false, true], 4),
        ] {
            let bent = lain(&curled(flat.clone(), round));
            let mut strip = lain(&flat);
            for (own, to) in strip.ribs.iter_mut().zip(&bent.ribs) {
                let by = [0, 1].map(|end| to.ends[end] - own.ends[end]);
                let still = goes == [false; 2];
                own.goes = [0, 1].map(|end| if goes[end] { by[end] } else { DVec3::ZERO });
                own.ends = if still { to.ends } else { own.ends };
            }
            strip.refine();
            assert_eq!(strip.parts, [parts; 8], "{round} {goes:?}");
            assert_eq!(strip.told().count(), usize::from(parts) * 8 + 1);
            for own in &mut strip.ribs {
                own.goes = [DVec3::ZERO; 2];
            }
            strip.refine();
            assert_eq!(strip.parts, [parts; 8], "{round} {goes:?}");
            let edges = strip.edges().filter(|edge| !edge.across);
            for edge in edges {
                let [from, to] = edge.cuts.map(|cut| strip.ribs[cut].name);
                assert_eq!(to - from, 8 / u32::from(parts));
            }
        }
    }

    #[test]
    fn a_rough_one_is_met_from_the_middle_of_the_link_that_is_held_however_finely_it_is_told() {
        for links in [1, 2, 3, 8, 16] {
            let mut soft = band(0.05, 0.004, links).held(Vec3::ZERO);
            soft.rough = true;
            for round in [0.0, 4.0] {
                let strip = lain(&curled(soft.clone(), round));
                let half = 0.15 / f64::from(links);
                let first = strip.ribs.iter().position(|rib| rib.met).unwrap();
                assert!(strip.ribs[first..].iter().all(|rib| rib.met));
                let on = strip.ribs[first].on.map(|on| {
                    let mut flat = soft.clone();
                    flat.at.clone_from(&flat.rest);
                    f64::from((flat.at(&on)).y)
                });
                let off = on
                    .map(|up| (up - half).abs())
                    .into_iter()
                    .fold(0.0, f64::max);
                assert!(round > 0.0 || off < 1e-5, "{links} {round}: {on:?}");
                let below = strip.ribs[..first].last().unwrap();
                assert!(below.name < strip.ribs[first].name);
            }
        }
    }

    #[test]
    fn a_strip_lies_where_the_soft_thing_it_is_of_does_however_that_bends() {
        for (links, round, cuts) in [(1, 0.0, 9), (1, 5.0, 9), (4, 9.0, 33), (16, 9.0, 33)] {
            let soft = curled(band(0.05, 0.004, links), round);
            let strip = lain(&soft);
            let told: Vec<(usize, &Rib)> = strip.told().collect();
            assert_eq!((strip.round, told.len()), (false, cuts), "{links}");
            let names: Vec<u32> = strip.ribs.iter().map(|rib| rib.name).collect();
            assert!(names.is_sorted_by(|one, next| one < next), "{names:?}");
            for two in told.windows(2) {
                let (cuts, two) = ([two[0].0, two[1].0], [two[0].1, two[1].1]);
                for own in two {
                    for (on, end) in own.on.iter().zip(own.ends) {
                        assert!(soft.at(on).as_dvec3().distance(end) < 1e-9);
                    }
                    let wide = own.ends[0].distance(own.ends[1]);
                    assert!((own.thick - 0.002).abs() < 1e-6 && wide < 0.0501);
                    assert!(own.goes == [DVec3::Z; 2] && own.met);
                }
                let on = |along: f64| On {
                    cuts,
                    along,
                    asides: [0.5; 2],
                    thick: 0.0,
                };
                let ends = [0, 1].map(|at| two[at].ends[0].midpoint(two[at].ends[1]));
                assert!(strip.at(on(0.25)).distance(ends[0].lerp(ends[1], 0.25)) < 1e-12);
                assert!(strip.by(on(0.25)).distance(DVec3::Z) < 1e-12);
            }
        }
    }

    #[test]
    fn a_strip_has_its_corners_and_edges_where_its_cuts_end_and_each_its_own_name() {
        for (wide, sides) in [(0.05, 2), (0.004, 1)] {
            let strip = lain(&band(wide, 0.004, 4));
            let ribs = strip.told().count();
            assert_eq!(strip.round, sides == 1);
            let corners: Vec<_> = strip.corners().collect();
            assert_eq!(corners.len(), ribs * sides);
            for (name, on, own) in &corners {
                assert!(strip.at(*on).distance(own.at) < 1e-12, "{name}");
                assert!((on.thick - 0.002).abs() < 1e-6);
            }
            assert_eq!(strip.patches().count(), ribs - 1);
            let edges: Vec<_> = strip.edges().collect();
            let across = edges.iter().filter(|edge| edge.across).count();
            assert_eq!(across, if sides == 2 { ribs } else { 0 });
            assert_eq!(edges.len() - across, (ribs - 1) * sides);
            let names = corners.iter().map(|own| own.0);
            let mut names: Vec<u32> = names.chain(edges.iter().map(|own| own.name)).collect();
            let all = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), all);
        }
    }

    #[test]
    fn a_rough_one_is_met_just_there_wherever_its_slices_are() {
        for nth in 1..600_u16 {
            let own = |up: f32, wide: f32| Slice {
                at: Vec3::Y * up,
                wide,
                thick: 0.004,
            };
            let share = f32::from(nth) / 600.0;
            let (below, above) = (0.07 * share, 0.08 + 0.06 * (share * 7.3).fract());
            let slices = [
                own(0.0, 0.03),
                own(below, 0.05),
                own(above, 0.03),
                own(0.3, 0.05),
            ];
            let mut soft = Soft::bendy(slices, Vec3::X, 300.0, 2).held(Vec3::ZERO);
            soft.rough = true;
            let strip = lain(&soft);
            let first = strip.ribs.iter().find(|rib| rib.met).unwrap();
            let off = first.ends[0].y - 0.075;
            assert!(off.abs() < 1e-5, "{below} {above}: {off}");
        }
    }

    #[test]
    fn only_what_lies_on_places_that_are_all_held_goes_as_what_is_held_does() {
        let way = |_: &Bound, held: bool| if held { Vec3::Z } else { Vec3::X };
        let one = band(0.05, 0.004, 4).held(Vec3::ZERO);
        let two = one.clone().held(Vec3::Y * 0.075);
        for (soft, last) in [(one, 0), (two, 1 << FINE)] {
            for rib in Strip::of(&soft, soft.row().unwrap(), &way).ribs {
                let wanted = if rib.name <= last { DVec3::Z } else { DVec3::X };
                assert_eq!(rib.goes, [wanted; 2], "{} of {last}", rib.name);
            }
        }
    }

    #[test]
    fn a_rough_one_is_met_nowhere_where_it_is_held() {
        let mut soft = band(0.05, 0.004, 4).held(Vec3::ZERO);
        for rough in [false, true] {
            soft.rough = rough;
            let strip = lain(&soft);
            let met = strip.told().filter(|(_, rib)| rib.met).count();
            assert_eq!(strip.told().count() - met, usize::from(rough));
            let end = strip.ribs.last().unwrap();
            assert!(end.met && end.name == 4 << FINE);
            assert_eq!(strip.corners().count(), met * 2);
        }
    }

    #[test]
    fn a_dab_keeps_the_names_of_what_met_apart_from_those_of_older_saves() {
        for names in [[0, 0], [5, 1 << 19], [1 << 19, 77]] {
            let dab = Dab::named(names);
            assert_eq!(dab.names(), names);
            assert!(dab.bead >= 1 << 20 && dab.over >= (1 << 20) * SPOTS);
        }
    }
}
