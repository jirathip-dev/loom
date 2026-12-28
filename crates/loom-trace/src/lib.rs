#![deny(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

#[cfg(any(target_family = "wasm", target_os = "ios"))]
compile_error!("loom-trace draws films: it does not build for the web or for iOS (R11)");

mod clean;
mod gpu;
mod grain;
mod keep;
mod paint;
mod pick;
mod reel;
mod scene;
mod shapes;
mod take;
mod words;

pub use paint::{Detail, PaintError, Painted, Painter};
use pick::RAYS;
pub use reel::{Missing, Reel};
use std::pin::pin;
use std::task::{Context, Poll, Waker};
pub use take::*;
pub use wgpu;

/// Why no GPU could be opened that traces rays; `NoRays` names those found, none with ray hardware we know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceError {
    NoAdapter(String),
    NoRays(String),
    NoDevice(String),
}

impl std::fmt::Display for TraceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(f, "no GPU: {why}"),
            Self::NoRays(name) => write!(f, "no ray hardware we know in {name}"),
            Self::NoDevice(why) => write!(f, "the GPU gave no device: {why}"),
        }
    }
}

impl std::error::Error for TraceError {}

/// A GPU opened with its ray hardware on, without a window.
#[derive(Clone, Debug)]
pub struct Tracer {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Tracer {
    /// The fastest GPU of this machine that has ray hardware, with all of its limits, or why there is none.
    pub fn open() -> Result<Self, TraceError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let found = waited(instance.enumerate_adapters(wgpu::Backends::all()));
        if found.is_empty() {
            return Err(TraceError::NoAdapter("wgpu finds none".to_owned()));
        }
        let names: Vec<String> = found.iter().map(|gpu| gpu.get_info().name).collect();
        let emulates = pick::radv_emulates(|name| {
            std::env::var_os(name).map(|options| options.to_string_lossy().into_owned())
        });
        let adapter = pick::fastest(found, emulates, |gpu| (gpu.get_info(), gpu.features()))
            .ok_or_else(|| TraceError::NoRays(names.join(", ")))?;
        let wanted = wgpu::DeviceDescriptor {
            label: Some("loom-trace"),
            required_features: RAYS,
            required_limits: adapter.limits(),
            experimental_features: experimental(),
            ..wgpu::DeviceDescriptor::default()
        };
        let (device, queue) = waited(adapter.request_device(&wanted))
            .map_err(|e| TraceError::NoDevice(e.to_string()))?;
        Ok(Self {
            adapter,
            device,
            queue,
        })
    }
}

#[allow(
    unsafe_code,
    reason = "wgpu hands out its ray queries by no safe call (R5, decision 011)"
)]
fn experimental() -> wgpu::ExperimentalFeatures {
    // SAFETY: experimental features may hold bugs that cause undefined behaviour; we accept that for films alone, and report any we find to wgpu.
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

fn waited<T>(answer: impl Future<Output = T>) -> T {
    let mut answer = pin!(answer);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(answer) = answer.as_mut().poll(&mut context) {
            return answer;
        }
        std::thread::yield_now();
    }
}
