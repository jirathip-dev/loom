use super::seen_at;

fn seen(samples: u32, moments: u32) -> Vec<u64> {
    let each = 0..samples;
    each.map(|sample| seen_at(sample, samples, moments))
        .collect()
}

#[test]
fn samples_are_spread_evenly_about_the_middle_of_the_shutter() {
    assert_eq!(seen(1, 16), [8]);
    assert_eq!(seen(2, 16), [4, 11]);
    assert_eq!(seen(3, 16), [2, 8, 13]);
    for moments in 1..=17 {
        for samples in 1..=40 {
            let seen = seen(samples, moments);
            assert!(seen.is_sorted() && seen.iter().all(|at| *at < moments.into()));
            let twice: u64 = seen.iter().map(|at| 2 * at).sum();
            let middle = u64::from(samples) * u64::from(moments - 1);
            assert!(
                twice.abs_diff(middle) <= 1,
                "{samples} samples of {moments} moments: {seen:?}"
            );
        }
    }
}

#[test]
fn moments_share_the_samples_in_order_when_there_are_enough() {
    let wanted: Vec<u64> = (0..16).flat_map(|nth| [nth; 20]).collect();
    assert_eq!(seen(320, 16), wanted);
    assert_eq!(seen(4, 1), [0; 4]);
}
