mod casters;
mod clock;
mod cut;
mod effects;
mod face;
mod figures;
mod frame;
mod handout;
mod meter;
mod moves;
mod open;
mod pass;
mod picture;
mod runs;
mod sheer;
mod shell;
mod skinning;
mod target;
mod turns;
mod uniform;

pub use casters::{Caster, CasterCoat};
pub use clock::PassTime;
pub use effects::{EffectsUniform, Features, LAMP_AXES};
pub use face::Face;
pub use frame::{Attach, FRAMES_IN_FLIGHT, Frame, FrameTarget, Load, Module, Recorded};
pub use handout::{Finish, HandedCoat, HandedDraw, HandedFall, HandedTexture, Handout};
pub use open::{Asks, Wanted};
pub use pass::Pass;
pub use target::{Extent, Target, TargetSpec};
pub use uniform::{CASCADES, MAX_POINT_LIGHTS, SHADOW_SIDE, SceneUniform};

use crate::figure::Hull;
use crate::half::from_half;
use crate::recipe::{
    Binding, HDR, extent, filled, group, layout, read_texture, read_texture_async, sampler,
    uniform, upload_2d, upload_levels,
};
use crate::{
    Cel, Flesh, GpuError, Hair, Material, MaterialId, MeshId, PbrSurface, Skin, TextureId,
    Translucent, Vertex, Water,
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
    whole: bool,
    skins: Option<wgpu::Buffer>,
    twins: Option<wgpu::Buffer>,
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
    missed: u32,
    #[cfg(test)]
    answers: VecDeque<wgpu::CurrentSurfaceTexture>,
    last: frame::Last,
    turns: turns::Turns,
    follows: bool,
    clock: Option<clock::Clock>,
    times: Vec<PassTime>,
    meter: Option<meter::Meter>,
    refresh: Option<u32>,
    shower: Option<wgpu::util::TextureBlitter>,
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

impl Device {
    /// A device that renders into an image of `size` pixels, with no window.
    pub fn offscreen(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::offscreen_with(size, |_, ours| ours)
    }

    /// `offscreen` with an image in linear light, 16-bit floats that `linear` reads and `pixels` does not: for the frames of a film's master.
    pub fn offscreen_linear(size: (u32, u32)) -> Result<Self, GpuError> {
        let mut device = Self::offscreen(size)?;
        device.output = device.targets.add(TargetSpec::shown("output", HDR));
        Ok(device)
    }

    /// A device on wgpu's noop backend: no GPU, every call still validated, every pass logged.
    pub fn recording(size: (u32, u32)) -> Result<Self, GpuError> {
        Self::recording_with(size, |_, ours| ours)
    }

    /// `recording` opened with what `asks` makes of this crate's wishes: the noop backend offers every feature.
    pub fn recording_with(size: (u32, u32), asks: open::Asks) -> Result<Self, GpuError> {
        let mut instance = wgpu::InstanceDescriptor::new_without_display_handle();
        instance.backends = wgpu::Backends::NOOP;
        instance.backend_options.noop = wgpu::NoopBackendOptions::enabled();
        let mut device = open::waited(Self::open(instance, None, size, asks))?;
        device.recording = true;
        Ok(device)
    }

    /// A device that presents each rendered frame to `window`, `size` pixels large.
    pub fn on_window(
        window: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Self, GpuError> {
        Self::on_window_with(window, size, |_, ours| ours)
    }

    async fn open(
        instance: wgpu::InstanceDescriptor,
        window: Option<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
        asks: Asks,
    ) -> Result<Self, GpuError> {
        open::supported(&instance).await?;
        let instance = wgpu::Instance::new(instance);
        let surface = window
            .map(|window| instance.create_surface(window))
            .transpose()
            .map_err(|e| GpuError::NoSurface(e.to_string()))?;
        let (adapter, gpu, queue) = open::found(&instance, surface.as_ref(), asks).await?;
        let window = surface
            .map(|surface| configure(surface, &adapter, &gpu, size))
            .transpose()?;
        let scene_layout = layout(&gpu, "scene", &[Binding::Uniform]);
        let material = [Binding::Uniform, Binding::Filtered, Binding::Sampler];
        let scene = uniform::<SceneUniform>(&gpu, "scene");
        let mut targets = Table::new(gpu.clone(), size);
        let output = targets.add(match &window {
            Some((_, config)) => TargetSpec::shown("output", open::seen(config.format)),
            None => TargetSpec::shown("output", SHOWN),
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
            missed: 0,
            #[cfg(test)]
            answers: VecDeque::new(),
            last: frame::Last::default(),
            turns: turns::Turns::default(),
            follows: false,
            clock: None,
            times: Vec::new(),
            meter: None,
            refresh: None,
            shower: None,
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
        self.hand_over();
        self.targets.rescale(share);
    }

    /// Draws the sun's cascades past the nearest every other frame, by turns, while the eye and the sun move little: a shadow that far off lags what casts it by a frame.
    pub fn shadows_in_turn(&mut self, on: bool) {
        self.turns.on = on;
    }

    /// Tells `Motion` what moved in every frame and not only under smoothed edges, for a pass of the caller's that looks for its own last image: each frame then keeps what it bent for the next.
    pub fn follow_moves(&mut self, on: bool) {
        self.follows = on;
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
        if size != self.shown() {
            self.measure_anew();
        }
        self.targets.shown = size;
        self.targets.remake();
        if let Some((_, config)) = &mut self.window {
            config.width = size.0.max(1);
            config.height = size.1.max(1);
        }
        self.fit();
    }

    /// Forgets the frames before, so the next is drawn as a new device's first: smoothed edges, the exposure and reflections begin again.
    pub fn cut(&mut self) {
        self.last = frame::Last::default();
        self.measure_anew();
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
        let read = read.union(casters::shaped(&self.wgpu));
        let kept = |label, bytes, usage| filled(&self.wgpu, label, bytes, usage);
        let (corners, order) = (
            bytemuck::cast_slice(vertices),
            bytemuck::cast_slice(indices),
        );
        let ordered = BufferUsages::INDEX.union(BufferUsages::COPY_SRC);
        let ordered = ordered.union(casters::shaped(&self.wgpu));
        let mesh = Mesh {
            vertices: kept("vertices", corners, BufferUsages::VERTEX.union(read)),
            indices: kept("indices", order, ordered),
            count: indices.len().try_into().unwrap_or(u32::MAX),
            bound: face::Bound::of(vertices),
            corners: vertices.len().try_into().unwrap_or(u32::MAX),
            whole: casters::whole(vertices.len(), indices),
            skins: skins.map(|skins| kept("skins", bytemuck::cast_slice(skins), read)),
            twins: shell::lent(&self.wgpu, "twins", || shell::twins(vertices)),
            hull,
        };
        self.meshes.push(Some(mesh));
        MeshId(self.meshes.len() - 1)
    }

    /// Whether `mesh` is on this device and was not freed.
    #[must_use]
    pub fn holds(&self, mesh: MeshId) -> bool {
        self.uploaded(mesh).is_some()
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

    /// `texture` with smaller copies of itself, which are read where it is seen from afar: a fine pattern, such as a weave, evens out there instead of showing stripes that are not in it. It takes about a third more memory, and up to twice as much where one side is far longer than the other.
    pub fn texture_with_levels(&mut self, pixels: &[u8], size: (u32, u32)) -> TextureId {
        let view = upload_levels(&self.wgpu, &self.queue, "texture", (pixels, size));
        self.textures.push(view);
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

    /// Registers skin that light goes into.
    pub fn flesh(&mut self, flesh: &Flesh) -> MaterialId {
        let from = Finish::Flesh(flesh.sanitized());
        self.bind_material(from, &flesh.uniform(), Some(flesh.pores))
    }

    /// Registers hair drawn as strips.
    pub fn hair(&mut self, hair: &Hair) -> MaterialId {
        self.bind_material(Finish::Hair(hair.sanitized()), &hair.uniform(), None)
    }

    /// Registers a surface coloured as a drawing is.
    pub fn cel(&mut self, cel: &Cel) -> MaterialId {
        self.bind_material(Finish::Cel(cel.sanitized()), &cel.uniform(), None)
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

    fn throws(&self, material: MaterialId) -> bool {
        let finish = self.materials.get(material.0).map(|(_, finish)| finish);
        !matches!(finish, Some(Finish::Cel(Cel { casts: false, .. })))
    }

    fn painted(&self, material: MaterialId) -> bool {
        let finish = self.materials.get(material.0).map(|(_, finish)| finish);
        matches!(finish, Some(Finish::Cel(_)))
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
