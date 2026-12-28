use glam::{DMat3, DVec3};
use std::ops::{Add, Mul, Sub};

/// Something of how a place moves and the same of how it turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Both<T> {
    pub goes: T,
    pub turns: T,
}

pub const NONE: Both<DVec3> = Both {
    goes: DVec3::ZERO,
    turns: DVec3::ZERO,
};

impl<T: Add<Output = T>> Add for Both<T> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            goes: self.goes + other.goes,
            turns: self.turns + other.turns,
        }
    }
}

impl<T: Sub<Output = T>> Sub for Both<T> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            goes: self.goes - other.goes,
            turns: self.turns - other.turns,
        }
    }
}

/// A matrix of six by six: what going and turning do to going, and what they do to turning.
#[derive(Clone, Copy, Debug)]
pub struct Six {
    pub goes: [DMat3; 2],
    pub turns: [DMat3; 2],
}

impl Six {
    pub const ZERO: Self = Self {
        goes: [DMat3::ZERO; 2],
        turns: [DMat3::ZERO; 2],
    };
    pub const ONE: Self = Self {
        goes: [DMat3::IDENTITY, DMat3::ZERO],
        turns: [DMat3::ZERO, DMat3::IDENTITY],
    };

    pub fn scaled(&self, by: f64) -> Self {
        Self {
            goes: self.goes.map(|own| own * by),
            turns: self.turns.map(|own| own * by),
        }
    }

    fn less(&self, taken: &Self) -> Self {
        let even = |own: DMat3, taken: DMat3| {
            let left = own - taken;
            (left + left.transpose()) * 0.5
        };
        let ([goes, over], [back, turns]) = (self.goes, self.turns);
        let ([goes_by, over_by], [back_by, turns_by]) = (taken.goes, taken.turns);
        let aside = (over - over_by + (back - back_by).transpose()) * 0.5;
        Self {
            goes: [even(goes, goes_by), aside],
            turns: [aside.transpose(), even(turns, turns_by)],
        }
    }

    pub fn flipped(&self) -> Self {
        let ([a, b], [c, d]) = (self.goes, self.turns);
        Self {
            goes: [a.transpose(), c.transpose()],
            turns: [b.transpose(), d.transpose()],
        }
    }

    fn inverse(&self) -> Self {
        let ([a, b], [c, d]) = (self.goes, self.turns);
        let first = a.inverse();
        let by = first * b;
        let turns = (d - c * by).inverse();
        let aside = by * turns;
        Self {
            goes: [first + aside * by.transpose(), aside * -1.0],
            turns: [aside.transpose() * -1.0, turns],
        }
    }

    fn times(&self, other: &Self) -> Self {
        let column = |at: usize| {
            let own = |rows: &[DMat3; 2]| rows.get(at).copied().unwrap_or(DMat3::ZERO);
            *self
                * Both {
                    goes: own(&other.goes),
                    turns: own(&other.turns),
                }
        };
        let (one, two) = (column(0), column(1));
        Self {
            goes: [one.goes, two.goes],
            turns: [one.turns, two.turns],
        }
    }
}

impl Add for Six {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let sum = |[a, b]: [DMat3; 2], [c, d]: [DMat3; 2]| [a + c, b + d];
        Self {
            goes: sum(self.goes, other.goes),
            turns: sum(self.turns, other.turns),
        }
    }
}

impl<T> Mul<Both<T>> for Six
where
    T: Copy + Add<Output = T>,
    DMat3: Mul<T, Output = T>,
{
    type Output = Both<T>;

    fn mul(self, of: Both<T>) -> Both<T> {
        let ([a, b], [c, d]) = (self.goes, self.turns);
        Both {
            goes: a * of.goes + b * of.turns,
            turns: c * of.goes + d * of.turns,
        }
    }
}

struct Row {
    inverse: Six,
    next: Six,
    back: Six,
}

/// What a row of places resists, each of them tied to the next, ready to be asked how it gives.
#[derive(Default)]
pub struct Chain(Vec<Row>);

impl Chain {
    /// From what each place resists by itself, and what ties it to the next one.
    pub fn new(each: impl Iterator<Item = (Six, Six)>) -> Self {
        let mut rows: Vec<Row> = Vec::new();
        let mut taken = Six::ZERO;
        for (own, tie) in each {
            let left = own.less(&taken);
            let inverse = left.inverse();
            let next = inverse.times(&tie);
            let back = next.flipped();
            taken = back.times(&tie);
            rows.push(Row {
                inverse,
                next,
                back,
            });
        }
        Self(rows)
    }

    /// Turns what pushes on each place into how each goes for it.
    pub fn solve<T>(&self, pushes: &mut [Both<T>], none: Both<T>)
    where
        T: Copy + Add<Output = T> + Sub<Output = T>,
        Six: Mul<Both<T>, Output = Both<T>>,
    {
        let mut before = none;
        for (own, row) in pushes.iter_mut().zip(&self.0) {
            *own = *own - before;
            before = row.back * *own;
        }
        let mut after = none;
        for (own, row) in pushes.iter_mut().zip(&self.0).rev() {
            *own = row.inverse * *own - row.next * after;
            after = *own;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Both, Chain, NONE, Six};
    use glam::{DMat3, DVec3};

    #[test]
    fn what_a_chain_gives_is_what_it_was_pushed_with() {
        let own = |i: f64| {
            let half = Six {
                goes: [
                    DMat3::from_diagonal(DVec3::new(5.0, 6.0 + i, 7.0)),
                    DMat3::from_rotation_x(0.3 * i),
                ],
                turns: [
                    DMat3::from_rotation_x(-0.3 * i),
                    DMat3::from_diagonal(DVec3::new(9.0, 8.0, 7.0 + i)),
                ],
            };
            half + Six::ONE
        };
        let tie = Six {
            goes: [
                DMat3::from_rotation_y(0.4),
                DMat3::from_rotation_z(1.0) * 0.5,
            ],
            turns: [DMat3::ZERO, DMat3::from_rotation_z(-0.7)],
        };
        let rows = [0.0, 1.0, 2.0, 3.0].map(|i| (own(i), tie));
        let chain = Chain::new(rows.into_iter());
        let pushes = [0.0, 1.0, 2.0, 3.0].map(|i| Both {
            goes: DVec3::new(i, 1.0, -2.0),
            turns: DVec3::new(0.5, -i, 1.0),
        });
        let mut gives = pushes;
        chain.solve(&mut gives, NONE);
        for (at, push) in pushes.iter().enumerate() {
            let mut sum = rows[at].0 * gives[at];
            if at > 0 {
                sum = sum + tie.flipped() * gives[at - 1];
            }
            if at < 3 {
                sum = sum + tie * gives[at + 1];
            }
            let off = sum - *push;
            assert!(off.goes.length() + off.turns.length() < 1e-9, "{off:?}");
        }
    }
}
