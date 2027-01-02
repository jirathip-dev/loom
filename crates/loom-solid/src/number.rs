#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "rounds to the nearest f64"
)]
pub const fn float(n: i64) -> f64 {
    n as f64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "rounds to the nearest f64"
)]
pub const fn float_unsigned(n: u64) -> f64 {
    n as f64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "rounds to the nearest f64"
)]
pub const fn float_long(n: i128) -> f64 {
    n as f64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "rounds to the nearest f32"
)]
pub const fn nearest(value: f64) -> f32 {
    value as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the cast saturates, and no number becomes 0"
)]
pub const fn whole(value: f64) -> i32 {
    value.round() as i32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "as above"
)]
pub const fn rounded_long(value: f64) -> i64 {
    value.round() as i64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "each half is asked for by itself"
)]
pub const fn halves(n: u128) -> [u64; 2] {
    [n as u64, (n >> 64) as u64]
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the caller's number is a part of a normal"
)]
pub const fn narrow(n: i128) -> i64 {
    n as i64
}

/// A count of things in memory, each of which takes more than one byte.
pub fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub fn index(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}
