use super::{Coat, FULL_PIXELS, GONE_PIXELS, LONGEST, MAX_FIBRES, Root, float, part, thinned};

#[kani::proof]
fn a_coat_is_usable_after_sanitizing_for_every_input() {
    let coat = Coat {
        length: kani::any(),
        width: kani::any(),
        curl: kani::any(),
        lean: kani::any(),
        wool: kani::any(),
        density: kani::any(),
        seed: kani::any(),
    }
    .sanitized();
    for size in [coat.length, coat.width, coat.wool] {
        assert!((0.0..=LONGEST).contains(&size));
    }
    for share in [coat.curl, coat.lean] {
        assert!((0.0..=1.0).contains(&share));
    }
    assert!(coat.density.is_finite() && coat.density >= 0.0);
}

#[kani::proof]
fn a_root_stays_on_its_triangle() {
    let root = Root {
        corners: kani::any(),
        share: kani::any(),
        colour: kani::any(),
        length: kani::any(),
        widest: kani::any(),
        number: kani::any(),
    };
    let Some(clean) = root.sanitized() else {
        assert!(!root.length.is_finite() || root.length <= 0.0);
        return;
    };
    let [u, v] = clean.share;
    assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
    assert!(u + v <= 1.0);
    assert!(clean.length > 0.0 && clean.length <= 1.0);
    assert!(clean.widest.is_finite() && clean.widest >= 0.0);
    assert!(clean.corners == root.corners && clean.number == root.number);
}

#[kani::proof]
fn a_scattered_part_is_below_one() {
    let at: u32 = kani::any();
    assert!((0.0..1.0).contains(&part(at)));
}

#[kani::proof]
fn a_fibre_count_as_a_float_is_exact() {
    let count: u32 = kani::any();
    kani::assume(count <= MAX_FIBRES);
    assert!(f64::from(float(count)) == f64::from(count));
}

#[kani::proof]
fn thinning_never_adds_a_fibre() {
    let total: u32 = kani::any();
    kani::assume(total <= MAX_FIBRES);
    let pixels: f32 = kani::any();
    let kept = thinned(total, pixels);
    assert!(kept <= total);
    if pixels.is_nan() || pixels <= GONE_PIXELS {
        assert!(kept == 0);
    }
    if pixels >= FULL_PIXELS {
        assert!(kept == total);
    }
}
