use loom_app::{
    Actions, Axis, Bind, Binds, Input, KeyCode, MouseButton, PadAxis, PadButton, Source,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    Jump,
    Steer,
    Look,
}

fn bind(from: Source) -> Bind {
    Bind { from, scale: 1.0 }
}

fn actions() -> Actions<Act> {
    Actions::new(Binds(vec![
        (Act::Jump, bind(Source::Key(KeyCode::Space))),
        (Act::Jump, bind(Source::Mouse(MouseButton::Left))),
        (Act::Jump, bind(Source::Pad(PadButton::South))),
        (Act::Steer, bind(Source::Stick(PadAxis::LeftX))),
        (
            Act::Look,
            Bind {
                from: Source::Drag(MouseButton::Right, Axis::X),
                scale: 0.01,
            },
        ),
    ]))
}

fn jumps_once(down: Input, up: Input) {
    let mut actions = actions();
    actions.step();
    assert!(!actions.held(Act::Jump));
    actions.feed(down);
    actions.step();
    assert_eq!(actions.value(Act::Jump), 1.0);
    assert!(actions.pressed(Act::Jump));
    actions.step();
    assert!(actions.held(Act::Jump));
    assert!(!actions.pressed(Act::Jump));
    actions.feed(up);
    actions.step();
    assert!(!actions.held(Act::Jump));
}

#[test]
fn a_key_a_mouse_button_and_a_pad_button_drive_one_action() {
    jumps_once(
        Input::Key(KeyCode::Space, true),
        Input::Key(KeyCode::Space, false),
    );
    jumps_once(
        Input::Mouse(MouseButton::Left, true),
        Input::Mouse(MouseButton::Left, false),
    );
    jumps_once(
        Input::Pad(PadButton::South, 1.0),
        Input::Pad(PadButton::South, 0.0),
    );
}

#[test]
fn a_release_lets_go_of_the_keys_and_the_mouse_but_not_of_a_pad() {
    let mut actions = actions();
    actions.feed(Input::Key(KeyCode::Space, true));
    actions.feed(Input::Mouse(MouseButton::Right, true));
    actions.feed(Input::Stick(PadAxis::LeftX, 1.0));
    actions.step();
    assert!(actions.held(Act::Jump));
    actions.release();
    actions.feed(Input::Moved(50.0, 0.0));
    actions.step();
    assert!(!actions.held(Act::Jump) && !actions.held(Act::Look));
    assert_eq!(actions.value(Act::Steer), 1.0);
}

#[test]
fn sources_add_up_and_clamp_to_one() {
    let mut actions = actions();
    actions.feed(Input::Key(KeyCode::Space, true));
    actions.feed(Input::Pad(PadButton::South, 1.0));
    actions.step();
    assert_eq!(actions.value(Act::Jump), 1.0);
}

#[test]
fn a_stick_inside_its_dead_zone_is_zero() {
    let mut actions = actions();
    actions.feed(Input::Stick(PadAxis::LeftX, 0.1));
    actions.step();
    assert_eq!(actions.value(Act::Steer), 0.0);
    assert!(!actions.pressed(Act::Steer));
    actions.feed(Input::Stick(PadAxis::LeftX, -1.0));
    actions.step();
    assert_eq!(actions.value(Act::Steer), -1.0);
    assert!(actions.pressed(Act::Steer));
}

#[test]
fn a_drag_counts_only_while_its_button_is_held_and_only_for_its_frame() {
    let mut actions = actions();
    actions.feed(Input::Moved(50.0, 0.0));
    actions.step();
    assert_eq!(actions.value(Act::Look), 0.0);
    actions.feed(Input::Mouse(MouseButton::Right, true));
    actions.feed(Input::Moved(50.0, 7.0));
    actions.step();
    assert_eq!(actions.value(Act::Look), 0.5);
    actions.step();
    assert_eq!(actions.value(Act::Look), 0.0);
    actions.feed(Input::Mouse(MouseButton::Right, false));
    actions.feed(Input::Moved(80.0, 0.0));
    actions.feed(Input::Mouse(MouseButton::Right, true));
    actions.feed(Input::Moved(50.0, 0.0));
    actions.step();
    assert_eq!(actions.value(Act::Look), 0.5);
}

fn rests_after(source: Source, scale: f32, inputs: &[Input]) {
    let bind = Bind {
        from: source,
        scale,
    };
    let mut actions = Actions::new(Binds(vec![(0_u8, bind)]));
    for input in inputs {
        actions.feed(*input);
    }
    actions.step();
    assert_eq!(actions.value(0), 0.0, "{inputs:?}");
    assert!(!actions.held(0));
    assert!(!actions.pressed(0));
}

