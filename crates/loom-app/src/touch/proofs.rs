use super::{Duration, Felt, State, Touches, Vec2};

fn any_distance(_from: Vec2, _to: Vec2) -> f32 {
    let far = kani::any();
    kani::assume(far >= 0.0);
    far
}

fn no_gesture(_pairs: ([Vec2; 2], [Vec2; 2])) -> Vec<Felt> {
    Vec::new()
}

fn any_place() -> Vec2 {
    if kani::any() { Vec2::ZERO } else { Vec2::X }
}

fn from_every_state(count: u8, act: impl Fn(&mut Touches)) {
    let (from, since) = (Vec2::ZERO, Duration::ZERO);
    match kani::any::<u8>() {
        0 if count == 1 => keeps_in_turn(count, State::Waiting { from, since }, act),
        1 if count == 1 => keeps_in_turn(count, State::Held(from), act),
        _ => keeps_in_turn(count, State::Idle, act),
    }
}

fn keeps_in_turn(count: u8, state: State, act: impl Fn(&mut Touches)) {
    let mut touches = Touches::default();
    for id in 0..count {
        touches.fingers.push((u64::from(id), any_place()));
    }
    touches.state = state;
    let held = down(&touches);
    act(&mut touches);
    assert!(follows(&touches, held));
}

fn down(touches: &Touches) -> bool {
    matches!(touches.state, State::Held(_))
}

fn follows(touches: &Touches, mut held: bool) -> bool {
    for felt in &touches.due {
        if let Felt::Left(down, _) = felt {
            if *down == held {
                return false;
            }
            held = *down;
        }
    }
    held == down(touches) && (touches.fingers.len() == 1 || matches!(touches.state, State::Idle))
}

fn land(id: u64) -> impl Fn(&mut Touches) {
    move |touches| touches.land(id, any_place(), Duration::ZERO)
}

#[kani::proof]
#[kani::unwind(6)]
fn the_first_finger_to_land_keeps_a_press_and_its_release_in_turn() {
    from_every_state(0, land(0));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_second_finger_to_land_keeps_a_press_and_its_release_in_turn() {
    from_every_state(1, land(1));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_finger_that_lands_again_keeps_a_press_and_its_release_in_turn() {
    from_every_state(1, land(0));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_third_finger_to_land_keeps_a_press_and_its_release_in_turn() {
    from_every_state(2, land(2));
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(glam::Vec2::distance, any_distance)]
#[kani::stub(super::both, no_gesture)]
fn a_finger_that_moves_keeps_a_press_and_its_release_in_turn() {
    let slide = |id| move |touches: &mut Touches| touches.slide(id, any_place(), 1.0);
    match kani::any::<u8>() {
        0 => from_every_state(0, slide(0)),
        1 => from_every_state(1, slide(0)),
        2 => from_every_state(1, slide(1)),
        3 => from_every_state(2, slide(0)),
        _ => from_every_state(2, slide(1)),
    }
}

fn lift(id: u64) -> impl Fn(&mut Touches) {
    move |touches| {
        if kani::any() {
            touches.lift(id, true);
        } else {
            touches.lift(id, false);
        }
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn the_only_finger_to_lift_or_be_lost_keeps_a_press_and_its_release_in_turn() {
    from_every_state(1, lift(0));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_finger_that_is_not_there_keeps_a_press_and_its_release_in_turn() {
    from_every_state(1, lift(1));
}

#[kani::proof]
#[kani::unwind(6)]
fn the_first_of_two_fingers_to_lift_keeps_a_press_and_its_release_in_turn() {
    from_every_state(2, lift(0));
}

#[kani::proof]
#[kani::unwind(6)]
fn the_second_of_two_fingers_to_lift_keeps_a_press_and_its_release_in_turn() {
    from_every_state(2, lift(1));
}

#[kani::proof]
#[kani::unwind(6)]
fn a_finger_that_waits_is_a_press_in_time() {
    let wait = |touches: &mut Touches| {
        touches.wait(Duration::from_millis(kani::any::<u16>().into()));
    };
    match kani::any::<u8>() {
        0 => from_every_state(0, wait),
        1 => from_every_state(1, wait),
        _ => from_every_state(2, wait),
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn letting_go_releases_just_what_was_down() {
    let let_go = |touches: &mut Touches| {
        let held = down(touches);
        let told = touches.let_go();
        assert!(matches!(told, Some(Felt::Left(false, _))) == held);
        assert!(held || told.is_none());
        assert!(touches.fingers.is_empty() && !down(touches));
        touches.due.extend(told);
    };
    match kani::any::<u8>() {
        0 => from_every_state(0, let_go),
        1 => from_every_state(1, let_go),
        _ => from_every_state(2, let_go),
    }
}
