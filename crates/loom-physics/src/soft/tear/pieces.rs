use super::super::form::{self, Bead, Cell};
use super::super::rail;
use super::super::{Bound, POINTS, Row};
use super::{Corners, Cut, Soft, index, number, pick};
use crate::{Part, Shape};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const BESIDE: f32 = 0.1;
const HALF: f32 = 0.5;

struct Told {
    cut: rail::Cut,
    rim: [Bound; 3],
    edges: Option<[Bound; 2]>,
    marks: Vec<Bead>,
}

impl Told {
    fn of(row: &Row, at: usize) -> Option<Self> {
        let width = index(row.rails);
        Some(Self {
            cut: *row.cuts.get(at)?,
            rim: *row.rims.get(at)?,
            edges: row.edges.get(at).copied(),
            marks: row.marks.get(at * width..(at + 1) * width)?.to_vec(),
        })
    }
}

fn whole(place: usize) -> f32 {
    u16::try_from(place).map_or(f32::MAX, f32::from)
}

impl Soft {
    pub(super) fn distance_to(&self, at: Vec3) -> f32 {
        let p = at - self.origin;
        if self.web.is_some() {
            return self.bound(p).blend(&self.rest).distance_squared(p);
        }
        if self.row.is_some() {
            let places: Vec<_> = Row::middles(&self.rest).collect();
            return places
                .windows(2)
                .filter_map(|pair| {
                    let [a, b] = pair else { return None };
                    let line = *b - *a;
                    let t = (p - *a).dot(line) / line.length_squared().max(f32::MIN_POSITIVE);
                    Some(p.distance_squared(a.lerp(*b, t.clamp(0.0, 1.0))))
                })
                .fold(f32::INFINITY, f32::min);
        }
        self.cells
            .iter()
            .filter_map(|cell| cell.nodes.first())
            .map(|&n| {
                let low = pick(&self.rest, n);
                p.distance_squared(p.clamp(low, low + self.grain))
            })
            .fold(f32::INFINITY, f32::min)
    }

    pub(super) fn cell_weights(&self) -> Vec<f32> {
        let each = self.cells.iter().map(|cell| {
            let from = pick(&self.rest, *cell.nodes.first()?);
            form::weigh(&self.parts, from, self.grain).map(|(_, mass)| mass)
        });
        each.collect::<Option<_>>().unwrap_or_default()
    }

    pub(super) fn rebuild_cells(&mut self, weights: &[f32]) {
        let radius = self.grain * 0.5;
        let volume = self.grain * self.grain * self.grain;
        let cells = self.cells.iter().zip(weights);
        let parts = cells.filter_map(|(cell, weight)| {
            let from = pick(&self.rest, *cell.nodes.first()?);
            let half = Vec3::splat(radius);
            Some(Part {
                at: from + radius,
                density: weight / volume,
                ..Shape::Block { half }.into()
            })
        });
        self.parts = parts.collect();
    }

    pub(super) fn rebuild_skin(
        &mut self,
        old: &Self,
        (cut, from): (&Cut, &[usize]),
        opened: &BTreeSet<u32>,
    ) {
        let own: BTreeMap<usize, &Cell> = from.iter().copied().zip(&self.cells).collect();
        let places: BTreeMap<[u32; 8], usize> = (0..)
            .zip(&old.cells)
            .map(|(at, cell)| (cell.nodes, at))
            .collect();
        let found = |on: &Bound| {
            let at = places.get(&on.nodes).copied();
            at.or_else(|| {
                let near = old.bound(on.blend(&old.rest));
                places.get(&near.nodes).copied()
            })
        };
        let tied = |one: &Cell, other: &Cell| one.nodes.iter().any(|n| other.nodes.contains(n));
        let mut beads = Vec::new();
        for bead in &old.beads {
            let Some(cell) = found(&bead.on).and_then(|at| own.get(&at)) else {
                continue;
            };
            let core = found(&bead.core).and_then(|at| own.get(&at));
            let core = core.filter(|core| tied(core, cell)).map_or_else(
                || self.bound_in(cell, bead.core.blend(&old.rest)),
                |core| Bound {
                    nodes: core.nodes,
                    ..bead.core
                },
            );
            let on = Bound {
                nodes: cell.nodes,
                ..bead.on
            };
            beads.push(Bead { on, core, ..*bead });
        }
        for (&at, cell) in &own {
            let nodes = cut.net.nodes(at).iter();
            let nodes = nodes.filter(|node| opened.contains(node));
            let beside: BTreeSet<usize> = nodes
                .flat_map(|node| cut.net.beside(*node).iter().copied())
                .collect();
            for next in beside {
                let way = (cut.net.middle(next) - cut.net.middle(at)) / self.grain;
                let whole = own.get(&next).is_some_and(|next| tied(next, cell));
                if whole || (way.length() - 1.0).abs() > BESIDE {
                    continue;
                }
                let place = form::Place {
                    core: cut.net.middle(at),
                    out: way.normalize_or_zero(),
                    radius: self.grain * 0.5,
                };
                beads.push(self.bead_in(cell, place));
            }
        }
        self.beads = beads;
    }

