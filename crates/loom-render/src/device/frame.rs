use super::effects::{EffectsUniform, Features, JITTERS, jitter};
use super::face::Face;
use super::figures::{Bent, Coated};
use super::sheer::{Run, Sheer};
use super::uniform::SceneUniform;
use super::{Device, Mesh, Target, acquire};
use crate::recipe::{failed, filled, write};
use crate::scene::Draw;
use crate::{
    Decal, FrameStats, GpuError, Instance, MaterialId, MeshId, Particle, Scene, TextureId,
};
use glam::{Mat4, Vec2, Vec4};
use std::ops::{Deref, DerefMut, Range};
use std::time::Instant;

/// A pass of the frame: made once on a device, it records into each frame it is handed.
pub trait Module {
    fn record(&mut self, frame: &mut Frame<'_>);
}

/// One pass as it ran: its label, the labels of the targets it drew into, and its draw calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub pass: &'static str,
    pub colour: Option<&'static str>,
    pub depth: Option<&'static str>,
    pub draws: u32,
}

/// What a pass does with a target's contents when it starts; `Read` keeps a depth and never writes it, so the pass may sample it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Clear,
    Keep,
    Read,
}

/// A target a pass draws into, one layer of it or all, cleared or kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attach {
    pub target: Target,
    pub layer: Option<u32>,
    pub load: Load,
}

impl Attach {
    #[must_use]
    pub fn clear(target: Target) -> Self {
        Self {
            target,
            layer: None,
            load: Load::Clear,
        }
    }

    #[must_use]
    pub fn keep(target: Target) -> Self {
        Self::clear(target).load(Load::Keep)
    }

    #[must_use]
    pub fn read(target: Target) -> Self {
        Self::clear(target).load(Load::Read)
    }

    fn load(self, load: Load) -> Self {
        Self { load, ..self }
    }

    #[must_use]
    pub fn layer(self, layer: u32) -> Self {
        Self {
            layer: Some(layer),
            ..self
        }
    }
}

/// A draw's mesh and material, both on the device, its share of the frame's instances and, for a skinned figure, where its bent vertices are.
pub struct Span {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub instances: Range<u32>,
    pub bent: Option<Bent>,
}

struct Content {
    scene: SceneUniform,
    draws: Vec<Span>,
    coats: Vec<Coated>,
    instances: wgpu::Buffer,
    placed: Vec<Instance>,
    features: Features,
    effects: EffectsUniform,
    decals: Vec<Decal>,
    sheer: Sheer,
}

/// One frame of one device: a single encoder the modules record into, submitted once. Every read of the device goes through it too.
#[must_use]
pub struct Frame<'d> {
    device: &'d mut Device,
    start: Instant,
    content: Content,
    steady: Option<Mat4>,
    shown: Option<(wgpu::SurfaceTexture, wgpu::TextureView)>,
    encoder: wgpu::CommandEncoder,
    log: Vec<Recorded>,
    wrote: Vec<Target>,
}

/// The frame's encoder and its last image, lent to a module that begins its own passes after tone mapping.
pub struct FrameTarget<'f> {
    pub gpu: &'f wgpu::Device,
    pub queue: &'f wgpu::Queue,
    pub encoder: &'f mut wgpu::CommandEncoder,
    pub view: &'f wgpu::TextureView,
    pub format: wgpu::TextureFormat,
}

/// A render pass that counts its draws into the frame's log; every other call goes to wgpu.
pub struct Pass<'f> {
    inner: wgpu::RenderPass<'f>,
    device: &'f Device,
    content: &'f Content,
    line: Option<&'f mut Recorded>,
}

fn ms(range: Range<Instant>) -> f32 {
    range.end.duration_since(range.start).as_secs_f32() * 1000.0
}

fn load_op<V>(load: Load, clear: V) -> wgpu::Operations<V> {
    wgpu::Operations {
        load: match load {
            Load::Clear => wgpu::LoadOp::Clear(clear),
            Load::Keep | Load::Read => wgpu::LoadOp::Load,
        },
        store: wgpu::StoreOp::Store,
    }
}

