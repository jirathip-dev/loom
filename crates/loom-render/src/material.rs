use crate::TextureId;

macro_rules! settings {
    ($(
        $(#[$about:meta])*
        pub struct $name:ident {
            $($(#[$note:meta])* pub $field:ident: $kind:ty = $default:expr => $kept:expr,)*
        }
    )*) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name {
            $($(#[$note])* pub $field: $kind,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }

        impl $name {
            pub(crate) fn sanitized(self) -> Self {
                Self { $($field: $kept(self.$field),)* }
            }
        }
    )*};
}
pub(crate) use settings;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct SurfaceUniform {
    pub colour_roughness: [f32; 4],
    pub sheen_fuzz: [f32; 4],
    pub warm_wrap: [f32; 4],
    pub cool_tiles: [f32; 4],
    pub rim: [f32; 4],
    pub terms: [u32; 4],
    pub deep: [f32; 4],
    pub foam: [f32; 4],
}

const WRAP: u32 = 1;
const HEMISPHERE: u32 = 2;
const RIM: u32 = 4;
const TRIPLANAR: u32 = 8;
const WATER: u32 = 16;
const PBR_SURFACE: u32 = 32;

/// The one material model: a base colour, a cloth sheen, a fibre texture and the stylised terms it turns on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub colour: [f32; 3],
    pub sheen: [f32; 3],
    pub roughness: f32,
    pub fuzz: f32,
    pub fibre: TextureId,
    pub stylised: Stylised,
}

/// The four stylised lighting terms, each on when set; all unset is plain PBR.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stylised {
    pub wrap: Option<f32>,
    pub hemisphere: Option<Hemisphere>,
    pub rim: Option<Rim>,
    pub triplanar: Option<Triplanar>,
}

/// The ambient's tint on a face that looks up and on one that looks down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hemisphere {
    pub warm: [f32; 3],
    pub cool: [f32; 3],
}

/// A soft Fresnel rim lit by the ambient: its colour and strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rim {
    pub colour: [f32; 3],
    pub strength: f32,
}

/// The fibre read on the three planes of the mesh's own space, `tiles` times a metre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triplanar {
    pub tiles: f32,
}

/// Animated water surface parameters; vertex alpha × `tint[3]` encodes shallowness (`0` deep, mid `shallow`, `>= 0.79` including default `255` shoreline `foam`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    pub shallow: [f32; 3],
    pub deep: [f32; 3],
    pub foam: [f32; 3],
    pub wave_scale: f32,
    pub wave_speed: f32,
    pub clarity: f32,
}

impl Default for Water {
    fn default() -> Self {
        Self {
            shallow: [0.16, 0.48, 0.50],
            deep: [0.04, 0.17, 0.24],
            foam: [0.88, 0.94, 0.95],
            wave_scale: 0.45,
            wave_speed: 1.15,
            clarity: 0.65,
        }
    }
}

/// World-space PBR surface with optional metallic finish, HDR emissive glow and triplanar normal detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PbrSurface {
    pub colour: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: [f32; 3],
    pub texture: TextureId,
    pub world_tiles: f32,
    pub bump: f32,
    pub hemisphere: Option<Hemisphere>,
}

/// A blended surface: glass, a ghost, a ward. Drawn only by `Scene::translucent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Translucent {
    /// Colour and opacity, multiplied by the vertex's and the instance's.
    pub colour: [f32; 4],
    /// Light of its own, added whatever the opacity.
    pub glow: [f32; 3],
    /// Opacity added where the surface turns from the eye, 0 to 1; the glow gathers there too.
    pub edge: f32,
}

pub(crate) fn four([x, y, z]: [f32; 3], w: f32) -> [f32; 4] {
    [x, y, z, w]
}

impl Translucent {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        bytemuck::cast(SurfaceUniform {
            colour_roughness: self.colour.map(finite_unit),
            sheen_fuzz: four(self.glow.map(finite_non_neg), finite_unit(self.edge)),
            ..SurfaceUniform::default()
        })
    }
}

