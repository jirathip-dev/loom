mod hold;
mod submit;

pub use submit::FRAMES_IN_FLIGHT;

use super::clock::Stamps;
use super::cut::{Opening, Parted};
use super::effects::{EffectsUniform, Features, JITTERS, jitter};
use super::face::{Ball, Bound, Eyed, whole};
use super::figures::Bent;
use super::moves::{Moves, Reach, Stood};
use super::pass::Pass;
use super::picture::Picture;
use super::runs::{Bits, Runs};
use super::sheer::Sheer;
use super::uniform::{CASCADES, SceneUniform};
use super::{Device, Mesh, Target};
use crate::clock::Instant;
use crate::recipe::{filled, write};
use crate::scene::Draw;
use crate::wind::Air;
use crate::{Decal, GpuError, Instance, MaterialId, MeshId, Particle, Scene, TextureId};
use glam::{Mat4, Vec4};
use std::ops::{Deref, Range};
use std::sync::OnceLock;

/// A pass of the frame: made once on a device, it records into each frame it is handed.
pub trait Module {
    fn record(&mut self, frame: &mut Frame<'_>);
}

/// One pass as it ran: its label, the labels of the targets it drew into, its draw calls and their triangles, a strip's counted as a list's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub pass: &'static str,
    pub colour: Option<&'static str>,
    pub depth: Option<&'static str>,
    pub draws: u32,
    pub triangles: u32,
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
    pub fn layer(mut self, layer: u32) -> Self {
        self.layer = Some(layer);
        self
    }
}

/// A draw's mesh and material, both on the device, its share of the frame's instances, for a skinned figure where its bent vertices are, and whether it throws a shadow.
pub struct Span {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub instances: Range<u32>,
    pub bent: Option<Bent>,
    pub casts: bool,
}

impl Span {
    fn places_as(&self, now: &Self) -> bool {
        let rigid = self.bent.is_none() && now.bent.is_none();
        rigid && self.mesh == now.mesh
    }
}

pub(super) struct Content {
    pub(super) scene: SceneUniform,
    pub(super) stood: Stood,
    pub(super) eyed: Eyed,
    pub(super) seen: Runs,
    pub(super) sunlit: OnceLock<[Bits; CASCADES]>,
    pub(super) parted: Option<Vec<Parted>>,
    pub(super) moves: Moves,
    pub(super) instances: wgpu::Buffer,
    features: Features,
    effects: EffectsUniform,
    decals: Vec<Decal>,
    pub(super) sheer: Sheer,
    fresh: [bool; CASCADES],
}

/// One frame of one device: a single encoder the modules record into, submitted once. Every read of the device goes through it too.
#[must_use]
pub struct Frame<'d> {
    device: &'d mut Device,
    start: Instant,
    content: Content,
    steady: Mat4,
    smooth: bool,
    follows: bool,
    phase: u16,
    shown: Option<(wgpu::SurfaceTexture, wgpu::TextureView)>,
    encoder: wgpu::CommandEncoder,
    log: Vec<Recorded>,
    wrote: Vec<Target>,
    kept: Vec<[Target; 2]>,
    timed: Vec<&'static str>,
    stamps: Option<Stamps>,
    marks: Option<(wgpu::QuerySet, [Option<u32>; 2])>,
    again: u32,
    sun: Option<[Mat4; CASCADES]>,
}

#[derive(Default)]
pub(super) struct Last {
    pub(super) recorded: Vec<Recorded>,
    pub(super) past: Option<Mat4>,
    smooth: bool,
    follows: bool,
    phase: u16,
    kept: Vec<[Target; 2]>,
    stood: Stood,
}

/// The frame's encoder and its last image, lent to a module that begins its own passes after tone mapping.
pub struct FrameTarget<'f> {
    pub gpu: &'f wgpu::Device,
    pub queue: &'f wgpu::Queue,
    pub encoder: &'f mut wgpu::CommandEncoder,
    pub view: &'f wgpu::TextureView,
    pub format: wgpu::TextureFormat,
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

