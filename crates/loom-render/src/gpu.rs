use crate::{
    Ao, Bloom, Decals, Device, Exposure, Frame, FrameStats, GpuError, Grade, Lamps, Lit, Material,
    MaterialId, MeshId, Module, PbrSurface, Prepass, Scene, Shadow, Sky, TextureId, Tone,
    Translucent, Transparent, Vertex, Water,
};

const LUT_SIZE: u32 = 16;

/// The default list in its order, each module fed the targets of the ones before; lamps, decals and transparent record nothing for a scene that has none.
pub struct DefaultModules {
    pub shadow: Shadow,
    pub lamps: Lamps,
    pub prepass: Prepass,
    pub decals: Decals,
    pub ao: Ao,
    pub lit: Lit,
    pub sky: Sky,
    pub transparent: Transparent,
    pub bloom: Bloom,
    pub exposure: Exposure,
    pub grade: Grade,
    pub tone: Tone,
}

impl DefaultModules {
    pub fn new(device: &mut Device) -> Self {
        let shadow = Shadow::new(device);
        let lamps = Lamps::new(device);
        let prepass = Prepass::new(device).with_effects(device);
        let decals = Decals::new(device, prepass.depth, prepass.normal);
        let ao = Ao::new(device, prepass.depth, prepass.normal);
        let lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion).with_effects(
            device,
            decals.paint,
            lamps.map,
        );
        let sky = Sky::new(device, lit.hdr, prepass.depth);
        let transparent = Transparent::new(device, lit.hdr, prepass.depth, shadow.map);
        let bloom = Bloom::new(device, lit.hdr);
        let exposure = Exposure::new(device, lit.hdr).with_effects(device, prepass.depth);
        let grade = Grade::new(device, LUT_SIZE, |colour| colour);
        let output = device.output();
        let tone = Tone::new(device, lit.hdr, output, Some(exposure.ev), Some(grade.lut))
            .with_effects(transparent.light);
        Self {
            shadow,
            lamps,
            prepass,
            decals,
            ao,
            lit,
            sky,
            transparent,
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
        self.decals.record(frame);
        self.ao.record(frame);
        self.lit.record(frame);
        self.sky.record(frame);
        self.transparent.record(frame);
        self.bloom.record(frame);
        self.exposure.record(frame);
        self.grade.record(frame);
        self.tone.record(frame);
    }
}

/// A device and the default list on it.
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

    pub fn resize(&mut self, size: (u32, u32)) {
        self.device.resize(size);
    }

    pub fn mesh(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshId {
        self.device.mesh(vertices, indices)
    }

    pub fn free(&mut self, mesh: MeshId) {
        self.device.free(mesh);
    }

    pub fn texture(&mut self, pixels: &[u8], size: (u32, u32)) -> TextureId {
        self.device.texture(pixels, size)
    }

    pub fn material(&mut self, material: &Material) -> MaterialId {
        self.device.material(material)
    }

    pub fn surface(&mut self, surface: &PbrSurface) -> MaterialId {
        self.device.surface(surface)
    }

    pub fn water(&mut self, water: &Water) -> MaterialId {
        self.device.water(water)
    }

    pub fn translucent(&mut self, surface: &Translucent) -> MaterialId {
        self.device.translucent(surface)
    }

    pub fn pixels(&mut self) -> Result<Vec<u8>, GpuError> {
        self.device.pixels()
    }
}
