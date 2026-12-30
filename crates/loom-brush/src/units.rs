#[cfg(kani)]
mod proofs;

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "The renderer accepts f32 pixels and world coordinates. Only presentation loses precision."
)]
/// A number as the renderer takes it.
pub fn scalar(value: impl Into<f64>) -> f32 {
    value.into() as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "A const cannot call `Into`, and callers count far below the 24 bits an f32 holds."
)]
#[must_use]
/// A count as the renderer takes it, in a constant too.
pub const fn whole(count: u32) -> f32 {
    count as f32
}

/// A place in a list as a number, up to 65535.
#[must_use]
pub fn slot(index: usize) -> f32 {
    f32::from(u16::try_from(index).unwrap_or(u16::MAX))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "The caller rounds or floors a scene coordinate, and the float-to-int cast saturates outliers."
)]
#[must_use]
/// The whole part of a coordinate.
pub fn sample(coordinate: f32) -> i32 {
    coordinate as i32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "GPU colour channels are unsigned bytes. Clamp before discarding the fractional part."
)]
#[must_use]
/// A colour channel as a byte.
pub fn channel(value: f32) -> u8 {
    value.clamp(0.0, 255.0) as u8
}

#[expect(
    clippy::expect_used,
    reason = "All procedural meshes have fixed subdivision counts and fit the renderer's 32-bit index buffer."
)]
pub(crate) fn vertex_index(index: usize) -> u32 {
    u32::try_from(index).expect("mesh exceeds the GPU index range")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_becomes_the_nearest_the_renderer_takes() {
        assert_eq!([scalar(-3), scalar(2.5)], [-3., 2.5]);
        assert_eq!([0, 1, 70_000].map(whole), [0., 1., 70_000.]);
        assert_eq!([0, 7, 65_535, 65_536].map(slot), [0., 7., 65_535., 65_535.]);
        assert_eq!([-1.9, 0.9, 7., 1e12].map(sample), [-1, 0, 7, i32::MAX]);
        assert_eq!([-1., 0.9, 254.9, 300.].map(channel), [0, 0, 254, 255]);
        assert_eq!(vertex_index(70_000), 70_000);
    }
}
