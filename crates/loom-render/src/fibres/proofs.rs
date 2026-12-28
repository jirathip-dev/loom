use super::{Fibres, LONGEST, MOST_FINER, Worn};
use crate::Coat;
use glam::Vec3;

#[kani::proof]
fn fibres_are_usable_after_sanitizing_for_every_input() {
    let own = Fibres {
        coat: Coat::default(),
        tuft: kani::any(),
        clump: kani::any(),
        mottle: kani::any(),
        strays: kani::any(),
        loose: kani::any(),
        under: kani::any(),
        short: kani::any(),
        pale: kani::any(),
        tip: kani::any(),
        stiff: kani::any(),
        droop: kani::any(),
        thread: kani::any(),
        rises: kani::any(),
        thick: kani::any(),
        finer: kani::any(),
        bundle: kani::any(),
        turn: kani::any(),
        waves: kani::any(),
        open: kani::any(),
    }
    .sanitized();
    for share in [
        own.clump, own.mottle, own.strays, own.loose, own.under, own.short, own.stiff, own.droop,
        own.bundle, own.waves,
    ] {
        assert!((0.0..=1.0).contains(&share));
    }
    for size in [own.tuft, own.thick, own.open] {
        assert!((0.0..=LONGEST).contains(&size));
    }
    for part in own.pale.into_iter().chain(own.tip) {
        assert!((0.0..=8.0).contains(&part));
    }
    assert!(own.rises >= 0.0 && own.turn >= 0.0);
    assert!((1.0..=MOST_FINER).contains(&own.finer));
    assert!(own.thread.is_none_or(f32::is_finite));
}

#[kani::proof]
fn a_worn_place_is_a_number_after_sanitizing_for_every_input() {
    let own = Worn {
        at: Vec3::new(kani::any(), kani::any(), kani::any()),
        radius: kani::any(),
        pressed: kani::any(),
        wet: kani::any(),
    }
    .sanitized();
    assert!(own.at.is_finite() && own.radius.is_finite() && own.radius >= 0.0);
    assert!((0.0..=1.0).contains(&own.pressed) && (0.0..=1.0).contains(&own.wet));
}
