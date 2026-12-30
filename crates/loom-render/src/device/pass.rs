use super::Device;
use super::cut::Parted;
use super::face::{Face, Sight};
use super::frame::{Content, Recorded, Span};
use super::runs::Bits;
use super::sheer;
use crate::MaterialId;
use glam::Mat4;
use std::ops::{Deref, DerefMut, Range};
use std::slice;

/// A render pass that counts its draws into the frame's log; every other call goes to wgpu.
pub struct Pass<'f> {
    pub(super) inner: wgpu::RenderPass<'f>,
    pub(super) device: &'f Device,
    pub(super) content: &'f Content,
    pub(super) line: Option<&'f mut Recorded>,
}

impl Pass<'_> {
    fn count(&mut self, corners: &Range<u32>, instances: &Range<u32>) {
        let triangles = corners.len().saturating_mul(instances.len()) / 3;
        if let Some(line) = &mut self.line {
            line.draws = line.draws.saturating_add(1);
            let triangles = u32::try_from(triangles).unwrap_or(u32::MAX);
            line.triangles = line.triangles.saturating_add(triangles);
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

    fn bind_material(&mut self, material: MaterialId, slot: Option<u32>) {
        if let Some(slot) = slot {
            let material = self
                .device
                .materials
                .get(material.0)
                .map(|(bound, _)| bound);
            self.inner.set_bind_group(slot, material, &[]);
        }
    }

    fn put(&mut self, span: &Span, runs: &[Range<u32>], material_slot: Option<u32>) {
        let mesh = self.device.uploaded(span.mesh);
        let Some(mesh) = mesh.filter(|_| !runs.is_empty()) else {
            return;
        };
        self.bind_material(span.material, material_slot);
        let posed = self.device.skinning.posed.as_ref();
        if let Some((bent, posed)) = span.bent.zip(posed) {
            self.inner.set_vertex_buffer(0, posed.slice(bent.start..));
            self.inner.set_vertex_buffer(2, mesh.vertices.slice(..));
        } else {
            self.inner.set_vertex_buffer(0, mesh.vertices.slice(..));
        }
        self.inner
            .set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        for instances in runs {
            self.draw_indexed(0..mesh.count, 0, instances.clone());
        }
    }

    fn bind_instances(&mut self) -> bool {
        let instances = &self.content.instances;
        let any = instances.size() > 0;
        if any {
            self.inner.set_vertex_buffer(1, instances.slice(..));
        }
        any
    }

    /// Draws the scene's shadow casters that a lamp's `face` may see.
    pub fn draw_seen(&mut self, face: Face) {
        self.draw_sight(&Sight::Face(face), |span| span.casts);
    }

    /// Draws the scene's instances that a view through `matrix` may see: a second eye.
    pub fn draw_through(&mut self, matrix: Mat4) {
        self.draw_sight(&Sight::through(matrix), |_| true);
    }

    /// The part of `draw_through` that throws a shadow, for a shadow map of a module's own.
    pub fn draw_casters(&mut self, matrix: Mat4) {
        self.draw_sight(&Sight::through(matrix), |span| span.casts);
    }

    /// Draws the scene's shadow casters whose shadow the eye may see in the sun's cascade `at`.
    pub fn draw_sunlit(&mut self, at: usize) {
        let Content {
            scene, eyed, stood, ..
        } = self.content;
        let casts = || eyed.casts(scene, &stood.balls);
        if let Some(bits) = self.content.sunlit.get_or_init(casts).get(at) {
            self.draw_bits(bits, |span| span.casts);
        }
    }

    fn draw_sight(&mut self, sight: &Sight, wanted: impl Fn(&Span) -> bool) {
        self.draw_bits(&sight.sees(&self.content.stood.balls), wanted);
    }

    fn draw_bits(&mut self, bits: &Bits, wanted: impl Fn(&Span) -> bool) {
        if !self.bind_instances() {
            return;
        }
        let content = self.content;
        let mut runs = Vec::new();
        for span in content.stood.draws.iter().filter(|span| wanted(span)) {
            runs.clear();
            bits.runs(span.instances.clone(), &mut runs);
            self.put(span, &runs, None);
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
                sheer::Run::Particles(range) => {
                    self.inner.set_pipeline(particle);
                    self.inner.set_bind_group(1, particles, &[]);
                    self.draw(0..6, range.clone());
                }
                sheer::Run::Mesh(span) => {
                    self.inner.set_pipeline(mesh);
                    self.bind_instances();
                    self.put(span, slice::from_ref(&span.instances), Some(1));
                }
            }
        }
    }

    /// Draws the scene's instances that its eye may see, binding each one's material at `material_slot` when given.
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
        let content = self.content;
        let seen = content.stood.draws.iter().zip(content.seen.iter());
        for (span, runs) in seen.filter(|(span, _)| wanted(span)) {
            self.put(span, runs, material_slot);
        }
    }

    /// The part of `draw_scene` that the scene's cutaway cannot open: all of it without one.
    pub fn draw_uncut(&mut self) {
        if self.content.parted.is_none() {
            return self.draw_scene(None);
        }
        self.draw_parted(|parted| &parted.whole);
    }

    /// The part of `draw_scene` that the scene's cutaway may open, for a pipeline that leaves out what it does.
    pub fn draw_cut(&mut self) {
        self.draw_parted(|parted| &parted.cut);
    }

    fn draw_parted(&mut self, part: fn(&Parted) -> &[Range<u32>]) {
        let content = self.content;
        let Some(all) = content.parted.as_ref().filter(|_| self.bind_instances()) else {
            return;
        };
        for (span, parted) in content.stood.draws.iter().zip(all) {
            self.put(span, part(parted), None);
        }
    }

    /// Draws what `Frame::moved` tells of but coats, through a pipeline of `recipe::moved`.
    pub fn draw_moved(&mut self) {
        let content = self.content;
        let Some(rows) = &content.moves.rows else {
            return;
        };
        self.inner.set_vertex_buffer(1, rows.slice(..));
        let skinning = &self.device.skinning;
        let [was, _] = &skinning.was;
        let posed = skinning.posed.as_ref().zip(was.as_ref());
        for body in &content.moves.bodies {
            let Some(mesh) = self.device.uploaded(body.mesh) else {
                continue;
            };
            let rest = mesh.vertices.slice(..);
            let bent = body.bent.zip(posed);
            let [now, was] = bent.map_or([rest; 2], |([now, was], (posed, before))| {
                [posed.slice(now..), before.slice(was..)]
            });
            self.inner.set_vertex_buffer(0, now);
            self.inner.set_vertex_buffer(2, was);
            self.inner
                .set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            self.draw_indexed(0..mesh.count, 0, body.rows.clone());
        }
    }

    /// Draws the coats that moved through a pipeline of `recipe::moved_coat`.
    pub fn draw_moved_coats(&mut self) {
        let skinning = &self.device.skinning;
        let [_, was] = &skinning.was;
        let Some((strands, before)) = skinning.strands.as_ref().zip(was.as_ref()) else {
            return;
        };
        for coat in &self.content.moves.coats {
            let [now, was] = coat.starts;
            self.inner.set_vertex_buffer(0, strands.slice(now..));
            self.inner.set_vertex_buffer(1, before.slice(was..));
            self.draw(0..coat.corners, 0..coat.count);
        }
    }

    /// Draws the frame's fibres through a pipeline of `recipe::coated`.
    pub fn draw_coats(&mut self, material_slot: Option<u32>) {
        let Some(strands) = &self.device.skinning.strands else {
            return;
        };
        self.inner.set_vertex_buffer(0, strands.slice(..));
        for coat in &self.content.stood.coats {
            self.bind_material(coat.material, material_slot);
            self.draw(0..coat.corners, coat.fibres.clone());
        }
    }

    /// Draws the one triangle that covers the target.
    pub fn fullscreen(&mut self) {
        self.draw(0..3, 0..1);
    }

    pub fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) {
        self.count(&vertices, &instances);
        self.inner.draw(vertices, instances);
    }

    pub fn draw_indexed(&mut self, indices: Range<u32>, base_vertex: i32, instances: Range<u32>) {
        self.count(&indices, &instances);
        self.inner.draw_indexed(indices, base_vertex, instances);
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
