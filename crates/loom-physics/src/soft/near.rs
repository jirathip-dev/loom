use glam::Vec3;

/// A hard or a soft piece, by its slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    Piece(usize),
    Soft(usize),
}

/// The box that a piece may get to in a step, and whether it asks what it meets there.
pub struct Reach {
    pub who: Who,
    pub bounds: [Vec3; 2],
    pub asks: bool,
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

/// Each soft piece with each other one that is near it, where either asks; of two soft ones, the lower slot first. Two that do not ask are never held against each other, so what sleeps costs its place in the row and no more.
pub fn near(mut all: Vec<Reach>) -> Vec<(Who, usize)> {
    let mut pairs = Vec::new();
    if !all.iter().any(|one| one.asks) {
        return pairs;
    }
    let from = |one: &Reach| one.bounds[0].x;
    all.sort_by(|a, b| from(a).total_cmp(&from(b)).then(a.who.cmp(&b.who)));
    let row: Vec<&Reach> = all.iter().collect();
    let asking: Vec<&Reach> = all.iter().filter(|one| one.asks).collect();
    let mut asked = 0;
    for (at, one) in row.iter().enumerate() {
        let after = if one.asks {
            asked += 1;
            row.iter().skip(at + 1)
        } else {
            asking.iter().skip(asked)
        };
        let after = after.take_while(|other| from(other) <= one.bounds[1].x);
        pairs.extend(after.filter_map(|other| one.with(other)));
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::{Reach, Who, near};
    use glam::Vec3;

    fn cube(who: Who, at: Vec3, asks: bool) -> Reach {
        Reach {
            who,
            bounds: [at - 0.6, at + 0.6],
            asks,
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
                cube(who, at, next(4) < 1.0)
            });
            let all: Vec<Reach> = each.collect();
            let mut pairs = Vec::new();
            for (at, one) in all.iter().enumerate() {
                let after = all.iter().skip(at + 1);
                let after = after.filter(|other| one.asks || other.asks);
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
