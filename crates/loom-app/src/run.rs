use crate::actions::Pads;
use crate::{Actions, App, Binds, Gpu, Handled, Input, Next, Pointer, Turn, WindowSpec};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

const PIXELS_A_LINE: f32 = 20.0;

struct Live<G: App> {
    window: Arc<Window>,
    gpu: Gpu,
    app: G,
    actions: Actions<G::Action>,
    last: Instant,
    cursor: Option<PhysicalPosition<f32>>,
    occluded: bool,
    focused: bool,
    pointer: Pointer,
}

struct Runner<G: App, S> {
    spec: WindowSpec,
    boot: Option<(Binds<G::Action>, S)>,
    live: Option<Live<G>>,
    pads: Pads,
    failed: bool,
}

/// Opens the window, makes the app with `start` once the GPU is ready, then calls its `frame` each display refresh.
pub fn run<G: App>(
    window: WindowSpec,
    binds: Binds<G::Action>,
    start: impl FnOnce(&mut Gpu) -> G,
) -> ExitCode {
    let mut runner = Runner {
        spec: window,
        boot: Some((binds, start)),
        live: None,
        pads: Pads::new(),
        failed: false,
    };
    if let Err(e) = EventLoop::new().and_then(|events| events.run_app(&mut runner)) {
        runner.fail(&e);
    }
    ExitCode::from(u8::from(runner.failed))
}

impl<G: App, S: FnOnce(&mut Gpu) -> G> Runner<G, S> {
    #[allow(
        clippy::print_stderr,
        reason = "run is the binary's edge: a failed start is told once"
    )]
    fn fail(&mut self, why: &dyn std::fmt::Display) {
        eprintln!("loom-app: {why}");
        self.failed = true;
    }

    fn boot(&mut self, events: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        let Some((binds, start)) = self.boot.take() else {
            return Ok(());
        };
        let attributes = Window::default_attributes()
            .with_title(self.spec.title.clone())
            .with_inner_size(PhysicalSize::new(self.spec.size.0, self.spec.size.1));
        let window = Arc::new(events.create_window(attributes)?);
        let size = window.inner_size();
        let mut gpu = Gpu::on_window(Arc::clone(&window), (size.width, size.height))?;
        let app = start(&mut gpu);
        let focused = window.has_focus();
        self.live = Some(Live {
            window,
            gpu,
            app,
            actions: Actions::new(binds),
            last: Instant::now(),
            cursor: None,
            occluded: false,
            focused,
            pointer: Pointer::Free,
        });
        Ok(())
    }
}

fn fold<A: Copy + Ord>(
    actions: &mut Actions<A>,
    cursor: &mut Option<PhysicalPosition<f32>>,
    handled: Handled,
    event: &WindowEvent,
) {
    if handled == Handled::Yes {
        return;
    }
    let input = match event {
        WindowEvent::KeyboardInput { event, .. } => match event.physical_key {
            PhysicalKey::Code(key) => Input::Key(key, event.state.is_pressed()),
            PhysicalKey::Unidentified(_) => return,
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
    actions.feed(input);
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

impl<G: App> Live<G> {
    fn shown(&self) -> bool {
        let size = self.window.inner_size();
        !self.occluded && size.width > 0 && size.height > 0
    }

    fn hold(&mut self) {
        let wanted = if self.focused {
            self.app.pointer()
        } else {
            Pointer::Free
        };
        if wanted == self.pointer {
            return;
        }
        let taken = match wanted {
            Pointer::Free => self.window.set_cursor_grab(CursorGrabMode::None),
            Pointer::Held => self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined)),
        };
        if taken.is_ok() {
            self.window.set_cursor_visible(wanted == Pointer::Free);
            (self.pointer, self.cursor) = (wanted, None);
        }
    }

    fn frame(&mut self, pads: &mut Pads) -> Next {
        self.hold();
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

impl<G: App, S: FnOnce(&mut Gpu) -> G> ApplicationHandler for Runner<G, S> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Err(e) = self.boot(events) {
            self.fail(&e);
            events.exit();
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
                live.hold();
            }
            WindowEvent::RedrawRequested => {
                if live.frame(&mut self.pads) == Next::Quit {
                    events.exit();
                }
            }
            other => fold(&mut live.actions, &mut live.cursor, handled, &other),
        }
        if !was_shown && live.shown() {
            live.last = Instant::now();
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let Some(live) = &mut self.live
            && live.pointer == Pointer::Held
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
    use super::{fold, looked};
    use crate::{Actions, Axis, Bind, Binds, Handled, MouseButton, Source};
    use winit::event::{DeviceEvent, DeviceId, ElementState, WindowEvent};

    fn clicked(handled: Handled) -> bool {
        let mut actions = Actions::new(Binds(vec![(
            0_u8,
            Bind {
                from: Source::Mouse(MouseButton::Left),
                scale: 1.0,
            },
        )]));
        let click = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        };
        fold(&mut actions, &mut None, handled, &click);
        actions.step();
        actions.pressed(0)
    }

    #[test]
    fn an_event_the_app_handled_drives_no_action() {
        assert!(!clicked(Handled::Yes));
        assert!(clicked(Handled::No));
    }
    #[test]
    fn the_mouse_turns_the_look_and_only_for_a_frame() {
        let bind = |axis| Bind {
            from: Source::Look(axis),
            scale: 0.01,
        };
        let mut actions = Actions::new(Binds(vec![(0_u8, bind(Axis::X)), (1, bind(Axis::Y))]));
        let moved = |x, y| looked(&DeviceEvent::MouseMotion { delta: (x, y) });
        for input in [moved(12.0, -4.0), moved(8.0, -6.0)] {
            assert!(input.is_some_and(|input| {
                actions.feed(input);
                true
            }));
        }
        actions.step();
        assert!((actions.value(0) - 0.2).abs() < 1e-6);
        assert!((actions.value(1) + 0.1).abs() < 1e-6);
        actions.step();
        assert!(!actions.held(0) && !actions.held(1));
        assert!(looked(&DeviceEvent::Added).is_none());
    }
}
