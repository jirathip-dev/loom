use super::{Laid, Title};

#[kani::proof]
#[kani::unwind(10)]
fn a_title_has_the_pixels_its_size_says() {
    let long: usize = kani::any();
    kani::assume(long <= 9);
    let size = (kani::any(), kani::any());
    let count = u64::from(size.0) * u64::from(size.1);
    let fits = count > 0 && count.checked_mul(4) == u64::try_from(long).ok();
    assert!(Title::new(size, vec![0; long]).is_some() == fits);
}

#[kani::proof]
#[kani::stub(crate::soft, any_share)]
fn a_title_shows_only_from_its_first_second_until_its_last() {
    let laid = Laid {
        title: kani::any(),
        left: 0,
        top: 0,
        wide: 1,
        film: 1,
        texels: Vec::new(),
    };
    let [from, until, fade] = laid.title;
    let secs: f64 = kani::any();
    kani::assume(secs.is_finite() && fade.is_finite());
    let strength = laid.strength(secs);
    assert!((0.0..=1.0).contains(&strength));
    assert!(strength == 0.0 || (from <= secs && secs < until));
}

fn any_share(_gone: f32) -> f32 {
    let share = kani::any();
    kani::assume((0.0..=1.0).contains(&share));
    share
}
