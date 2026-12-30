#[cfg(kani)]
mod proofs;

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a film's frames and sides are below 2^24, which an f32 holds exactly"
)]
pub const fn float(n: u32) -> f32 {
    n as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the cast saturates, and no number becomes 0"
)]
pub fn whole(value: f32) -> u32 {
    value.round() as u32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the cast saturates, and no number becomes 0"
)]
pub fn signed(value: f64) -> i64 {
    value.round() as i64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the cast rounds to the nearest f32"
)]
pub const fn nearest(value: f64) -> f32 {
    value as f32
}

pub fn sample(value: f64) -> u64 {
    u64::try_from(signed(value)).unwrap_or(0)
}

pub fn byte(value: f32) -> u8 {
    u8::try_from(whole(value)).unwrap_or(u8::MAX)
}

pub fn index(n: impl TryInto<usize>) -> usize {
    n.try_into().unwrap_or(usize::MAX)
}
