mod effects;
mod face;
mod figures;
mod frame;
mod open;
mod sheer;
mod skinning;
mod uniform;

pub use effects::{EffectsUniform, Features, LAMP_AXES};
pub use face::Face;
pub use frame::{Attach, FRAMES_IN_FLIGHT, Frame, FrameTarget, Load, Module, Pass, Recorded};
pub use uniform::{CASCADES, MAX_POINT_LIGHTS, SceneUniform};

use crate::figure::Hull;
use crate::recipe::{
    Binding, HDR, extent, filled, group, layout, read_texture, read_texture_async, sampler,
    uniform, upload_2d,
};
use crate::{
    GpuError, Material, MaterialId, MeshId, PbrSurface, Skin, TextureId, Translucent, Vertex, Water,
};
use glam::{Mat4, Vec3};
use std::collections::VecDeque;
use std::sync::OnceLock;
use wgpu::{BufferUsages, TextureFormat};

type Window = (wgpu::Surface<'static>, wgpu::SurfaceConfiguration);

struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    reach: f32,
    corners: u32,
    skins: Option<wgpu::Buffer>,
    hull: Hull,
}

/// The caller's GPU: the wgpu device and queue, the uploaded meshes, textures and materials, and every target.
pub struct Device {
    wgpu: wgpu::Device,
    queue: wgpu::Queue,
    recording: bool,
    scene_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    scene: wgpu::Buffer,
    scene_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    flat: wgpu::TextureView,
    white: wgpu::TextureView,
    effects: effects::Shared,
    targets: Table,
    output: Target,
    blank: Target,
    meshes: Vec<Option<Mesh>>,
    coats: Vec<Option<figures::Fur>>,
    skinning: skinning::Skinning,
    textures: Vec<wgpu::TextureView>,
    materials: Vec<wgpu::BindGroup>,
    window: Option<Window>,
    in_flight: VecDeque<wgpu::SubmissionIndex>,
    recorded: Vec<Recorded>,
    past: Option<Mat4>,
    wrote: Vec<Target>,
    phase: u16,
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pixels: &[u8],
    size: (u32, u32),
) -> wgpu::TextureView {
    let whole = extent(size);
    let len = u64::from(whole.width) * u64::from(whole.height) * 4;
    let mut data = pixels.to_vec();
    data.resize(usize::try_from(len).unwrap_or(0), 0);
    let format = TextureFormat::Rgba8Unorm;
    upload_2d(device, queue, "texture", format, (&data, size))
}

fn configure(
    surface: wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    size: (u32, u32),
) -> Result<Window, GpuError> {
    let formats = surface.get_capabilities(adapter).formats;
    let format = formats
        .iter()
        .copied()
        .find(wgpu::TextureFormat::is_srgb)
        .or(formats.first().copied())
        .ok_or_else(|| GpuError::NoSurface("the adapter cannot present to it".into()))?;
    let seen = open::seen(format);
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width: size.0.max(1),
        height: size.1.max(1),
        desired_maximum_frame_latency: 2,
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats: (seen != format).then_some(seen).into_iter().collect(),
    };
    surface.configure(device, &config);
    Ok((surface, config))
}

fn acquire(
    window: Option<&Window>,
    device: &wgpu::Device,
) -> Result<Option<(wgpu::SurfaceTexture, wgpu::TextureView)>, GpuError> {
    let Some((surface, config)) = window else {
        return Ok(None);
    };
    match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame) => {
            let view = wgpu::TextureViewDescriptor {
                format: Some(open::seen(config.format)),
                ..wgpu::TextureViewDescriptor::default()
            };
            let view = frame.texture.create_view(&view);
            Ok(Some((frame, view)))
        }
        wgpu::CurrentSurfaceTexture::Suboptimal(_)
        | wgpu::CurrentSurfaceTexture::Outdated
        | wgpu::CurrentSurfaceTexture::Lost => {
            surface.configure(device, config);
            Ok(None)
        }
        wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Ok(None),
        wgpu::CurrentSurfaceTexture::Validation => {
            Err(GpuError::NoSurface("acquiring a frame failed".into()))
        }
    }
}

impl Device {
    /// A device that renders into an image of `size` pixels, with no window.
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError> {
        let instance = wgpu::InstanceDescriptor::new_without_display_handle();
        open::waited(Self::open(instance, None, size))
    }

