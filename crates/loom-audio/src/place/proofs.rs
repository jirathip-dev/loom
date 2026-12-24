use super::{Heard, Listener, Place, kept, narrow};

#[kani::proof]
fn a_place_or_listener_is_valid_only_when_every_number_is_finite() {
    let place = Place {
        at: kani::any(),
        near: kani::any(),
        far: kani::any(),
    };
    let finite = place.at.iter().all(|v| v.is_finite());
    assert!(place.valid() == (finite && place.near.is_finite() && place.far.is_finite()));
    let listener = Listener {
        at: kani::any(),
        right: kani::any(),
    };
    let finite = listener.at.iter().all(|v| v.is_finite());
    assert!(listener.valid() == (finite && listener.right.iter().all(|v| v.is_finite())));
}

#[kani::proof]
fn a_sound_is_whole_within_near_and_silent_from_far_on() {
    let metres = || f64::from(kani::any::<u8>());
    let near = metres();
    let far = metres().max(near);
    let distance = f64::from(kani::any::<u16>()) * 0.125;
    let kept = kept(distance, near, far);
    assert!((0.0..=1.0).contains(&kept));
    if distance <= near {
        assert!(kept == 1.0);
    } else if distance >= far {
        assert!(kept == 0.0);
    }
}

#[kani::proof]
fn panning_a_full_sound_keeps_both_sides_in_range() {
    let pan = f32::from(kani::any::<i8>().max(-127)) / 127.0;
    let heard = Heard::panned(1.0, pan);
    assert!((0.0..=1.0).contains(&heard.left));
    assert!((0.0..=1.0).contains(&heard.right));
    assert!(pan < 1.0 || heard.left == 0.0);
    assert!(pan > -1.0 || heard.right == 0.0);
}

#[kani::proof]
fn a_sound_without_a_place_is_heard_alike_on_both_sides() {
    let heard = Listener::default().hears(None);
    assert!(heard.falloff == 1.0);
    assert!(heard.left == heard.right);
}

#[kani::proof]
fn narrowing_a_share_keeps_it_in_range() {
    let value: f64 = kani::any();
    kani::assume((-1.0..=1.0).contains(&value));
    assert!((-1.0..=1.0).contains(&narrow(value)));
}
