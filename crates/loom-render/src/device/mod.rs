mod drawn;
mod effects;
mod frame;
mod sheer;
mod surface;
mod targets;
mod uniform;

pub use drawn::Face;
pub use effects::{EffectsUniform, Features, LAMP_AXES};
pub use frame::{Attach, Frame, FrameTarget, Load, Module, Pass, Recorded};
pub use targets::{Extent, Target, TargetSpec};
pub use uniform::{CASCADES, MAX_POINT_LIGHTS, SceneUniform};

use crate::recipe::{entry, group, layout, texture, uniform};
use crate::{
    GpuError, Material, MaterialId, MeshId, PbrSurface, TextureId, Translucent, Vertex, Water,
};
use glam::{Mat4, Vec3};
use surface::Window;
use targets::{Table, extent};
use wgpu::util::DeviceExt;
use wgpu::{BindingType, ShaderStages, TextureSampleType, TextureViewDimension};

const ROW_ALIGN: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    reach: f32,
}

/// The caller's GPU: the wgpu device and queue, the uploaded meshes, textures and materials, and every target.
pub struct Device {
    wgpu: wgpu::Device,
    queue: wgpu::Queue,
    size: (u32, u32),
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
    meshes: Vec<Option<Mesh>>,
    textures: Vec<wgpu::TextureView>,
    materials: Vec<wgpu::BindGroup>,
    window: Option<Window>,
    recorded: Vec<Recorded>,
    past: Option<Mat4>,
    wrote: Vec<Target>,
    phase: u16,
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pixels: &[u8],
    size: (u32, u32),
) -> wgpu::TextureView {
    let size = extent(size);
    let len = usize::try_from(u64::from(size.width) * u64::from(size.height) * 4).unwrap_or(0);
    let data: Vec<u8> = pixels
        .iter()
        .copied()
        .chain(std::iter::repeat(0))
        .take(len)
        .collect();
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &data,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), GpuError> {
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface: surface,
        ..wgpu::RequestAdapterOptions::default()
    }))
    .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .map_err(|e| GpuError::NoDevice(e.to_string()))?;
    Ok((adapter, device, queue))
}