    /// A device on wgpu's noop backend: no GPU, every call still validated, every pass logged.
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError> {
        let mut instance = wgpu::InstanceDescriptor::new_without_display_handle();
        instance.backends = wgpu::Backends::NOOP;
        instance.backend_options.noop = wgpu::NoopBackendOptions::enabled();
        let device = open::waited(Self::open(instance, None, size))?;
        Ok(Self {
            recording: true,
            ..device
        })
    }

    /// A device that presents each rendered frame to `window`, `size` pixels large.
    pub fn on_window(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        let instance = wgpu::InstanceDescriptor::new_without_display_handle();
        open::waited(Self::open(instance, Some(window.into()), size))
    }

    async fn open(
        instance: wgpu::InstanceDescriptor,
        window: Option<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        open::supported(&instance).await?;
        let instance = wgpu::Instance::new(instance);
        let surface = window
            .map(|window| instance.create_surface(window))
            .transpose()
            .map_err(|e| GpuError::NoSurface(e.to_string()))?;
        let wanted = wgpu::RequestAdapterOptions {
            compatible_surface: surface.as_ref(),
            ..wgpu::RequestAdapterOptions::default()
        };
        let adapter = instance
            .request_adapter(&wanted)
            .await
            .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let (gpu, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| GpuError::NoDevice(e.to_string()))?;
        let window = surface
            .map(|surface| configure(surface, &adapter, &gpu, size))
            .transpose()?;
        let scene_layout = layout(&gpu, "scene", &[Binding::Uniform]);
        let material = [Binding::Uniform, Binding::Filtered, Binding::Sampler];
        let scene = uniform::<SceneUniform>(&gpu, "scene");
        let mut targets = Table::new(gpu.clone(), size);
        let output = targets.add(match &window {
            Some((_, config)) => TargetSpec::fixed("output", open::seen(config.format), (1, 1), 1),
            None => TargetSpec::screen("output", TextureFormat::Rgba8UnormSrgb),
        });
        let blank = targets.add(TargetSpec::blank());
        let white = upload(&gpu, &queue, &[255; 4], (1, 1));
        Ok(Self {
            effects: effects::Shared::new(&gpu, &white),
            white,
            flat: upload(&gpu, &queue, &[128, 128, 255, 255], (1, 1)),
            recording: false,
            scene_group: group(&gpu, &scene_layout, &[scene.as_entire_binding()]),
            scene_layout,
            material_layout: layout(&gpu, "material", &material),
            scene,
            sampler: sampler(&gpu, wgpu::AddressMode::Repeat),
            targets,
            output,
            blank,
            meshes: Vec::new(),
            coats: Vec::new(),
            skinning: skinning::Skinning::default(),
            textures: Vec::new(),
            materials: Vec::new(),
            window,
            in_flight: VecDeque::new(),
            recorded: Vec::new(),
            past: None,
            wrote: Vec::new(),
            phase: 0,
            wgpu: gpu,
            queue,
        })
    }

