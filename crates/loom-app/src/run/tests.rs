use super::{Away, Mouse, close, feel, fold, grab, held, key, left, looked, moved, seen, started};
use crate::actions::By;
use crate::touch::Touches;
use crate::{
    Actions, App, Axis, Bind, Binds, Gpu, Handled, Input, KeyCode, MouseButton, Next, Pointer,
    Source, Turn,
};
use glam::Vec2;
use std::time::Duration;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseScrollDelta, Touch, TouchPhase, WindowEvent,
};
use winit::keyboard::{NativeKeyCode, PhysicalKey};

const HELD: MouseButton = MouseButton::Left;

fn hand() -> Actions<u8> {
    let binds = [
        Source::Mouse(HELD),
        Source::Wheel,
        Source::Drag(HELD, Axis::X),
        Source::Drag(HELD, Axis::Y),
    ];
    let bind = |from| Bind { from, scale: 0.01 };
    Actions::new(Binds((0..).zip(binds.map(bind)).collect()))
}

fn wheel(delta: MouseScrollDelta) -> WindowEvent {
    WindowEvent::MouseWheel {
        device_id: DeviceId::dummy(),
        delta,
        phase: TouchPhase::Moved,
    }
}

fn cursor(x: f64, y: f64) -> WindowEvent {
    WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: PhysicalPosition::new(x, y),
    }
}

fn told(events: &[WindowEvent]) -> [f32; 4] {
    let (mut actions, mut at) = (hand(), None);
    for event in events {
        fold(&mut actions, By::Mouse, &mut at, Handled::No, event);
    }
    actions.step();
    [0, 1, 2, 3].map(|action| (actions.value(action) * 100.0).round())
}

#[test]
fn an_event_the_app_handled_drives_no_action() {
    for (handled, pressed) in [(Handled::Yes, false), (Handled::No, true)] {
        let mut actions = hand();
        fold(&mut actions, By::Mouse, &mut None, handled, &left(true));
        actions.step();
        assert_eq!(actions.pressed(0), pressed);
    }
}

#[test]
fn a_release_the_app_handled_still_ends_the_press_it_did_not() {
    let mut actions = hand();
    for (handled, down) in [(Handled::No, true), (Handled::Yes, false)] {
        fold(&mut actions, By::Mouse, &mut None, handled, &left(down));
        actions.step();
        assert_eq!(actions.held(0), down);
    }
}

#[test]
fn a_wheel_turns_by_the_line_and_twenty_pixels_are_one() {
    let lines = wheel(MouseScrollDelta::LineDelta(7.0, 3.0));
    let pixels = wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
        90.0, -100.0,
    )));
    assert_eq!(told(std::slice::from_ref(&lines)), [0.0, 3.0, 0.0, 0.0]);
    assert_eq!(told(std::slice::from_ref(&pixels)), [0.0, -5.0, 0.0, 0.0]);
    assert_eq!(told(&[lines, pixels]), [0.0, -2.0, 0.0, 0.0]);
}