fn layouts(device: &wgpu::Device) -> (wgpu::BindGroupLayout, wgpu::BindGroupLayout) {
    let scene_layout = layout(
        device,
        "scene",
        &[uniform(0, ShaderStages::VERTEX_FRAGMENT)],
    );
    let material_layout = layout(
        device,
        "material",
        &[
            uniform(0, ShaderStages::FRAGMENT),
            texture(
                1,
                TextureSampleType::Float { filterable: true },
                TextureViewDimension::D2,
            ),
            entry(
                2,
                ShaderStages::FRAGMENT,
                BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    );
    (scene_layout, material_layout)
}

fn output_spec(window: Option<&Window>) -> TargetSpec {
    match window {
        Some((_, config)) => TargetSpec {
            label: "output",
            format: config.format,
            extent: Extent::Fixed {
                width: 1,
                height: 1,
                layers: 1,
            },
        },
        None => TargetSpec {
            label: "output",
            format: OUTPUT,
            extent: Extent::Screen,
        },
    }
}

impl Device {
    /// A device that renders into an image of `size` pixels, with no window.
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (_, device, queue) = adapter(&instance, None)?;
        Ok(Self::new(device, queue, size, None, false))
    }

    /// A device on wgpu's noop backend: no GPU, every call still validated, every pass logged.
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::NOOP,
            backend_options: wgpu::BackendOptions {
                noop: wgpu::NoopBackendOptions::enabled(),
                ..wgpu::BackendOptions::default()
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let (_, device, queue) = adapter(&instance, None)?;
        Ok(Self::new(device, queue, size, None, true))
    }

    /// A device that presents each rendered frame to `window`, `size` pixels large.
    pub fn on_window(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window)
            .map_err(|e| GpuError::NoSurface(e.to_string()))?;
        let (adapter, device, queue) = adapter(&instance, Some(&surface))?;
        let config = surface::configure(&surface, &adapter, &device, size)?;
        Ok(Self::new(
            device,
            queue,
            size,
            Some((surface, config)),
            false,
        ))
    }

    fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        size: (u32, u32),
        window: Option<Window>,
        recording: bool,
    ) -> Self {
        let (scene_layout, material_layout) = layouts(&device);
        let scene = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene"),
            size: size_of::<SceneUniform>().try_into().unwrap_or(0),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let scene_group = group(&device, &scene_layout, &[scene.as_entire_binding()]);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let mut targets = Table::new(device.clone(), size);
        let output = targets.add(output_spec(window.as_ref()));
        let white = upload(&device, &queue, &[255; 4], (1, 1));
        Self {
            effects: effects::Shared::new(&device, &white),
            white,
            flat: upload(&device, &queue, &[128, 128, 255, 255], (1, 1)),
            wgpu: device,
            queue,
            size,
            recording,
            scene_layout,
            material_layout,
            scene,
            scene_group,
            sampler,
            targets,
            output,
            meshes: Vec::new(),
            textures: Vec::new(),
            materials: Vec::new(),
            window,
            recorded: Vec::new(),
            past: None,
            wrote: Vec::new(),
            phase: 0,
        }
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

    pub fn format(&self, target: Target) -> wgpu::TextureFormat {
        self.targets.spec(target).format
    }

    /// The passes of the last submitted frame, in order.
    pub fn recorded(&self) -> &[Recorded] {
        &self.recorded
    }

    /// Resizes every screen-sized target, and the window's surface on a window.
    pub fn resize(&mut self, size: (u32, u32)) {
        self.size = size;
        self.past = None;
        self.targets.resize(size);
        if let Some((surface, config)) = &mut self.window {
            config.width = size.0.max(1);
            config.height = size.1.max(1);
            surface.configure(&self.wgpu, config);
        }
    }

    pub fn mesh(&mut self, vertices: &[Vertex], indices: &[u32]) -> MeshId {
        let buffer = |contents: &[u8], usage| {
            self.wgpu
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents,
                    usage,
                })
        };
        let mesh = Mesh {
            vertices: buffer(bytemuck::cast_slice(vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(indices), wgpu::BufferUsages::INDEX),
            count: indices.len().try_into().unwrap_or(u32::MAX),
            reach: vertices
                .iter()
                .map(|corner| Vec3::from_array(corner.at).length())
                .fold(0.0, f32::max),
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
        let values = material.uniform();
        self.bind_material("material", &values, Some(material.fibre))
    }

    /// Registers a metallic, emissive and world-triplanar PBR surface material on this device.
    pub fn surface(&mut self, surface: &PbrSurface) -> MaterialId {
        let values = surface.uniform();
        self.bind_material("surface", &values, Some(surface.texture))
    }

    /// Uploads an animated water surface material (mesh vertex alpha × `tint[3]` encodes shallowness: `0` deep, `1` shoreline foam).
    pub fn water(&mut self, water: &Water) -> MaterialId {
        let values = water.uniform();
        self.bind_material("water", &values, None)
    }

    /// Registers a blended surface for `Scene::translucent`.
    pub fn translucent(&mut self, surface: &Translucent) -> MaterialId {
        let values = surface.uniform();
        self.bind_material("translucent", &values, None)
    }

    fn bind_material(
        &mut self,
        label: &'static str,
        values: &[u32; 32],
        texture: Option<TextureId>,
    ) -> MaterialId {
        let uniform = self
            .wgpu
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(values),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let view = texture
            .and_then(|id| self.textures.get(id.0))
            .unwrap_or(&self.flat);
        let bound = group(
            &self.wgpu,
            &self.material_layout,
            &[
                uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(view),
                wgpu::BindingResource::Sampler(&self.sampler),
            ],
        );
        self.materials.push(bound);
        MaterialId(self.materials.len() - 1)
    }

    /// The last image rendered offscreen: RGBA8 in sRGB, row by row from the top left.
    pub fn pixels(&mut self) -> Result<Vec<u8>, GpuError> {
        if self.window.is_some() {
            return Err(GpuError::Readback("a window's frames are not kept".into()));
        }
        if self.recording {
            return Err(GpuError::Readback(
                "a recording device draws nothing".into(),
            ));
        }
        let size = extent(self.size);
        let row = size.width * 4;
        let padded = row.div_ceil(ROW_ALIGN) * ROW_ALIGN;
        let buffer = self.wgpu.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixels"),
            size: u64::from(padded) * u64::from(size.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .wgpu
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            self.targets.texture(self.output).as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let (sent, mapped) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            sent.send(result).ok();
        });
        self.wait()?;
        mapped
            .recv()
            .map_err(|e| GpuError::Readback(e.to_string()))?
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let view = buffer
            .get_mapped_range(..)
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        let row = usize::try_from(row).unwrap_or(0);
        let padded = usize::try_from(padded).unwrap_or(0);
        Ok(view
            .chunks(padded)
            .flat_map(|line| line.iter().take(row).copied())
            .collect())
    }

    fn wait(&self) -> Result<(), GpuError> {
        self.wgpu
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| GpuError::Readback(e.to_string()))
    }
}
