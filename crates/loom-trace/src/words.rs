#[cfg(kani)]
mod proofs;

use crate::PaintError;

pub(crate) fn ints(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_ne_bytes()).collect()
}

pub(crate) fn floats<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
    let numbers = rows.iter().flatten();
    numbers.flat_map(|n| n.to_ne_bytes()).collect()
}

pub(crate) fn four([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
    [x, y, z, w]
}

pub(crate) fn packed(way: [f32; 3]) -> f32 {
    let part = |n: f32| (n.clamp(-1.0, 1.0).max(-1.0) * 127.0).round() + 128.0;
    way.into_iter()
        .rev()
        .fold(0.0, |all, n| all * 256.0 + part(n))
}

pub(crate) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

pub(crate) fn unit(a: [f32; 3]) -> [f32; 3] {
    let long = dot(a, a).sqrt().max(1e-12);
    a.map(|n| n / long)
}

pub(crate) fn count(of: usize) -> Result<u32, PaintError> {
    u32::try_from(of).map_err(|_| PaintError::TooBig(format!("{of} of one thing are too many")))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "counts here stay far below 2^24, where an f32 holds every whole number"
)]
pub(crate) fn real(count: u32) -> f32 {
    count as f32
}

#[cfg(test)]
mod tests;
