use super::face::{Ball, whole};
use glam::{Mat4, Vec4};
use std::iter::once;
use std::ops::Range;

const JOINED: u32 = 8;
const WORD: u32 = 64;

/// Four balls side by side, a lane each, so that one test tells of all four.
#[derive(Clone, Copy, Debug)]
pub struct Four {
    pub x: Vec4,
    pub y: Vec4,
    pub z: Vec4,
    pub radius: Vec4,
}

/// A yes or a no for each instance of a frame.
#[derive(Clone, Debug, Default)]
pub struct Bits {
    words: Vec<u64>,
    count: usize,
}

/// The runs of instances that each draw of a frame puts, in the order of the draws.
#[derive(Debug, Default)]
pub struct Runs {
    all: Vec<Range<u32>>,
    ends: Vec<usize>,
}

impl Four {
    fn of(balls: &[Ball]) -> Self {
        let lane = |ball: &Ball| ball.centre.extend(ball.radius);
        let lanes = if let [a, b, c, d] = balls {
            [a, b, c, d].map(lane)
        } else {
            [0, 1, 2, 3].map(|at| balls.get(at).map_or(Vec4::ZERO, lane))
        };
        let [a, b, c, d] = lanes;
        let turned = Mat4::from_cols(a, b, c, d).transpose();
        Self {
            x: turned.x_axis,
            y: turned.y_axis,
            z: turned.z_axis,
            radius: turned.w_axis,
        }
    }
}

/// Asks `tells` of every ball, the `nth` four at a time, `N` questions at once: an answer's lowest bit is the first ball's.
pub fn swept<const N: usize>(
    balls: &[Ball],
    tells: impl Fn(usize, &Four) -> [u32; N],
) -> [Bits; N] {
    let mut told = [(); N].map(|()| Bits {
        words: Vec::with_capacity(balls.len().div_ceil(64)),
        count: balls.len(),
    });
    for (block, first) in balls.chunks(64).zip((0..).step_by(16)) {
        let mut words = [0; N];
        for (four, at) in block.chunks(4).zip(0_u8..) {
            let bits = tells(first + usize::from(at), &Four::of(four));
            for (word, bits) in words.iter_mut().zip(bits) {
                *word |= u64::from(bits) << (at * 4);
            }
        }
        for (own, word) in told.iter_mut().zip(words) {
            own.words.push(word);
        }
    }
    told
}

impl Bits {
    /// The answers for the `nth` four.
    pub fn four(&self, nth: usize) -> u32 {
        let word = self.words.get(nth / 16).copied().unwrap_or(0);
        let [low, ..] = (word >> (nth % 16 * 4)).to_le_bytes();
        u32::from(low & 0b1111)
    }

    fn from(&self, at: u32, count: u32) -> u64 {
        let word = usize::try_from(at / WORD).ok();
        let word = word.and_then(|word| self.words.get(word)).copied();
        word.unwrap_or(0) >> (at % WORD) & (u64::MAX >> (WORD - count))
    }

    /// Adds to `into` the runs of `instances` that are a yes; a short gap is put into a run rather than split it.
    pub fn runs(&self, instances: Range<u32>, into: &mut Vec<Range<u32>>) {
        if whole(&instances).end > self.count {
            return;
        }
        let Range { start: mut at, end } = instances;
        let mut open: Option<Range<u32>> = None;
        while at < end {
            let count = (WORD - at % WORD).min(end - at);
            let mut word = self.from(at, count);
            let mut start = at;
            while word != 0 {
                let gap = word.trailing_zeros();
                word >>= gap;
                start += gap;
                let long = word.trailing_ones();
                word = word.checked_shr(long).unwrap_or(0);
                match &mut open {
                    Some(run) if start - run.end <= JOINED => run.end = start + long,
                    _ => into.extend(open.replace(start..start + long)),
                }
                start += long;
            }
            at += count;
        }
        into.extend(open);
    }
}

impl Runs {
    /// The runs of each draw's share of the instances.
    pub fn of(bits: &Bits, draws: impl Iterator<Item = Range<u32>>) -> Self {
        let mut made = Self::default();
        for instances in draws {
            bits.runs(instances, &mut made.all);
            made.ends.push(made.all.len());
        }
        made
    }

    pub fn iter(&self) -> impl Iterator<Item = &[Range<u32>]> {
        let starts = once(&0).chain(&self.ends);
        let each = starts.zip(&self.ends);
        each.map(|(start, end)| self.all.get(*start..*end).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests;
