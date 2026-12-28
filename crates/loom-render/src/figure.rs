#[cfg(kani)]
mod proofs;
use crate::{Bounds, CoatId, Dressed, Instance, MaterialId, MeshId, Scene, Vertex};
use glam::{Mat4, Vec3};

/// How many bones one skinned mesh may name.
pub const MAX_JOINTS: usize = 256;
/// How many figures one frame draws; later ones are left out.
pub const MAX_FIGURES: usize = 1024;
/// How many vertices of skinned meshes one frame bends; a figure past it is left out.
pub const MAX_SKINNED_VERTICES: u32 = 2_000_000;

const ABOUT_ONE: f32 = 1e-2;
const SHORTEST: f32 = 1e-20;
const LONGEST: f32 = 1e38;

/// The four bones that pull one vertex, and how much each does.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Skin {
    pub joints: [u8; 4],
    pub weights: [f32; 4],
}

impl Skin {
    /// A vertex that follows one bone alone.
    #[must_use]
    pub const fn rigid(joint: u8) -> Self {
        Self {
            joints: [joint, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }
    }

    pub(crate) fn sanitized(self) -> Self {
        let weights = self
            .weights
            .map(|weight| if weight.is_nan() { 0.0 } else { weight }.clamp(0.0, 1.0));
        let sum: f32 = weights.iter().sum();
        if sum <= 1e-6 {
            let [first, ..] = self.joints;
            return Self::rigid(first);
        }
        Self {
            joints: self.joints,
            weights: weights.map(|weight| weight / sum),
        }
    }
}

/// One placed body: a mesh, its bones' matrices and, when it has one, its coat.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub at: Instance,
    /// One matrix a joint, from the rest pose to the bent one in the mesh's own space; a joint without one stays at rest.
    pub palette: Vec<Mat4>,
    /// Drawn with the body's own material.
    pub coat: Option<CoatId>,
}

impl Scene {
    /// Draws `figure`; one whose place is not finite is left out, and a bone's matrix that is not finite keeps it at rest.
    pub fn figure(&mut self, figure: impl Into<Dressed>) {
        self.stand(figure.into(), Instance::sanitized);
    }

    /// `figure` for one that a cutaway leaves whole, its coat too.
    pub fn figure_whole(&mut self, figure: impl Into<Dressed>) {
        self.stand(figure.into(), Instance::kept_whole);
    }

    fn stand(&mut self, mut dressed: Dressed, clean: fn(Instance) -> Instance) {
        let figure = &mut dressed.figure;
        if self.figures.len() >= MAX_FIGURES || !figure.at.place.is_finite() {
            return;
        }
        figure.at = clean(figure.at);
        figure.palette.truncate(MAX_JOINTS);
        self.figures.push(dressed);
    }
}

pub(crate) fn unit(normal: Vec3) -> Vec3 {
    let square = normal.length_squared();
    if square > SHORTEST && square < LONGEST {
        normal.normalize()
    } else {
        Vec3::Y
    }
}

pub(crate) fn upright(normal: Vec3) -> Vec3 {
    if (normal.length_squared() - 1.0).abs() < ABOUT_ONE {
        normal
    } else {
        unit(normal)
    }
}

pub(crate) struct Clean {
    pub vertices: Vec<Vertex>,
    pub skins: Vec<Skin>,
    pub indices: Vec<u32>,
}

impl Clean {
    pub fn new(vertices: &[Vertex], skins: &[Skin], indices: &[u32]) -> Self {
        let tidy = |v: Vec3| if v.is_finite() { v } else { Vec3::ZERO };
        let vertices: Vec<Vertex> = vertices
            .iter()
            .map(|v| Vertex {
                at: tidy(Vec3::from_array(v.at)).to_array(),
                normal: unit(Vec3::from_array(v.normal)).to_array(),
                uv: v.uv.map(crate::material::finite_or_zero),
                colour: v.colour,
            })
            .collect();
        let rest = std::iter::repeat(Skin::rigid(0));
        let skins = skins.iter().copied().chain(rest);
        let skins = skins.take(vertices.len()).map(Skin::sanitized).collect();
        let indices = whole_triangles(indices, vertices.len()).collect();
        Self {
            vertices,
            skins,
            indices,
        }
    }
}

fn whole_triangles(indices: &[u32], vertices: usize) -> impl Iterator<Item = u32> {
    let (whole, _) = indices.as_chunks::<3>();
    let here = move |&i: &u32| usize::try_from(i).is_ok_and(|i| i < vertices);
    let whole = whole.iter().filter(move |corners| corners.iter().all(here));
    whole.flatten().copied()
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Hull {
    boxes: Vec<Option<Bounds>>,
    bends: bool,
}

fn grown(slot: &mut Option<Bounds>, at: Vec3) {
    let old = slot.unwrap_or(Bounds { min: at, max: at });
    *slot = Some(Bounds {
        min: old.min.min(at),
        max: old.max.max(at),
    });
}

impl Hull {
    pub fn rigid(vertices: &[Vertex]) -> Self {
        let mut whole = None;
        let places = vertices.iter().map(|vertex| Vec3::from_array(vertex.at));
        for at in places.filter(|at| at.is_finite()) {
            grown(&mut whole, at);
        }
        Self {
            boxes: vec![whole],
            bends: false,
        }
    }

    pub fn skinned(clean: &Clean) -> Self {
        let mut boxes = vec![None; MAX_JOINTS];
        for (vertex, skin) in clean.vertices.iter().zip(&clean.skins) {
            for (joint, weight) in skin.joints.iter().zip(skin.weights) {
                let slot = boxes.get_mut(usize::from(*joint));
                if let Some(slot) = slot.filter(|_| weight > 0.0) {
                    grown(slot, Vec3::from_array(vertex.at));
                }
            }
        }
        let used = boxes.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        boxes.truncate(used);
        Self { boxes, bends: true }
    }

    /// Each joint's box, `None` for one that pulls no vertex, and its matrix. One that `palette` lacks or gives a matrix that is not finite is at rest, and so is a rigid mesh.
    pub fn bones<'a>(
        &'a self,
        palette: &'a [Mat4],
    ) -> impl Iterator<Item = (&'a Option<Bounds>, &'a Mat4)> {
        let own = if self.bends { palette } else { &[] };
        let still = &Mat4::IDENTITY;
        let own = own
            .iter()
            .map(move |bone| if bone.is_finite() { bone } else { still });
        self.boxes.iter().zip(own.chain(std::iter::repeat(still)))
    }

    /// The box around the mesh bent by `palette`, `None` for a mesh with no finite vertex or a box past what a float holds.
    pub fn posed(&self, palette: &[Mat4]) -> Option<Bounds> {
        let mut whole = None;
        for (own, bone) in self.bones(palette) {
            let Some(own) = own else { continue };
            for corner in corners(*own) {
                grown(&mut whole, bone.transform_point3(corner));
            }
        }
        whole.filter(|found: &Bounds| found.min.is_finite() && found.max.is_finite())
    }
}

pub(crate) fn corners(of: Bounds) -> [Vec3; 8] {
    let (low, high) = (of.min, of.max);
    let sheet = |z| [low.with_z(z), low.with_y(high.y).with_z(z)];
    let [[a, b], [c, d]] = [sheet(low.z), sheet(high.z)];
    let across = |at: Vec3| at.with_x(high.x);
    [a, b, c, d, across(a), across(b), across(c), across(d)]
}

#[cfg(test)]
mod tests;