#[test]
fn a_drag_is_how_far_the_cursor_went_since_it_was_first_seen() {
    let first = cursor(40.0, 90.0);
    assert_eq!(told(&[left(true), first.clone()]), [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        told(&[left(true), first, cursor(47.0, 81.0), cursor(52.0, 79.0)]),
        [1.0, 0.0, 12.0, -11.0]
    );
}

#[test]
fn a_key_with_a_code_is_told_by_it_and_any_other_is_not() {
    let code = PhysicalKey::Code(KeyCode::KeyW);
    assert_eq!(
        [ElementState::Pressed, ElementState::Released].map(|state| key(code, state)),
        [true, false].map(|down| Some(Input::Key(KeyCode::KeyW, down)))
    );
    let nameless = PhysicalKey::Unidentified(NativeKeyCode::Unidentified);
    assert_eq!(key(nameless, ElementState::Pressed), None);
}

#[test]
fn a_window_is_seen_while_it_has_an_area_and_nothing_hides_or_suspends_it() {
    for (suspended, occluded, width, height, want) in [
        (false, false, 1, 1, true),
        (false, true, 1, 1, false),
        (true, false, 1, 1, false),
        (true, true, 1, 1, false),
        (false, false, 0, 1, false),
        (false, false, 1, 0, false),
        (false, false, 0, 0, false),
    ] {
        let size = PhysicalSize::new(width, height);
        let away = Away {
            occluded,
            suspended,
        };
        assert_eq!(seen(away, size), want);
    }
}

struct Screen {
    actions: Actions<u8>,
    mouse: Mouse,
    fingers: Vec<u64>,
    first: Option<u64>,
    finger: Option<PhysicalPosition<f32>>,
    touches: Touches,
    now: Duration,
    app: fn(&WindowEvent) -> Handled,
}

impl Screen {
    fn new(x11: bool, app: fn(&WindowEvent) -> Handled) -> Self {
        Self {
            actions: hand(),
            mouse: Mouse {
                x11,
                ..Mouse::default()
            },
            fingers: Vec::new(),
            first: None,
            finger: None,
            touches: Touches::default(),
            now: Duration::ZERO,
            app,
        }
    }

    fn touch(&mut self, id: u64, phase: TouchPhase, x: f32) {
        let at = Vec2::new(x, 0.0);
        self.fingers.retain(|own| *own != id);
        if matches!(phase, TouchPhase::Started | TouchPhase::Moved) {
            if phase == TouchPhase::Started && self.fingers.is_empty() {
                self.first = Some(id);
            }
            self.fingers.push(id);
        } else if self.first == Some(id) {
            self.first = None;
        }
        if self.mouse.x11 && self.first == Some(id) {
            self.mouse(&moved(at));
        }
        self.mouse(&WindowEvent::Touch(Touch {
            device_id: DeviceId::dummy(),
            phase,
            location: PhysicalPosition::new(x.into(), 0.0),
            force: None,
            id,
        }));
        self.touches.feed(id, phase, at, 1.0, self.now);
    }

    fn mouse(&mut self, event: &WindowEvent) {
        self.mouse.hear(&mut self.actions, Handled::No, event);
    }

    fn frame(&mut self) -> f32 {
        self.now += Duration::from_millis(16);
        self.mouse(&WindowEvent::RedrawRequested);
        for felt in self.touches.step(self.now) {
            feel(&mut self.actions, &mut self.finger, felt, &mut self.app);
        }
        self.actions.step();
        (self.actions.value(2) * 100.0).round()
    }
}

#[test]
fn a_finger_drags_by_all_it_moved_once_also_where_it_moves_the_cursor_too() {
    for x11 in [false, true] {
        let mut screen = Screen::new(x11, |_| Handled::No);
        for from in [100.0, 500.0] {
            for (phase, to, want) in [
                (TouchPhase::Started, 0.0, 0.0),
                (TouchPhase::Moved, 5.0, 0.0),
                (TouchPhase::Moved, 10.0, 10.0),
                (TouchPhase::Moved, 35.0, 25.0),
                (TouchPhase::Ended, 35.0, 0.0),
            ] {
                screen.touch(7, phase, from + to);
                assert_eq!(screen.frame(), want, "{phase:?} {to} {x11}");
            }
        }
    }
}

#[test]
fn a_finger_that_moves_and_lifts_within_a_frame_drags_to_where_it_lifts() {
    for x11 in [false, true] {
        for (moved, lifted) in [(45.0, 45.0), (30.0, 45.0), (10.0, 45.0)] {
            let mut screen = Screen::new(x11, |_| Handled::No);
            screen.touch(7, TouchPhase::Started, 0.0);
            screen.touch(7, TouchPhase::Moved, 10.0);
            assert_eq!(screen.frame(), 10.0);
            screen.touch(7, TouchPhase::Moved, moved);
            screen.touch(7, TouchPhase::Ended, lifted);
            assert_eq!(screen.frame(), 35.0, "{moved} {lifted} {x11}");
            assert!(!screen.actions.held(0));
            assert_eq!(screen.finger, Some(PhysicalPosition::new(lifted, 0.0)));
            assert_eq!(screen.frame(), 0.0);
        }
    }
}

#[test]
fn the_first_tap_after_the_app_was_away_presses_though_a_finger_was_down_before() {
    let mut screen = Screen::new(false, |_| Handled::No);
    screen.touch(1, TouchPhase::Started, 10.0);
    screen.touch(1, TouchPhase::Moved, 90.0);
    screen.frame();
    assert!(screen.actions.held(0));
    if let Some(felt) = screen.touches.let_go() {
        feel(
            &mut screen.actions,
            &mut screen.finger,
            felt,
            &mut screen.app,
        );
    }
    screen.actions.release();
    screen.touch(2, TouchPhase::Started, 40.0);
    screen.touch(2, TouchPhase::Ended, 40.0);
    assert_eq!(screen.frame(), 0.0, "the drag before is over");
    assert!(screen.actions.pressed(0));
}

#[test]
fn two_taps_within_a_frame_press_twice() {
    for x11 in [false, true] {
        let mut screen = Screen::new(x11, |_| Handled::No);
        for (id, x) in [(1, 10.0), (2, 90.0)] {
            screen.touch(id, TouchPhase::Started, x);
            screen.touch(id, TouchPhase::Ended, x);
        }
        let pressed = [(); 5].map(|()| {
            assert_eq!(screen.frame(), 0.0, "a tap is no drag");
            screen.actions.pressed(0)
        });
        assert_eq!(pressed, [true, false, true, false, false]);
    }
}

#[test]
fn a_finger_that_moved_a_little_and_then_stayed_drags_that_far() {
    for x11 in [false, true] {
        let mut screen = Screen::new(x11, |_| Handled::No);
        screen.touch(1, TouchPhase::Started, 10.0);
        screen.touch(1, TouchPhase::Moved, 17.0);
        let dragged = [(); 8].map(|()| screen.frame());
        assert_eq!(dragged, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 7.0, 0.0], "{x11}");
        screen.touch(1, TouchPhase::Ended, 17.0);
        assert_eq!(screen.frame(), 0.0);
        assert_eq!(screen.finger, Some(PhysicalPosition::new(17.0, 0.0)));
    }
}

