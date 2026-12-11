use crate::material::{finite_or_zero, finite_unit};
use crate::{MaterialId, MeshId};
use glam::{Mat4, Vec3};

#[cfg(kani)]
pub(crate) const BLINK_REACH: f32 = 0.25;

/// One placed copy of a mesh: a colour it is multiplied by, its sway and its blink.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub place: Mat4,
    pub tint: [f32; 4],
    pub wobble: f32,
    pub sway: f32,
    pub blink: f32,
    pub pad: f32,
}

impl Instance {
    /// A still copy with its eyes open.
    #[must_use]
    pub fn new(place: Mat4, tint: [f32; 4]) -> Self {
        Self {
            place,
            tint,
            wobble: 0.0,
            sway: 0.0,
            blink: 0.0,
            pad: 0.0,
        }
    }

    pub(crate) fn sanitized(self) -> Self {
        Self {
            place: self.place,
            tint: self.tint.map(finite_or_zero),
            wobble: finite_or_zero(self.wobble),
            sway: finite_or_zero(self.sway),
            blink: finite_unit(self.blink),
            pad: 0.0,
        }
    }
}

#[cfg(kani)]
pub(crate) fn posed_vertex(
    at: Vec3,
    normal: Vec3,
    still: f32,
    sin_wobble: f32,
    instance: Instance,
) -> Vec3 {
    let clean = instance.sanitized();
    let shut = at - normal * ((1.0 - finite_unit(still)) * BLINK_REACH * clean.blink);
    let lift = shut.y.max(0.0);
    shut + Vec3::new(
        finite_or_zero(sin_wobble).clamp(-1.0, 1.0) * clean.sway * lift * lift,
        0.0,
        0.0,
    )
}

/// Where the scene is seen from and how it is projected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub view: Mat4,
    pub proj: Mat4,
}

/// The sun: the direction towards it and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub towards: Vec3,
    pub colour: [f32; 3],
}

pub(crate) struct Draw {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub instances: Vec<Instance>,
}

/// One frame's eye, light, sky, ambient and draws.
pub struct Scene {
    pub(crate) eye: Eye,
    pub(crate) light: Light,
    pub(crate) sky: [f32; 3],
    pub(crate) ambient: [f32; 3],
    pub(crate) draws: Vec<Draw>,
}

impl Scene {
    #[must_use]
    pub fn new(eye: Eye, light: Light, sky: [f32; 3], ambient: [f32; 3]) -> Self {
        Self {
            eye,
            light,
            sky,
            ambient,
            draws: Vec::new(),
        }
    }

    pub fn draw(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]) {
        self.draws.push(Draw {
            mesh,
            material,
            instances: at.iter().copied().map(Instance::sanitized).collect(),
        });
    }
}
