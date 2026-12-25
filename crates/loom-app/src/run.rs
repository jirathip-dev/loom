use crate::actions::Pads;
use crate::{Actions, App, Binds, Gpu, Handled, Input, Next, Pointer, Turn};
use std::error::Error;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase,
    WindowEvent,
};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

#[cfg(not(target_family = "wasm"))]
use {crate::WindowSpec, std::process::ExitCode, std::time::Instant, winit::event_loop::EventLoop};
#[cfg(target_family = "wasm")]
use {crate::web::locked, web_time::Instant};

const PIXELS_A_LINE: f32 = 20.0;

type Finger = (u64, PhysicalPosition<f32>);

pub struct Live<G: App> {
    window: Arc<Window>,
    gpu: Gpu,
    app: G,
    actions: Actions<G::Action>,
    last: Instant,
    cursor: Option<PhysicalPosition<f32>>,
    occluded: bool,
    focused: bool,
    pointer: Pointer,
    hidden: bool,
    finger: Option<Finger>,
}

pub struct Runner<G: App, B> {
    boot: Option<B>,
    live: Option<Live<G>>,
    pads: Pads,
    failed: bool,
}

/// Opens the window, makes the app with `start` once the GPU is ready, then calls its `frame` each display refresh.
#[cfg(not(target_family = "wasm"))]
pub fn run<G: App>(
    window: WindowSpec,
    binds: Binds<G::Action>,
    start: impl FnOnce(&mut Gpu) -> G,
) -> ExitCode {
    let mut runner = Runner::new(move |events: &ActiveEventLoop| {
        let attributes = Window::default_attributes()
            .with_title(window.title)
            .with_inner_size(PhysicalSize::new(window.size.0, window.size.1));
        let window = Arc::new(events.create_window(attributes)?);
        let size = window.inner_size();
        let mut gpu = Gpu::on_window(Arc::clone(&window), (size.width, size.height))?;
        let app = start(&mut gpu);
        Ok(Live::new(window, gpu, app, binds))
    });
    if let Err(e) = EventLoop::new().and_then(|events| events.run_app(&mut runner)) {
        runner.fail(&e);
    }
    ExitCode::from(u8::from(runner.failed))
}

impl<G: App, B: FnOnce(&ActiveEventLoop) -> Result<Live<G>, Box<dyn Error>>> Runner<G, B> {
    pub fn new(boot: B) -> Self {
        Self {
            boot: Some(boot),
            live: None,
            pads: Pads::new(),
            failed: false,
        }
    }

    #[allow(
        clippy::print_stderr,
        reason = "run is the binary's edge: a failed start is told once"
    )]
    fn fail(&mut self, why: &dyn std::fmt::Display) {
        eprintln!("loom-app: {why}");
        self.failed = true;
    }
}

fn key(key: PhysicalKey, state: ElementState) -> Option<Input> {
    match key {
        PhysicalKey::Code(key) => Some(Input::Key(key, state.is_pressed())),
        PhysicalKey::Unidentified(_) => None,
    }
}

const fn seen(occluded: bool, size: PhysicalSize<u32>) -> bool {
    !occluded && size.width > 0 && size.height > 0
}

fn fold<A: Copy + Ord>(
    actions: &mut Actions<A>,
    cursor: &mut Option<PhysicalPosition<f32>>,
    finger: Option<Finger>,
    handled: Handled,
    event: &WindowEvent,
) {
    if handled == Handled::Yes {
        return;
    }
    let input = match event {
        WindowEvent::KeyboardInput { event, .. } => match key(event.physical_key, event.state) {
            Some(key) => key,
            None => return,
        },
        WindowEvent::MouseInput { state, button, .. } => Input::Mouse(*button, state.is_pressed()),
        WindowEvent::MouseWheel { delta, .. } => Input::Wheel(match delta {
            MouseScrollDelta::LineDelta(_, lines) => *lines,
            MouseScrollDelta::PixelDelta(at) => at.cast::<f32>().y / PIXELS_A_LINE,
        }),
        WindowEvent::CursorMoved { position, .. } => {
            let at = position.cast::<f32>();
            let from = cursor.replace(at).unwrap_or(at);
            if finger.is_some() {
                return;
            }
            Input::Moved(at.x - from.x, at.y - from.y)
        }
        _ => return,
    };
    actions.feed(input);
}

fn touched<A: Copy + Ord>(
    actions: &mut Actions<A>,
    finger: &mut Option<Finger>,
    handled: Handled,
    touch: &Touch,
) {
    let at = touch.location.cast::<f32>();
    let from = match *finger {
        None if touch.phase == TouchPhase::Started && handled == Handled::No => at,
        Some((id, from)) if id == touch.id => from,
        _ => return,
    };
    let down = matches!(touch.phase, TouchPhase::Started | TouchPhase::Moved);
    *finger = down.then_some((touch.id, at));
    if handled == Handled::No {
        actions.feed(Input::Moved(at.x - from.x, at.y - from.y));
    }
    if handled == Handled::No || !down {
        actions.feed(Input::Mouse(MouseButton::Left, down));
    }
}