#[test]
fn a_mouse_pressed_before_a_tap_is_over_stays_down_and_drags_by_its_own_moves() {
    let mut screen = Screen::new(false, |_| Handled::No);
    screen.mouse(&cursor(500.0, 0.0));
    screen.touch(1, TouchPhase::Started, 10.0);
    screen.touch(1, TouchPhase::Ended, 10.0);
    screen.frame();
    assert!(screen.actions.pressed(0));
    screen.mouse(&cursor(510.0, 0.0));
    screen.mouse(&left(true));
    for (to, want) in [(513.0, 3.0), (520.0, 7.0), (520.0, 0.0)] {
        screen.mouse(&cursor(to, 0.0));
        assert_eq!(screen.frame(), want, "{to}");
        assert!(
            screen.actions.held(0),
            "the finger let go, the mouse did not"
        );
    }
    screen.mouse(&left(false));
    screen.frame();
    assert!(!screen.actions.held(0));
}

#[test]
fn a_finger_drags_alone_while_the_mouse_is_held_though_x11_moves_the_cursor_to_it() {
    for (x11, mouse) in [(false, 50.0), (true, 30.0)] {
        let mut screen = Screen::new(x11, |_| Handled::No);
        screen.mouse(&cursor(45.0, 0.0));
        screen.mouse(&left(true));
        screen.mouse(&cursor(50.0, 0.0));
        screen.touch(1, TouchPhase::Started, 10.0);
        assert_eq!(screen.frame(), 5.0, "the mouse's move before it counts");
        screen.touch(1, TouchPhase::Moved, 30.0);
        assert_eq!(screen.frame(), 20.0, "{x11}");
        screen.mouse(&cursor(mouse + 4.0, 0.0));
        assert_eq!(screen.frame(), 4.0, "from where the cursor is now");
        screen.touch(1, TouchPhase::Ended, 30.0);
        assert_eq!(screen.frame(), 0.0);
        assert!(screen.actions.held(0), "the mouse still holds the button");
    }
}

#[test]
fn a_mouse_that_moves_and_then_a_finger_elsewhere_or_a_release_keeps_its_move() {
    for next in [None, Some(left(false))] {
        let mut screen = Screen::new(false, |_| Handled::No);
        screen.mouse(&cursor(50.0, 0.0));
        screen.mouse(&left(true));
        screen.mouse(&cursor(57.0, 0.0));
        match next {
            Some(event) => screen.mouse(&event),
            None => screen.touch(1, TouchPhase::Started, 10.0),
        }
        assert_eq!(screen.frame(), 7.0);
    }
}

