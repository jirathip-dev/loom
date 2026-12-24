#[cfg(kani)]
mod proofs;

use crate::emitter::Emitter;
use crate::material::{finite_non_neg, finite_or_zero, finite_unit};
use crate::scene::Draw;
use crate::{Instance, MaterialId, MeshId, Scene, TextureId};
use glam::{Mat4, Vec2, Vec3};

/// How many points one frame's cutaway may keep in view.
pub const MAX_CUTAWAY_POINTS: usize = 16;
/// How many decals one frame draws; later ones are left out.
pub const MAX_DECALS: usize = 128;
/// How many emitters one frame draws; later ones are left out.
pub const MAX_EMITTERS: usize = 512;
/// How many translucent instances one frame draws; later ones are left out.
pub const MAX_TRANSLUCENT: usize = 1024;
/// How many point lights may cast shadows in one frame.
pub const MAX_LAMP_SHADOWS: usize = 4;
/// How many texels a side a visibility mask may have.
pub const MAX_VISIBILITY_SIDE: u32 = 2048;

const LEAST_VOLUME: f32 = 1e-9;

/// A tint projected along its box's own y axis onto the opaque surfaces inside, lit as they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decal {
    /// Places the unit cube, from -0.5 to 0.5 a side: the texture's u runs along x, its v along z.
    pub place: Mat4,
    /// Albedo and opacity, multiplied by the texture's.
    pub colour: [f32; 4],
    /// The share of each half side, 0 to 1, over which the edge fades.
    pub soft: f32,
    pub texture: Option<TextureId>,
}

impl Decal {
    /// A decal on the ground around `at`: `size` metres in x and z, `depth` metres up and down, turned by `yaw`.
    #[must_use]
    pub fn ground(at: Vec3, size: Vec2, depth: f32, yaw: f32, colour: [f32; 4]) -> Self {
        Self {
            place: Mat4::from_translation(at)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::new(size.x, depth, size.y)),
            colour,
            soft: 0.25,
            texture: None,
        }
    }

    pub(crate) fn sanitized(self) -> Option<Self> {
        let volume = self.place.determinant();
        let usable = self.place.is_finite()
            && volume.is_finite()
            && volume.abs() > LEAST_VOLUME
            && self.place.inverse().is_finite();
        let mut place = self.place;
        if volume < 0.0 {
            place.y_axis = -place.y_axis;
        }
        let colour = self.colour.map(finite_unit);
        (usable && colour[3] > 0.0).then_some(Self {
            place,
            colour,
            soft: finite_unit(self.soft),
            texture: self.texture,
        })
    }
}

/// Fades what stands between the eye and each point by a dither; its shadow stays whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Cutaway {
    /// What must stay in view. Seen from above, geometry below a point's height is never cut.
    pub points: Vec<Vec3>,
    /// The radius in metres of the opening around the line from the eye to a point.
    pub radius: f32,
    /// The metres over which the opening's edge fades.
    pub soft: f32,
    /// The metres in front of a point that stay whole.
    pub clearance: f32,
    /// How much of the geometry goes, 0 to 1.
    pub strength: f32,
}

impl Default for Cutaway {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            radius: 1.5,
            soft: 0.5,
            clearance: 0.75,
            strength: 1.0,
        }
    }
}

impl Cutaway {
    fn sanitized(self) -> Option<Self> {
        let points: Vec<Vec3> = self
            .points
            .into_iter()
            .filter(|point| point.is_finite())
            .take(MAX_CUTAWAY_POINTS)
            .collect();
        let radius = finite_non_neg(self.radius);
        let strength = finite_unit(self.strength);
        (!points.is_empty() && radius > 0.0 && strength > 0.0).then_some(Self {
            points,
            radius,
            soft: finite_non_neg(self.soft).max(0.01),
            clearance: finite_non_neg(self.clearance),
            strength,
        })
    }
}

/// What is unseen, remembered and seen over the world's x and z, a byte a texel, row by row along x.
#[derive(Clone, Debug, PartialEq)]
pub struct Visibility {
    texels: Vec<u8>,
    size: (u32, u32),
    origin: Vec2,
    extent: Vec2,
    /// The tint of a remembered place, which is drawn grey.
    pub remembered: [f32; 3],
    /// The metres the edges are softened by, on top of the blend between two texels.
    pub soft: f32,
}

