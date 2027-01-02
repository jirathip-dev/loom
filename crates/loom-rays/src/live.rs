use crate::{Rays, Shadows, offscreen, on_window};
use loom_render::{DefaultModules, Device, Frame, FrameStats, GpuError, Module, Scene, wgpu};
use std::ops::{Deref, DerefMut};

/// A `Gpu` whose sun casts traced shadows where its player's hardware can, and the shadow map's anywhere else.
pub struct Live {
    pub device: Device,
    pub modules: DefaultModules,
    /// None where the rays are off or the GPU has no ray hardware we know.
    pub shadows: Option<Shadows>,
}

impl Live {
    /// The default list on `device`, which `offscreen` or `on_window` of this crate opened, with the traced shadow before its lit pass.
    #[must_use]
    pub fn new(mut device: Device) -> Self {
        let mut modules = DefaultModules::new(&mut device);
        let (depth, normal) = (modules.prepass.depth, modules.prepass.normal);
        let shadows = Shadows::new(&mut device, depth, normal);
        if let Some(Shadows { shade, instead, .. }) = &shadows {
            modules.lit = (modules.lit).with_traced(&device, *shade, *instead);
        }
        Self {
            device,
            modules,
            shadows,
        }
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
        self.drawn(scene)?
            .map_or_else(|| Ok(FrameStats::default()), Frame::submit)
    }

    /// `Gpu::render_ahead`.
    pub fn render_ahead(&mut self, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.drawn(scene)?
            .map_or_else(|| Ok(FrameStats::default()), Frame::submit_ahead)
    }

    fn drawn(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError> {
        let mut frame = self.device.frame(scene)?;
        if let Some(frame) = &mut frame {
            self.modules.record_around(frame, |frame| {
                if let Some(shadows) = &mut self.shadows {
                    shadows.record(frame);
                }
            });
        }
        Ok(frame)
    }
}

impl Deref for Live {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.device
    }
}

impl DerefMut for Live {
    fn deref_mut(&mut self) -> &mut Device {
        &mut self.device
    }
}
