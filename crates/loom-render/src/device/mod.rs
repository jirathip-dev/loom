mod clock;
mod cut;
mod effects;
mod face;
mod figures;
mod frame;
mod handout;
mod moves;
mod open;
mod pass;
mod sheer;
mod skinning;
mod target;
mod turns;
mod uniform;

pub use clock::PassTime;
pub use effects::{EffectsUniform, Features, LAMP_AXES};
pub use face::Face;
pub use frame::{Attach, FRAMES_IN_FLIGHT, Frame, FrameTarget, Load, Module, Recorded};
pub use handout::{Finish, HandedCoat, HandedDraw, HandedFall, HandedTexture, Handout};
pub use pass::Pass;
pub use target::{Extent, Target, TargetSpec};
pub use uniform::{CASCADES, MAX_POINT_LIGHTS, SHADOW_SIDE, SceneUniform};

use crate::figure::Hull;
use crate::half::from_half;
use crate::recipe::{
    Binding, HDR, extent, filled, group, layout, read_texture, read_texture_async, sampler,
    uniform, upload_2d,
};
use crate::{
    GpuError, Material, MaterialId, MeshId, PbrSurface, Skin, TextureId, Translucent, Vertex, Water,
};

use std::collections::VecDeque;
use std::sync::Arc;
use target::Table;
use wgpu::{BufferUsages, TextureFormat};

const SHOWN: TextureFormat = TextureFormat::Rgba8UnormSrgb;

type Window = (wgpu::Surface<'static>, wgpu::SurfaceConfiguration);

struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    bound: face::Bound,
    corners: u32,
    skins: Option<wgpu::Buffer>,
    hull: Hull,
}

/// Which `Device` a thing was made on: no two have the same, though their meshes and materials have the same ids.
#[derive(Clone, Debug, Default)]
pub struct Identity(Arc<()>);

impl PartialEq for Identity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Identity {}

/// The caller's GPU: the wgpu device and queue, the uploaded meshes, textures and materials, and every target.
pub struct Device {
    identity: Identity,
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
    materials: Vec<(wgpu::BindGroup, Finish)>,
    window: Option<Window>,
    in_flight: VecDeque<wgpu::SubmissionIndex>,
    last: frame::Last,
    phase: u16,
    turns: turns::Turns,
    clock: Option<clock::Clock>,
    times: Vec<PassTime>,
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

    /// `offscreen` with an image in linear light, 16-bit floats that `linear` reads and `pixels` does not: for the frames of a film's master.
    pub fn offscreen_linear(size: (u32, u32)) -> Result<Self, GpuError> {
        let mut device = Self::offscreen(size)?;
        device.output = device.targets.add(TargetSpec {
            extent: Extent::Shown,
            ..TargetSpec::screen("output", HDR)
        });
        Ok(device)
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
        let (adapter, gpu, queue) = open::found(&instance, surface.as_ref()).await?;
        let window = surface
            .map(|surface| configure(surface, &adapter, &gpu, size))
            .transpose()?;
        let scene_layout = layout(&gpu, "scene", &[Binding::Uniform]);
        let material = [Binding::Uniform, Binding::Filtered, Binding::Sampler];
        let scene = uniform::<SceneUniform>(&gpu, "scene");
        let mut targets = Table::new(gpu.clone(), size);
        let output = targets.add(match &window {
            Some((_, config)) => TargetSpec::fixed("output", open::seen(config.format), (1, 1), 1),
            None => TargetSpec {
                extent: Extent::Shown,
                ..TargetSpec::screen("output", SHOWN)
            },
        });
        let blank = targets.add(TargetSpec::blank());
        let white = upload(&gpu, &queue, &[255; 4], (1, 1));
        Ok(Self {
            identity: Identity::default(),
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
            last: frame::Last::default(),
            phase: 0,
            turns: turns::Turns::default(),
            clock: None,
            times: Vec::new(),
            wgpu: gpu,
            queue,
        })
    }

    pub fn wgpu(&self) -> &wgpu::Device {
        &self.wgpu
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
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
        &self.last.recorded
    }

    /// Draws the scene at `share` of each side of the output, from a half to all of it, for `Tone` to enlarge: what a module draws into the output stays sharp.
    pub fn render_scale(&mut self, share: f32) {
        let share = if share.is_finite() {
            share.clamp(0.5, 1.0)
        } else {
            1.0
        };
        if share.to_bits() == self.targets.scale.to_bits() {
            return;
        }
        self.last.past = None;
        self.targets.scale = share;
        self.targets.remake();
    }

    /// Draws the sun's cascades past the nearest every other frame, by turns, while the eye and the sun move little: a shadow that far off lags what casts it by a frame.
    pub fn shadows_in_turn(&mut self, on: bool) {
        self.turns.on = on;
    }

    /// The output's size in pixels.
    pub fn shown(&self) -> (u32, u32) {
        self.targets.shown
    }