fn shares(draws: &[Span]) -> impl Iterator<Item = Range<u32>> {
    draws.iter().map(|span| span.instances.clone())
}

impl Device {
    /// Opens a frame of `scene`, or none while the window has no picture to draw into: covered, its screen locked or asleep, its surface lost or to be fitted again. On `None` a caller may skip the frame and ask again, at once or later and however often: what was written until then, its own uploads too, has been sent, so memory stays level. But no picture then paces its loop: it should rest between tries once `missed` is past 1.
    pub fn frame(&mut self, scene: &Scene) -> Result<Option<Frame<'_>>, GpuError> {
        let start = self.measured()?;
        self.hand_over();
        let mut encoder = self.encoder();
        let (stood, clear, bent) = self.stand(scene, &mut encoder)?;
        let edges = scene.look.edges.is_some();
        let (phase, mut uniform) = self.step_aside(scene);
        let fresh = self.turns.next(&mut uniform.cascades);
        let steady = scene.eye.proj * scene.eye.view;
        self.queue
            .write_buffer(&self.scene, 0, bytemuck::bytes_of(&uniform));
        let eye = Vec4::from_array(uniform.eye).truncate();
        let sheer = Sheer::new(scene, &clear, &stood.placed, eye);
        let past = self.last.past.map(|past| past * steady.inverse());
        let [smooth, follows] = [edges && self.last.smooth, edges || self.follows];
        let effects = EffectsUniform::new(scene, &uniform).settled(phase, past, smooth);
        let mask = scene.effects.visibility.as_ref();
        self.effects.write(&self.wgpu, &self.queue, &effects, mask);
        let eyed = Eyed::new(&uniform, &stood.balls);
        let seen = Runs::of(&eyed.seen, shares(&stood.draws));
        let parted = Opening::new(&uniform, &effects).part(&stood.balls, &seen);
        let instances = self.instances(&stood.placed);
        let moves = self.moves(past.is_some() && follows, scene, &stood, &seen);
        let content = Content {
            scene: uniform,
            features: effects.features(!sheer.runs.is_empty(), stood.painted, scene.look),
            eyed,
            seen,
            sunlit: OnceLock::new(),
            parted,
            stood,
            moves,
            instances,
            effects,
            decals: scene.effects.decals.clone(),
            sheer,
            fresh,
        };
        let Some(Picture(shown)) = self.picture()? else {
            return Ok(None);
        };
        Ok(Some(Frame {
            stamps: self.stamps(),
            marks: None,
            again: shown.as_ref().map_or(0, |_| self.refreshes() - 1),
            device: self,
            start,
            content,
            steady,
            smooth: edges,
            follows,
            phase,
            shown,
            encoder,
            log: bent.into_iter().collect(),
            wrote: Vec::new(),
            kept: Vec::new(),
            timed: Vec::new(),
            sun: None,
        }))
    }

    fn encoder(&self) -> wgpu::CommandEncoder {
        let plain = wgpu::CommandEncoderDescriptor::default();
        self.wgpu.create_command_encoder(&plain)
    }

    fn instances(&self, placed: &[Instance]) -> wgpu::Buffer {
        let rows = bytemuck::cast_slice(placed);
        filled(&self.wgpu, "instances", rows, wgpu::BufferUsages::VERTEX)
    }

    pub(super) fn stand(
        &mut self,
        scene: &Scene,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(Stood, Vec<Span>, Option<Recorded>), GpuError> {
        let all = scene.draws.iter().chain(&scene.effects.translucent);
        let count = all.map(|draw| draw.instances.len()).sum::<usize>();
        let mut placed: Vec<Instance> = Vec::with_capacity(count + scene.figures.len());
        let mut draws = self.spans(&scene.draws, scene, &mut placed)?;
        let clear = self.spans(&scene.effects.translucent, scene, &mut placed)?;
        let cast = self.figures(scene, &mut placed, encoder)?;
        draws.extend(cast.draws);
        let (balls, still) = self.balls(&draws, &placed);
        let painted = draws.iter().filter(|span| self.painted(span.material));
        let stood = Stood {
            painted: painted.count(),
            balls,
            still,
            placed,
            draws,
            coats: cast.coats,
            shells: cast.shells,
            bones: cast.bones,
        };
        Ok((stood, clear, cast.log))
    }

    fn moves(&self, follows: bool, scene: &Scene, stood: &Stood, seen: &Runs) -> Moves {
        if !(follows && self.last.follows) {
            return Moves::default();
        }
        let reach = Reach::new(&scene.eye, self.drawn().1);
        Moves::new(self, &self.last.stood, stood, seen, reach)
    }

    fn step_aside(&self, scene: &Scene) -> (u16, SceneUniform) {
        if scene.look.edges.is_none() {
            return (0, SceneUniform::new(scene, None));
        }
        let phase = self.last.phase % JITTERS + 1;
        let aside = jitter(phase, self.drawn());
        (phase, SceneUniform::new(scene, Some(aside)))
    }

    fn spans(
        &self,
        draws: &[Draw],
        scene: &Scene,
        placed: &mut Vec<Instance>,
    ) -> Result<Vec<Span>, GpuError> {
        let air = Air::new(scene);
        let end = |placed: &[Instance]| u32::try_from(placed.len()).unwrap_or(u32::MAX);
        let span = |draw: &Draw| {
            let &Draw { mesh, material, .. } = draw;
            self.known(mesh, material)?;
            let first = end(placed);
            placed.extend_from_slice(&draw.instances);
            let own = placed.iter_mut().skip(whole(&(0..first)).end);
            own.for_each(|one| air.bend(one));
            Ok(Span {
                mesh,
                material,
                instances: first..end(placed),
                bent: None,
                casts: draw.casts && self.throws(material),
            })
        };
        draws.iter().map(span).collect()
    }

    fn balls(&self, draws: &[Span], placed: &[Instance]) -> (Vec<Ball>, Vec<bool>) {
        let mut balls = vec![Ball::default(); placed.len()];
        let mut still = vec![false; placed.len()];
        let last = &self.last.stood;
        for (nth, span) in draws.iter().enumerate() {
            let bent = span.bent.map(|bent| Bound::about_origin(bent.reach));
            let own = self.uploaded(span.mesh).map(|mesh| mesh.bound);
            let bound = bent.or(own).unwrap_or_default();
            let range = whole(&span.instances);
            let rows = placed.get(range.clone()).unwrap_or_default();
            let into = balls.get_mut(range.clone()).unwrap_or_default();
            let still = still.get_mut(range).unwrap_or_default();
            let was = last.draws.get(nth).filter(|was| was.places_as(span));
            let was = was.map_or(0..0, |was| whole(&was.instances));
            let kept = (last.placed.get(was.clone())).zip(last.balls.get(was));
            bound.place(rows, (into, still), kept.unwrap_or_default());
        }
        (balls, still)
    }

    pub(super) fn uploaded(&self, mesh: MeshId) -> Option<&Mesh> {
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
        let Stood { draws, coats, .. } = &self.content.stood;
        let bent = draws.iter().any(|span| span.bent.is_some());
        (bent, !coats.is_empty())
    }

    /// Under smooth edges or `Device::follow_moves`, whether something the eye sees has moved since the last frame, and whether a coat has.
    #[must_use]
    pub fn moved(&self) -> (bool, bool) {
        let Moves { bodies, coats, .. } = &self.content.moves;
        (!bodies.is_empty(), !coats.is_empty())
    }

    /// Whether a pass or a copy of this frame has written `target` yet: if not, it holds an older frame's image.
    #[must_use]
    pub fn wrote(&self, target: Target) -> bool {
        self.wrote.contains(&target)
    }

    /// `target` with what this frame has drawn into it so far, or cleared if it has not.
    #[must_use]
    pub fn onto(&self, target: Target) -> Attach {
        if self.wrote(target) {
            Attach::keep(target)
        } else {
            Attach::clear(target)
        }
    }

    /// Whether the last submitted frame wrote `target`: if not, a history kept in it is more than a frame old.
    #[must_use]
    pub fn last_wrote(&self, target: Target) -> bool {
        self.device.targets.last_wrote(target)
    }

    /// The number of the last submitted frame that wrote `target`, counted from 1, or 0 for none since the last `Device::cut`: a frame dropped before `submit` leaves it as it was.
    #[must_use]
    pub fn written(&self, target: Target) -> u64 {
        self.device.targets.written(target)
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

    /// The view of `target` this frame: the window's image for the output on a window, unless the picture is shown more than once.
    #[must_use]
    pub fn view(&self, target: Target) -> &wgpu::TextureView {
        match (&self.shown, self.again) {
            (Some((_, view)), 0) if target == self.output => view,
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

    pub(super) fn stood(&self) -> &Stood {
        &self.content.stood
    }

    fn attached(&self, attach: Attach) -> (wgpu::TextureView, Load) {
        let view = match attach.layer {
            Some(layer) => self.layer(attach.target, layer),
            None => self.view(attach.target).clone(),
        };
        (view, attach.load)
    }

    fn log(&mut self, pass: &'static str, colour: Option<Attach>, depth: Option<Attach>) {
        let [colour, depth] =
            [colour, depth].map(|to| to.map(|to| self.targets.spec(to.target).label));
        self.log.push(Recorded {
            pass,
            colour,
            depth,
            draws: 0,
            triangles: 0,
        });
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
        let shows = colours.iter().any(|to| to.target == self.output);
        for to in colours {
            self.save(to.target);
        }
        self.log(label, colours.first().copied(), depth);
        let deep = depth.filter(|to| to.load != Load::Read);
        let written = colours.iter().chain(&deep);
        self.wrote.extend(written.map(|to| to.target));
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
        let stamps = match (&self.device.clock, &mut self.stamps) {
            (Some(clock), _) => clock.stamps(self.timed.len()),
            (None, Some(stamps)) => stamps.next(shows),
            (None, None) => None,
        };
        let marks = self.marks.take();
        let marks = marks.as_ref().filter(|(_, at)| *at != [None; 2]);
        let marks = marks.map(|(set, [begins, ends])| wgpu::RenderPassTimestampWrites {
            query_set: set,
            beginning_of_pass_write_index: *begins,
            end_of_pass_write_index: *ends,
        });
        self.timed.push(label);
        Pass {
            inner: self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &colours,
                depth_stencil_attachment: depth,
                timestamp_writes: stamps.or(marks),
                occlusion_query_set: None,
                multiview_mask: None,
            }),
            device: self.device,
            content: &self.content,
            line: self.log.last_mut(),
        }
    }

    /// Has the next pass stamp where it begins and ends, into those two places of `set`. A pass stamps for one alone, so one that `time_passes` or a `pace` stamps leaves `set` as it was.
    pub fn stamp_next(&mut self, set: &wgpu::QuerySet, at: [Option<u32>; 2]) {
        self.marks = Some((set.clone(), at));
    }

    /// Which layers of the sun's shadow map this frame draws: all but those that hold another frame's under `shadows_in_turn`.
    pub fn sunlit(&mut self) -> impl Iterator<Item = usize> + use<> {
        self.sun = Some(self.content.scene.cascades);
        let fresh = self.content.fresh;
        (0..CASCADES).filter(move |at| fresh.get(*at) == Some(&true))
    }

    /// Lends the encoder and the output's view this frame, as `view` has it.
    pub fn output(&mut self) -> FrameTarget<'_> {
        let device = &*self.device;
        let view = match (&self.shown, self.again) {
            (Some((_, view)), 0) => view,
            _ => device.targets.view(device.output),
        };
        FrameTarget {
            gpu: &device.wgpu,
            queue: &device.queue,
            encoder: &mut self.encoder,
            view,
            format: device.format(device.output),
        }
    }
}

impl Deref for Frame<'_> {
    type Target = Device;

    fn deref(&self) -> &Device {
        self.device
    }
}

#[cfg(test)]
mod tests;
