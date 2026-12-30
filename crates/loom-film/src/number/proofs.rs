use super::{byte, sample, signed, whole};

#[kani::proof]
fn a_whole_number_is_the_nearest_and_never_less_than_none() {
    let value: f32 = kani::any();
    let own = whole(value);
    if value.is_nan() || value < 0.5 {
        assert!(own == 0);
    } else if value < 8_388_608.0 {
        assert!((f64::from(own) - f64::from(value)).abs() <= 0.5);
    }
}

#[kani::proof]
fn a_brighter_light_is_never_a_darker_byte() {
    let (one, other): (f32, f32) = (kani::any(), kani::any());
    kani::assume(one <= other);
    assert!(byte(one) <= byte(other));
    assert!(byte(f32::NAN) == 0 && (other < 254.5 || byte(other) == u8::MAX));
}

#[kani::proof]
fn a_later_second_is_never_an_earlier_sample() {
    let (one, other): (f64, f64) = (kani::any(), kani::any());
    kani::assume(one <= other);
    assert!(sample(one) <= sample(other));
    assert!(signed(one) <= signed(other));
    assert!(one >= 0.5 || sample(one) == 0);
}
