use super::{blend, noise, ramp, rand, tone};

fn any_share() -> f32 {
    let n: u8 = kani::any();
    kani::assume(n <= 16);
    f32::from(n) * 0.0625
}

#[kani::proof]
fn a_scattered_number_is_a_share() {
    assert!((0.0..=1.0).contains(&rand(kani::any())));
}

#[kani::proof]
fn a_ramp_rises_from_none_to_all() {
    let (one, other) = (any_share(), any_share());
    kani::assume(one <= other);
    let (low, high) = (ramp(0.25, 0.75, one), ramp(0.25, 0.75, other));
    assert!(0.0 <= low && low <= high && high <= 1.0);
    assert!(one > 0.25 || low == 0.0);
    assert!(other < 0.75 || high == 1.0);
}

#[kani::proof]
#[kani::unwind(6)]
fn a_blend_lies_between_its_two_colours_and_ends_at_each() {
    let (from, to): (u8, u8) = (kani::any(), kani::any());
    let share: f32 = kani::any();
    kani::assume(!share.is_nan());
    let own = blend(u32::from(from) << 8, u32::from(to) << 8, share);
    let [none, nor, own, neither] = own.to_be_bytes();
    assert!(none == 0 && nor == 0 && neither == 0);
    assert!((from.min(to)..=from.max(to)).contains(&own));
    assert!(share > 0.0 || own == from);
    assert!(share < 1.0 || own == to);
}

fn any_chance(_bits: u32) -> f32 {
    any_share()
}

fn any_rise(_from: f32, _to: f32, _at: f32) -> f32 {
    any_share()
}

#[kani::proof]
#[kani::stub(super::rand, any_chance)]
#[kani::stub(super::ramp, any_rise)]
fn noise_stays_within_half_of_nothing() {
    let own = noise(kani::any::<i8>().into(), kani::any::<i8>().into());
    assert!((-0.5..=0.5).contains(&own));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_piece_is_the_colour_of_the_rest_where_nothing_sets_it_apart() {
    let tint: u32 = kani::any();
    assert!(tone(tint, kani::any(), 0.0) == tint);
}
