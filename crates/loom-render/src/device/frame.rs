use super::drawn::{Drawn, Face};
use super::effects::{EffectsUniform, Features, JITTERS, jitter};
use super::sheer::{Run, Sheer};
use super::targets::Target;
use super::uniform::SceneUniform;
use super::{Device, surface};
use crate::scene::Draw;
use crate::{Decal, FrameStats, GpuError, Instance, Particle, Scene, TextureId};
use glam::{Mat4, Vec2, Vec3};
use std::ops::{Deref, DerefMut, Range};
use std::time::Instant;
use wgpu::util::DeviceExt;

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
        Self {
            load: Load::Keep,
            ..Self::clear(target)
        }
    }

    #[must_use]
    pub fn read(target: Target) -> Self {
        Self {
            load: Load::Read,
            ..Self::clear(target)
        }
    }

    #[must_use]
    pub fn layer(self, layer: u32) -> Self {
        Self {
            layer: Some(layer),
            ..self
        }
    }
}

/// One frame of one device: a single encoder the modules record into, submitted once.
#[must_use]
pub struct Frame<'d> {
    device: &'d mut Device,
    start: Instant,
    scene: SceneUniform,
    draws: Vec<Drawn>,
    instances: wgpu::Buffer,
    placed: Vec<Instance>,
    features: Features,
    effects: EffectsUniform,
    decals: Vec<Decal>,
    sheer: Sheer,
    steady: Option<Mat4>,
    shown: Option<(wgpu::SurfaceTexture, wgpu::TextureView)>,
    encoder: wgpu::CommandEncoder,
    log: Vec<Recorded>,
    wrote: Vec<Target>,
}

/// The frame's encoder and its last image, lent to a module that begins its own passes after tone mapping.
pub struct FrameTarget<'f> {
    pub encoder: &'f mut wgpu::CommandEncoder,
    pub view: &'f wgpu::TextureView,
    pub format: wgpu::TextureFormat,
}

/// A render pass that counts its draws into the frame's log; every other call goes to wgpu.
pub struct Pass<'f> {
    inner: wgpu::RenderPass<'f>,
    scene: &'f wgpu::BindGroup,
    draws: &'f [Drawn],
    instances: &'f wgpu::Buffer,
    placed: &'f [Instance],
    effects: &'f wgpu::BindGroup,
    sheer: &'f Sheer,
    log: &'f mut Vec<Recorded>,
}

fn ms(range: Range<Instant>) -> f32 {
    range.end.duration_since(range.start).as_secs_f32() * 1000.0
}

fn coloured(view: &wgpu::TextureView, load: Load) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: match load {
                Load::Clear => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                Load::Keep | Load::Read => wgpu::LoadOp::Load,
            },
            store: wgpu::StoreOp::Store,
        },
    }
}