impl Material {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let Stylised {
            wrap,
            hemisphere,
            rim,
            triplanar,
        } = self.stylised;
        let on = [
            (wrap.is_some(), WRAP),
            (hemisphere.is_some(), HEMISPHERE),
            (rim.is_some(), RIM),
            (triplanar.is_some(), TRIPLANAR),
        ];
        let terms = on.iter().map(|&(on, bit)| u32::from(on) * bit).sum();
        let (warm, cool) = hemisphere.map_or(([0.0; 3], [0.0; 3]), |h| (h.warm, h.cool));
        let (rim, strength) = rim.map_or(([0.0; 3], 0.0), |rim| (rim.colour, rim.strength));
        let tiles = triplanar.map_or(0.0, |t| finite_non_neg(t.tiles));
        let finite = |colour: [f32; 3], w| four(colour.map(finite_or_zero), w);
        bytemuck::cast(SurfaceUniform {
            colour_roughness: finite(self.colour, finite_unit(self.roughness)),
            sheen_fuzz: finite(self.sheen, finite_unit(self.fuzz)),
            warm_wrap: finite(warm, wrap.map_or(0.0, finite_non_neg)),
            cool_tiles: finite(cool, tiles),
            rim: finite(rim, finite_non_neg(strength)),
            terms: [terms, 0, 0, 0],
            ..SurfaceUniform::default()
        })
    }
}

impl PbrSurface {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let tinted = u32::from(self.hemisphere.is_some()) * HEMISPHERE;
        let (warm, cool) = self
            .hemisphere
            .map_or(([1.0; 3], [1.0; 3]), |h| (h.warm, h.cool));
        let lit = |colour: [f32; 3], w| four(colour.map(finite_non_neg), w);
        let tiles = finite_non_neg(self.world_tiles);
        bytemuck::cast(SurfaceUniform {
            colour_roughness: lit(self.colour, finite_unit(self.roughness)),
            warm_wrap: lit(warm, 0.0),
            cool_tiles: lit(cool, 0.0),
            terms: [PBR_SURFACE + tinted, 0, 0, 0],
            deep: lit(self.emissive, finite_unit(self.metallic)),
            foam: [tiles, finite_unit(self.bump), 0.0, 0.0],
            ..SurfaceUniform::default()
        })
    }
}

impl Water {
    pub(crate) fn uniform(&self) -> [u32; 32] {
        let lit = |colour: [f32; 3], w| four(colour.map(finite_non_neg), w);
        bytemuck::cast(SurfaceUniform {
            colour_roughness: lit(self.shallow, 0.08),
            rim: [0.0, 0.0, 0.0, finite_unit(self.clarity)],
            terms: [WATER, 0, 0, 0],
            deep: lit(self.deep, finite_non_neg(self.wave_scale)),
            foam: lit(self.foam, finite_non_neg(self.wave_speed)),
            ..SurfaceUniform::default()
        })
    }
}

pub(crate) fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

pub(crate) fn finite_non_neg(value: f32) -> f32 {
    finite_or_zero(value).max(0.0)
}

pub(crate) fn finite_unit(value: f32) -> f32 {
    finite_or_zero(value).clamp(0.0, 1.0)
}

#[cfg(kani)]
pub(crate) fn wrap_diffuse(n_l: f32, wrap: f32) -> f32 {
    let w = finite_non_neg(wrap);
    ((finite_or_zero(n_l) + w) / (1.0 + w)).clamp(0.0, 1.0)
}

#[cfg(kani)]
pub(crate) fn hemisphere_blend(n_y: f32) -> f32 {
    0.5 + 0.5 * finite_or_zero(n_y).clamp(-1.0, 1.0)
}

#[cfg(kani)]
pub(crate) fn rim_term(n_v: f32) -> f32 {
    let base = (1.0 - finite_or_zero(n_v).max(0.0)).clamp(0.0, 1.0);
    base * base * base.sqrt()
}

#[cfg(kani)]
pub(crate) fn fuzzed_shade(fuzz: f32) -> f32 {
    0.93 + 0.12 * finite_unit(fuzz)
}

#[cfg(test)]
mod tests;