    fn told_on(&self, row: &Row, (at, share): (usize, f32), place: usize) -> Option<Told> {
        let one = Told::of(row, at)?;
        let next = Told::of(row, at + 1).or_else(|| Told::of(row, at))?;
        let middle = Row::middles(&self.rest).nth(place)?;
        let fix = |[from, to]: [&Bound; 2]| {
            let at = from.blend(&self.rest).lerp(to.blend(&self.rest), share);
            row.shared((place, place), 0.0, [at - middle; 2])
        };
        let marks = one.marks.iter().zip(&next.marks).map(|(one, next)| Bead {
            on: fix([&one.on, &next.on]),
            core: fix([&one.core, &next.core]),
            rest: one.rest.lerp(next.rest, share),
            radius: one.radius + (next.radius - one.radius) * share,
        });
        let mut rim = one.rim;
        for (own, to) in rim.iter_mut().zip(&next.rim) {
            *own = fix([own, to]);
        }
        let edges = one.edges.zip(next.edges).map(|(mut edges, next)| {
            for (own, to) in edges.iter_mut().zip(&next) {
                *own = fix([own, to]);
            }
            edges
        });
        Some(Told {
            cut: rail::Cut { place, share: 0.0 },
            rim,
            edges,
            marks: marks.collect(),
        })
    }

    fn cut_rows(&self, row: &Row, span: &Range<usize>) -> Vec<Told> {
        let far = |at: usize| {
            let cut = row.cuts.get(at)?;
            Some(whole(cut.place) + cut.share)
        };
        let broken = |border: f32, place: usize| {
            let at = (0..row.cuts.len()).rfind(|at| far(*at).is_some_and(|far| far <= border))?;
            let (from, to) = (far(at)?, far(at + 1)?);
            self.told_on(row, (at, (border - from) / (to - from)), place)
        };
        let [first, last] = [span.start, span.end - 1];
        let borders = [whole(first) - HALF, whole(last) + HALF];
        let mut all = Vec::new();
        all.extend(broken(borders[0], first).filter(|_| first > 0));
        for at in 0..row.cuts.len() {
            let Some(far) = far(at).filter(|far| borders[0] < *far && *far < borders[1]) else {
                continue;
            };
            all.extend(if far < whole(first) {
                self.told_on(row, (at, 0.0), first)
            } else if far > whole(last) {
                self.told_on(row, (at, 0.0), last)
            } else {
                Told::of(row, at)
            });
        }
        all.extend(broken(borders[1], last).filter(|_| span.end < row.turns.len()));
        all
    }

