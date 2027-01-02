use super::Wide;

#[kani::proof]
fn sums_and_signs_of_wide_numbers_are_those_of_i128() {
    let (a, b): (i128, i128) = (kani::any(), kani::any());
    let (wide_a, wide_b) = (Wide::<2>::new(a), Wide::<2>::new(b));
    assert!(wide_a.plus(wide_b) == Wide::new(a.wrapping_add(b)));
    assert!(wide_a.minus(wide_b) == Wide::new(a.wrapping_sub(b)));
    assert!(wide_a.negated() == Wide::new(a.wrapping_neg()));
    assert!(i128::from(wide_a.sign()) == a.signum());
}

#[kani::proof]
fn a_sum_that_outgrows_i128_keeps_its_sign_in_a_wider_number() {
    let (a, b): (i128, i128) = (kani::any(), kani::any());
    let sum = Wide::<2>::new(a).widen::<4>().plus(Wide::new(b));
    let want = match a.checked_add(b) {
        Some(sum) => sum.signum(),
        None => a.signum(),
    };
    assert!(i128::from(sum.sign()) == want);
}
