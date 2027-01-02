#![deny(unsafe_code)]

mod actions;
mod camera;
#[cfg(any(kani, test))]
mod curves;
mod follow;
#[cfg(kani)]
mod invariant_proofs;
#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", linux_devices)
)))]
mod no_pads;
mod pacer;
#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", linux_devices)
))]
mod pads;
#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", linux_devices)
)))]
use no_pads as pads;
mod rest;
mod run;
#[cfg(target_os = "ios")]
mod scene;
mod screen;
mod touch;
#[cfg(target_family = "wasm")]
mod web;

pub use actions::{Actions, Axis, Bind, Binds, Input, PadAxis, PadButton, Source};
pub use camera::{CameraRig, RigActions};
pub use follow::FollowCamera;
pub use loom_render::Gpu;
pub use pacer::Pacer;
#[cfg(not(target_family = "wasm"))]
pub use run::{run, run_on};
#[cfg(target_family = "wasm")]
pub use web::run_on_canvas;
pub use winit::event::{MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
pub use winit::keyboard::KeyCode;
pub use winit::window::{Fullscreen, Icon, Window};

/// A game's side of the loop: one call a displayed frame, and `closing` once, the last before the program ends, however it was asked to: by the app, its window or the desktop.
pub trait App {
    type Action: Copy + Ord;
    fn frame(&mut self, turn: &Turn<Self::Action>, gpu: &mut Gpu) -> Next;

    fn window_event(&mut self, _window: &Window, _event: &WindowEvent) -> Handled {
        Handled::No
    }

    fn pause(&mut self) {}

    fn closing(&mut self) {}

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

/// What one frame hands the app: the actions, the seconds since the last frame, the window's size, how many of its pixels make a point, and the edges a notch or a system bar may cover.
pub struct Turn<'a, A> {
    pub actions: &'a Actions<A>,
    pub dt: f32,
    pub size: (u32, u32),
    pub scale: f32,
    pub covered: Edges,
}

/// How far in from each edge of the window, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// Whether the loop goes on after a frame; iOS lets no app quit itself, so there it always does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Go,
    Quit,
}

/// The window to open: its title and its inner size in pixels; a phone gives it the whole screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSpec {
    pub title: String,
    pub size: (u32, u32),
}