impl Device {
    /// Opens a frame of `scene`, or none while the window's surface is lost or covered.
    pub fn frame(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError> {
        let start = Instant::now();
        let mut placed: Vec<Instance> = Vec::new();
        let mut draws = self.spans(&scene.draws, &mut placed)?;
        let clear = self.spans(&scene.effects.translucent, &mut placed)?;
        let mut encoder = self
            .wgpu
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let cast = self.figures(scene, &mut placed, &mut encoder)?;
        draws.extend(cast.draws);
        let edges = scene.look.edges.is_some();
        let uniform = SceneUniform::new(scene, self.step_aside(edges));
        let steady = scene.eye.proj * scene.eye.view;
        self.queue
            .write_buffer(&self.scene, 0, bytemuck::bytes_of(&uniform));
        let eye = Vec4::from_array(uniform.eye).truncate();
        let sheer = Sheer::new(scene, &clear, &placed, eye);
        let effects = EffectsUniform::new(scene, &uniform)
            .settled(self.phase, self.past.map(|past| past * steady.inverse()));
        let mask = scene.effects.visibility.as_ref();
        self.effects.write(&self.wgpu, &self.queue, &effects, mask);
        let rows = bytemuck::cast_slice(&placed);
        let content = Content {
            scene: uniform,
            draws,
            coats: cast.coats,
            instances: filled(&self.wgpu, "instances", rows, wgpu::BufferUsages::VERTEX),
            features: effects.features(!sheer.runs.is_empty(), scene.look),
            placed,
            effects,
            decals: scene.effects.decals.clone(),
            sheer,
        };
        let shown = acquire(self.window.as_ref(), &self.wgpu)?;
        if self.window.is_some() && shown.is_none() {
            return Ok(None);
        }
        Ok(Some(Frame {
            device: self,
            start,
            content,
            steady: edges.then_some(steady),
            shown,
            encoder,
            log: cast.log.into_iter().collect(),
            wrote: Vec::new(),
        }))
    }

    fn step_aside(&mut self, edges: bool) -> Option<Vec2> {
        self.phase = if edges { self.phase % JITTERS + 1 } else { 0 };
        self.past = self.past.filter(|_| edges);
        edges.then(|| jitter(self.phase, self.targets.size))
    }

    fn spans(&self, draws: &[Draw], placed: &mut Vec<Instance>) -> Result<Vec<Span>, GpuError> {
        let end = |placed: &[Instance]| u32::try_from(placed.len()).unwrap_or(u32::MAX);
        let span = |draw: &Draw| {
            let &Draw { mesh, material, .. } = draw;
            self.known(mesh, material)?;
            let first = end(placed);
            placed.extend_from_slice(&draw.instances);
            Ok(Span {
                mesh,
                material,
                instances: first..end(placed),
                bent: None,
            })
        };
        draws.iter().map(span).collect()
    }

    fn uploaded(&self, mesh: MeshId) -> Option<&Mesh> {
        self.meshes.get(mesh.0)?.as_ref()
    }
}

impl Frame<'_> {
    #[must_use]
    pub fn scene(&self) -> &SceneUniform {
        &self.content.scene
    }

    /// The effects uniform: every value zero that the scene did not set.
    #[must_use]
    pub fn effects(&self) -> &EffectsUniform {
        &self.content.effects
    }

    /// Which effects this frame's scene uses.
    #[must_use]
    pub fn features(&self) -> Features {
        self.content.features
    }

    /// Whether the frame draws a skinned mesh, and whether it draws fibres.
    #[must_use]
    pub fn figures(&self) -> (bool, bool) {
        let bent = self.content.draws.iter().any(|span| span.bent.is_some());
        (bent, !self.content.coats.is_empty())
    }

    /// Whether a pass or a copy of this frame has written `target` yet: if not, it holds an older frame's image.
    #[must_use]
    pub fn wrote(&self, target: Target) -> bool {
        self.wrote.contains(&target)
    }

    /// Whether the last submitted frame wrote `target`: if not, a history kept in it is more than a frame old.
    #[must_use]
    pub fn last_wrote(&self, target: Target) -> bool {
        self.device.wrote.contains(&target)
    }

    #[must_use]
    pub fn decals(&self) -> &[Decal] {
        &self.content.decals
    }

    /// The frame's particles, farthest first.
    #[must_use]
    pub fn particles(&self) -> &[Particle] {
        &self.content.sheer.particles
    }

    /// An uploaded texture's view, white for none.
    #[must_use]
    pub fn texture(&self, texture: Option<TextureId>) -> &wgpu::TextureView {
        texture
            .and_then(|id| self.textures.get(id.0))
            .unwrap_or(&self.white)
    }

    /// The view of `target` this frame: the window's image for the output on a window.
    #[must_use]
    pub fn view(&self, target: Target) -> &wgpu::TextureView {
        match &self.shown {
            Some((_, view)) if target == self.output => view,
            _ => self.targets.view(target),
        }
    }

