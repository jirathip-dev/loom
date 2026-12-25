#![forbid(unsafe_code)]

mod actions;
mod camera;
#[cfg(any(kani, test))]
mod curves;
mod follow;
#[cfg(kani)]
mod invariant_proofs;
mod pacer;
mod run;
#[cfg(target_family = "wasm")]
mod web;

pub use actions::{Actions, Axis, Bind, Binds, Input, PadAxis, PadButton, Source};
pub use camera::{CameraRig, RigActions};
pub use follow::FollowCamera;
pub use loom_render::Gpu;
pub use pacer::Pacer;
#[cfg(not(target_family = "wasm"))]
pub use run::run;
#[cfg(target_family = "wasm")]
pub use web::run_on_canvas;
pub use winit::event::{MouseButton, WindowEvent};
pub use winit::keyboard::KeyCode;
pub use winit::window::Window;

/// A game's side of the loop: one call a displayed frame.
pub trait App {
    type Action: Copy + Ord;
    fn frame(&mut self, turn: &Turn<Self::Action>, gpu: &mut Gpu) -> Next;

    fn window_event(&mut self, _window: &Window, _event: &WindowEvent) -> Handled {
        Handled::No
    }

    fn pointer(&self) -> Pointer {
        Pointer::Free
    }
}

/// Who has the mouse: the desktop, or the app alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    #[default]
    Free,
    Held,
}

/// Whether the app took a window event for itself, keeping it from the actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    Yes,
    No,
}

/// What one frame hands the app: the actions, the seconds since the last frame and the window's size.
pub struct Turn<'a, A> {
    pub actions: &'a Actions<A>,
    pub dt: f32,
    pub size: (u32, u32),
}

/// Whether the loop goes on after a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Go,
    Quit,
}

/// The window to open: its title and its inner size in pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSpec {
    pub title: String,
    pub size: (u32, u32),
}
