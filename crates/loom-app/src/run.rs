use crate::actions::By;
use crate::pads::Pads;
use crate::rest::Rest;
use crate::screen::{canvas, covered, refreshes};
use crate::touch::{Felt, Touches};
use crate::{Actions, App, Binds, Gpu, Handled, Input, Next, Pointer, Turn};
use glam::Vec2;
use loom_render::{Device, GpuError};
use std::error::Error;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase,
    WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

#[cfg(target_family = "wasm")]
use {crate::web::locked, web_time::Instant};
#[cfg(not(target_family = "wasm"))]
use {
    crate::{WindowSpec, screen::asked},
    std::process::ExitCode,
    std::time::Instant,
    winit::event_loop::EventLoop,
};

const PIXELS_A_LINE: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default)]
struct Away {
    occluded: bool,
    suspended: bool,
}

#[derive(Debug, Default)]
struct FirstFinger {
    id: Option<u64>,
    down: u32,
}

#[derive(Debug, Default)]
struct Mouse {
    x11: bool,
    first: FirstFinger,
    cursor: Option<PhysicalPosition<f32>>,
    moved: Option<(Handled, WindowEvent)>,
}

pub struct Live<G: App> {
    window: Arc<Window>,
    gpu: Gpu,
    app: G,
    actions: Actions<G::Action>,
    start: Instant,
    last: Instant,
    mouse: Mouse,
    away: Away,
    rest: Rest,
    focused: bool,
    pointer: Pointer,
    hidden: bool,
    touches: Touches,
    finger: Option<PhysicalPosition<f32>>,
}

pub struct Runner<G: App, B> {
    boot: Option<B>,
    live: Option<Live<G>>,
    pads: Pads,
    closed: bool,
    failed: bool,
}

/// Opens the window, makes the app with `start` once the GPU is ready, then calls its `frame` each display refresh.
#[cfg(not(target_family = "wasm"))]
pub fn run<G: App>(
    window: WindowSpec,
    binds: Binds<G::Action>,
    start: impl FnOnce(&mut Gpu) -> G,
) -> ExitCode {
    run_on(window, binds, Device::on_window, start)
}

/// `run` on a device that the caller's `open` makes for the window, given its size in pixels: for a crate that asks a GPU for more than `Device::on_window` does.
#[cfg(not(target_family = "wasm"))]
pub fn run_on<G: App>(
    window: WindowSpec,
    binds: Binds<G::Action>,
    open: impl FnOnce(Arc<Window>, (u32, u32)) -> Result<Device, GpuError>,
    start: impl FnOnce(&mut Gpu) -> G,
) -> ExitCode {
    let mut runner = Runner::new(move |events: &ActiveEventLoop| {
        let window = Arc::new(events.create_window(asked(&window))?);
        #[cfg(target_os = "ios")]
        crate::scene::join(&window);
        let device = open(Arc::clone(&window), canvas(&window));
        let (gpu, app) = started(device, start)?;
        Ok(Live::new(window, gpu, app, binds))
    });
    if let Err(e) = EventLoop::new().and_then(|events| events.run_app(&mut runner)) {
        runner.fail(&e);
    }
    ExitCode::from(u8::from(runner.failed))
}

pub fn started<G>(
    device: Result<Device, GpuError>,
    start: impl FnOnce(&mut Gpu) -> G,
) -> Result<(Gpu, G), GpuError> {
    let mut gpu = Gpu::from(device?);
    let app = start(&mut gpu);
    Ok((gpu, app))
}

