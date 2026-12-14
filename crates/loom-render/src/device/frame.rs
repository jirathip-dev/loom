use super::targets::Target;
use super::uniform::SceneUniform;
use super::{Device, surface};
use crate::{FrameStats, GpuError, Instance, Scene};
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

/// What a pass does with a target's contents when it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Clear,
    Keep,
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
    pub fn layer(self, layer: u32) -> Self {
        Self {
            layer: Some(layer),
            ..self
        }
    }
}

struct Drawn {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    material: wgpu::BindGroup,
    instances: Range<u32>,
}

/// One frame of one device: a single encoder the modules record into, submitted once.
#[must_use]
pub struct Frame<'d> {
    device: &'d mut Device,
    start: Instant,
    scene: SceneUniform,
    draws: Vec<Drawn>,
    instances: wgpu::Buffer,
    shown: Option<(wgpu::SurfaceTexture, wgpu::TextureView)>,
    encoder: wgpu::CommandEncoder,
    log: Vec<Recorded>,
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
    log: &'f mut Vec<Recorded>,
}

fn ms(range: Range<Instant>) -> f32 {
    range.end.duration_since(range.start).as_secs_f32() * 1000.0
}

impl Device {
    /// Opens a frame of `scene`, or none while the window's surface is lost or covered.
    pub fn frame(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError> {
        let start = Instant::now();
        let mut instances: Vec<Instance> = Vec::new();
        let mut draws = Vec::new();
        for draw in &scene.draws {
            let mesh = self
                .meshes
                .get(draw.mesh.0)
                .and_then(Option::as_ref)
                .ok_or(GpuError::FreedMesh(draw.mesh))?;
            let material = self
                .materials
                .get(draw.material.0)
                .ok_or(GpuError::UnknownMaterial(draw.material))?;
            let first = u32::try_from(instances.len()).unwrap_or(u32::MAX);
            instances.extend_from_slice(&draw.instances);
            let last = u32::try_from(instances.len()).unwrap_or(u32::MAX);
            draws.push(Drawn {
                vertices: mesh.vertices.clone(),
                indices: mesh.indices.clone(),
                count: mesh.count,
                material: material.clone(),
                instances: first..last,
            });
        }
        let uniform = SceneUniform::new(scene);
        self.queue
            .write_buffer(&self.scene, 0, bytemuck::bytes_of(&uniform));
        let instances = self
            .wgpu
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("instances"),
                contents: bytemuck::cast_slice(&instances),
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
            shown,
            encoder,
            log: Vec::new(),
        }))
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
        let label_of = |attach: Option<Attach>| {
            attach.map(|attach| self.device.targets.spec(attach.target).label)
        };
        self.log.push(Recorded {
            pass: label,
            colour: label_of(colour),
            depth: label_of(depth),
            draws: 0,
        });
        let colour = colour.map(|attach| (self.attached(attach), attach.load));
        let depth = depth.map(|attach| (self.attached(attach), attach.load));
        let colour = colour
            .as_ref()
            .map(|(view, load)| wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: match load {
                        Load::Clear => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        Load::Keep => wgpu::LoadOp::Load,
                    },
                    store: wgpu::StoreOp::Store,
                },
            });
        let pass = self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: if colour.is_some() {
                std::slice::from_ref(&colour)
            } else {
                &[]
            },
            depth_stencil_attachment: depth.as_ref().map(|(view, load)| {
                wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations {
                        load: match load {
                            Load::Clear => wgpu::LoadOp::Clear(1.0),
                            Load::Keep => wgpu::LoadOp::Load,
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
            log: &mut self.log,
        }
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

    /// Draws every draw of the scene, binding each one's material at `material_slot` when given.
    pub fn draw_scene(&mut self, material_slot: Option<u32>) {
        if self.instances.size() == 0 {
            return;
        }
        self.inner.set_vertex_buffer(1, self.instances.slice(..));
        for draw in self.draws {
            if let Some(slot) = material_slot {
                self.inner.set_bind_group(slot, &draw.material, &[]);
            }
            self.inner.set_vertex_buffer(0, draw.vertices.slice(..));
            self.inner
                .set_index_buffer(draw.indices.slice(..), wgpu::IndexFormat::Uint32);
            self.inner
                .draw_indexed(0..draw.count, 0, draw.instances.clone());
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
