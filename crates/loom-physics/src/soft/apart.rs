use super::strip::Strip;
use glam::DVec3;

const LOOKS: u8 = 4;
const TRIES: u8 = 24;
const PARALLEL: f64 = 0.02;
const WITHIN: f64 = 1e-4;
const FACES: u32 = 1 << 19;

/// How far across a cut a line along the strip goes, and how thick the strip is there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rim {
    pub aside: f64,
    pub thick: f64,
}

/// A place on a strip: between which two cuts, how far on from the first to the next, how far across either of the two, and how thick it is there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct On {
    pub cuts: [usize; 2],
    pub along: f64,
    pub asides: [f64; 2],
    pub thick: f64,
}

/// Where a corner of one strip meets a face of another, or an edge of one an edge of the other: by the numbers of the two, where on either, the way from the first to the second, and how far their outsides are apart that way.
#[derive(Clone, Copy, Debug)]
pub struct Cross {
    pub names: [u32; 2],
    pub on: [On; 2],
    pub normal: DVec3,
    pub gap: f64,
}

/// A corner of a strip: where it is and how far it goes, how far across and how thick.
#[derive(Clone, Copy)]
pub struct Corner {
    pub at: DVec3,
    pub by: DVec3,
    pub rim: Rim,
}

/// A face of it between two cuts, and how it is met.
#[derive(Clone, Copy)]
pub struct Patch {
    pub cuts: [usize; 2],
    pub corners: [[Corner; 2]; 2],
}

/// An edge of it, along it or across it.
#[derive(Clone, Copy)]
pub struct Edge {
    pub name: u32,
    pub ends: [(Corner, f64); 2],
    pub cuts: [usize; 2],
    pub across: bool,
}

fn share([from, to]: [DVec3; 2], at: DVec3) -> f64 {
    let way = to - from;
    let share = (at - from).dot(way) / way.length_squared().max(f64::MIN_POSITIVE);
    share.clamp(0.0, 1.0)
}

fn mixed([from, to]: [f64; 2], share: f64) -> f64 {
    from + (to - from) * share
}

impl Corner {
    fn after(&self, gone: f64) -> DVec3 {
        self.at + self.by * gone
    }

    fn mixed(&self, other: &Self, share: f64) -> Self {
        Self {
            at: self.at.lerp(other.at, share),
            by: self.by.lerp(other.by, share),
            rim: self.rim.mixed(&other.rim, share),
        }
    }
}

impl Rim {
    fn mixed(&self, other: &Self, share: f64) -> Self {
        Self {
            aside: mixed([self.aside, other.aside], share),
            thick: mixed([self.thick, other.thick], share),
        }
    }
}

impl Patch {
    fn under(&self, at: DVec3, gone: f64) -> (On, Corner) {
        let [[a, b], [c, d]] = self.corners.map(|cut| cut.map(|own| own.after(gone)));
        let (mut along, mut aside) = (0.5, 0.5);
        for _ in 0..LOOKS {
            along = share([a.lerp(b, aside), c.lerp(d, aside)], at);
            aside = share([a.lerp(c, along), b.lerp(d, along)], at);
        }
        let [from, to] = self.corners.map(|[one, other]| one.mixed(&other, aside));
        let there = from.mixed(&to, along);
        let on = On {
            cuts: self.cuts,
            along,
            asides: [from.rim.aside, to.rim.aside],
            thick: there.rim.thick,
        };
        (on, there)
    }

    fn out(&self) -> DVec3 {
        let [[a, b], [c, d]] = self.corners;
        (d.at - a.at).cross(c.at - b.at).normalize_or_zero()
    }

    fn fastest(&self, by: DVec3) -> f64 {
        let each = self.corners.as_flattened().iter();
        each.map(|own| own.by.distance(by)).fold(0.0, f64::max)
    }

    fn boxed(self, far: f64) -> (Self, Boxed) {
        let round = Boxed::of(self.corners.as_flattened(), far);
        (self, round)
    }
}

impl Edge {
    fn after(&self, gone: f64) -> [DVec3; 2] {
        self.ends.map(|(own, _)| own.after(gone))
    }

    fn thick(&self, share: f64) -> f64 {
        mixed(self.ends.map(|(own, _)| own.rim.thick), share)
    }

    fn fastest(&self, other: &Self) -> f64 {
        let each = other.ends.iter();
        let each = each.flat_map(|(own, _)| self.ends.iter().map(|(by, _)| own.by.distance(by.by)));
        each.fold(0.0, f64::max)
    }