impl<G: App, B: FnOnce(&ActiveEventLoop) -> Result<Live<G>, Box<dyn Error>>> Runner<G, B> {
    pub fn new(boot: B) -> Self {
        Self {
            boot: Some(boot),
            live: None,
            pads: Pads::new(),
            closed: false,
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

fn close(app: Option<&mut impl App>, closed: &mut bool) {
    if let Some(app) = app
        && !std::mem::replace(closed, true)
    {
        app.closing();
    }
}

fn key(key: PhysicalKey, state: ElementState) -> Option<Input> {
    match key {
        PhysicalKey::Code(key) => Some(Input::Key(key, state.is_pressed())),
        PhysicalKey::Unidentified(_) => None,
    }
}

const fn seen(away: Away, size: PhysicalSize<u32>) -> bool {
    !away.suspended && !away.occluded && size.width > 0 && size.height > 0
}

fn fold<A: Copy + Ord>(
    actions: &mut Actions<A>,
    by: By,
    cursor: &mut Option<PhysicalPosition<f32>>,
    handled: Handled,
    event: &WindowEvent,
) {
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
            Input::Moved(at.x - from.x, at.y - from.y)
        }
        _ => return,
    };
    let lets_go = matches!(input, Input::Key(_, false) | Input::Mouse(_, false));
    if handled == Handled::No || lets_go {
        actions.feed_by(by, input);
    }
}

impl FirstFinger {
    fn moves_cursor(&mut self, touch: &Touch) -> bool {
        match touch.phase {
            TouchPhase::Started => {
                if self.down == 0 {
                    self.id = Some(touch.id);
                }
                self.down += 1;
            }
            TouchPhase::Moved => {}
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.id = self.id.filter(|first| *first != touch.id);
                self.down = self.down.saturating_sub(1);
            }
        }
        self.id == Some(touch.id)
    }
}

impl Mouse {
    fn hear<A: Copy + Ord>(
        &mut self,
        actions: &mut Actions<A>,
        handled: Handled,
        event: &WindowEvent,
    ) {
        let by_finger = match event {
            WindowEvent::Touch(touch) => self.x11 && self.first.moves_cursor(touch),
            _ => false,
        };
        if let Some((handled, moved)) = self.moved.take() {
            let handled = if by_finger { Handled::Yes } else { handled };
            fold(actions, By::Mouse, &mut self.cursor, handled, &moved);
        }
        if matches!(event, WindowEvent::CursorMoved { .. }) {
            self.moved = Some((handled, event.clone()));
        } else {
            fold(actions, By::Mouse, &mut self.cursor, handled, event);
        }
    }
}

fn feel<A: Copy + Ord>(
    actions: &mut Actions<A>,
    cursor: &mut Option<PhysicalPosition<f32>>,
    felt: Felt,
    app: &mut impl FnMut(&WindowEvent) -> Handled,
) {
    let events = match felt {
        Felt::Both(input) => return actions.feed(input),
        Felt::At(at) => vec![moved(at)],
        Felt::Left(down, at) => vec![moved(at), left(down)],
    };
    for event in events {
        fold(actions, By::Finger, cursor, app(&event), &event);
    }
}

fn moved(to: Vec2) -> WindowEvent {
    WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: PhysicalPosition::new(to.x.into(), to.y.into()),
    }
}

fn left(down: bool) -> WindowEvent {
    WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state: if down {
            ElementState::Pressed
        } else {
            ElementState::Released
        },
        button: MouseButton::Left,
    }
}

fn scale(window: &Window) -> f32 {
    LogicalPosition::new(1.0, 1.0)
        .to_physical::<f32>(window.scale_factor())
        .x
}

#[cfg(not(target_family = "wasm"))]
fn locked(_: &Window) -> bool {
    true
}

#[cfg(target_os = "linux")]
fn x11(events: &ActiveEventLoop) -> bool {
    winit::platform::x11::ActiveEventLoopExtX11::is_x11(events)
}