#[test]
fn a_mouse_that_moves_to_where_a_finger_is_keeps_its_move() {
    for x11 in [false, true] {
        for (id, phase) in [
            (1, TouchPhase::Started),
            (1, TouchPhase::Moved),
            (1, TouchPhase::Ended),
            (1, TouchPhase::Cancelled),
            (2, TouchPhase::Started),
            (2, TouchPhase::Moved),
            (2, TouchPhase::Ended),
        ] {
            let mut screen = Screen::new(x11, |_| Handled::No);
            if (id, phase) != (1, TouchPhase::Started) {
                screen.touch(1, TouchPhase::Started, 57.0);
            }
            if id == 2 && phase != TouchPhase::Started {
                screen.touch(2, TouchPhase::Started, 57.0);
            }
            screen.mouse(&cursor(50.0, 0.0));
            screen.mouse(&left(true));
            screen.mouse(&cursor(57.0, 0.0));
            screen.touch(id, phase, 57.0);
            assert_eq!(screen.frame(), 7.0, "{x11} {id} {phase:?}");
        }
    }
}

#[test]
fn x11_moves_the_cursor_with_no_finger_after_the_first_until_all_are_up() {
    let mut screen = Screen::new(true, |_| Handled::Yes);
    screen.touch(1, TouchPhase::Started, 10.0);
    screen.touch(2, TouchPhase::Started, 90.0);
    screen.touch(1, TouchPhase::Ended, 10.0);
    screen.mouse(&cursor(50.0, 0.0));
    screen.mouse(&left(true));
    for (id, phase) in [(3, TouchPhase::Started), (2, TouchPhase::Moved)] {
        screen.mouse(&cursor(50.0, 0.0));
        screen.mouse(&cursor(57.0, 0.0));
        screen.touch(id, phase, 57.0);
        assert_eq!(screen.frame(), 7.0, "{id}: the mouse's own move");
        screen.mouse(&cursor(50.0, 0.0));
        screen.frame();
    }
    for id in [2, 3] {
        screen.touch(id, TouchPhase::Ended, 57.0);
    }
    screen.touch(4, TouchPhase::Started, 80.0);
    assert_eq!(screen.frame(), 0.0, "the finger's move");
    screen.mouse(&cursor(83.0, 0.0));
    assert_eq!(screen.frame(), 3.0);
}

#[test]
fn a_move_the_app_handled_is_no_part_of_the_drag_after_it() {
    for by in [By::Mouse, By::Finger] {
        let (mut actions, mut at) = (hand(), None);
        for (handled, event) in [
            (Handled::No, cursor(20.0, 10.0)),
            (Handled::No, left(true)),
            (Handled::Yes, cursor(40.0, 70.0)),
            (Handled::No, cursor(45.0, 73.0)),
        ] {
            fold(&mut actions, by, &mut at, handled, &event);
        }
        actions.step();
        let dragged = [2, 3].map(|axis| (actions.value(axis) * 100.0).round());
        assert_eq!(dragged, [5.0, 3.0], "{by:?}");
    }
}

#[test]
fn the_drags_of_a_finger_and_the_mouse_add_up_on_both_axes() {
    let mut actions = hand();
    for (by, x, y) in [(By::Mouse, 3.0, 5.0), (By::Finger, 20.0, 40.0)] {
        actions.feed_by(by, Input::Mouse(HELD, true));
        actions.feed_by(by, Input::Moved(x, y));
    }
    actions.step();
    let dragged = [2, 3].map(|axis| (actions.value(axis) * 100.0).round());
    assert_eq!(dragged, [23.0, 45.0]);
}

#[test]
fn a_finger_drags_on_when_the_mouse_lets_go_and_both_end_with_the_focus() {
    let mut screen = Screen::new(false, |_| Handled::No);
    screen.mouse(&cursor(500.0, 0.0));
    screen.mouse(&left(true));
    screen.touch(1, TouchPhase::Started, 0.0);
    screen.touch(1, TouchPhase::Moved, 10.0);
    screen.mouse(&cursor(505.0, 0.0));
    assert_eq!(screen.frame(), 15.0, "each by its own");
    screen.mouse(&left(false));
    screen.mouse(&cursor(600.0, 0.0));
    screen.touch(1, TouchPhase::Moved, 14.0);
    assert_eq!(screen.frame(), 4.0);
    assert!(screen.actions.held(0));
    screen.mouse(&left(true));
    screen.actions.release();
    assert_eq!(screen.frame(), 0.0);
    assert!(!screen.actions.held(0));
}

