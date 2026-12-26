use loom_app::{
    Actions, Axis, Bind, Binds, Input, KeyCode, MouseButton, PadAxis, PadButton, Source,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    Jump,
    Look,
}

fn bind(from: Source) -> Bind {
    Bind { from, scale: 1.0 }
}

fn actions() -> Actions<Act> {
    Actions::new(Binds(vec![
        (Act::Jump, bind(Source::Key(KeyCode::Space))),
        (Act::Jump, bind(Source::Mouse(MouseButton::Left))),
        (
            Act::Look,
            Bind {
                from: Source::Drag(MouseButton::Right, Axis::X),
                scale: 0.01,
            },
        ),
    ]))
}

#[test]
fn a_mouse_button_presses_its_action_once_and_adds_up_with_a_key_to_no_more_than_one() {
    let mut actions = actions();
    let button = |down| Input::Mouse(MouseButton::Left, down);
    let seen = |actions: &Actions<Act>| (actions.value(Act::Jump), actions.pressed(Act::Jump));
    actions.feed(button(true));
    actions.step();
    assert_eq!(seen(&actions), (1.0, true));
    actions.feed(Input::Key(KeyCode::Space, true));
    actions.step();
    assert_eq!(seen(&actions), (1.0, false));
    actions.feed(button(false));
    actions.feed(Input::Key(KeyCode::Space, false));
    actions.step();
    assert_eq!(seen(&actions), (0.0, false));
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

#[test]
fn a_drag_keeps_what_it_moved_before_its_release_in_the_same_frame() {
    let drag = |axis| bind(Source::Drag(MouseButton::Right, axis));
    let mut actions = Actions::new(Binds(vec![(0_u8, drag(Axis::X)), (1, drag(Axis::Y))]));
    let button = |down| Input::Mouse(MouseButton::Right, down);
    let read = |actions: &Actions<u8>| [0, 1].map(|axis| actions.value(axis));
    actions.feed(button(true));
    actions.step();
    actions.feed(Input::Moved(0.25, 0.125));
    actions.feed(button(false));
    actions.feed(button(false));
    actions.feed(Input::Moved(0.5, 0.5));
    actions.step();
    assert_eq!(read(&actions), [0.25, 0.125]);
    actions.step();
    assert_eq!(read(&actions), [0.0, 0.0]);
    for _ in 0..2 {
        actions.feed(Input::Moved(0.5, 0.5));
        actions.feed(button(true));
        actions.feed(Input::Moved(0.25, 0.125));
        actions.feed(button(false));
    }
    actions.step();
    assert_eq!(read(&actions), [0.5, 0.25], "two drags add up");
}

#[test]
fn a_press_after_a_release_is_a_new_one_unless_a_pad_held_the_action_all_along() {
    let key = |down| Input::Key(KeyCode::Space, down);
    let pad = |value| Input::Pad(PadButton::South, value);
    for (before, unseen, after, want) in [
        (vec![key(true)], None, key(true), true),
        (vec![key(true)], None, pad(1.0), true),
        (vec![key(true), pad(1.0)], None, key(true), false),
        (vec![pad(1.0)], None, key(true), false),
        (vec![key(false)], Some(pad(1.0)), key(true), true),
    ] {
        let sources = [Source::Key(KeyCode::Space), Source::Pad(PadButton::South)];
        let binds = sources.map(|from| (Act::Jump, Bind { from, scale: 2.0 }));
        let mut actions = Actions::new(Binds(binds.into()));
        for input in &before {
            actions.feed(*input);
        }
        actions.step();
        let by_pad = before.contains(&pad(1.0));
        if let Some(input) = unseen {
            actions.feed(input);
        }
        actions.release();
        let kept = f32::from(u8::from(by_pad));
        assert_eq!(actions.value(Act::Jump), kept, "{before:?}");
        actions.feed(after);
        actions.step();
        assert_eq!(actions.pressed(Act::Jump), want, "{before:?} {after:?}");
    }
}

#[test]
fn a_release_drops_a_drag_that_no_frame_has_seen() {
    let mut actions = actions();
    actions.feed(Input::Mouse(MouseButton::Right, true));
    actions.feed(Input::Moved(50.0, 0.0));
    actions.feed(Input::Mouse(MouseButton::Right, false));
    actions.release();
    actions.step();
    assert_eq!(actions.value(Act::Look), 0.0);
}

#[test]
fn a_release_lets_go_of_the_keys_and_the_mouse_but_not_of_a_pad() {
    let binds = SOURCES.iter().copied().map(bind);
    let mut actions = Actions::new(Binds((0_u8..).zip(binds).collect()));
    for input in frame(1.0, 1.0) {
        actions.feed(input);
    }
    actions.release();
    actions.feed(Input::Moved(50.0, 50.0));
    actions.step();
    let held = [0, 1, 2, 3, 4, 5].map(|action| actions.held(action));
    assert_eq!(held, [false, true, false, false, true, true]);
}

#[test]
fn a_drag_starts_where_its_button_went_down_on_both_axes() {
    let drag = |axis| bind(Source::Drag(MouseButton::Right, axis));
    let mut actions = Actions::new(Binds(vec![(0_u8, drag(Axis::X)), (1, drag(Axis::Y))]));
    actions.feed(Input::Moved(8.0, 16.0));
    actions.feed(Input::Mouse(MouseButton::Right, true));
    actions.feed(Input::Moved(0.25, 0.5));
    actions.step();
    assert_eq!([0, 1].map(|axis| actions.value(axis)), [0.25, 0.5]);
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