    /// `view` as what a bind group reads.
    #[must_use]
    pub fn read(&self, target: Target) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::TextureView(self.view(target))
    }

    /// A view of one layer of `target`, to draw into.
    #[must_use]
    pub fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView {
        self.targets.layer(target, layer)
    }

    /// Replaces every texel of the one-layer `target`, before any pass of this frame runs.
    pub fn write(&self, target: Target, texels: &[u8]) {
        write(&self.queue, self.targets.texture(target), texels);
    }

    fn attached(&self, attach: Attach) -> (wgpu::TextureView, Load) {
        let view = match attach.layer {
            Some(layer) => self.layer(attach.target, layer),
            None => self.view(attach.target).clone(),
        };
        (view, attach.load)
    }

    /// Begins a render pass into `colour` and `depth`, and adds its line to the log.
    pub fn pass(
        &mut self,
        label: &'static str,
        colour: Option<Attach>,
        depth: Option<Attach>,
    ) -> Pass<'_> {
        self.pass_into(label, colour.as_slice(), depth)
    }

    /// `pass` into several colour targets at once; the log names the first.
    pub fn pass_into(
        &mut self,
        label: &'static str,
        colours: &[Attach],
        depth: Option<Attach>,
    ) -> Pass<'_> {
        let label_of = |attach: &Attach| self.targets.spec(attach.target).label;
        let line = Recorded {
            pass: label,
            colour: colours.first().map(label_of),
            depth: depth.as_ref().map(label_of),
            draws: 0,
        };
        self.wrote.extend(colours.iter().map(|to| to.target));
        let colours: Vec<_> = colours.iter().map(|&to| self.attached(to)).collect();
        let depth = depth.map(|to| self.attached(to));
        let colours: Vec<_> = colours
            .iter()
            .map(|(view, load)| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: load_op(*load, wgpu::Color::TRANSPARENT),
                })
            })
            .collect();
        let depth = depth.as_ref().map(|(view, load)| {
            let written = *load != Load::Read;
            wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: written.then(|| load_op(*load, 1.0)),
                stencil_ops: None,
            }
        });
        self.log.push(line);
        Pass {
            inner: self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &colours,
                depth_stencil_attachment: depth,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            }),
            device: self.device,
            content: &self.content,
            line: self.log.last_mut(),
        }
    }

    /// Copies the whole of `from` over `to`, a target of its size and format, and adds a line with no draws to the log.
    pub fn copy(&mut self, label: &'static str, from: Target, to: Target) {
        let targets = &self.device.targets;
        self.log.push(Recorded {
            pass: label,
            colour: Some(targets.spec(to).label),
            depth: None,
            draws: 0,
        });
        self.wrote.push(to);
        let [from, to] = [from, to].map(|target| targets.texture(target));
        self.encoder
            .copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
    }

    /// Lends the encoder and the output's view this frame: the window's image on a window.
    pub fn output(&mut self) -> FrameTarget<'_> {
        let device = &*self.device;
        let view = match &self.shown {
            Some((_, view)) => view,
            None => device.targets.view(device.output),
        };
        FrameTarget {
            gpu: &device.wgpu,
            queue: &device.queue,
            encoder: &mut self.encoder,
            view,
            format: device.format(device.output),
        }
    }

    /// Submits the frame, presents it on a window and waits for the GPU to finish it.
    pub fn submit(self) -> Result<FrameStats, GpuError> {
        let submitted = Instant::now();
        self.device.queue.submit([self.encoder.finish()]);
        if let Some((frame, _)) = self.shown {
            self.device.queue.present(frame);
        }
        let waited = self.device.wgpu.poll(wgpu::PollType::wait_indefinitely());
        waited.map_err(failed)?;
        self.device.recorded = self.log;
        self.device.past = self.steady;
        self.device.wrote = self.wrote;
        let Content { draws, coats, .. } = &self.content;
        let triangles = |span: &Span| {
            let mesh = self.device.uploaded(span.mesh)?;
            Some((mesh.count / 3).saturating_mul(span.instances.end - span.instances.start))
        };
        Ok(FrameStats {
            cpu_ms: ms(self.start..submitted),
            gpu_ms: ms(submitted..Instant::now()),
            draws: u32::try_from(draws.len() + coats.len()).unwrap_or(u32::MAX),
            triangles: draws
                .iter()
                .filter_map(triangles)
                .chain(coats.iter().map(Coated::triangles))
                .fold(0, u32::saturating_add),
        })
    }
}

impl Deref for Frame<'_> {
    type Target = Device;

    fn deref(&self) -> &Device {
        self.device
    }
}