    pub fn wgpu(&self) -> &wgpu::Device {
        &self.wgpu
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Bind group 0 of every pass that reads the eye, the light and the cascades.
    pub fn scene_layout(&self) -> &wgpu::BindGroupLayout {
        &self.scene_layout
    }

    /// The bind group of the effects uniform and the visibility mask, `recipe::EFFECTS` in WGSL.
    pub fn effects_layout(&self) -> &wgpu::BindGroupLayout {
        &self.effects.layout
    }

    /// The one material model's bind group layout.
    pub fn material_layout(&self) -> &wgpu::BindGroupLayout {
        &self.material_layout
    }

    /// Makes a target; a screen-sized one is made again on each resize.
    pub fn target(&mut self, spec: TargetSpec) -> Target {
        self.targets.add(spec)
    }

    /// The frame's last image: the window's, or the one `pixels` reads.
    pub fn output(&self) -> Target {
        self.output
    }

    /// The one texel of zeros a pass reads in place of a target it was given none of.
    pub fn blank(&self) -> Target {
        self.blank
    }

    pub fn format(&self, target: Target) -> wgpu::TextureFormat {
        self.targets.spec(target).format
    }

    /// The passes of the last submitted frame, in order.
    pub fn recorded(&self) -> &[Recorded] {
        &self.recorded
    }

    /// Resizes every screen-sized target, and the window's surface on a window.
    pub fn resize(&mut self, size: (u32, u32)) {
        self.past = None;
        self.targets.resize(size);
        if let Some((surface, config)) = &mut self.window {
            config.width = size.0.max(1);
            config.height = size.1.max(1);
            surface.configure(&self.wgpu, config);
        }
    }

    pub fn mesh(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshId {
        self.upload_mesh(vertices, indices, None, Hull::rigid(vertices))
    }

    fn upload_mesh(
        &mut self,
        vertices: &[Vertex],
        indices: &[u32],
        skins: Option<&[Skin]>,
        hull: Hull,
    ) -> MeshId {
        let read = BufferUsages::STORAGE;
        let (corners, order) = (
            bytemuck::cast_slice(vertices),
            bytemuck::cast_slice(indices),
        );
        let mesh = Mesh {
            vertices: filled(&self.wgpu, "vertices", corners, BufferUsages::VERTEX | read),
            indices: filled(&self.wgpu, "indices", order, BufferUsages::INDEX),
            count: indices.len().try_into().unwrap_or(u32::MAX),
            reach: vertices
                .iter()
                .map(|corner| Vec3::from_array(corner.at).length())
                .fold(0.0, f32::max),
            corners: vertices.len().try_into().unwrap_or(u32::MAX),
            skins: skins
                .map(|skins| filled(&self.wgpu, "skins", bytemuck::cast_slice(skins), read)),
            hull,
        };
        self.meshes.push(Some(mesh));
        MeshId(self.meshes.len() - 1)
    }

    pub fn free(&mut self, mesh: MeshId) {
        if let Some(slot) = self.meshes.get_mut(mesh.0) {
            *slot = None;
        }
    }

    /// An RGBA8 texture: in a fibre texture, rgb is the tangent-space normal and alpha the fibre's shade.
    pub fn texture(&mut self, pixels: &[u8], size: (u32, u32)) -> TextureId {
        self.textures
            .push(upload(&self.wgpu, &self.queue, pixels, size));
        TextureId(self.textures.len() - 1)
    }

    pub fn material(&mut self, material: &Material) -> MaterialId {
        self.bind_material("material", &material.uniform(), Some(material.fibre))
    }

    /// Registers a metallic, emissive and world-triplanar PBR surface material on this device.
    pub fn surface(&mut self, surface: &PbrSurface) -> MaterialId {
        self.bind_material("surface", &surface.uniform(), Some(surface.texture))
    }

    /// Uploads an animated water surface material (mesh vertex alpha × `tint[3]` encodes shallowness: `0` deep, `1` shoreline foam).
    pub fn water(&mut self, water: &Water) -> MaterialId {
        self.bind_material("water", &water.uniform(), None)
    }

    /// Registers a blended surface for `Scene::translucent`.
    pub fn translucent(&mut self, surface: &Translucent) -> MaterialId {
        self.bind_material("translucent", &surface.uniform(), None)
    }

    fn bind_material(
        &mut self,
        label: &str,
        values: &[u32; 32],
        texture: Option<TextureId>,
    ) -> MaterialId {
        let values = bytemuck::bytes_of(values);
        let uniform = filled(&self.wgpu, label, values, BufferUsages::UNIFORM);
        let view = texture
            .and_then(|id| self.textures.get(id.0))
            .unwrap_or(&self.flat);
        let reads = [
            uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(view),
            wgpu::BindingResource::Sampler(&self.sampler),
        ];
        let bound = group(&self.wgpu, &self.material_layout, &reads);
        self.materials.push(bound);
        MaterialId(self.materials.len() - 1)
    }

    /// The last image rendered offscreen: RGBA8 in sRGB, row by row from the top left.
    pub fn pixels(&mut self) -> Result<Vec<u8>, GpuError> {
        read_texture(&self.wgpu, &self.queue, self.kept()?)
    }

    /// `pixels` that never waits: a page awaits it.
    pub async fn pixels_async(&mut self) -> Result<Vec<u8>, GpuError> {
        read_texture_async(&self.wgpu, &self.queue, self.kept()?).await
    }

    fn kept(&self) -> Result<&wgpu::Texture, GpuError> {
        if self.window.is_some() {
            return Err(GpuError::Readback("a window's frames are not kept".into()));
        }
        if self.recording {
            return Err(GpuError::Readback(
                "a recording device draws nothing".into(),
            ));
        }
        Ok(self.targets.texture(self.output))
    }
}

/// A texture in one device's table, drawn into by one module and read by others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target(usize);

/// What a target is: its label in the pass log, its format and its size.
#[derive(Clone, Copy, Debug)]
pub struct TargetSpec {
    pub label: &'static str,
    pub format: TextureFormat,
    pub extent: Extent,
}

impl TargetSpec {
    /// A target of the screen's size.
    #[must_use]
    pub fn screen(label: &'static str, format: TextureFormat) -> Self {
        Self {
            label,
            format,
            extent: Extent::Screen,
        }
    }

    /// The screen's size, each side halved `times` times.
    #[must_use]
    pub fn halved(label: &'static str, format: TextureFormat, times: u32) -> Self {
        Self {
            extent: Extent::Halved(times),
            ..Self::screen(label, format)
        }
    }

    /// A size of its own, that a resize leaves alone.
    #[must_use]
    pub fn fixed(
        label: &'static str,
        format: TextureFormat,
        (width, height): (u32, u32),
        layers: u32,
    ) -> Self {
        Self {
            extent: Extent::Fixed {
                width,
                height,
                layers,
            },
            ..Self::screen(label, format)
        }
    }

    /// One texel of zeros, for a pass to read in place of a target it was given none of.
    #[must_use]
    pub fn blank() -> Self {
        Self::fixed("blank", HDR, (1, 1), 1)
    }
}

/// A target's size: the screen's or a part of it, made again on a resize, or its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Screen,
    Halved(u32),
    Fixed {
        width: u32,
        height: u32,
        layers: u32,
    },
}

struct Entry {
    spec: TargetSpec,
    made: OnceLock<(wgpu::Texture, wgpu::TextureView)>,
}

struct Table {
    device: wgpu::Device,
    size: (u32, u32),
    entries: Vec<Entry>,
}

fn make(
    device: &wgpu::Device,
    size: (u32, u32),
    spec: TargetSpec,
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = match spec.extent {
        Extent::Screen => extent(size),
        Extent::Halved(times) => extent((
            size.0.checked_shr(times).unwrap_or(0),
            size.1.checked_shr(times).unwrap_or(0),
        )),
        Extent::Fixed {
            width,
            height,
            layers,
        } => wgpu::Extent3d {
            depth_or_array_layers: layers.max(1),
            ..extent((width, height))
        },
    };
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC;
    if !spec.format.is_depth_stencil_format() {
        usage |= wgpu::TextureUsages::COPY_DST;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(spec.label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: spec.format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

impl Table {
    fn new(device: wgpu::Device, size: (u32, u32)) -> Self {
        Self {
            device,
            size,
            entries: Vec::new(),
        }
    }

    fn add(&mut self, spec: TargetSpec) -> Target {
        self.entries.push(Entry {
            spec,
            made: OnceLock::new(),
        });
        Target(self.entries.len() - 1)
    }

    fn resize(&mut self, size: (u32, u32)) {
        self.size = size;
        for entry in &mut self.entries {
            if !matches!(entry.spec.extent, Extent::Fixed { .. }) {
                entry.made = OnceLock::new();
            }
        }
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "a Target is made only by this table, which never shrinks"
    )]
    fn entry(&self, target: Target) -> &Entry {
        &self.entries[target.0]
    }

    fn made(&self, target: Target) -> &(wgpu::Texture, wgpu::TextureView) {
        let entry = self.entry(target);
        entry
            .made
            .get_or_init(|| make(&self.device, self.size, entry.spec))
    }

    fn spec(&self, target: Target) -> TargetSpec {
        self.entry(target).spec
    }

    fn texture(&self, target: Target) -> &wgpu::Texture {
        &self.made(target).0
    }

    fn view(&self, target: Target) -> &wgpu::TextureView {
        &self.made(target).1
    }

    fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView {
        self.texture(target)
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..wgpu::TextureViewDescriptor::default()
            })
    }
}