fn unfocused<A: Copy + Ord>(actions: &mut Actions<A>, finger: &mut Option<Finger>) {
    actions.release();
    *finger = None;
}

#[cfg(not(target_family = "wasm"))]
fn locked(_: &Window) -> bool {
    true
}

fn grab(now: Pointer, wanted: Pointer, clicked: bool) -> Option<Pointer> {
    let again = clicked && wanted == Pointer::Held;
    (again || wanted != now).then_some(wanted)
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a frame's mouse motion is far inside f32"
)]
fn looked(event: &DeviceEvent) -> Option<Input> {
    match event {
        DeviceEvent::MouseMotion { delta: (x, y) } => Some(Input::Looked(*x as f32, *y as f32)),
        _ => None,
    }
}

const fn held(focused: bool, asked: Pointer) -> Pointer {
    if focused { asked } else { Pointer::Free }
}

impl<G: App> Live<G> {
    pub fn new(window: Arc<Window>, gpu: Gpu, app: G, binds: Binds<G::Action>) -> Self {
        Self {
            focused: window.has_focus(),
            window,
            gpu,
            app,
            actions: Actions::new(binds),
            last: Instant::now(),
            cursor: None,
            occluded: false,
            pointer: Pointer::Free,
            hidden: false,
            finger: None,
        }
    }

    fn shown(&self) -> bool {
        seen(self.occluded, self.window.inner_size())
    }

    fn has_mouse(&self) -> bool {
        self.pointer == Pointer::Held && locked(&self.window)
    }

    fn hold(&mut self, clicked: bool) {
        let wanted = held(self.focused, self.app.pointer());
        if let Some(wanted) = grab(self.pointer, wanted, clicked) {
            let taken = match wanted {
                Pointer::Free => self.window.set_cursor_grab(CursorGrabMode::None),
                Pointer::Held => self
                    .window
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined)),
            };
            if taken.is_ok() {
                (self.pointer, self.cursor) = (wanted, None);
            }
        }
        let hidden = self.has_mouse();
        if hidden != self.hidden {
            self.window.set_cursor_visible(!hidden);
            self.hidden = hidden;
        }
    }

    fn frame(&mut self, pads: &mut Pads) -> Next {
        self.hold(false);
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        pads.poll(&mut self.actions);
        self.actions.step();
        let size = self.window.inner_size();
        let turn = Turn {
            actions: &self.actions,
            dt,
            size: (size.width, size.height),
        };
        self.app.frame(&turn, &mut self.gpu)
    }
}