    fn on(&self, share: f64) -> On {
        let [(one, from), (other, to)] = self.ends;
        let rim = one.rim.mixed(&other.rim, share);
        let along = mixed([from, to], share);
        On {
            cuts: self.cuts,
            along,
            asides: if self.across {
                [rim.aside; 2]
            } else {
                [one.rim.aside, other.rim.aside]
            },
            thick: rim.thick,
        }
    }

    fn boxed(self, far: f64) -> (Self, Boxed) {
        let round = Boxed::of(&self.ends.map(|(own, _)| own), far);
        (self, round)
    }
}

struct Near {
    at: [DVec3; 2],
    shares: [f64; 2],
    within: bool,
}

fn nearest(one: [DVec3; 2], other: [DVec3; 2]) -> Near {
    let [own, next] = [one, other].map(|[from, to]| to - from);
    let off = other[0] - one[0];
    let long = own.length_squared().max(f64::MIN_POSITIVE);
    let wide = next.length_squared().max(f64::MIN_POSITIVE);
    let both = own.dot(next);
    let turned = long * wide - both * both;
    let crosses = turned > PARALLEL * PARALLEL * long * wide;
    let free = if crosses {
        let (along, back) = (off.dot(own), off.dot(next));
        [
            (along * wide - back * both) / turned,
            (along * both - back * long) / turned,
        ]
    } else {
        [0.5, f64::INFINITY]
    };
    let within = crosses && free.iter().all(|own| (0.0..=1.0).contains(own));
    let shares = if within {
        free
    } else {
        let on = |share: f64| one[0] + own * share;
        let under = share(other, on(free[0].clamp(0.0, 1.0)));
        let over = share(one, other[0] + next * under);
        [over, share(other, on(over))]
    };
    Near {
        at: [one[0] + own * shares[0], other[0] + next * shares[1]],
        shares,
        within,
    }
}

fn first(gap: &dyn Fn(f64) -> f64, most: f64, margin: f64) -> Option<f64> {
    let mut gone = 0.0;
    for _ in 0..TRIES {
        let gap = gap(gone);
        if gap <= margin {
            return Some(gone);
        }
        gone += (gap - margin * 0.5) / most.max(f64::MIN_POSITIVE);
        if gone > 1.0 {
            return None;
        }
    }
    Some(gone)
}

/// All that a few corners pass on their way, as a box.
pub struct Boxed([DVec3; 2]);

impl Boxed {
    pub fn of(each: &[Corner], far: f64) -> Self {
        let start = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        let [low, high] = each.iter().fold(start, |[low, high], own| {
            let (to, far) = (own.after(1.0), own.rim.thick + far);
            [
                low.min(own.at.min(to) - far),
                high.max(own.at.max(to) + far),
            ]
        });
        Self([low, high])
    }

    pub fn meets(&self, other: &Self) -> bool {
        let ([low, high], [from, to]) = (self.0, other.0);
        low.cmple(to).all() && high.cmpge(from).all()
    }
}

/// Which side of the other each two were on when they were last looked at.
pub type Known<'a> = &'a dyn Fn([u32; 2]) -> Option<DVec3>;

struct Looks<'a> {
    margin: f64,
    known: Known<'a>,
}

