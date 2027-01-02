use proptest::prelude::*;

use super::{Wide, double_by_parts};

fn any_size() -> impl Strategy<Value = i128> {
    (any::<i128>(), 0..127_u32, -2..=2_i128).prop_map(|(n, shift, near)| {
        if n % 3 == 0 {
            (1_i128 << shift) + near
        } else {
            n >> shift
        }
    })
}

proptest! {
    #[test]
    fn prop_a_product_made_from_parts_is_the_same(a in any_size(), b in any_size()) {
        let [a, b] = [a, b].map(|n| crate::number::halves(n.cast_unsigned())[0]);
        prop_assert_eq!(double_by_parts(a, b), crate::number::halves(u128::from(a) * u128::from(b)));
    }

    #[test]
    fn prop_sums_signs_and_products_of_wide_numbers_are_those_of_i128(a in any_size(), b in any_size()) {
        let (wide_a, wide_b) = (Wide::<4>::new(a), Wide::<4>::new(b));
        prop_assert_eq!(wide_a.sign(), i32::try_from(a.signum()).unwrap());
        prop_assert_eq!(wide_a.times(wide_b), wide_b.times(wide_a));
        prop_assert_eq!(wide_a.widen::<9>().times(wide_b.widen()), wide_a.times(wide_b).widen::<9>());
        if let Some(sum) = a.checked_add(b) {
            prop_assert_eq!(wide_a.plus(wide_b), Wide::new(sum));
        }
        if let Some(rest) = a.checked_sub(b) {
            prop_assert_eq!(wide_a.minus(wide_b), Wide::new(rest));
        }
        if let Some(product) = a.checked_mul(b) {
            prop_assert_eq!(wide_a.times(wide_b), Wide::new(product));
        }
    }

    #[test]
    fn prop_products_of_wide_numbers_share_out_over_a_sum(a in any_size(), b in any_size(), c in any_size()) {
        let [a, b, c] = [a, b, c].map(Wide::<9>::new);
        prop_assert_eq!(a.times(b).times(c), a.times(b.times(c)));
        prop_assert_eq!(a.times(b.plus(c)), a.times(b).plus(a.times(c)));
    }

    #[test]
    fn prop_a_wide_number_is_near_its_float(a in any_size(), b in any_size()) {
        #[expect(clippy::as_conversions, clippy::cast_precision_loss, reason = "the float that the number is held against")]
        let (near_a, near_b) = (a as f64, b as f64);
        let want = near_a * near_b;
        prop_assert!((Wide::<4>::new(a).times(Wide::new(b)).float() - want).abs() <= want.abs() * 1e-15);
        let long = Wide::<9>::new(a).times(Wide::new(b)).times(Wide::new(b)).times(Wide::new(a));
        prop_assert!((long.float() - want * want).abs() <= want * want * 2e-15);
    }
}
