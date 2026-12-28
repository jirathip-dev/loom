use glam::Vec3;

/// A hard or a soft piece, by its slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    Piece(usize),
    Soft(usize),
}

/// The box that a piece may get to in a step, whether it asks what it meets there, and whether it is a rough one, which meets no other such.
pub struct Reach {
    pub who: Who,
    pub bounds: [Vec3; 2],
    pub asks: bool,
    pub rough: bool,
}

impl Reach {
    fn meets(&self, other: &Self) -> bool {
        let ([low, high], [from, to]) = (self.bounds, other.bounds);
        low.cmple(to).all() && high.cmpge(from).all()
    }

    fn with(&self, other: &Self) -> Option<(Who, usize)> {
        let last = self.who.max(other.who);
        match last {
            Who::Soft(soft) if self.meets(other) => Some((self.who.min(other.who), soft)),
            Who::Soft(_) | Who::Piece(_) => None,
        }
    }
}

fn beside(all: &mut [Reach]) -> impl Iterator<Item = [&Reach; 2]> {
    let from = |one: &Reach| one.bounds[0].x;
    all.sort_by(|a, b| from(a).total_cmp(&from(b)).then(a.who.cmp(&b.who)));
    let all: &[Reach] = all;
    let rows = [(false, false), (false, true), (true, false), (true, true)];
    let rows = rows.map(|(asks, fine)| {
        let own = move |(_, one): &(usize, &Reach)| (one.asks || !asks) && !(one.rough && fine);
        let row: Vec<(usize, &Reach)> = all.iter().enumerate().filter(own).collect();
        (asks, fine, row)
    });
    let after = move |(at, one): (usize, &Reach)| {
        let own = |(asks, fine, _): &&(bool, bool, _)| *asks != one.asks && *fine == one.rough;
        let row = rows.iter().find(own).map_or(&[][..], |(.., row)| row);
        let start = row.partition_point(|(place, _)| *place <= at);
        let row = row.iter().skip(start).map(|(_, other)| *other);
        let near: Vec<&Reach> = row
            .take_while(|other| from(other) <= one.bounds[1].x)
            .collect();
        near
    };
    let each = all.iter().enumerate();
    each.flat_map(move |(at, one)| after((at, one)).into_iter().map(move |other| [one, other]))
}

/// Each soft piece with each other one that is near it, where either asks and not both are rough; of two soft ones, the lower slot first. It looks only at those that may meet: what sleeps costs its place in the row and no more, and so does each rough one among others, however dense they stand.
pub fn near(mut all: Vec<Reach>) -> Vec<(Who, usize)> {
    if !all.iter().any(|one| one.asks) {
        return Vec::new();
    }
    let pairs = beside(&mut all);
    pairs.filter_map(|[one, other]| one.with(other)).collect()
}

#[cfg(test)]
mod tests {
    use super::{Reach, Who, beside, near};
    use glam::Vec3;

    fn cube(who: Who, at: Vec3, asks: bool) -> Reach {
        Reach {
            who,
            bounds: [at - 0.6, at + 0.6],
            asks,
            rough: false,
        }
    }

    fn row(way: Vec3, asks: impl Fn(u16) -> bool) -> Vec<Reach> {
        let each = (0..1000_u16).map(|i| {
            let who = Who::Soft(usize::from(i));
            cube(who, way * f32::from(i), asks(i))
        });
        each.collect()
    }

    #[test]
    fn a_thousand_that_do_not_ask_make_no_pairs_and_one_that_does_only_its_own() {
        for way in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert_eq!(near(row(way, |_| false)), []);
            let mut own = near(row(way, |i| i == 500));
            own.sort_unstable();
            assert_eq!(own, [(Who::Soft(499), 500), (Who::Soft(500), 501)]);
            assert_eq!(near(row(way, |_| true)).len(), 999);
        }
    }

    #[test]
    fn rough_ones_all_in_one_place_look_at_none_of_each_other() {
        let dense = |count: u16, fine: u16| {
            let each = (0..count).map(|i| Reach {
                rough: i >= fine,
                ..cube(Who::Soft(usize::from(i)), Vec3::ZERO, true)
            });
            let mut all: Vec<Reach> = each.collect();
            (beside(&mut all).count(), near(all).len())
        };
        for count in [250, 500, 1000] {
            let all = usize::from(count);
            assert_eq!(dense(count, 1), (all - 1, all - 1));
            let fine = 4 * (all - 4) + 6;
            assert_eq!(dense(count, 4), (fine, fine));
        }
        let each = row(Vec3::ZERO, |i| i % 2 == 0).into_iter();
        let mut all: Vec<Reach> = each.map(|one| Reach { rough: true, ..one }).collect();
        assert_eq!(beside(&mut all).count(), 0);
        assert_eq!(near(all), []);
    }

    #[test]
    fn it_finds_each_pair_that_looking_at_all_of_them_does() {
        let mut seed = 7_u32;
        let mut next = |most: u16| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f32::from(u16::try_from(seed >> 17).unwrap() % most)
        };
        for most in [3, 6, 20] {
            let each = (0..120_usize).map(|i| {
                let at = Vec3::new(next(most), next(most), next(most));
                let who = if i % 3 == 0 {
                    Who::Piece(i)
                } else {
                    Who::Soft(i)
                };
                Reach {
                    rough: i % 3 == 1 && next(2) < 1.0,
                    ..cube(who, at, next(4) < 1.0)
                }
            });
            let all: Vec<Reach> = each.collect();
            let mut pairs = Vec::new();
            for (at, one) in all.iter().enumerate() {
                let after = all.iter().skip(at + 1);
                let after =
                    after.filter(|other| (one.asks || other.asks) && !(one.rough && other.rough));
                pairs.extend(after.filter_map(|other| one.with(other)));
            }
            pairs.sort_unstable();
            let mut found = near(all);
            found.sort_unstable();
            assert!(pairs.len() > 3);
            assert_eq!(found, pairs);
        }
    }
}