impl Looks<'_> {
    fn side(&self, names: [u32; 2], (normal, far): (DVec3, f64), thick: f64) -> (DVec3, f64) {
        let through = (self.known)(names).is_some_and(|side| side.dot(normal) < 0.0);
        if through && far < thick {
            (-normal, -far)
        } else {
            (normal, far)
        }
    }

    fn corner(
        &self,
        own: &Corner,
        patches: &[(Patch, Boxed)],
        names: [u32; 2],
    ) -> Option<(On, DVec3, f64)> {
        let round = Boxed::of(&[*own], 0.0);
        let near = || patches.iter().filter(|(_, other)| other.meets(&round));
        let gap = |patch: &Patch, gone: f64| {
            let to = own.after(gone);
            let (on, there) = patch.under(to, gone);
            there.after(gone).distance(to) - own.rim.thick - on.thick
        };
        let here = near().map(|(patch, _)| (gap(patch, 0.0), patch));
        let here = here.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let (gone, patch) = if here.0 <= self.margin {
            (0.0, here.1)
        } else {
            let each = near().filter_map(|(patch, _)| {
                let gap = |gone: f64| gap(patch, gone);
                Some((first(&gap, patch.fastest(own.by), self.margin)?, patch))
            });
            each.min_by(|a, b| a.0.total_cmp(&b.0))?
        };
        let to = own.after(gone);
        let (on, there) = patch.under(to, gone);
        let thick = own.rim.thick + on.thick;
        let (off, out) = (there.after(gone) - to, patch.out());
        let normal = off.try_normalize().unwrap_or(out);
        if gone > 0.0 {
            return Some((on, normal, (there.at - own.at).dot(normal) - thick));
        }
        let within = off.cross(out).length() < WITHIN;
        let (normal, far) = if within {
            self.side(names, (normal, off.length()), thick)
        } else {
            (normal, off.length())
        };
        Some((on, normal, far - thick))
    }

    fn edges(&self, one: &Edge, other: &Edge) -> Option<Cross> {
        let names = [one.name, other.name];
        let look = |gone: f64| nearest(one.after(gone), other.after(gone));
        let thick = |near: &Near| one.thick(near.shares[0]) + other.thick(near.shares[1]);
        let gap = |gone: f64| {
            let near = look(gone);
            near.at[0].distance(near.at[1]) - thick(&near)
        };
        let gone = first(&gap, one.fastest(other), self.margin)?;
        let near = look(gone);
        if !near.within {
            return None;
        }
        let (off, thick) = (near.at[1] - near.at[0], thick(&near));
        let across = || {
            let [own, next] = [one, other].map(|edge| {
                let [from, to] = edge.after(gone);
                to - from
            });
            own.cross(next).try_normalize()
        };
        let normal = off.try_normalize().or_else(across)?;
        let (normal, far) = if gone > 0.0 {
            let here = |edge: &Edge, share: f64| {
                let [from, to] = edge.after(0.0);
                from.lerp(to, share)
            };
            let off = here(other, near.shares[1]) - here(one, near.shares[0]);
            (normal, off.dot(normal))
        } else {
            self.side(names, (normal, off.length()), thick)
        };
        Some(Cross {
            names,
            on: [one.on(near.shares[0]), other.on(near.shares[1])],
            normal,
            gap: far - thick,
        })
    }
}

