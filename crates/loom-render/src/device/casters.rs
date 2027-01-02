use super::figures::Coated;
use super::frame::Span;
use super::{Device, Frame};
use crate::{Instance, MeshId, Vertex};
use std::ops::Range;
use wgpu::{BufferUsages, Features};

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

/// A figure's fibres in this frame, as rows of `recipe::STRAND_BYTES` placed in the world, each a ribbon of `recipe::COAT`.
#[derive(Clone, Debug)]
pub struct CasterCoat {
    /// The mesh they grow on and its place, of which `Frame::casters` has the body.
    pub mesh: MeshId,
    pub place: Instance,
    pub strands: wgpu::Buffer,
    pub fibres: Range<u32>,
    /// How many pieces each ribbon has, of two corners an end.
    pub segments: u32,
}

pub(super) fn shaped(gpu: &wgpu::Device) -> BufferUsages {
    if gpu.features().contains(Features::EXPERIMENTAL_RAY_QUERY) {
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

    /// The fibres this frame draws: a figure out of the eye's sight has none.
    #[must_use]
    pub fn caster_coats(&self) -> Vec<CasterCoat> {
        let stood = self.stood();
        let Some(strands) = &self.skinning.strands else {
            return Vec::new();
        };
        let coat = |coat: &Coated| {
            let at = u32::try_from(coat.figure).ok()?;
            let body = stood
                .draws
                .iter()
                .rfind(|span| span.instances.start == at)?;
            Some(CasterCoat {
                mesh: body.mesh,
                place: *stood.placed.get(coat.figure)?,
                strands: strands.clone(),
                fibres: coat.fibres.clone(),
                segments: coat.corners / 2 - 1,
            })
        };
        stood.coats.iter().filter_map(coat).collect()
    }
}