    fn row_piece(&self, row: &Row, span: Range<usize>) -> Option<Self> {
        let first = span.start * POINTS;
        let after = span.end * POINTS;
        let mut group = Corners::default();
        let mut total = vec![0.0; self.rest.len()];
        for i in first..after {
            group.corner(number(i), false, 1.0);
            *total.get_mut(i)? = 1.0;
        }
        let mut piece = group.piece(self, &total);
        let own = piece.row.as_mut()?;
        own.held = row.held.get(span.clone())?.to_vec();
        own.rooms = row.rooms.get(span.clone())?.to_vec();
        own.turns = row.turns.get(span.clone())?.to_vec();
        own.sails = row.sails.get(span.clone())?.to_vec();
        own.links = row.links.get(span.start..span.end - 1)?.to_vec();
        let shift = |mut on: Bound| {
            for n in &mut on.nodes {
                *n = number(index(*n).saturating_sub(first));
            }
            on
        };
        own.cuts.clear();
        own.rims.clear();
        own.edges.clear();
        own.marks.clear();
        for mut told in self.cut_rows(row, &span) {
            told.cut.place -= span.start;
            own.cuts.push(told.cut);
            own.rims.push(told.rim.map(shift));
            own.edges.extend(told.edges.map(|edges| edges.map(shift)));
            own.marks.extend(told.marks.into_iter().map(|bead| Bead {
                on: shift(bead.on),
                core: shift(bead.core),
                ..bead
            }));
        }
        Some(piece)
    }