#[test]
fn a_finger_whose_release_the_app_handles_leaves_nothing_held() {
    let mut screen = Screen::new(false, |event| {
        if *event == left(false) {
            Handled::Yes
        } else {
            Handled::No
        }
    });
    screen.touch(1, TouchPhase::Started, 10.0);
    screen.touch(1, TouchPhase::Moved, 90.0);
    screen.frame();
    assert!(screen.actions.held(0));
    screen.touch(1, TouchPhase::Cancelled, 90.0);
    screen.frame();
    assert!(!screen.actions.held(0));
}

#[test]
fn a_finger_the_app_handles_drives_no_action() {
    let mut screen = Screen::new(false, |_| Handled::Yes);
    screen.touch(1, TouchPhase::Started, 10.0);
    screen.touch(1, TouchPhase::Moved, 90.0);
    assert_eq!(screen.frame(), 0.0);
    assert!(!screen.actions.held(0));
}

#[test]
fn two_fingers_reach_the_actions_past_the_app() {
    let bind = |from| Bind { from, scale: 0.01 };
    let mut screen = Screen::new(false, |_| Handled::Yes);
    screen.actions = Actions::new(Binds(vec![(2, bind(Source::Slide(Axis::X)))]));
    screen.touch(1, TouchPhase::Started, 10.0);
    screen.touch(2, TouchPhase::Started, 90.0);
    screen.touch(2, TouchPhase::Moved, 130.0);
    assert_eq!(screen.frame(), 20.0);
}

#[test]
fn a_click_asks_for_the_mouse_again_and_still_lets_it_go() {
    let (free, held) = (Pointer::Free, Pointer::Held);
    assert_eq!(grab(held, held, true), Some(held));
    assert_eq!(grab(held, free, true), Some(free));
    assert_eq!(grab(held, free, false), Some(free));
    assert_eq!(grab(free, held, false), Some(held));
    assert_eq!(grab(held, held, false), None);
    assert_eq!(grab(free, free, true), None);
}

#[test]
fn the_mouse_turns_the_look_and_only_for_a_frame() {
    let bind = |axis| Bind {
        from: Source::Look(axis),
        scale: 0.01,
    };
    let mut actions = Actions::new(Binds(vec![(0_u8, bind(Axis::X)), (1, bind(Axis::Y))]));
    for delta in [(12.0, -4.0), (8.0, -6.0)] {
        actions.feed(looked(&DeviceEvent::MouseMotion { delta }).unwrap());
    }
    for want in [[20.0, -10.0], [0.0, 0.0]] {
        actions.step();
        assert_eq!([0, 1].map(|at| (actions.value(at) * 100.0).round()), want);
    }
    assert!(looked(&DeviceEvent::Added).is_none());
}

#[test]
fn a_window_out_of_focus_lets_the_mouse_go() {
    let ask = |focused| [Pointer::Free, Pointer::Held].map(|asked| held(focused, asked));
    assert_eq!(ask(true), [Pointer::Free, Pointer::Held]);
    assert_eq!(ask(false), [Pointer::Free; 2]);
}

struct Saves(u32);

impl App for Saves {
    type Action = u8;
    fn frame(&mut self, _: &Turn<u8>, _: &mut Gpu) -> Next {
        Next::Quit
    }
    fn closing(&mut self) {
        self.0 += 1;
    }
}

#[test]
fn an_app_hears_once_that_the_program_ends_however_often_the_loop_says_so() {
    for said in 1..4 {
        let (mut app, mut closed) = (Saves(0), false);
        for _ in 0..said {
            close(Some(&mut app), &mut closed);
        }
        assert_eq!(app.0, 1, "said {said} times");
    }
}

#[test]
fn an_end_before_the_app_came_up_is_told_to_nobody() {
    let mut closed = false;
    close(None::<&mut Saves>, &mut closed);
    assert!(!closed);
}

#[cfg(not(target_family = "wasm"))]
mod props;

#[test]
fn an_app_is_started_on_the_device_that_was_opened_for_it_and_not_without_one() {
    let device = loom_render::Device::recording((64, 32)).unwrap();
    let (gpu, shown) = started(Ok(device), |gpu| gpu.shown()).unwrap();
    assert_eq!((gpu.shown(), shown), ((64, 32), (64, 32)));
    let none = Err(loom_render::GpuError::NoAdapter(String::new()));
    let none = started(none, |_| panic!("an app without a GPU"));
    assert!(none.is_err());
}
