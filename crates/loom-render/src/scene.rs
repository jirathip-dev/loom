use crate::effects::Effects;
use crate::material::{finite_non_neg, finite_or_zero, finite_unit};
use crate::{Dressed, Look, MaterialId, MeshId, Weather, Wind};
use glam::{Mat4, Vec3};

pub(crate) const BLINK_REACH: f32 = 0.25;

/// One placed copy of a mesh: a colour it is multiplied by, its sway and its blink. It swings along its own x by the sine of `wobble`, and leans with the scene's `Wind`, both by `sway`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub place: Mat4,
    pub tint: [f32; 4],
    pub wobble: f32,
    pub sway: f32,
    pub blink: f32,
    /// Not read from a caller: `Scene::draw_whole` and `Scene::figure_whole` set it.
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

    pub(crate) fn kept_whole(self) -> Self {
        Self {
            pad: 1.0,
            ..self.sanitized()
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
    let any_cosine: f32 = kani::any();
    let [x, z] = [sin_wobble, any_cosine].map(|part| finite_or_zero(part).clamp(-1.0, 1.0));
    shut + Vec3::new(x, 0.0, z) * clean.sway * lift * lift
}

/// Where the scene is seen from and how it is projected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub view: Mat4,
    pub proj: Mat4,
}

impl Eye {
    /// Whether any of a ball may be inside the view. It never says no to one that shows, and says yes when a number is broken. A ball out of view may still cast a shadow into it.
    #[must_use]
    pub fn sees(&self, centre: Vec3, radius: f32) -> bool {
        let clip = self.proj * self.view;
        if !(clip.is_finite() && centre.is_finite() && radius.is_finite()) {
            return true;
        }
        let rows = clip.transpose();
        let (x, y, z, w) = (rows.x_axis, rows.y_axis, rows.z_axis, rows.w_axis);
        let radius = radius.max(0.0);
        ![w + x, w - x, w + y, w - y, z, w - z]
            .iter()
            .any(|side| side.dot(centre.extend(1.0)) < -radius * side.truncate().length())
    }
}

/// The sun: the direction towards it and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub towards: Vec3,
    pub colour: [f32; 3],
}

/// The seconds after which `Scene::with_time` begins again.
pub const TIME_WRAP_SECS: f32 = 4096.0;
const TIME_EXACT_MULTIPLES: f32 = TIME_WRAP_SECS * 16_777_216.0;
pub(crate) const DEFAULT_SHADOW_RANGE: f32 = 120.0;
const MIN_SHADOW_RANGE: f32 = 12.0;
const MAX_SHADOW_RANGE: f32 = 2_000.0;

pub(crate) fn sanitize_time(time: f32) -> f32 {
    let clean = finite_or_zero(time);
    if clean.abs() >= TIME_EXACT_MULTIPLES {
        return 0.0;
    }
    let wrapped = clean - (clean / TIME_WRAP_SECS).floor() * TIME_WRAP_SECS;
    if (0.0..TIME_WRAP_SECS).contains(&wrapped) {
        wrapped
    } else {
        0.0
    }
}

pub(crate) fn sanitize_shadow_range(reach: f32) -> f32 {
    if reach.is_finite() && reach > 0.0 {
        reach.clamp(MIN_SHADOW_RANGE, MAX_SHADOW_RANGE)
    } else {
        DEFAULT_SHADOW_RANGE
    }
}

/// One local omnidirectional light source casting warm or cool pools on nearby surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointLight {
    pub position: Vec3,
    pub colour: [f32; 3],
    pub radius: f32,
}

impl PointLight {
    pub(crate) fn sanitized(self) -> Option<Self> {
        if !self.position.is_finite() {
            return None;
        }
        let colour = self.colour.map(finite_non_neg);
        let radius = finite_non_neg(self.radius);
        (radius > 0.0 && colour.iter().any(|&c| c > 0.0)).then_some(Self {
            position: self.position,
            colour,
            radius,
        })
    }
}

/// Atmospheric sky scattering, aerial-perspective distance fog and high-altitude clouds.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Atmosphere {
    pub horizon: [f32; 3],
    pub fog_density: f32,
    pub fog_start: f32,
    pub fog_height_falloff: f32,
    pub sun_glow: f32,
    pub cloud_cover: f32,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self::none()
    }
}

