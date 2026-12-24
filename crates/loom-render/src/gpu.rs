use crate::{
    Ao, Bloom, Bounce, Contact, Decals, Device, Exposure, Focus, Frame, FrameStats, GpuError,
    Grade, Lamps, Lit, Module, Prepass, Scene, Settle, Shadow, Shafts, Sky, Tone, Transparent,
};
use std::ops::{Deref, DerefMut};

const LUT_SIZE: u32 = 16;

/// The default list in its order, each module fed the targets of the ones before; one whose effect the scene leaves off records nothing.
pub struct DefaultModules {
    pub shadow: Shadow,
    pub lamps: Lamps,
    pub prepass: Prepass,
    pub contact: Contact,
    pub decals: Decals,
    pub ao: Ao,
    pub lit: Lit,
    pub bounce: Bounce,
    pub sky: Sky,
    pub shafts: Shafts,
    pub transparent: Transparent,
    pub settle: Settle,
    pub focus: Focus,
    pub bloom: Bloom,
    pub exposure: Exposure,
    pub grade: Grade,
    pub tone: Tone,
}

impl DefaultModules {
    pub fn new(device: &mut Device) -> Self {
        let shadow = Shadow::new(device);
        let lamps = Lamps::new(device);
        let prepass = Prepass::new(device).with_effects();
        let contact = Contact::new(device, prepass.depth, prepass.normal);
        let decals = Decals::new(device, prepass.depth, prepass.normal);
        let ao = Ao::new(device, prepass.depth, prepass.normal);
        let lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion).with_effects(
            decals.paint,
            lamps.map,
            contact.shade,
        );
        let sky = Sky::new(device, lit.hdr, prepass.depth);
        let bounce = Bounce::new(device, lit.hdr, prepass.depth, prepass.normal);
        let transparent = Transparent::new(device, lit.hdr, prepass.depth, shadow.map);
        let shafts =
            Shafts::new(device, lit.hdr, prepass.depth, shadow.map).with_effects(transparent.light);
        let settle = Settle::new(device, lit.hdr, prepass.depth, sky.share)
            .with_effects(device, transparent.light);
        let focus = Focus::new(device, lit.hdr, prepass.depth, sky.share)
            .with_effects(device, transparent.light);
        let bloom = Bloom::new(device, lit.hdr).with_effects(sky.share);
        let exposure = Exposure::new(device, lit.hdr).with_effects(prepass.depth);
        let grade = Grade::new(device, LUT_SIZE, |colour| colour);
        let output = device.output();
        let tone = Tone::new(device, lit.hdr, output, Some(exposure.ev), Some(grade.lut))
            .with_effects(transparent.light, sky.share);
        Self {
            shadow,
            lamps,
            prepass,
            contact,
            decals,
            ao,
            lit,
            bounce,
            sky,
            shafts,
            transparent,
            settle,
            focus,
            bloom,
            exposure,
            grade,
            tone,
        }
    }
}

impl Module for DefaultModules {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.shadow.record(frame);
        self.lamps.record(frame);
        self.prepass.record(frame);
        self.contact.record(frame);
        self.decals.record(frame);
        self.ao.record(frame);
        self.lit.record(frame);
        self.bounce.record(frame);
        self.sky.record(frame);
        self.shafts.record(frame);
        self.transparent.record(frame);
        self.settle.record(frame);
        self.focus.record(frame);
        self.bloom.record(frame);
        self.exposure.record(frame);
        self.grade.record(frame);
        self.tone.record(frame);
    }
}

/// A device and the default list on it: a mesh, a material or a resize goes straight to the device.
pub struct Gpu {
    pub device: Device,
    pub modules: DefaultModules,
}

impl Gpu {
    fn with(device: Result<Device, GpuError>) -> Result<Self, GpuError> {
        let mut device = device?;
        let modules = DefaultModules::new(&mut device);
        Ok(Self { device, modules })
    }

    /// A GPU that renders into an image of `size` pixels, with no window.
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::with(Device::offscreen(size))
    }

    /// The default list on a recording device: no GPU, every pass logged.
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::with(Device::recording(size))
    }

    /// A GPU that presents each rendered frame to `window`, `size` pixels large.
    pub fn on_window(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        Self::with(Device::on_window(window, size))
    }

    /// Renders `scene` through the default list and waits for the GPU to finish it.
    pub fn render(&mut self, scene: &Scene) -> Result<FrameStats, GpuError> {
        let Some(mut frame) = self.device.frame(scene)? else {
            return Ok(FrameStats::default());
        };
        self.modules.record(&mut frame);
        frame.submit()
    }
}

impl Deref for Gpu {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.device
    }
}

impl DerefMut for Gpu {
    fn deref_mut(&mut self) -> &mut Device {
        &mut self.device
    }
}
