use crate::TextureId;
use crate::material::{SurfaceUniform, finite_non_neg, finite_unit, four};

const FLESH: u32 = 64;
const HAIR: u32 = 128;
const FARTHEST: f32 = 1.5;

#[cfg(test)]
mod tests;

/// Skin that light goes into: it glows past the edge of a shadow, redder than it is lit, and shines with a dull and an oily highlight.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Flesh {
    /// What the mesh's colour is multiplied by.
    pub colour: [f32; 3],
    /// How far red, green and blue light goes past the edge of the light; 0 is as hard as stone.
    pub scatter: [f32; 3],
    pub roughness: f32,
    /// How much of the highlight is the tight one of oily skin, 0 to 1.
    pub oil: f32,
    /// The pores, a fibre texture as `Device::texture` takes it, read on the three planes of the mesh at rest.
    pub pores: TextureId,
    /// How often it repeats in a metre.
    pub tiles: f32,
    /// How deep it bends the light, 0 to 1.
    pub depth: f32,
}

/// Hair drawn as strips, lit along each strand: a white highlight and a coloured one beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Hair {
    /// What the mesh's colour is multiplied by.
    pub colour: [f32; 3],
    /// How far the highlights spread along the strand, 0 to 1.
    pub roughness: f32,
    /// How strong they are.
    pub shine: f32,
}

impl Flesh {
    pub(crate) fn sanitized(self) -> Self {
        Self {
            colour: self.colour.map(finite_non_neg),
            scatter: self.scatter.map(|way| finite_non_neg(way).min(FARTHEST)),
            roughness: finite_unit(self.roughness),
            oil: finite_unit(self.oil),
            pores: self.pores,
            tiles: finite_non_neg(self.tiles),
            depth: finite_unit(self.depth),
        }
    }

    pub(crate) fn uniform(&self) -> [u32; 32] {
        let own = self.sanitized();
        bytemuck::cast(SurfaceUniform {
            colour_roughness: four(own.colour, own.roughness),
            sheen_fuzz: four(own.scatter, own.oil),
            warm_wrap: four([0.0; 3], own.depth),
            cool_tiles: four([0.0; 3], own.tiles),
            terms: [FLESH, 0, 0, 0],
            ..SurfaceUniform::default()
        })
    }
}

impl Hair {
    pub(crate) fn sanitized(self) -> Self {
        Self {
            colour: self.colour.map(finite_non_neg),
            roughness: finite_unit(self.roughness),
            shine: finite_non_neg(self.shine),
        }
    }

    pub(crate) fn uniform(&self) -> [u32; 32] {
        let own = self.sanitized();
        bytemuck::cast(SurfaceUniform {
            colour_roughness: four(own.colour, own.roughness),
            sheen_fuzz: four([0.0; 3], own.shine),
            terms: [HAIR, 0, 0, 0],
            ..SurfaceUniform::default()
        })
    }
}