impl Atmosphere {
    /// Disabled atmosphere: flat sky colour and zero distance fog.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            horizon: [0.0; 3],
            fog_density: 0.0,
            fog_start: 0.0,
            fog_height_falloff: 0.0,
            sun_glow: 0.0,
            cloud_cover: 0.0,
        }
    }

    /// Crisp mountain daylight with warm horizon haze, solar halo and gentle drifting clouds.
    #[must_use]
    pub const fn clear_day() -> Self {
        Self {
            horizon: [0.76, 0.85, 0.90],
            fog_density: 0.0022,
            fog_start: 42.0,
            fog_height_falloff: 0.028,
            sun_glow: 0.85,
            cloud_cover: 0.36,
        }
    }

    pub(crate) fn sanitized(self) -> Self {
        Self {
            horizon: self.horizon.map(finite_non_neg),
            fog_density: finite_non_neg(self.fog_density),
            fog_start: finite_non_neg(self.fog_start),
            fog_height_falloff: finite_non_neg(self.fog_height_falloff),
            sun_glow: finite_non_neg(self.sun_glow),
            cloud_cover: finite_unit(self.cloud_cover),
        }
    }
}

pub(crate) struct Draw {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub instances: Vec<Instance>,
    pub casts: bool,
}

/// One frame's eye, light, sky, ambient, atmosphere, shadow reach, animation time and draws.
pub struct Scene {
    pub(crate) eye: Eye,
    pub(crate) light: Light,
    pub(crate) sky: [f32; 3],
    pub(crate) ambient: [f32; 3],
    pub(crate) atmosphere: Atmosphere,
    pub(crate) shadow_range: f32,
    pub(crate) time: f32,
    pub(crate) draws: Vec<Draw>,
    pub(crate) figures: Vec<Dressed>,
    pub(crate) point_lights: Vec<PointLight>,
    pub(crate) effects: Effects,
    pub(crate) look: Look,
    pub(crate) wind: Wind,
    pub(crate) night: f32,
    pub(crate) weather: Weather,
    pub(crate) moon: bool,
}

impl Scene {
    #[must_use]
    pub fn new(eye: Eye, light: Light, sky: [f32; 3], ambient: [f32; 3]) -> Self {
        Self {
            eye,
            light,
            sky,
            ambient,
            atmosphere: Atmosphere::none(),
            shadow_range: DEFAULT_SHADOW_RANGE,
            time: 0.0,
            draws: Vec::new(),
            figures: Vec::new(),
            point_lights: Vec::new(),
            effects: Effects::default(),
            look: Look::default(),
            wind: Wind::default(),
            night: 0.0,
            weather: Weather::default(),
            moon: false,
        }
    }

    /// Enables atmospheric scattering, aerial-perspective fog and clouds for this frame.
    #[must_use]
    pub fn with_atmosphere(mut self, atmosphere: Atmosphere) -> Self {
        self.atmosphere = atmosphere.sanitized();
        self
    }

    /// How far it is night, 0 to 1: stars come out, clouds go dark and the sun's glow fades, or the moon shows if the light is `with_moon`.
    #[must_use]
    pub fn with_night(mut self, night: f32) -> Self {
        self.night = finite_unit(night);
        self
    }

    /// Whether the light is the moon and not the sun, which it is by default: its disc is then a moon, as bright as `with_night` says.
    #[must_use]
    pub fn with_moon(mut self, moon: bool) -> Self {
        self.moon = moon;
        self
    }

    /// Sets the shader animation clock in seconds, wrapped to preserve `f32` precision (drives water ripples and clouds).
    #[must_use]
    pub fn with_time(mut self, time: f32) -> Self {
        self.time = sanitize_time(time);
        self
    }

    /// Sets how far along the view frustum the three sun shadow cascades reach, in metres (default 120).
    #[must_use]
    pub fn with_shadow_range(mut self, reach: f32) -> Self {
        self.shadow_range = sanitize_shadow_range(reach);
        self
    }

    /// Registers a local point light for this frame (closest 16 active finite-position lights illuminate each frame).
    pub fn point_light(&mut self, light: PointLight) {
        if let Some(clean) = light.sanitized() {
            self.point_lights.push(clean);
        }
    }

    pub fn draw(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]) {
        self.push(mesh, material, at, Instance::sanitized, true);
    }

    /// `draw` left out of the sun's and the lamps' shadow maps: it takes shadows and throws none there.
    pub fn draw_shadowless(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]) {
        self.push(mesh, material, at, Instance::sanitized, false);
    }

    /// `draw` for instances that a cutaway leaves whole.
    pub fn draw_whole(&mut self, mesh: MeshId, material: MaterialId, at: &[Instance]) {
        self.push(mesh, material, at, Instance::kept_whole, true);
    }

    fn push(
        &mut self,
        mesh: MeshId,
        material: MaterialId,
        at: &[Instance],
        clean: fn(Instance) -> Instance,
        casts: bool,
    ) {
        self.draws.push(Draw {
            mesh,
            material,
            instances: at.iter().copied().map(clean).collect(),
            casts,
        });
    }
}

#[cfg(test)]
mod tests;