    /// The size in pixels the scene is drawn at: the output's under `render_scale`.
    pub fn drawn(&self) -> (u32, u32) {
        self.targets.drawn()
    }

    /// Resizes every screen-sized target, and the window's surface on a window.
    pub fn resize(&mut self, size: (u32, u32)) {
        self.last.past = None;
        self.targets.shown = size;
        self.targets.remake();
        if let Some((surface, config)) = &mut self.window {
            config.width = size.0.max(1);
            config.height = size.1.max(1);
            surface.configure(&self.wgpu, config);
        }
    }

    /// Forgets the frames before, so the next is drawn as a new device's first: smoothed edges, the exposure and reflections begin again.
    pub fn cut(&mut self) {
        self.last = frame::Last::default();
        self.phase = 0;
        self.turns.forget();
        self.targets.forget();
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
        let read = BufferUsages::STORAGE.union(BufferUsages::COPY_SRC);
        let (corners, order) = (
            bytemuck::cast_slice(vertices),
            bytemuck::cast_slice(indices),
        );
        let mesh = Mesh {
            vertices: filled(
                &self.wgpu,
                "vertices",
                corners,
                BufferUsages::VERTEX.union(read),
            ),
            indices: filled(
                &self.wgpu,
                "indices",
                order,
                BufferUsages::INDEX.union(BufferUsages::COPY_SRC),
            ),
            count: indices.len().try_into().unwrap_or(u32::MAX),
            bound: face::Bound::of(vertices),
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
        let from = Finish::Material(material.sanitized());
        self.bind_material(from, &material.uniform(), Some(material.fibre))
    }

    /// Registers a metallic, emissive and world-triplanar PBR surface material on this device.
    pub fn surface(&mut self, surface: &PbrSurface) -> MaterialId {
        let from = Finish::Surface(surface.sanitized());
        self.bind_material(from, &surface.uniform(), Some(surface.texture))
    }

    /// Uploads an animated water surface material (mesh vertex alpha × `tint[3]` encodes shallowness: `0` deep, `1` shoreline foam).
    pub fn water(&mut self, water: &Water) -> MaterialId {
        self.bind_material(Finish::Water(water.sanitized()), &water.uniform(), None)
    }

    /// Registers a blended surface for `Scene::translucent`.
    pub fn translucent(&mut self, surface: &Translucent) -> MaterialId {
        let from = Finish::Translucent(surface.sanitized());
        self.bind_material(from, &surface.uniform(), None)
    }

    fn bind_material(
        &mut self,
        from: Finish,
        values: &[u32; 32],
        texture: Option<TextureId>,
    ) -> MaterialId {
        let values = bytemuck::bytes_of(values);
        let uniform = filled(&self.wgpu, "material", values, BufferUsages::UNIFORM);
        let view = texture
            .and_then(|id| self.textures.get(id.0))
            .unwrap_or(&self.flat);
        let reads = [
            uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(view),
            wgpu::BindingResource::Sampler(&self.sampler),
        ];
        let bound = group(&self.wgpu, &self.material_layout, &reads);
        self.materials.push((bound, from));
        MaterialId(self.materials.len() - 1)
    }

    /// The last image rendered offscreen: RGBA8 in sRGB, row by row from the top left.
    pub fn pixels(&mut self) -> Result<Vec<u8>, GpuError> {
        read_texture(&self.wgpu, &self.queue, self.kept(SHOWN)?)
    }

    /// The last image rendered by an `offscreen_linear` device: red, green and blue in linear light, 0 to 1, row by row from the top left.
    pub fn linear(&mut self) -> Result<Vec<[f32; 3]>, GpuError> {
        let halves = read_texture(&self.wgpu, &self.queue, self.kept(HDR)?)?;
        let texels = halves.as_chunks::<2>().0.as_chunks::<4>().0;
        let light = |half: [u8; 2]| from_half(u16::from_ne_bytes(half));
        Ok(texels
            .iter()
            .map(|[r, g, b, _]| [*r, *g, *b].map(light))
            .collect())
    }

    /// `pixels` that never waits: a page awaits it.
    pub async fn pixels_async(&mut self) -> Result<Vec<u8>, GpuError> {
        read_texture_async(&self.wgpu, &self.queue, self.kept(SHOWN)?).await
    }

    fn kept(&self, wanted: TextureFormat) -> Result<&wgpu::Texture, GpuError> {
        if self.window.is_some() {
            return Err(GpuError::Readback("a window's frames are not kept".into()));
        }
        if self.recording {
            return Err(GpuError::Readback(
                "a recording device draws nothing".into(),
            ));
        }
        let own = self.format(self.output);
        if own != wanted {
            return Err(GpuError::Readback(format!(
                "the image is {own:?} and not {wanted:?}: `offscreen` has `pixels`, `offscreen_linear` has `linear`"
            )));
        }
        Ok(self.targets.texture(self.output))
    }
}
