use super::frame::Span;
use super::shell::{Shell, traces};
use super::{Device, Frame};
use crate::{Instance, MeshId, Vertex};
use std::ops::Range;
use wgpu::BufferUsages;

/// A mesh that throws a shadow in this frame, for a module that builds a shape of its own from it.
#[derive(Clone, Debug)]
pub struct Caster {
    pub mesh: MeshId,
    /// Rows of `Vertex`. A skinned figure's are bent by its bones; an instance's own sway and blink are still to come, by `recipe::PLACE`.
    pub corners: wgpu::Buffer,
    /// Its first row in `corners`, and how many it has.
    pub rows: Range<u32>,
    /// Its corners' numbers, three a triangle, counted from its first row.
    pub indices: wgpu::Buffer,
    pub count: u32,
    /// Whether each of those numbers is that of a corner: a shape may be built from no other.
    pub whole: bool,
    pub skinned: bool,
    /// Its copies, already leaning with the wind.
    pub places: Vec<Instance>,
}

/// The coat of a figure that throws a shadow, seen by the eye or not, for a module that builds a shell over its skin in place of its fibres.
#[derive(Clone, Debug)]
pub struct CasterCoat {
    /// The figure without its coat, as `Frame::casters` has it, with its one place.
    pub body: Caster,
    /// For each corner of the body, how long the fibres about it are, as a share of `tall`: an `f32` each, and none for the last corners where no fibre grows on them.
    pub grown: wgpu::Buffer,
    /// For each corner of the body the next one at the same place at rest, a `u32` each, the last of them naming the first.
    pub twins: wgpu::Buffer,
    /// How far over the skin a middling tip reaches, in metres of the body's own space.
    pub tall: f32,
    /// How much light a metre of the way through the coat stops there: `exp(-thick * metres)` is left.
    pub thick: f32,
}

pub(super) fn shaped(gpu: &wgpu::Device) -> BufferUsages {
    if traces(gpu) {
        BufferUsages::BLAS_INPUT.union(BufferUsages::STORAGE)
    } else {
        BufferUsages::empty()
    }
}

pub(super) fn whole(corners: usize, indices: &[u32]) -> bool {
    let most = indices.iter().max();
    most.is_none_or(|most| usize::try_from(*most).is_ok_and(|most| most < corners))
}

fn rows(bytes: u64) -> u32 {
    let row = u64::try_from(size_of::<Vertex>()).unwrap_or(u64::MAX);
    u32::try_from(bytes / row).unwrap_or(u32::MAX)
}

impl Device {
    fn caster(&self, span: &Span, placed: &[Instance]) -> Option<Caster> {
        let mesh = self.uploaded(span.mesh)?;
        let bent = span.bent.zip(self.skinning.posed.as_ref());
        let (corners, first) = bent.map_or((&mesh.vertices, 0), |(bent, posed)| {
            (posed, rows(bent.start))
        });
        Some(Caster {
            mesh: span.mesh,
            corners: corners.clone(),
            rows: first..first.saturating_add(mesh.corners),
            indices: mesh.indices.clone(),
            count: mesh.count,
            whole: mesh.whole,
            skinned: span.bent.is_some(),
            places: placed.get(super::face::whole(&span.instances))?.to_vec(),
        })
    }
}

impl Frame<'_> {
    /// The meshes that throw a shadow, seen by the eye or not, as the sun's shadow map draws them.
    #[must_use]
    pub fn casters(&self) -> Vec<Caster> {
        let stood = self.stood();
        let casts = stood.draws.iter().filter(|span| span.casts);
        casts
            .filter_map(|span| self.caster(span, &stood.placed))
            .collect()
    }

    /// The coats of the figures among `casters`, those out of the eye's sight too: none on a device that was opened without rays.
    #[must_use]
    pub fn caster_coats(&self) -> Vec<CasterCoat> {
        let stood = self.stood();
        let coat = |shell: &Shell| {
            let at = u32::try_from(shell.figure).ok()?;
            let own = |span: &&Span| span.instances.start == at && span.casts;
            let span = stood.draws.iter().rfind(own)?;
            Some(CasterCoat {
                body: self.caster(span, &stood.placed)?,
                grown: shell.grown.clone(),
                twins: self.uploaded(span.mesh)?.twins.clone()?,
                tall: shell.tall,
                thick: shell.thick,
            })
        };
        stood.shells.iter().filter_map(coat).collect()
    }
}
