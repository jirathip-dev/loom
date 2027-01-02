use crate::number;

/// A whole number of `N` times 64 bits, in two's complement; what does not fit is cut off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wide<const N: usize>([u64; N]);

#[inline]
fn double(a: u64, b: u64) -> [u64; 2] {
    if cfg!(target_arch = "wasm32") {
        double_by_parts(a, b)
    } else {
        number::halves(u128::from(a) * u128::from(b))
    }
}

#[inline]
fn double_by_parts(a: u64, b: u64) -> [u64; 2] {
    let halves = |n: u64| [n & 0xffff_ffff, n >> 32];
    let ([a_low, a_high], [b_low, b_high]) = (halves(a), halves(b));
    let ([left, left_over], [right, right_over]) = (halves(a_high * b_low), halves(a_low * b_high));
    let middle = ((a_low * b_low) >> 32) + left + right;
    [
        a.wrapping_mul(b),
        a_high * b_high + left_over + right_over + (middle >> 32),
    ]
}

fn add(a: u64, b: u64) -> [u64; 2] {
    let (sum, over) = a.overflowing_add(b);
    [sum, u64::from(over)]
}

impl<const N: usize> Wide<N> {
    pub const ZERO: Self = Self([0; N]);

    pub fn new(n: i128) -> Self {
        Self::filled(n < 0, number::halves(n.cast_unsigned()))
    }

    fn filled(below: bool, low: impl IntoIterator<Item = u64>) -> Self {
        let mut limbs = [if below { u64::MAX } else { 0 }; N];
        for (limb, part) in limbs.iter_mut().zip(low) {
            *limb = part;
        }
        Self(limbs)
    }

    pub fn widen<const M: usize>(self) -> Wide<M> {
        Wide::filled(self.sign() < 0, self.0)
    }

    pub fn sign(self) -> i32 {
        if self.0.last().is_some_and(|top| top.cast_signed() < 0) {
            -1
        } else {
            i32::from(self != Self::ZERO)
        }
    }

    pub fn plus(self, other: Self) -> Self {
        let mut limbs = self.0;
        let mut carry = 0;
        for (limb, more) in limbs.iter_mut().zip(other.0) {
            let [sum, over] = add(*limb, more);
            let [sum, again] = add(sum, carry);
            *limb = sum;
            carry = over + again;
        }
        Self(limbs)
    }

    pub fn negated(self) -> Self {
        Self(self.0.map(|limb| !limb)).plus(Self::new(1))
    }

    pub fn minus(self, other: Self) -> Self {
        self.plus(other.negated())
    }

    pub fn times(self, other: Self) -> Self {
        let mut limbs = [0; N];
        for (shift, &a) in self.0.iter().enumerate().filter(|(_, limb)| **limb != 0) {
            let mut carry = 0;
            for (limb, &b) in limbs.iter_mut().skip(shift).zip(&other.0) {
                let [low, high] = double(a, b);
                let [low, over] = add(low, *limb);
                let [low, again] = add(low, carry);
                *limb = low;
                carry = high.wrapping_add(over).wrapping_add(again);
            }
        }
        Self(limbs)
    }

    /// The nearest `f64`, to within two units in its last place.
    pub fn float(self) -> f64 {
        let below = self.sign().is_negative();
        let size = if below { self.negated() } else { self };
        let Some(top) = size.0.iter().rposition(|&limb| limb != 0) else {
            return 0.0;
        };
        let limb = |down: usize| {
            top.checked_sub(down)
                .and_then(|at| size.0.get(at))
                .copied()
                .unwrap_or(0)
        };
        let shift = limb(0).leading_zeros();
        let head = (u128::from(limb(0)) << 64) + u128::from(limb(1));
        let [_, high] = number::halves(head << shift).map(number::float_unsigned);
        let power = 1023 - u64::from(shift) + 64 * u64::from(number::count(top));
        let value = high * f64::from_bits(power << 52);
        if below { -value } else { value }
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
