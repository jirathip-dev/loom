use super::{Wave, cycle, settle, share};

#[kani::proof]
fn an_envelope_stays_from_silent_to_full() {
    let (at, attack, hold, decay): (u32, u32, u32, u32) =
        (kani::any(), kani::any(), kani::any(), kani::any());
    let looped: bool = kani::any();
    let out = share(at, [attack, hold, decay], looped);
    assert!((0.0..=1.0).contains(&out));
    if at >= attack && (looped || at - attack <= hold) {
        assert!(out == 1.0);
    }
    if at == 0 && attack > 0 {
        assert!(out == 0.0);
    }
}

#[kani::proof]
fn a_filter_never_keeps_a_state_that_is_not_finite() {
    let state: f32 = kani::any();
    let kept = settle(state);
    assert!(kept.is_finite());
    assert!(kept == 0.0 || kept.is_normal());
    if state.is_finite() && state.abs() > 1e-15 {
        assert!(kept == state);
    }
}

fn phase() -> f32 {
    let at: f32 = kani::any();
    kani::assume((0.0..1.0).contains(&at));
    at
}

#[kani::proof]
fn a_triangle_wave_stays_in_range() {
    let out = cycle(Wave::Triangle, phase(), kani::any());
    assert!((-1.0..=1.0).contains(&out));
}

#[kani::proof]
fn a_sine_wave_stays_in_range() {
    let at = f32::from(kani::any::<u16>()) / 65_536.0;
    let out = cycle(Wave::Sine, at, kani::any());
    assert!((-1.000_1..=1.000_1).contains(&out));
}

#[kani::proof]
fn a_saw_wave_stays_in_range() {
    let at = f32::from(kani::any::<u8>()) / 256.0;
    let step = f32::from(kani::any::<u8>()) / 512.0;
    kani::assume(step <= super::TOP_TURNS);
    let out = cycle(Wave::Saw, at, step);
    assert!((-1.000_1..=1.000_1).contains(&out));
}