#[cfg(not(target_os = "linux"))]
const fn x11(_: &ActiveEventLoop) -> bool {
    false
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
    pub fn new(window: Arc<Window>, mut gpu: Gpu, app: G, binds: Binds<G::Action>) -> Self {
        gpu.refresh_rate(refreshes(&window));
        Self {
            focused: window.has_focus(),
            window,
            gpu,
            app,
            actions: Actions::new(binds),
            start: Instant::now(),
            last: Instant::now(),
            mouse: Mouse::default(),
            away: Away::default(),
            rest: Rest::default(),
            pointer: Pointer::Free,
            hidden: false,
            touches: Touches::default(),
            finger: None,
        }
    }

    fn shown(&self) -> bool {
        seen(self.away, canvas(&self.window).into())
    }

    fn touch(&mut self, handled: Handled, touch: Touch) {
        let phase = match handled {
            Handled::Yes => TouchPhase::Cancelled,
            Handled::No => touch.phase,
        };
        let at = touch.location.cast::<f32>();
        self.touches.feed(
            touch.id,
            phase,
            Vec2::new(at.x, at.y),
            scale(&self.window),
            self.start.elapsed(),
        );
    }

    fn feel(&mut self, felt: Felt) {
        feel(&mut self.actions, &mut self.finger, felt, &mut |event| {
            self.app.window_event(&self.window, event)
        });
    }

    fn let_go(&mut self) {
        if let Some(felt) = self.touches.let_go() {
            self.feel(felt);
        }
        self.actions.release();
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
                (self.pointer, self.mouse.cursor) = (wanted, None);
            }
        }
        let hidden = self.has_mouse();
        if hidden != self.hidden {
            self.window.set_cursor_visible(!hidden);
            self.hidden = hidden;
        }
    }

    fn frame(&mut self, pads: &mut Pads) -> Next {
        self.gpu.turn_begins();
        self.hold(false);
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        pads.poll(&mut self.actions);
        for felt in self.touches.step(now.duration_since(self.start)) {
            self.feel(felt);
        }
        self.actions.step();
        let turn = Turn {
            actions: &self.actions,
            dt,
            size: canvas(&self.window),
            scale: scale(&self.window),
            covered: covered(&self.window),
        };
        let next = self.app.frame(&turn, &mut self.gpu);
        self.gpu.turn_ends();
        self.rest = Rest::after(self.gpu.missed(), self.start.elapsed());
        next
    }
}

impl<G: App, B: FnOnce(&ActiveEventLoop) -> Result<Live<G>, Box<dyn Error>>> ApplicationHandler
    for Runner<G, B>
{
    fn resumed(&mut self, events: &ActiveEventLoop) {
        match self.boot.take().map(|boot| boot(events)) {
            Some(Ok(live)) => self.live = Some(live),
            Some(Err(e)) => {
                self.fail(&e);
                events.exit();
            }
            None => {}
        }
        if let Some(live) = &mut self.live {
            live.mouse.x11 = x11(events);
            live.away.suspended = false;
            live.rest = Rest::default();
            live.last = Instant::now();
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        if let Some(live) = &mut self.live {
            live.away.suspended = true;
            live.let_go();
            live.app.pause();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = &mut self.live else { return };
        if !live.rest.hear(&event, live.start.elapsed()) {
            return;
        }
        let was_shown = live.shown();
        let handled = live.app.window_event(&live.window, &event);
        live.mouse.hear(&mut live.actions, handled, &event);
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(_) => {
                live.gpu.resize(canvas(&live.window));
                live.gpu.refresh_rate(refreshes(&live.window));
            }
            WindowEvent::Moved(_) => live.gpu.refresh_rate(refreshes(&live.window)),
            WindowEvent::Occluded(occluded) => live.away.occluded = occluded,
            WindowEvent::Focused(focused) => {
                live.focused = focused;
                if !focused {
                    live.let_go();
                }
                live.hold(false);
            }
            WindowEvent::RedrawRequested => {
                if live.shown() && live.frame(&mut self.pads) == Next::Quit {
                    events.exit();
                }
            }
            WindowEvent::Touch(touch) => live.touch(handled, touch),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } if cfg!(target_family = "wasm") => live.hold(true),
            _ => {}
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

    fn exiting(&mut self, _: &ActiveEventLoop) {
        close(
            self.live.as_mut().map(|live| &mut live.app),
            &mut self.closed,
        );
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        #[cfg(target_os = "ios")]
        if let Some(live) = &self.live {
            crate::scene::join(&live.window);
        }
        let live = self.live.as_ref().filter(|live| live.shown());
        let left = live.and_then(|live| live.rest.left(live.start.elapsed()));
        events.set_control_flow(left.map_or(ControlFlow::Wait, ControlFlow::wait_duration));
        if let Some(live) = live
            && left.is_none()
        {
            live.window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests;