impl Device {
    /// Opens a frame of `scene`, or none while the window's surface is lost or covered.
    pub fn frame(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError> {
        let start = Instant::now();
        let mut placed: Vec<Instance> = Vec::new();
        let draws = self.drawn(&scene.draws, &mut placed)?;
        let clear = self.drawn(&scene.effects.translucent, &mut placed)?;
        let edges = scene.look.edges.is_some();
        let uniform = SceneUniform::new(scene, self.step_aside(edges));
        let steady = scene.eye.proj * scene.eye.view;
        self.queue
            .write_buffer(&self.scene, 0, bytemuck::bytes_of(&uniform));
        let [x, y, z, _] = uniform.eye;
        let single = clear.iter().flat_map(|draw| {
            draw.instances.clone().map(|one| Drawn {
                instances: one..one + 1,
                ..draw.clone()
            })
        });
        let sheer = Sheer::new(scene, single.collect(), &placed, Vec3::new(x, y, z));
        let effects = EffectsUniform::new(scene, &uniform)
            .settled(self.phase, self.past.map(|past| past * steady.inverse()));
        let features = effects.features(!sheer.runs.is_empty(), scene.look);
        let mask = scene.effects.visibility.as_ref();
        self.effects.write(&self.wgpu, &self.queue, &effects, mask);
        let instances = self
            .wgpu
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("instances"),
                contents: bytemuck::cast_slice(&placed),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let shown = surface::acquire(self.window.as_ref(), &self.wgpu)?;
        if self.window.is_some() && shown.is_none() {
            return Ok(None);
        }
        let shown = shown.map(|frame| {
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            (frame, view)
        });
        let encoder = self
            .wgpu
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        Ok(Some(Frame {
            device: self,
            start,
            scene: uniform,
            draws,
            instances,
            placed,
            features,
            effects,
            decals: scene.effects.decals.clone(),
            sheer,
            steady: edges.then_some(steady),
            shown,
            encoder,
            log: Vec::new(),
            wrote: Vec::new(),
        }))
    }

    fn step_aside(&mut self, edges: bool) -> Option<Vec2> {
        self.phase = if edges { self.phase % JITTERS + 1 } else { 0 };
        self.past = self.past.filter(|_| edges);
        edges.then(|| jitter(self.phase, self.size))
    }

    fn drawn(&self, scene: &[Draw], placed: &mut Vec<Instance>) -> Result<Vec<Drawn>, GpuError> {
        let mut draws = Vec::new();
        for draw in scene {
            let mesh = self
                .meshes
                .get(draw.mesh.0)
                .and_then(Option::as_ref)
                .ok_or(GpuError::FreedMesh(draw.mesh))?;
            let material = self
                .materials
                .get(draw.material.0)
                .ok_or(GpuError::UnknownMaterial(draw.material))?;
            let first = u32::try_from(placed.len()).unwrap_or(u32::MAX);
            placed.extend_from_slice(&draw.instances);
            let last = u32::try_from(placed.len()).unwrap_or(u32::MAX);
            draws.push(Drawn {
                vertices: mesh.vertices.clone(),
                indices: mesh.indices.clone(),
                count: mesh.count,
                reach: mesh.reach,
                material: material.clone(),
                instances: first..last,
            });
        }
        Ok(draws)
    }
}

impl Frame<'_> {
    #[must_use]
    pub fn wgpu(&self) -> &wgpu::Device {
        &self.device.wgpu
    }

    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.device.queue
    }

    #[must_use]
    pub fn scene(&self) -> &SceneUniform {
        &self.scene
    }

    /// The effects uniform: every value zero that the scene did not set.
    #[must_use]
    pub fn effects(&self) -> &EffectsUniform {
        &self.effects
    }

    /// Which effects this frame's scene uses.
    #[must_use]
    pub fn features(&self) -> Features {
        self.features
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
        &self.decals
    }

    /// The frame's particles, farthest first.
    #[must_use]
    pub fn particles(&self) -> &[Particle] {
        &self.sheer.particles
    }

    /// An uploaded texture's view, white for none.
    #[must_use]
    pub fn texture(&self, texture: Option<TextureId>) -> &wgpu::TextureView {
        texture
            .and_then(|id| self.device.textures.get(id.0))
            .unwrap_or(&self.device.white)
    }

    /// The view of `target` this frame: the window's image for the output on a window.
    #[must_use]
    pub fn view(&self, target: Target) -> &wgpu::TextureView {
        match &self.shown {
            Some((_, view)) if target == self.device.output => view,
            _ => self.device.targets.view(target),
        }
    }

    /// A view of one layer of `target`, to draw into.
    #[must_use]
    pub fn layer(&self, target: Target, layer: u32) -> wgpu::TextureView {
        self.device.targets.layer(target, layer)
    }

    fn attached(&self, attach: Attach) -> wgpu::TextureView {
        attach.layer.map_or_else(
            || self.view(attach.target).clone(),
            |layer| self.layer(attach.target, layer),
        )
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
        let label_of = |attach: Option<Attach>| {
            attach.map(|attach| self.device.targets.spec(attach.target).label)
        };
        self.log.push(Recorded {
            pass: label,
            colour: label_of(colours.first().copied()),
            depth: label_of(depth),
            draws: 0,
        });
        self.wrote
            .extend(colours.iter().map(|attach| attach.target));
        let colours: Vec<_> = colours
            .iter()
            .map(|&attach| (self.attached(attach), attach.load))
            .collect();
        let depth = depth.map(|attach| (self.attached(attach), attach.load));
        let colours: Vec<_> = colours
            .iter()
            .map(|(view, load)| Some(coloured(view, *load)))
            .collect();
        let pass = self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &colours,
            depth_stencil_attachment: depth.as_ref().map(|(view, load)| {
                wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: (*load != Load::Read).then_some(wgpu::Operations {
                        load: match load {
                            Load::Clear => wgpu::LoadOp::Clear(1.0),
                            Load::Keep | Load::Read => wgpu::LoadOp::Load,
                        },
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        Pass {
            inner: pass,
            scene: &self.device.scene_group,
            draws: &self.draws,
            instances: &self.instances,
            placed: &self.placed,
            effects: &self.device.effects.group,
            sheer: &self.sheer,
            log: &mut self.log,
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
        self.encoder.copy_texture_to_texture(
            targets.texture(from).as_image_copy(),
            targets.texture(to).as_image_copy(),
            targets.texture(from).size(),
        );
    }

    /// Lends the encoder and the output's view this frame: the window's image on a window.
    pub fn output(&mut self) -> FrameTarget<'_> {
        let output = self.device.output;
        let view = match &self.shown {
            Some((_, view)) => view,
            None => self.device.targets.view(output),
        };
        FrameTarget {
            encoder: &mut self.encoder,
            view,
            format: self.device.targets.spec(output).format,
        }
    }

    /// Submits the frame, presents it on a window and waits for the GPU to finish it.
    pub fn submit(self) -> Result<FrameStats, GpuError> {
        let submitted = Instant::now();
        self.device.queue.submit([self.encoder.finish()]);
        if let Some((frame, _)) = self.shown {
            self.device.queue.present(frame);
        }
        self.device.wait()?;
        self.device.recorded = self.log;
        self.device.past = self.steady;
        self.device.wrote = self.wrote;
        let triangles = self
            .draws
            .iter()
            .map(|draw| (draw.count / 3).saturating_mul(draw.instances.end - draw.instances.start))
            .fold(0, u32::saturating_add);
        Ok(FrameStats {
            cpu_ms: ms(self.start..submitted),
            gpu_ms: ms(submitted..Instant::now()),
            draws: u32::try_from(self.draws.len()).unwrap_or(u32::MAX),
            triangles,
        })
    }
}

impl Pass<'_> {
    fn count(&mut self, draws: usize) {
        if let Some(line) = self.log.last_mut() {
            line.draws = line
                .draws
                .saturating_add(u32::try_from(draws).unwrap_or(u32::MAX));
        }
    }

    /// Binds the scene uniform at `slot`.
    pub fn bind_scene(&mut self, slot: u32) {
        self.inner.set_bind_group(slot, self.scene, &[]);
    }

    /// Binds the effects uniform and the visibility mask at `slot`.
    pub fn bind_effects(&mut self, slot: u32) {
        self.inner.set_bind_group(slot, self.effects, &[]);
    }

    fn put(&mut self, draw: &Drawn, instances: Range<u32>, material_slot: Option<u32>) {
        if let Some(slot) = material_slot {
            self.inner.set_bind_group(slot, &draw.material, &[]);
        }
        self.inner.set_vertex_buffer(0, draw.vertices.slice(..));
        self.inner
            .set_index_buffer(draw.indices.slice(..), wgpu::IndexFormat::Uint32);
        self.inner.draw_indexed(0..draw.count, 0, instances);
    }

    /// Draws the scene's instances that `face` may see.
    pub fn draw_seen(&mut self, face: Face) {
        if self.instances.size() == 0 {
            return;
        }
        self.inner.set_vertex_buffer(1, self.instances.slice(..));
        for draw in self.draws {
            let runs = draw.seen(self.placed, face);
            self.count(runs.len());
            for run in runs {
                self.put(draw, run, None);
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
        let sheer = self.sheer;
        for run in &sheer.runs {
            match run {
                Run::Particles(range) => {
                    self.inner.set_pipeline(particle);
                    self.inner.set_bind_group(1, particles, &[]);
                    self.draw(0..6, range.clone());
                }
                Run::Mesh(index) => {
                    let Some(draw) = sheer.meshes.get(*index) else {
                        continue;
                    };
                    self.inner.set_pipeline(mesh);
                    self.inner.set_vertex_buffer(1, self.instances.slice(..));
                    self.put(draw, draw.instances.clone(), Some(1));
                    self.count(1);
                }
            }
        }
    }

    /// Draws every draw of the scene, binding each one's material at `material_slot` when given.
    pub fn draw_scene(&mut self, material_slot: Option<u32>) {
        if self.instances.size() == 0 {
            return;
        }
        self.inner.set_vertex_buffer(1, self.instances.slice(..));
        for draw in self.draws {
            self.put(draw, draw.instances.clone(), material_slot);
        }
        self.count(self.draws.len());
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