impl Visibility {
    /// The texel of a place never seen, drawn black.
    pub const UNSEEN: u8 = 0;
    /// The texel of a place seen before, drawn grey and without effects.
    pub const REMEMBERED: u8 = 128;
    /// The texel of a place in sight.
    pub const SEEN: u8 = 255;

    /// A mask over `extent` metres from `origin`, its edge texels held outside; `None` for no or too many texels, a wrong count or an unusable number.
    #[must_use]
    pub fn new(texels: Vec<u8>, size: (u32, u32), origin: Vec2, extent: Vec2) -> Option<Self> {
        let sides = 1..=MAX_VISIBILITY_SIDE;
        let whole = usize::try_from(u64::from(size.0) * u64::from(size.1)) == Ok(texels.len());
        let usable = whole
            && sides.contains(&size.0)
            && sides.contains(&size.1)
            && origin.is_finite()
            && extent.is_finite()
            && extent.min_element() > 0.0;
        usable.then_some(Self {
            texels,
            size,
            origin,
            extent,
            remembered: [0.22, 0.24, 0.30],
            soft: 0.5,
        })
    }

    pub(crate) fn texels(&self) -> (&[u8], (u32, u32)) {
        (&self.texels, self.size)
    }

    pub(crate) fn area(&self) -> [f32; 4] {
        let per = self.extent.recip();
        [self.origin.x, self.origin.y, per.x, per.y]
    }

    pub(crate) fn look(&self) -> [f32; 4] {
        let [r, g, b] = self.remembered.map(finite_unit);
        [r, g, b, finite_non_neg(self.soft)]
    }
}

/// Shadows for the point lights nearest the eye: six passes a light, over the draws its radius reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampShadows {
    /// How many lights cast, at most `MAX_LAMP_SHADOWS`.
    pub count: u32,
    /// Geometry nearer the light than this many metres casts nothing, so a lamp's own mesh can hold it.
    pub near: f32,
}

impl Default for LampShadows {
    fn default() -> Self {
        Self {
            count: 4,
            near: 0.1,
        }
    }
}

#[derive(Default)]
pub(crate) struct Effects {
    pub decals: Vec<Decal>,
    pub cutaway: Option<Cutaway>,
    pub visibility: Option<Visibility>,
    pub lamp_shadows: Option<LampShadows>,
    pub emitters: Vec<Emitter>,
    pub translucent: Vec<Draw>,
}

impl Scene {
    /// Paints a decal onto this frame's opaque surfaces, over the ones added before it.
    pub fn decal(&mut self, decal: Decal) {
        if self.effects.decals.len() < MAX_DECALS {
            self.effects.decals.extend(decal.sanitized());
        }
    }

    /// Keeps the cutaway's points in view this frame.
    pub fn cutaway(&mut self, cutaway: Cutaway) {
        self.effects.cutaway = cutaway.sanitized();
    }

    /// Hides what the mask has not seen this frame.
    pub fn visibility(&mut self, visibility: Visibility) {
        self.effects.visibility = Some(visibility);
    }

    /// Lets the nearest point lights cast shadows this frame.
    pub fn lamp_shadows(&mut self, shadows: LampShadows) {
        self.effects.lamp_shadows = (shadows.count > 0).then_some(LampShadows {
            count: shadows.count,
            near: finite_or_zero(shadows.near).max(0.01),
        });
    }

    /// Draws an emitter's particles this frame, at its own `time`.
    pub fn emitter(&mut self, emitter: Emitter) {
        if self.effects.emitters.len() < MAX_EMITTERS {
            self.effects.emitters.push(emitter);
        }
    }

    /// Draws a mesh after the sky, blended, back to front; `material` comes from `Device::translucent`.
    pub fn translucent(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]) {
        let drawn: usize = self
            .effects
            .translucent
            .iter()
            .map(|draw| draw.instances.len())
            .sum();
        self.effects.translucent.push(Draw {
            mesh,
            material,
            instances: at
                .iter()
                .filter(|one| one.place.is_finite())
                .take(MAX_TRANSLUCENT.saturating_sub(drawn))
                .copied()
                .map(Instance::sanitized)
                .collect(),
        });
    }
}
