use super::{Moment, Shutter};

fn any_second() -> f32 {
    f32::from(kani::any::<u16>()) * 0.015_625
}

fn stays_in_its_shot(scenes: u16) {
    let now = Moment {
        shot: 0,
        frame: 7,
        at: any_second(),
        secs: any_second(),
        film: 0.0,
        aspect: 1.0,
    };
    kani::assume(now.at <= now.secs);
    let open = kani::any();
    let mut count = 0;
    for seen in (Shutter { open, scenes }).moments(now, 1.0 / 24.0) {
        assert!((0.0..=now.secs).contains(&seen.at));
        assert!(seen.frame == now.frame && seen.shot == now.shot);
        count += 1;
    }
    assert!(count == scenes.max(1));
}

#[kani::proof]
#[kani::unwind(4)]
fn an_open_shutter_never_sees_out_of_its_shot() {
    match kani::any::<u8>() {
        0 => stays_in_its_shot(0),
        1 => stays_in_its_shot(1),
        _ => stays_in_its_shot(2),
    }
}