    pub(super) fn separate_row(&self, at: usize) -> Option<Vec<Self>> {
        let row = self.row.as_ref()?;
        let mut parts = vec![
            self.row_piece(row, 0..at)?,
            self.row_piece(row, at..row.turns.len())?,
        ];
        parts.sort_by(|a, b| b.whole.total_cmp(&a.whole));
        Some(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{sheet, stem};
    use super::super::{Line, Net};
    use super::*;
    use crate::{Kind, Piece, Press, Quat, Tearing, Thing, World};

    fn torn(soft: &Soft, x: f32, at_once: usize) -> Vec<Soft> {
        let line = Line {
            through: Vec3::X * (x - soft.origin.x),
            normal: Vec3::X,
        };
        let weights = soft.cell_weights();
        let net = Net::of(soft);
        let cut = Cut { net: &net, line };
        let all: Vec<u32> = (0..number(soft.rest.len())).collect();
        let Some(first) = cut.start(&all, line.through, 9.0) else {
            return vec![soft.clone()];
        };
        let opened = cut.whole([first]).into_iter().take(at_once).collect();
        let parts = cut.open(soft, &opened, &weights).into_iter();
        parts
            .flat_map(|(part, _)| torn(&part, x, at_once))
            .collect()
    }

    fn told(parts: &[Soft]) -> Vec<[i32; 7]> {
        let each = parts.iter().flat_map(|part| {
            part.skin().map(|(at, out)| {
                let all = at.to_array().into_iter().chain(out.to_array());
                let mut own = [0; 7];
                for (own, at) in own.iter_mut().zip(all) {
                    *own = (at * 1e4).round().to_string().parse().unwrap_or(0);
                }
                own
            })
        });
        let mut each: Vec<_> = each.collect();
        each.sort_unstable();
        each
    }

    #[test]
    fn prop_a_cushion_has_one_outside_however_fast_it_is_torn() {
        let block = |z| Shape::Block {
            half: Vec3::new(0.1, 0.05, z),
        };
        let (half, radius) = (0.06, 0.06);
        for (shape, fresh, wanted) in [
            (block(0.05), 22, 30),
            (block(0.1), 0, 0),
            (Shape::Ball { radius: 0.12 }, 0, 0),
            (Shape::Capsule { half, radius }, 0, 0),
        ] {
            let soft = Soft::stuffed([shape], 0.05);
            let before = told(std::slice::from_ref(&soft));
            let at_once = torn(&soft, 0.0, usize::MAX);
            assert_eq!(at_once.len(), 2);
            let whole = told(&at_once);
            assert!(before.iter().all(|own| whole.binary_search(own).is_ok()));
            if fresh > 0 {
                assert_eq!((before.len(), whole.len()), (fresh, wanted));
            }
            for count in 1..5 {
                let slow = torn(&soft, 0.0, count);
                assert_eq!(slow.len(), 2);
                assert_eq!(told(&slow), whole, "{count} places at a time");
                for part in &slow {
                    for bead in &part.beads {
                        let on = part.cells.iter().any(|cell| cell.nodes == bead.on.nodes);
                        assert!(on, "a place of its outside is on no cube of its own");
                    }
                }
            }
        }
    }

    #[test]
    fn prop_a_stem_keeps_all_of_its_outside_up_to_the_break() {
        let tapered = [[0.0, 0.01, 0.01], [0.15, 0.05, 0.03], [0.3, 0.01, 0.01]];
        let bulged = [
            [0.0, 0.01, 0.01],
            [0.12, 0.04, 0.02],
            [0.17, 0.03, 0.03],
            [0.3, 0.02, 0.01],
        ];
        let even = [[0.0, 0.02, 0.02], [0.3, 0.02, 0.02]];
        let flat = [[0.0, 0.06, 0.004], [0.14, 0.09, 0.004], [0.3, 0.0, 0.002]];
        for slices in [&tapered[..], &bulged, &even, &flat] {
            for links in [3, 4, 7, 12] {
                let soft = stem(slices, links);
                let before: Vec<Vec3> = soft.skin().map(|(at, _)| at).collect();
                for at in 1..usize::from(links) {
                    let parts = soft.separate_row(at).unwrap();
                    let after: Vec<(Vec3, usize)> = (0..)
                        .zip(&parts)
                        .flat_map(|(own, part)| part.skin().map(move |(at, _)| (at, own)))
                        .collect();
                    let near = |at: &Vec3| {
                        let each = after.iter().map(|(own, _)| own.distance(*at));
                        each.fold(f32::MAX, f32::min)
                    };
                    assert!(before.iter().all(|at| near(at) < 1e-4), "{links} at {at}");
                    let long = 0.3 / f32::from(links);
                    let broken = long * (whole(at) - HALF);
                    let mut ends = [0, 1].map(|part| {
                        let own = after.iter().filter(|(_, own)| *own == part);
                        let each = own.map(|(at, _)| at.x);
                        each.fold([f32::MAX, f32::MIN], |[low, high], x| {
                            [low.min(x), high.max(x)]
                        })
                    });
                    ends.sort_by(|a, b| a[0].total_cmp(&b[0]));
                    let off = [ends[0][1] - broken, ends[1][0] - broken];
                    assert!(off.iter().all(|off| off.abs() < 2e-3), "{off:?}");
                    let wet = parts.iter().flat_map(|part| {
                        let covers = part.covers().into_iter();
                        let each = covers.flat_map(|cover| cover.corners);
                        each.map(|on| part.at(&on).x).collect::<Vec<_>>()
                    });
                    let close = wet.filter(|x| (x - broken).abs() < 2e-3).count();
                    assert!(close > 8, "it cannot get wet up to the break");
                }
            }
        }
    }

    #[test]
    fn prop_what_sleeps_on_it_or_hangs_on_it_wakes() {
        let rates = [24_u16, 60, 144].into_iter();
        for (rate, hangs) in rates.flat_map(|rate| [(rate, true), (rate, false)]) {
            let dt = 1.0 / f32::from(rate);
            let corner = |x, z| Vec3::new(x, 0.0, z);
            let mut soft = sheet(0.4, 0.4, 0.05);
            soft.damping = 20.0;
            for z in 0..=8_u8 {
                let z = f32::from(z) * 0.05;
                soft.hold(corner(0.0, z));
                soft.hold(corner(0.4, z));
            }
            let mut world = World::default();
            let id = world.add_soft(soft.placed(Vec3::Y, Quat::IDENTITY));
            let ball = crate::Part {
                density: 300.0,
                ..Shape::Ball { radius: 0.03 }.into()
            };
            let at = Vec3::new(0.2, if hangs { 0.96 } else { 1.04 }, 0.2);
            let load = Piece::new(Kind::Free, [ball]).placed(at, Quat::IDENTITY);
            let load = world.add(load);
            for (x, z) in [(0.17, 0.2), (0.23, 0.2), (0.2, 0.23)] {
                let at = Vec3::new(x, 1.0, z);
                assert!(!hangs || world.sew(id, load, at).is_some());
            }
            let sleeps = |world: &World| world.piece(load).is_some_and(Piece::asleep);
            let high = |world: &World| world.piece(load).map_or(0.0, |own| own.at.y);
            for _ in 0..rate {
                world.step(dt, &|_| 0.0);
            }
            for own in world.pieces.iter_mut().flatten() {
                own.asleep = Some(7);
            }
            assert!(sleeps(&world), "{rate}, hangs {hangs}");
            let before = high(&world);
            let own = world.own_soft(id).unwrap();
            let ends = [corner(0.2, 0.0), corner(0.2, 0.4)];
            own.set_tearing(Some(Tearing::new(0.1).along(ends, 0.1)));
            own.asleep = None;
            world.open_tears(dt);
            assert_eq!(world.tears().len(), 1, "{rate}");
            assert!(!sleeps(&world), "{rate}, hangs {hangs}");
            let touches = world.softs.touching.iter().any(|own| own.soft == id.slot);
            assert!(!touches, "it is held up by a push from before");
            for _ in 0..rate {
                world.step(dt, &|_| 0.0);
            }
            let fell = before - high(&world);
            assert!(fell > 0.1, "{rate}, hangs {hangs}: it fell {fell}");
        }
    }

    fn slit() -> Soft {
        let mid = Vec3::X * 0.05;
        let mut tear = Tearing::new(0.1).along([mid, mid + Vec3::Z * 0.2], 0.01);
        tear.speed = 100.0;
        sheet(0.1, 0.2, 0.05).tearable(tear)
    }

    #[test]
    fn prop_what_was_told_of_a_step_goes_to_the_part_that_was_pressed() {
        for turn in [0.0_f32, 1.0, 2.5] {
            for (one, other) in [(0.02, 0.08), (0.08, 0.02), (0.01, 0.03)] {
                let to = Vec3::new(3.0, 2.0, 1.0);
                let turn = Quat::from_rotation_y(turn);
                let mut world = World::default();
                let id = world.add_soft(slit().placed(to, turn));
                let beside = world.add_soft(Soft::stuffed([Shape::Ball { radius: 0.1 }], 0.1));
                let own = world.own_soft(id).unwrap();
                let wide = |at: &Vec3| (*at + own.origin) * Vec3::new(1.25, 1.0, 1.0);
                own.at = own.rest.iter().map(|at| to + turn * wide(at)).collect();
                let press = |soft, other, x: f32| Press {
                    soft,
                    other,
                    at: to + turn * Vec3::new(x * 1.25, 0.001, 0.1),
                    normal: Vec3::NEG_Y,
                    depth: 0.0,
                    speed: 3.0,
                    slide: 0.0,
                    impulse: 2.0,
                    force: 6.39,
                    new: true,
                };
                let before = [
                    press(id, None, one),
                    press(beside, Some(id.into()), other),
                    press(beside, None, one),
                ];
                world.softs.presses = before.to_vec();
                world.open_tears(1.0 / 60.0);
                let event = world.tears().first().unwrap();
                assert_eq!(event.pieces.len(), 2);
                let on = |x: f32| event.piece_at(&world, Vec3::new(x, 0.0, 0.1)).unwrap();
                let mut wanted = before;
                wanted[0].soft = on(one);
                wanted[1].other = Some(on(other).into());
                assert_eq!(world.presses(), wanted);
            }
        }
    }

    #[test]
    fn prop_a_seam_tracks_the_piece_under_its_anchor_and_wakes_the_load() {
        for rate in [24u16, 60, 144] {
            let mut world = World::default();
            let id = world.add_soft(slit().held(Vec3::X * 0.05));
            let anchor = Vec3::new(0.09, 0.0, 0.1);
            let weight = Piece::new(Kind::Free, [Shape::Ball { radius: 0.02 }]);
            let load = world.add(weight.placed(anchor, Quat::IDENTITY));
            assert!(world.sew(id, load, anchor).is_some());
            let s = world.own_soft(id).unwrap();
            for at in &mut s.at {
                at.x *= 1.25;
            }
            let old = s.puts;
            world.open_tears(1.0 / f32::from(rate));
            let event = world.tears().first().unwrap();
            let part = event.piece_at(&world, anchor).unwrap();
            let seam = world.softs.seams.iter().flatten().next().unwrap();
            assert_eq!(seam.things(), [Thing::Soft(part), Thing::Piece(load)]);
            assert_eq!(world.softs().count(), 2);
            for (_, piece) in world.softs() {
                assert_ne!(old, piece.puts);
                assert!(!piece.asleep());
                assert!(piece.is_held());
            }
        }
    }
}