impl<G: App, B: FnOnce(&ActiveEventLoop) -> Result<Live<G>, Box<dyn Error>>> ApplicationHandler
    for Runner<G, B>
{
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let Some(boot) = self.boot.take() else { return };
        match boot(events) {
            Ok(live) => self.live = Some(live),
            Err(e) => {
                self.fail(&e);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = &mut self.live else { return };
        let was_shown = live.shown();
        let handled = live.app.window_event(&live.window, &event);
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(size) => live.gpu.resize((size.width, size.height)),
            WindowEvent::Occluded(occluded) => live.occluded = occluded,
            WindowEvent::Focused(focused) => {
                live.focused = focused;
                if !focused {
                    unfocused(&mut live.actions, &mut live.finger);
                }
                live.hold(false);
            }
            WindowEvent::RedrawRequested => {
                if live.frame(&mut self.pads) == Next::Quit {
                    events.exit();
                }
            }
            WindowEvent::Touch(touch) => {
                touched(&mut live.actions, &mut live.finger, handled, &touch);
            }
            other => {
                let pressed = matches!(
                    other,
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        ..
                    }
                );
                if cfg!(target_family = "wasm") && pressed {
                    live.hold(true);
                }
                let (cursor, finger) = (&mut live.cursor, live.finger);
                fold(&mut live.actions, cursor, finger, handled, &other);
            }
        }
        if !was_shown && live.shown() {
            live.last = Instant::now();
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(live) = &mut self.live
            && live.has_mouse()
            && let Some(input) = looked(&event)
        {
            live.actions.feed(input);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(live) = self.live.as_ref().filter(|live| live.shown()) {
            live.window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fold, grab, held, key, looked, seen, touched, unfocused};
    use crate::{
        Actions, Axis, Bind, Binds, Handled, Input, KeyCode, MouseButton, Pointer, Source,
    };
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

    fn click() -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: HELD,
        }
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
            fold(&mut actions, &mut at, None, Handled::No, event);
        }
        actions.step();
        [0, 1, 2, 3].map(|action| (actions.value(action) * 100.0).round())
    }

    #[test]
    fn an_event_the_app_handled_drives_no_action() {
        for (handled, pressed) in [(Handled::Yes, false), (Handled::No, true)] {
            let mut actions = hand();
            fold(&mut actions, &mut None, None, handled, &click());
            actions.step();
            assert_eq!(actions.pressed(0), pressed);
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
        assert_eq!(told(&[click(), first.clone()]), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(
            told(&[click(), first, cursor(47.0, 81.0), cursor(52.0, 79.0)]),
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
    fn a_window_is_seen_while_it_has_an_area_and_nothing_hides_it() {
        for (occluded, width, height, want) in [
            (false, 1, 1, true),
            (true, 1, 1, false),
            (false, 0, 1, false),
            (false, 1, 0, false),
            (false, 0, 0, false),
        ] {
            assert_eq!(seen(occluded, PhysicalSize::new(width, height)), want);
        }
    }

    #[test]
    fn the_first_finger_is_the_left_button_and_a_second_does_nothing() {
        let bind = |from| Bind { from, scale: 0.01 };
        let mut actions = Actions::new(Binds(vec![
            (0_u8, bind(Source::Mouse(MouseButton::Left))),
            (1, bind(Source::Drag(MouseButton::Left, Axis::X))),
            (2, bind(Source::Drag(MouseButton::Left, Axis::Y))),
        ]));
        let mut finger = None;
        let mut touch = |id, phase, x, handled| {
            let touch = Touch {
                device_id: DeviceId::dummy(),
                phase,
                location: (x, 100.0 - x).into(),
                force: None,
                id,
            };
            touched(&mut actions, &mut finger, handled, &touch);
            actions.step();
            assert_eq!(actions.value(2), -actions.value(1));
            (actions.held(0), actions.value(1))
        };
        let (no, yes) = (Handled::No, Handled::Yes);
        assert_eq!(touch(7, TouchPhase::Started, 50.0, no), (true, 0.0));
        assert_eq!(touch(8, TouchPhase::Started, 90.0, no), (true, 0.0));
        assert_eq!(touch(8, TouchPhase::Ended, 10.0, no), (true, 0.0));
        assert_eq!(touch(7, TouchPhase::Moved, 75.0, no), (true, 0.25));
        assert_eq!(touch(7, TouchPhase::Moved, 80.0, yes), (true, 0.0));
        assert_eq!(touch(7, TouchPhase::Cancelled, 80.0, yes), (false, 0.0));
        assert_eq!(touch(9, TouchPhase::Started, 1.0, yes), (false, 0.0));
        assert_eq!(touch(9, TouchPhase::Moved, 26.0, no), (false, 0.0));
    }

    #[test]
    fn a_finger_that_also_moves_the_cursor_counts_once_and_starts_without_a_jump() {
        let mut actions = Actions::new(Binds(vec![(
            0_u8,
            Bind {
                from: Source::Drag(MouseButton::Left, Axis::X),
                scale: 0.01,
            },
        )]));
        let (mut cursor, mut finger) = (None, None);
        let mut pair = |phase, x| {
            let (device_id, location) = (DeviceId::dummy(), (x, 0.0).into());
            let moved = WindowEvent::CursorMoved {
                device_id,
                position: location,
            };
            let touch = Touch {
                device_id,
                phase,
                location,
                force: None,
                id: 7,
            };
            fold(&mut actions, &mut cursor, finger, Handled::No, &moved);
            touched(&mut actions, &mut finger, Handled::No, &touch);
            actions.step();
            actions.value(0)
        };
        assert_eq!(pair(TouchPhase::Started, 100.0), 0.0);
        assert_eq!(pair(TouchPhase::Moved, 125.0), 0.25);
        assert_eq!(pair(TouchPhase::Ended, 125.0), 0.0);
        assert_eq!(pair(TouchPhase::Started, 500.0), 0.0);
        assert_eq!(pair(TouchPhase::Moved, 525.0), 0.25);
    }

    #[test]
    fn a_lost_focus_lets_go_of_a_key_and_a_finger_whose_end_goes_elsewhere() {
        let bind = |from| Bind { from, scale: 1.0 };
        let mut actions = Actions::new(Binds(vec![
            (0_u8, bind(Source::Key(KeyCode::ArrowRight))),
            (1, bind(Source::Mouse(MouseButton::Left))),
        ]));
        let touch = |id, phase| Touch {
            device_id: DeviceId::dummy(),
            phase,
            location: (50.0, 0.0).into(),
            force: None,
            id,
        };
        let mut finger = None;
        actions.feed(Input::Key(KeyCode::ArrowRight, true));
        let first = touch(7, TouchPhase::Started);
        touched(&mut actions, &mut finger, Handled::No, &first);
        actions.step();
        assert!(actions.held(0) && actions.held(1));
        unfocused(&mut actions, &mut finger);
        actions.step();
        assert!(!actions.held(0) && !actions.held(1));
        let next = touch(8, TouchPhase::Started);
        touched(&mut actions, &mut finger, Handled::No, &next);
        actions.step();
        assert!(!actions.held(0) && actions.pressed(1));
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
}
