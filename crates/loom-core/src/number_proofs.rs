use crate::positive_or;

#[kani::proof]
fn a_number_that_must_be_positive_is_and_a_good_one_is_kept() {
    let (value, other): (f32, f32) = (kani::any(), kani::any());
    kani::assume(other.is_finite() && other >= 0.0);
    let kept = positive_or(value, other);
    assert!(kept.is_finite() && kept >= 0.0);
    assert!(kept == value || kept == other);
    assert!(!(value.is_finite() && value > 0.0) || kept == value);
}
