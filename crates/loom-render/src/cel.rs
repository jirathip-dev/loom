use crate::Vertex;
use crate::material::{SurfaceUniform, finite_non_neg, finite_unit, four};
use glam::Vec3;

const CEL: u32 = 256;

#[cfg(test)]
mod tests;

/// A surface coloured as a drawing is: one flat colour in the light, one in the shade and a clean edge between them. It is shown as it is painted, as the exposure and the tone curve leave it alone.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Cel {
    /// What the mesh's colour is multiplied by.
    pub colour: [f32; 3],
    /// What is left of that in the shade.
    pub shade: [f32; 3],
    /// How far the light goes round: 0 is half the way, and 1 leaves no shade.
    pub wrap: f32,
    /// How wide the edge of the shade is; 0 is as sharp as the picture can show.
    pub soft: f32,
    /// How bright the hard-edged highlight is.
    pub shine: f32,
    /// How small it is, 0 to 1.
    pub gloss: f32,
    /// How bright the line of light along the far edge is, where a light stands behind.
    pub rim: f32,
    /// Whether what is drawn with it throws a shadow.
    pub casts: bool,
}

impl Default for Cel {
    fn default() -> Self {
        Self {
            colour: [1.0; 3],
            shade: [0.62, 0.56, 0.70],
            wrap: 0.1,
            soft: 0.0,
            shine: 0.0,
            gloss: 0.9,
            rim: 0.0,
            casts: true,
        }
    }
}

impl Cel {
    /// Ink: one dark colour that no light changes much, for an `outline`. It throws no shadow, as its shape stands round another that throws one.
    #[must_use]
    pub const fn ink(colour: [f32; 3]) -> Self {
        Self {
            colour,
            shade: [1.0; 3],
            wrap: 1.0,
            soft: 0.0,
            shine: 0.0,
            gloss: 1.0,
            rim: 0.0,
            casts: false,
        }
    }

    pub(crate) fn sanitized(self) -> Self {
        Self {
            colour: self.colour.map(finite_non_neg),
            shade: self.shade.map(finite_unit),
            wrap: finite_unit(self.wrap),
            soft: finite_unit(self.soft),
            shine: finite_non_neg(self.shine),
            gloss: finite_unit(self.gloss),
            rim: finite_non_neg(self.rim),
            casts: self.casts,
        }
    }

    pub(crate) fn uniform(&self) -> [u32; 32] {
        let own = self.sanitized();
        bytemuck::cast(SurfaceUniform {
            colour_roughness: four(own.colour, own.soft),
            sheen_fuzz: four(own.shade, own.wrap),
            warm_wrap: four([own.shine, own.gloss, own.rim], 0.0),
            terms: [CEL, 0, 0, 0],
            ..SurfaceUniform::default()
        })
    }
}

/// The ink line round a mesh, as a mesh of its own: the same shape `width` metres larger and turned inside out, so only what stands past the edge of the shape is seen. `uv[1]` of each vertex from 0 to 1 is taken off the width, and each keeps its alpha, so the line blinks with the shape.
#[must_use]
pub fn outline(vertices: &[Vertex], indices: &[u32], width: f32) -> (Vec<Vertex>, Vec<u32>) {
    let larger = vertices.iter().map(|v| {
        let out = Vec3::from_array(v.normal).normalize_or_zero();
        let wide = width * (1.0 - finite_unit(v.uv[1]));
        Vertex {
            at: (Vec3::from_array(v.at) + out * wide).to_array(),
            colour: [255, 255, 255, v.colour[3]],
            uv: [0.0; 2],
            ..*v
        }
    });
    let (corners, _) = indices.as_chunks::<3>();
    let inside_out = corners.iter().flat_map(|[a, b, c]| [*a, *c, *b]);
    (larger.collect(), inside_out.collect())
}
