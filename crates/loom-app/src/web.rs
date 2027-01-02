use crate::run::{Live, Runner, started};
use crate::{App, Binds, Gpu};
use loom_render::Device;
use loom_render::wgpu::{SurfaceTarget, web_sys};
use std::error::Error;
use std::sync::Arc;
use web_sys::{HtmlCanvasElement, js_sys::Reflect, wasm_bindgen::JsValue};
use winit::dpi::LogicalSize;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys, WindowExtWebSys};
use winit::window::Window;

fn pixels(canvas: &HtmlCanvasElement) -> (u32, u32) {
    let ratio = web_sys::window().map_or(1.0, |window| window.device_pixel_ratio());
    LogicalSize::new(canvas.client_width(), canvas.client_height())
        .to_physical::<u32>(ratio)
        .into()
}

/// Whether the browser has given the window's canvas the mouse; `winit` reports neither a refusal nor an Escape.
pub fn locked(window: &Window) -> bool {
    window.canvas().is_some_and(|canvas| {
        Reflect::get(&canvas.get_root_node(), &"pointerLockElement".into())
            .is_ok_and(|holder| holder == JsValue::from(canvas))
    })
}

/// Opens the GPU on `canvas`, makes the app with `start` and leaves its loop running; after an error nothing runs, so the page can show something else.
pub async fn run_on_canvas<G: App + 'static>(
    canvas: HtmlCanvasElement,
    binds: Binds<G::Action>,
    start: impl FnOnce(&mut Gpu) -> G,
) -> Result<(), Box<dyn Error>> {
    let events = EventLoop::new()?;
    let surface = SurfaceTarget::Canvas(canvas.clone());
    let device = Device::on_window_async(surface, pixels(&canvas)).await;
    let (gpu, app) = started(device, start)?;
    events.spawn_app(Runner::new(move |events: &ActiveEventLoop| {
        let attributes = Window::default_attributes()
            .with_active(false)
            .with_canvas(Some(canvas));
        let window = Arc::new(events.create_window(attributes)?);
        Ok(Live::new(window, gpu, app, binds))
    }));
    Ok(())
}
