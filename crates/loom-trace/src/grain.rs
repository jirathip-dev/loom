#[cfg(kani)]
mod proofs;

use crate::PaintError;
use crate::take::Frame;
use std::ops::Range;

const LEAST: u32 = 32;
const REACH: usize = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Tally {
    pub grey: f64,
    pub spread: f64,
}

pub(crate) fn luma([r, g, b]: [f64; 3]) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sums {
    pub light: [f32; 3],
    pub front: [f32; 3],
    pub open: [f32; 3],
    pub cover: f32,
    pub colours: f32,
    pub parts: f32,
}

fn plus(mut light: [f64; 3], other: [f64; 3], by: f64) -> [f64; 3] {
    for (own, other) in light.iter_mut().zip(other) {
        *own += by * other;
    }
    light
}

pub(crate) fn tally(sums: &Sums, samples: u32) -> Tally {
    let n = f64::from(samples);
    let mean = |sum: f32| f64::from(sum) / n;
    let [light, front, open] = [sums.light, sums.front, sums.open].map(|own| own.map(mean));
    let [whole, things] = [plus(light, open, 1.0), plus(light, front, -1.0)];
    let square = |own: [f64; 3]| luma(own.map(|own| own * own));
    let grey = luma(whole);
    let cover = mean(sums.cover);
    let spreads = [
        mean(sums.colours) - square(whole),
        mean(sums.parts) - square(things) - square(front) - square(open),
        cover * (1.0 - cover) * grey * grey,
    ];
    let known = samples > 1 && grey.is_finite() && spreads.iter().all(|own| own.is_finite());
    let spread = spreads.into_iter().fold(0.0, f64::max) / (n - 1.0);
    Tally {
        grey: if grey.is_finite() { grey } else { 0.0 },
        spread: if known { spread } else { f64::INFINITY },
    }
}

pub(crate) fn rounds(ask: &Frame, moments: u32) -> impl Iterator<Item = Range<u32>> {
    let (most, stops) = (ask.samples, ask.grain > 0.0);
    let both = moments.max(1).saturating_mul(2);
    let mut from = 0_u32;
    std::iter::from_fn(move || {
        let wanted = LEAST.max(from.saturating_add(from / 2));
        let whole = wanted.checked_next_multiple_of(both);
        let to = whole.filter(|_| stops).unwrap_or(most).min(most);
        let round = from..to;
        from = to;
        (!round.is_empty()).then_some(round)
    })
}

pub(crate) fn sides(size: [u32; 2]) -> Result<[usize; 2], PaintError> {
    let [width, height] = size.map(usize::try_from);
    let big = |_| PaintError::TooBig(format!("{size:?} pixels"));
    Ok([width.map_err(big)?, height.map_err(big)?])
}

pub(crate) fn about(at: usize, end: usize, reach: usize) -> Range<usize> {
    at.saturating_sub(reach)..(at + reach + 1).min(end)
}

pub(crate) fn left(size: [u32; 2], seen: &[Tally]) -> Result<Vec<f64>, PaintError> {
    let [width, height] = sides(size)?;
    let total: f64 = seen.iter().map(|own| own.grey).sum();
    let cells: f64 = seen.iter().map(|_| 1.0).sum();
    let mean = total / cells;
    let near = |x, y| {
        let rows = about(y, height, REACH);
        let pixels = rows.flat_map(move |y| about(x, width, REACH).map(move |x| y * width + x));
        let (mut grey, mut spread, mut many) = (0.0, 0.0, 0.0);
        for own in pixels.filter_map(|at| seen.get(at)) {
            grey += own.grey;
            spread += own.spread;
            many += 1.0;
        }
        (grey / many, spread / many)
    };
    let grain = |(at, own): (usize, &Tally)| {
        let (light, spread) = near(at % width, at / width);
        let error = own.spread.max(spread).sqrt();
        if error > 0.0 {
            error / light.max((light * mean).sqrt())
        } else {
            0.0
        }
    };
    Ok(seen.iter().enumerate().map(grain).collect())
}

#[cfg(test)]
mod tests;
