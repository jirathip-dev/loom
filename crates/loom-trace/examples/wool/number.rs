#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "counts here stay far below 2^24, where an f32 holds every whole number"
)]
pub(crate) fn real(count: u32) -> f32 {
    count as f32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the callers round first, and `as` saturates"
)]
pub(crate) fn whole(x: f32) -> i32 {
    x as i32
}

pub(crate) fn percent(share: Option<f64>) -> String {
    share.map_or_else(
        || "unknown".to_owned(),
        |share| format!("{:.2} %", 100.0 * share),
    )
}

pub(crate) fn byte(share: f32) -> u8 {
    u8::try_from(whole((share.clamp(0.0, 1.0) * 255.0).round())).unwrap_or(u8::MAX)
}
