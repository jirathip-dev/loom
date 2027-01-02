use crate::{
    Ao, Bloom, Bounce, Contact, Cover, Decals, Device, Exposure, Falling, Focus, Frame, FrameStats,
    GpuError, Grade, Lamps, Lit, Module, Motion, Prepass, Reflections, Scene, Settle, Shadow,
    Shafts, Sky, Tone, Transparent,
};
use std::ops::{Deref, DerefMut};

const LUT_SIZE: u32 = 16;

macro_rules! default_modules {
    (($device:ident, $output:ident) $(
        $name:ident = $module:ident($($given:expr),*)$(.with_effects($($more:expr),*))?;
    )*) => {
        /// The default list in its order, each module fed the targets of the ones before; one whose effect the scene leaves off records nothing.
        pub struct DefaultModules {
            $(pub $name: $module,)*
        }

        impl DefaultModules {
            fn chained($device: &mut Device) -> Self {
                let $output = $device.output();
                $(let $name = $module::new($($given),*)$(.with_effects($($more),*))?;)*
                Self { $($name),* }
            }

            fn each(&mut self) -> impl Iterator<Item = (&'static str, &mut dyn Module)> {
                let all: [(_, &mut dyn Module); _] = [$((stringify!($name), &mut self.$name)),*];
                all.into_iter()
            }
        }

        impl Module for DefaultModules {
            fn record(&mut self, frame: &mut Frame<'_>) {
                self.each().for_each(|(_, module)| module.record(frame));
            }
        }
    };
}

default_modules! {
    (device, output)
    shadow = Shadow(device);
    lamps = Lamps(device);
    cover = Cover(device);
    prepass = Prepass(device).with_effects();
    contact = Contact(device, prepass.depth, prepass.normal);
    decals = Decals(device, prepass.depth, prepass.normal);
    ao = Ao(device, prepass.depth, prepass.normal);
    lit = Lit(device, prepass.depth, shadow.map, ao.occlusion)
        .with_effects(decals.paint, lamps.map, contact.shade);
    bounce = Bounce(device, lit.hdr, prepass.depth, prepass.normal);
    sky = Sky(device, lit.hdr, prepass.depth);
    shafts = Shafts(device, lit.hdr, prepass.depth, shadow.map);
    transparent = Transparent(device, lit.hdr, prepass.depth, shadow.map);
    reflections = Reflections(device, lit.hdr);
    motion = Motion(device, prepass.depth);
    settle = Settle(device, lit.hdr, prepass.depth, sky.share)
        .with_effects(device, transparent.light);
    focus = Focus(device, lit.hdr, prepass.depth, sky.share)
        .with_effects(device, transparent.light);
    falling = Falling(device, lit.hdr, prepass.depth, cover.map, [transparent.light, sky.share]);
    bloom = Bloom(device, lit.hdr).with_effects(sky.share);
    exposure = Exposure(device, lit.hdr).with_effects(prepass.depth);
    grade = Grade(device, LUT_SIZE, |colour| colour);
    tone = Tone(device, lit.hdr, output, Some(exposure.ev), Some(grade.lut))
        .with_effects(transparent.light, sky.share);
}

impl DefaultModules {
    /// Records the list with `more` just before its lit pass, for a pass that `Lit` is to read. What moved is drawn before `more`, so that it can look for its own last image by it.
    pub fn record_around(&mut self, frame: &mut Frame<'_>, mut more: impl FnMut(&mut Frame<'_>)) {
        let mut all: Vec<_> = self.each().collect();
        let lit = all.iter().take_while(|(name, _)| *name != "lit").count();
        let motion = all.iter().position(|(name, _)| *name == "motion");
        let mut record = |from: usize, many: usize, frame: &mut Frame<'_>| {
            let own = all.iter_mut().skip(from).take(many);
            own.for_each(|(_, module)| module.record(frame));
        };
        record(0, lit, frame);
        record(motion.unwrap_or(0), motion.map_or(0, |_| 1), frame);
        more(frame);
        record(lit, usize::MAX, frame);
    }

    pub fn new(device: &mut Device) -> Self {
        let mut made = Self::chained(device);
        made.shafts = (made.shafts)
            .with_effects(made.transparent.light)
            .with_open(made.sky.open);
        made.transparent = made.transparent.with_open(made.sky.open);
        made.lit = (made.lit)
            .with_reflections(made.reflections.seen)
            .with_weather(made.cover.map);
        made.settle = made.settle.with_motion(made.motion.moved);
        made
    }
}

/// A device and the default list on it: a mesh, a material or a resize goes straight to the device.
pub struct Gpu {
    pub device: Device,
    pub modules: DefaultModules,
}

impl Gpu {
    fn with(device: Result<Device, GpuError>) -> Result<Self, GpuError> {
        device.map(Self::from)
    }

    /// A GPU that renders into an image of `size` pixels, with no window.
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::with(Device::offscreen(size))
    }

    /// `offscreen` with an image in linear light, as `Device::offscreen_linear` has it.
    pub fn offscreen_linear(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::with(Device::offscreen_linear(size))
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

    /// `offscreen` for a page, which cannot wait for the browser's GPU.
    pub async fn offscreen_async(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::with(Device::offscreen_async(size).await)
    }

    /// `on_window` for a page, on a canvas (`wgpu::SurfaceTarget::Canvas`) or a window.
    pub async fn on_window_async(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        Self::with(Device::on_window_async(window, size).await)
    }

    /// Renders `scene` through the default list and waits for the GPU to finish it.
    pub fn render(&mut self, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.drawn(scene)?
            .map_or_else(|| Ok(FrameStats::default()), Frame::submit)
    }

    /// `render` that leaves the frame on the GPU, as `Frame::submit_ahead` does.
    pub fn render_ahead(&mut self, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.drawn(scene)?
            .map_or_else(|| Ok(FrameStats::default()), Frame::submit_ahead)
    }

    fn drawn(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError> {
        let mut frame = self.device.frame(scene)?;
        if let Some(frame) = &mut frame {
            self.modules.record(frame);
        }
        Ok(frame)
    }
}

impl From<Device> for Gpu {
    fn from(mut device: Device) -> Self {
        let modules = DefaultModules::new(&mut device);
        Self { device, modules }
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