/// Where two strips come within `margin` of each other on their way: each corner of one with the nearest face of the other, and each two edges that cross.
pub fn crosses([one, other]: [&Strip; 2], margin: f64, known: Known) -> Vec<Cross> {
    let looks = Looks { margin, known };
    let boxed = |strip: &Strip| -> Vec<(Patch, Boxed)> {
        strip.patches().map(|own| own.boxed(margin)).collect()
    };
    let mut found = Vec::new();
    let patches = boxed(other);
    for (name, own, corner) in one.corners() {
        let names = [name, FACES];
        let met = looks.corner(&corner, &patches, names);
        found.extend(met.map(|(on, normal, gap)| Cross {
            names,
            on: [own, on],
            normal,
            gap,
        }));
    }
    let patches = boxed(one);
    let back = |names: [u32; 2]| known(names).map(|side| -side);
    let looks = Looks {
        margin,
        known: &back,
    };
    for (name, own, corner) in other.corners() {
        let names = [FACES, name];
        let met = looks.corner(&corner, &patches, names);
        found.extend(met.map(|(on, normal, gap)| Cross {
            names,
            on: [on, own],
            normal: -normal,
            gap,
        }));
    }
    let looks = Looks { margin, known };
    let boxed = |strip: &Strip| -> Vec<(Edge, Boxed)> {
        strip.edges().map(|own| own.boxed(margin)).collect()
    };
    let (first, second) = (boxed(one), boxed(other));
    for (own, round) in &first {
        let near = second.iter().filter(|(_, other)| round.meets(other));
        found.extend(near.filter_map(|(next, _)| looks.edges(own, next)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::Bound;
    use super::super::strip::{Rib, Strip};
    use super::{Cross, FACES, Near, crosses, first, nearest};
    use glam::{DQuat, DVec3};

    fn dice(seed: &mut u32) -> f64 {
        *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        f64::from(*seed >> 16) / 65_536.0 - 0.5
    }

    fn strip(place: &dyn Fn(DVec3) -> DVec3, goes: DVec3, round: bool) -> Strip {
        let rib = |name: u32| {
            let high = f64::from(name) - 1.0;
            Rib {
                name,
                on: [Bound::default(); 2],
                ends: [-0.2, 0.2].map(|x| place(DVec3::new(x, high, 0.0))),
                goes: [goes; 2],
                thick: 0.05,
                met: true,
                starts: true,
            }
        };
        Strip {
            ribs: (0..3).map(rib).collect(),
            round,
            ..Strip::default()
        }
    }

    fn across(high: f64, far: f64) -> impl Fn(DVec3) -> DVec3 {
        let turn = DQuat::from_rotation_z(1.2);
        move |at| turn * (at + DVec3::Y * 0.5) + DVec3::new(0.0, high, far)
    }

    fn none(_: [u32; 2]) -> Option<DVec3> {
        None
    }

    fn told(cross: &Cross) -> String {
        format!("{cross:?}")
    }

    #[test]
    fn the_nearest_of_two_lines_is_no_further_than_any_two_places_on_them() {
        let mut seed = 7;
        let mut inside = 0;
        for round in 0..400_u16 {
            let mut at = || DVec3::new(dice(&mut seed), dice(&mut seed), dice(&mut seed));
            let one = [at(), at()];
            let mut other = [at(), at()];
            if round % 5 == 0 {
                other[1] = other[0] + (one[1] - one[0]) * 0.7;
            }
            let one = if round % 25 == 0 { [one[0]; 2] } else { one };
            other[1] = if round % 50 == 0 { other[0] } else { other[1] };
            let Near { at, shares, within } = nearest(one, other);
            for (own, (line, share)) in at.iter().zip([one, other].iter().zip(shares)) {
                assert!(own.distance(line[0].lerp(line[1], share)) < 1e-12);
                assert!((0.0..=1.0).contains(&share), "{round}: {share}");
            }
            let far = at[0].distance(at[1]);
            let steps = || (0..=40_u8).map(|step| f64::from(step) / 40.0);
            for (on, by) in steps().flat_map(|on| steps().map(move |by| (on, by))) {
                let [here, there] = [one[0].lerp(one[1], on), other[0].lerp(other[1], by)];
                assert!(far <= here.distance(there) + 1e-9, "{round}: {on} {by}");
            }
            if within {
                inside += 1;
                let square = (at[1] - at[0]).dot(one[1] - one[0]).abs();
                assert!(square < 1e-9, "{round}: {square}");
                assert!(round % 5 > 0, "two that go side by side cross nowhere");
            }
        }
        assert!(inside > 30, "{inside}");
    }

    #[test]
    fn a_gap_is_looked_for_on_the_way_until_it_is_small_enough() {
        for (from, fast, margin, wanted) in [
            (1.0, 2.0, 0.1, Some(0.45)),
            (0.05, 2.0, 0.1, Some(0.0)),
            (1.25, 1.0, 0.5, Some(0.75)),
            (1.0, 0.5, 0.1, None),
            (1.0, 0.0, 0.1, None),
        ] {
            let gap = |gone: f64| from - fast * gone;
            let told = first(&gap, fast, margin);
            assert_eq!(told.is_some(), wanted.is_some(), "{from} at {fast}");
            for (told, wanted) in told.into_iter().zip(wanted) {
                let left = gap(told);
                assert!(told >= wanted - 1e-9, "{told} is too soon");
                assert!(left > 0.0, "{left} is too late");
            }
        }
        let dips = |gone: f64| (gone - 0.5).abs() + 0.05;
        let gone = first(&dips, 1.0, 0.1).unwrap();
        assert!((0.45..=0.55).contains(&gone), "{gone}");
    }

    #[test]
    fn two_that_cross_meet_at_their_edges_with_the_gap_and_the_way_between_them() {
        for (far, wanted) in [(0.13, 1.0), (-0.13, -1.0)] {
            let one = strip(&|at| at, DVec3::ZERO, false);
            let other = strip(&across(0.5, far), DVec3::ZERO, false);
            let found = crosses([&one, &other], 0.05, &none);
            assert_eq!(found.len(), 4, "{found:?}");
            for own in &found {
                assert!((own.gap - 0.03).abs() < 1e-9, "{}", told(own));
                assert!(own.normal.distance(DVec3::Z * wanted) < 1e-9);
                let [here, there] = [one.at(own.on[0]), other.at(own.on[1])];
                assert!((there - here).distance(DVec3::Z * far) < 1e-9);
                assert!(own.on.iter().all(|on| (on.thick - 0.05).abs() < 1e-12));
                assert!(own.names.iter().all(|name| *name < FACES));
            }
            assert!(crosses([&one, &other], 0.02, &none).is_empty());
        }
    }

    #[test]
    fn a_corner_over_a_face_meets_it_and_so_does_the_other_way_round() {
        let one = strip(&|at| at, DVec3::ZERO, false);
        let turn = DQuat::from_rotation_y(0.9);
        let small = |at: DVec3| turn * at * 0.3 + DVec3::new(0.0, 0.45, 0.18);
        let other = strip(&small, DVec3::ZERO, false);
        let low = 0.18 - (0.06 * 0.9_f64.sin()) - 0.1;
        for (pair, up) in [([&one, &other], 1.0), ([&other, &one], -1.0)] {
            let found = crosses(pair, 0.05, &none);
            let faces = found.iter().filter(|own| own.names.contains(&FACES));
            let faces: Vec<&Cross> = faces.collect();
            assert_eq!(faces.len(), 3, "{found:?}");
            for own in faces {
                assert!((own.gap - low).abs() < 1e-9, "{}", told(own));
                assert!(own.normal.distance(DVec3::Z * up) < 1e-9, "{}", told(own));
                let [here, there] = [pair[0].at(own.on[0]), pair[1].at(own.on[1])];
                let gap = (there - here).dot(own.normal) - 0.1;
                assert!((gap - low).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn one_that_was_on_the_other_side_is_held_to_be_in_it_and_not_through_it() {
        let one = strip(&|at| at, DVec3::ZERO, false);
        for (far, side, wanted) in [
            (0.02, DVec3::NEG_Z, (-1.0, -0.12)),
            (0.02, DVec3::Z, (1.0, -0.08)),
            (0.12, DVec3::NEG_Z, (1.0, 0.02)),
        ] {
            let other = strip(&across(0.5, far), DVec3::ZERO, false);
            let small = |at: DVec3| at * 0.3 + DVec3::new(0.0, 0.45, far);
            let over = strip(&small, DVec3::ZERO, false);
            for other in [&other, &over] {
                for (pair, turned) in [([&one, other], 1.0), ([other, &one], -1.0)] {
                    let known = |_: [u32; 2]| Some(side * turned);
                    let found = crosses(pair, 0.05, &known);
                    let flat = found.iter().filter(|own| own.normal.z.abs() > 0.999);
                    let flat: Vec<&Cross> = flat.collect();
                    assert!(flat.len() >= 3, "{found:?}");
                    for own in flat {
                        assert!((own.gap - wanted.1).abs() < 1e-9, "{}", told(own));
                        assert!((own.normal.z - wanted.0 * turned).abs() < 1e-9);
                    }
                }
            }
        }
    }

    #[test]
    fn what_comes_fast_is_met_on_its_way_with_the_gap_that_it_has_now() {
        let one = strip(&|at| at, DVec3::ZERO, false);
        for (goes, met) in [(-4.0, true), (-1.7, false), (4.0, false)] {
            let other = strip(&across(0.5, 2.0), DVec3::Z * goes, false);
            let small = |at: DVec3| at * 0.3 + DVec3::new(0.0, 0.45, 2.0);
            let over = strip(&small, DVec3::Z * goes, false);
            for other in [&other, &over] {
                for (pair, up) in [([&one, other], 1.0), ([other, &one], -1.0)] {
                    let found = crosses(pair, 0.05, &none);
                    let flat = found.iter().filter(|own| own.normal.z * up > 0.999);
                    assert_eq!(flat.clone().count() >= 3, met, "{goes}: {found:?}");
                    for own in flat {
                        assert!((own.gap - 1.9).abs() < 1e-6, "{}", told(own));
                        assert!(
                            (pair[1].by(own.on[1]).z - pair[0].by(own.on[0]).z - goes * up).abs()
                                < 1e-9
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn round_ones_meet_in_one_place_and_what_is_not_met_in_none() {
        let mut one = strip(&|at| at, DVec3::ZERO, true);
        let other = strip(&across(0.5, 0.12), DVec3::ZERO, true);
        let found = crosses([&one, &other], 0.05, &none);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].gap - 0.02).abs() < 1e-9);
        for rib in &mut one.ribs {
            rib.met = false;
        }
        assert!(crosses([&one, &other], 0.05, &none).is_empty());
    }
}
