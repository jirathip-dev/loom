use super::Step;
use super::knot::Knot;
use super::side::Bodies;
use std::collections::BTreeSet;

const STRIDE: f32 = 0.003;
const FINEST: u8 = 8;
const ROUNDS: u8 = 32;
const SETTLED: f64 = 0.001;

/// Bendy things that meet each other and nothing else, and in how many parts each part of a step is cut for them, as they come together too fast for it whole.
pub struct Alone {
    pub slots: BTreeSet<usize>,
    pub knots: Vec<usize>,
    pub cut: u8,
}

impl Alone {
    /// Finds those that go too far in a part of `step`, where `busy` tells which things are met by what is no knot.
    pub fn all(knots: &mut [Knot], busy: &BTreeSet<usize>, step: &Step) -> Vec<Self> {
        let mut found: Vec<Self> = Vec::new();
        for (at, knot) in knots.iter().enumerate() {
            let mut own = Self {
                slots: knot.slots().into(),
                knots: vec![at],
                cut: cuts(knot.coming(), step),
            };
            let meets = |other: &mut Self| !other.slots.is_disjoint(&own.slots);
            for other in found.extract_if(.., meets).collect::<Vec<_>>() {
                own.slots.extend(other.slots);
                own.knots.extend(other.knots);
                own.cut = own.cut.max(other.cut);
            }
            found.push(own);
        }
        found.retain(|own| own.cut > 1 && own.slots.is_disjoint(busy));
        for own in &found {
            for at in &own.knots {
                if let Some(knot) = knots.get_mut(*at) {
                    knot.cut(own.cut);
                }
            }
        }
        found
    }

    /// Takes them through one of their own parts of a step, all but the last of which are theirs alone.
    pub fn pass(&self, knots: &mut [Knot], bodies: &mut Bodies, h: f32) {
        for at in &self.knots {
            if let Some(knot) = knots.get_mut(*at) {
                knot.warm(bodies);
            }
        }
        for back in [true, false] {
            for _ in 0..ROUNDS {
                let each = self.knots.iter().filter_map(|at| {
                    let knot = knots.get_mut(*at)?;
                    Some(knot.solve(bodies, f64::from(h), back))
                });
                if each.fold(0.0, f64::max) < SETTLED {
                    break;
                }
            }
            for slot in self.slots.iter().filter(|_| back) {
                if let Some(body) = bodies.get_mut(*slot).and_then(Option::as_mut) {
                    body.go(h);
                }
            }
            for at in self.knots.iter().filter(|_| back) {
                if let Some(knot) = knots.get_mut(*at) {
                    knot.go(bodies);
                }
            }
        }
        for slot in &self.slots {
            if let Some(body) = bodies.get_mut(*slot).and_then(Option::as_mut) {
                body.flush();
            }
        }
        for at in &self.knots {
            if let Some(knot) = knots.get_mut(*at) {
                knot.bear(bodies);
            }
        }
    }
}

fn cuts(coming: f32, step: &Step) -> u8 {
    let most = FINEST.min(u8::MAX / step.count.max(1));
    let mut each = 1..=most;
    let own = each.find(|cut| coming * step.h <= STRIDE * f32::from(*cut));
    own.unwrap_or(most)
}

#[cfg(test)]
mod tests {
    use super::{Alone, FINEST, STRIDE, cuts};
    use crate::Vec3;
    use crate::soft::{Against, Dabs, Strip};
    use crate::solve::Step;
    use crate::solve::knot::Knot;
    use std::collections::BTreeSet;

    fn between([one, other]: [u32; 2], coming: f32) -> Dabs {
        Dabs {
            soft: other,
            other: Against::Soft(one),
            friction: 0.0,
            each: Vec::new(),
            coming,
            care: false,
            idle: false,
        }
    }

    #[test]
    fn only_what_meets_nothing_else_and_comes_fast_goes_in_more_parts_and_all_of_it_in_as_many() {
        let step = Step {
            h: 0.01,
            count: 4,
            gravity: Vec3::ZERO,
        };
        let fast = |parts: f32| (parts - 0.5) * STRIDE / step.h;
        let own = [
            between([0, 1], fast(3.0)),
            between([2, 3], fast(1.0)),
            between([4, 5], fast(4.0)),
            between([6, 7], fast(99.0)),
            between([1, 8], fast(1.0)),
            between([9, 8], fast(5.0)),
        ];
        for (busy, wanted) in [
            (None, [5, 1, 4, FINEST, 5, 5]),
            (Some(4), [5, 1, 1, FINEST, 5, 5]),
            (Some(0), [1, 1, 4, FINEST, 1, 1]),
        ] {
            let mut dabs = own.clone();
            let each = dabs.iter_mut();
            let knots =
                each.filter_map(|dabs| Knot::new(dabs, [Strip::default(), Strip::default()]));
            let mut knots: Vec<Knot> = knots.collect();
            let busy: BTreeSet<usize> = busy.into_iter().collect();
            let found = Alone::all(&mut knots, &busy, &step);
            let cut = |at: usize| {
                let mut each = found.iter().filter(|own| own.knots.contains(&at));
                each.next().map_or(1, |own| own.cut)
            };
            let told: Vec<u8> = (0..knots.len()).map(cut).collect();
            assert_eq!(told, wanted, "{busy:?}");
            assert!(
                found
                    .iter()
                    .all(|own| own.cut > 1 && own.slots.is_disjoint(&busy))
            );
        }
        let many = Step { count: 200, ..step };
        assert_eq!(cuts(fast(9.0), &many), 1);
        let even = Step {
            h: 1.0 / 128.0,
            ..step
        };
        for (coming, wanted) in [(0.0, 1), (STRIDE * 128.0, 1), (STRIDE * 384.0, 3)] {
            assert_eq!(cuts(coming, &even), wanted, "{coming}");
        }
    }
}
