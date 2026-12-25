use crate::streams::{Stream, bits_to_unit, unit_below};
use crate::{Seed, StreamName};

#[kani::proof]
fn stream_unit_in_half_open_unit_interval() {
    let bits: u64 = kani::any();
    let value = bits_to_unit(bits);
    assert!(value.is_finite());
    assert!(value >= 0.0);
    assert!(value < 1.0);
}

#[kani::proof]
fn stream_below_zero_returns_zero() {
    let mut stream = Stream::new(Seed(kani::any()), StreamName("sim"));
    assert_eq!(stream.below(0), 0);
}

#[kani::proof]
fn chance_respects_its_probability_bounds() {
    let bits: u64 = kani::any();
    let p: f32 = kani::any();
    let q: f32 = kani::any();
    let unit = bits_to_unit(bits);
    let hit = unit_below(bits, p);
    if p <= 0.0 || p.is_nan() {
        assert!(!hit);
    }
    if p >= 1.0 {
        assert!(hit);
    }
    if hit && q >= p {
        assert!(unit < q);
    }
}