impl Pass<'_> {
    fn count(&mut self, draws: usize) {
        if let Some(line) = &mut self.line {
            let draws = u32::try_from(draws).unwrap_or(u32::MAX);
            line.draws = line.draws.saturating_add(draws);
        }
    }

    /// Binds the scene uniform at `slot`.
    pub fn bind_scene(&mut self, slot: u32) {
        self.inner
            .set_bind_group(slot, &self.device.scene_group, &[]);
    }

    /// Binds the effects uniform and the visibility mask at `slot`.
    pub fn bind_effects(&mut self, slot: u32) {
        self.inner
            .set_bind_group(slot, &self.device.effects.group, &[]);
    }

    fn put(&mut self, span: &Span, instances: Range<u32>, material_slot: Option<u32>) {
        let Some(mesh) = self.device.uploaded(span.mesh) else {
            return;
        };
        if let Some(slot) = material_slot {
            let material = self.device.materials.get(span.material.0);
            self.inner.set_bind_group(slot, material, &[]);
        }
        let posed = self.device.skinning.posed.as_ref();
        if let Some((bent, posed)) = span.bent.zip(posed) {
            self.inner.set_vertex_buffer(0, posed.slice(bent.start..));
            self.inner.set_vertex_buffer(2, mesh.vertices.slice(..));
        } else {
            self.inner.set_vertex_buffer(0, mesh.vertices.slice(..));
        }
        self.inner
            .set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        self.inner.draw_indexed(0..mesh.count, 0, instances);
        self.count(1);
    }

    fn bind_instances(&mut self) -> bool {
        let instances = &self.content.instances;
        let any = instances.size() > 0;
        if any {
            self.inner.set_vertex_buffer(1, instances.slice(..));
        }
        any
    }

    /// Draws the scene's instances that `face` may see.
    pub fn draw_seen(&mut self, face: Face) {
        if !self.bind_instances() {
            return;
        }
        let content = self.content;
        for span in &content.draws {
            let whole = self.device.uploaded(span.mesh).map(|mesh| mesh.reach);
            let still = span.bent.map(|bent| bent.reach).or(whole).unwrap_or(0.0);
            for run in face.seen(&content.placed, span.instances.clone(), still) {
                self.put(span, run, None);
            }
        }
    }

    /// Draws the translucent meshes and the particles farthest first, each kind through its own pipeline and group 1.
    pub fn draw_sheer(
        &mut self,
        mesh: &wgpu::RenderPipeline,
        particle: &wgpu::RenderPipeline,
        particles: &wgpu::BindGroup,
    ) {
        for run in &self.content.sheer.runs {
            match run {
                Run::Particles(range) => {
                    self.inner.set_pipeline(particle);
                    self.inner.set_bind_group(1, particles, &[]);
                    self.draw(0..6, range.clone());
                }
                Run::Mesh(span) => {
                    self.inner.set_pipeline(mesh);
                    self.bind_instances();
                    self.put(span, span.instances.clone(), Some(1));
                }
            }
        }
    }

    /// Draws every draw of the scene, binding each one's material at `material_slot` when given.
    pub fn draw_scene(&mut self, material_slot: Option<u32>) {
        self.draw_where(material_slot, |_| true);
    }

    /// The part of `draw_scene` that no palette bends.
    pub fn draw_rigid(&mut self, material_slot: Option<u32>) {
        self.draw_where(material_slot, |span| span.bent.is_none());
    }

    /// The part of `draw_scene` that a palette bends, for a pipeline of `recipe::skinned`, which also reads the unbent mesh.
    pub fn draw_skinned(&mut self, material_slot: Option<u32>) {
        self.draw_where(material_slot, |span| span.bent.is_some());
    }

    fn draw_where(&mut self, material_slot: Option<u32>, wanted: impl Fn(&Span) -> bool) {
        if !self.bind_instances() {
            return;
        }
        for span in self.content.draws.iter().filter(|span| wanted(span)) {
            self.put(span, span.instances.clone(), material_slot);
        }
    }

    /// Draws the frame's fibres through a pipeline of `recipe::coated`.
    pub fn draw_coats(&mut self, material_slot: Option<u32>) {
        let Some(strands) = &self.device.skinning.strands else {
            return;
        };
        self.inner.set_vertex_buffer(0, strands.slice(..));
        for coat in &self.content.coats {
            if let Some(slot) = material_slot {
                let material = self.device.materials.get(coat.material.0);
                self.inner.set_bind_group(slot, material, &[]);
            }
            self.draw(0..coat.corners, coat.fibres.clone());
        }
    }

    /// Draws the one triangle that covers the target.
    pub fn fullscreen(&mut self) {
        self.draw(0..3, 0..1);
    }

    pub fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) {
        self.inner.draw(vertices, instances);
        self.count(1);
    }

    pub fn draw_indexed(&mut self, indices: Range<u32>, base_vertex: i32, instances: Range<u32>) {
        self.inner.draw_indexed(indices, base_vertex, instances);
        self.count(1);
    }
}

impl<'f> Deref for Pass<'f> {
    type Target = wgpu::RenderPass<'f>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Pass<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}