#[test]
fn a_nan_stick_leaves_the_action_at_rest() {
    let stick = Source::Stick(PadAxis::LeftX);
    rests_after(stick, 1.0, &[Input::Stick(PadAxis::LeftX, f32::NAN)]);
}

#[test]
fn an_infinite_wheel_on_a_zero_scale_leaves_the_action_at_rest() {
    for lines in [f32::INFINITY, f32::NEG_INFINITY] {
        rests_after(Source::Wheel, 0.0, &[Input::Wheel(lines)]);
    }
}

#[test]
fn opposite_infinite_wheels_leave_the_action_at_rest() {
    let turns = [Input::Wheel(f32::INFINITY), Input::Wheel(f32::NEG_INFINITY)];
    rests_after(Source::Wheel, 1.0, &turns);
}

#[test]
fn an_infinite_stick_is_a_full_push() {
    let mut actions = actions();
    actions.feed(Input::Stick(PadAxis::LeftX, f32::NEG_INFINITY));
    actions.step();
    assert_eq!(actions.value(Act::Steer), -1.0);
}

#[test]
fn a_nan_source_leaves_the_actions_other_sources_working() {
    let mut actions = actions();
    actions.feed(Input::Pad(PadButton::South, f32::NAN));
    actions.feed(Input::Key(KeyCode::Space, true));
    actions.step();
    assert_eq!(actions.value(Act::Jump), 1.0);
}

const EDGES: [f32; 13] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    -f32::MAX,
    f32::MIN_POSITIVE,
    0.0,
    -0.0,
    0.15,
    -0.2,
    0.6,
    1.0,
    -1.0,
];

const SOURCES: [Source; 6] = [
    Source::Key(KeyCode::Space),
    Source::Wheel,
    Source::Drag(MouseButton::Right, Axis::X),
    Source::Drag(MouseButton::Right, Axis::Y),
    Source::Pad(PadButton::South),
    Source::Stick(PadAxis::LeftX),
];

fn frame(a: f32, b: f32) -> [Input; 7] {
    [
        Input::Key(KeyCode::Space, a > 0.0),
        Input::Mouse(MouseButton::Right, true),
        Input::Wheel(a),
        Input::Wheel(b),
        Input::Moved(a, b),
        Input::Pad(PadButton::South, a),
        Input::Stick(PadAxis::LeftX, b),
    ]
}

fn read(source: Source, a: f32, b: f32) -> f32 {
    match source {
        Source::Key(_) => f32::from(u8::from(a > 0.0)),
        Source::Wheel => a + b,
        Source::Stick(_) if b.is_nan() || b.abs() <= 0.15 => 0.0,
        Source::Stick(_) => ((b.abs().min(1.0) - 0.15) / (1.0 - 0.15)).copysign(b),
        Source::Drag(_, Axis::Y) => b,
        _ => a,
    }
}

fn folded(terms: &[f32]) -> f32 {
    let sum: f32 = terms.iter().filter(|term| !term.is_nan()).sum();
    if sum.is_nan() {
        0.0
    } else {
        sum.clamp(-1.0, 1.0)
    }
}

#[test]
fn bug_178_every_raw_input_and_scale_folds_to_a_number_from_minus_one_to_one() {
    for (from, scale) in SOURCES.iter().flat_map(|&s| EDGES.map(|e| (s, e))) {
        let steady = Bind {
            from: Source::Key(KeyCode::Enter),
            scale: 0.25,
        };
        let binds = Binds(vec![(0_u8, Bind { from, scale }), (0, steady), (1, steady)]);
        for (a, b) in EDGES.iter().flat_map(|&a| EDGES.map(|b| (a, b))) {
            let mut actions = Actions::new(binds.clone());
            actions.feed(Input::Key(KeyCode::Enter, true));
            let mut before = 0.0;
            for (a, b) in [(a, b), (b, a), (0.0, 0.0)] {
                for input in frame(a, b) {
                    actions.feed(input);
                }
                actions.step();
                let value = actions.value(0);
                let model = folded(&[read(from, a, b) * scale, 0.25]);
                let case = format!("{from:?} times {scale}, fed {a} and {b}: {value}");
                assert!((-1.0..=1.0).contains(&value), "{case}");
                assert!((value - model).abs() < 1e-6, "{case}, not {model}");
                assert_eq!(actions.held(0), value != 0.0, "{case}");
                assert_eq!(actions.pressed(0), value != 0.0 && before == 0.0, "{case}");
                assert_eq!(actions.value(1), 0.25, "{case} reached another action");
                before = value;
            }
        }
    }
}
