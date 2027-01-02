use crate::{Rays, Traced, offscreen, on_window};
use loom_render::{Device, FrameStats, Gpu, GpuError, Scene, wgpu};
use std::ops::{Deref, DerefMut};

/// A `Gpu` with traced light where its player's hardware can, and just that `Gpu` anywhere else.
pub struct Live {
    pub gpu: Gpu,
    pub rays: Traced,
}

impl Live {
    /// The default list on `device`, which `offscreen` or `on_window` of this crate opened, with traced light before its lit pass.
    #[must_use]
    pub fn new(device: Device) -> Self {
        let mut gpu = Gpu::from(device);
        let rays = Traced::new(&mut gpu);
        Self { gpu, rays }
    }

    pub fn offscreen(size: (u32, u32), rays: Rays) -> Result<Self, GpuError> {
        offscreen(size, rays).map(Self::new)
    }

    pub fn on_window(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
        rays: Rays,
    ) -> Result<Self, GpuError> {
        on_window(window, size, rays).map(Self::new)
    }

    /// `Gpu::render`.
    pub fn render(&mut self, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.rays.render(&mut self.gpu, scene)
    }

    /// `Gpu::render_ahead`.
    pub fn render_ahead(&mut self, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.rays.render_ahead(&mut self.gpu, scene)
    }
}

impl Deref for Live {
    type Target = Gpu;

    fn deref(&self) -> &Gpu {
        &self.gpu
    }
}

impl DerefMut for Live {
    fn deref_mut(&mut self) -> &mut Gpu {
        &mut self.gpu
    }
}
