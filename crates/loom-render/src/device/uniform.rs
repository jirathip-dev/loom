use crate::material::four;
use crate::scene::DEFAULT_SHADOW_RANGE;
use crate::{PointLight, Scene};
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Vec2, Vec3};

/// How many shadow cascades the sun casts, each a layer of the shadow map scaled by `Scene::with_shadow_range`.
pub const CASCADES: usize = 3;
/// Maximum number of local point lights evaluated per frame.
pub const MAX_POINT_LIGHTS: usize = 16;

const BASE_SLICES: [(f32, f32); CASCADES] = [(0.0, 8.0), (8.0, 30.0), (30.0, DEFAULT_SHADOW_RANGE)];
const BASE_BACKOFF: f32 = 60.0;
/// The texels along each side of a cascade's map.
pub const SHADOW_SIDE: u16 = 2048;

/// The scene as every pass reads it: bind group 0, matching the shaders (`towards[3]` time, `light[3]` point count, `sky[3]` the wind's speed, `ambient[3]` shadow bias scale, `air[0]` how far it is night, `air[1]` 1 when the light is the moon).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SceneUniform {
    pub view_proj: Mat4,
    pub eye: [f32; 4],
    pub towards: [f32; 4],
    pub light: [f32; 4],
    pub ambient: [f32; 4],
    pub sky: [f32; 4],
    pub inverse: Mat4,
    pub cascades: [Mat4; CASCADES],
    pub horizon: [f32; 4],
    pub fog: [f32; 4],
    pub point_pos: [[f32; 4]; MAX_POINT_LIGHTS],
    pub point_col: [[f32; 4]; MAX_POINT_LIGHTS],
    pub air: [f32; 4],
}

impl SceneUniform {
    pub(super) fn new(scene: &Scene, aside: Option<Vec2>) -> Self {
        let eye = scene.eye.view.inverse().w_axis;
        let steady = scene.eye.proj * scene.eye.view;
        let view_proj = aside.map_or(steady, |by| Mat4::from_translation(by.extend(0.0)) * steady);
        let towards = scene.light.towards;
        let atmo = scene.atmosphere;
        let lights = nearest(&scene.point_lights, eye.truncate());
        let count = f32::from(u16::try_from(lights.len()).unwrap_or(0));
        let mut point_pos = [[0.0; 4]; MAX_POINT_LIGHTS];
        let mut point_col = point_pos;
        for ((pos, col), light) in point_pos.iter_mut().zip(&mut point_col).zip(lights) {
            *pos = four(light.position.to_array(), light.radius);
            *col = four(light.colour, 0.0);
        }
        let scale = scene.shadow_range / DEFAULT_SHADOW_RANGE;
        let slices = BASE_SLICES.map(|(from, to)| (from * scale, to * scale));
        let backoff = BASE_BACKOFF.max(scene.shadow_range * 0.25);
        Self {
            view_proj,
            eye: eye.to_array(),
            towards: four(towards.to_array(), scene.time),
            light: four(scene.light.colour, count),
            ambient: four(scene.ambient, scale),
            sky: four(scene.sky, scene.wind.speed),
            inverse: view_proj.inverse(),
            cascades: cascades(steady, towards, slices, backoff),
            horizon: four(atmo.horizon, atmo.fog_height_falloff),
            fog: [
                atmo.fog_density,
                atmo.fog_start,
                atmo.sun_glow,
                atmo.cloud_cover,
            ],
            point_pos,
            point_col,
            air: [scene.night, f32::from(scene.moon), 0.0, 0.0],
        }
    }
}

fn nearest(lights: &[PointLight], eye: Vec3) -> Vec<&PointLight> {
    let far = |light: &PointLight| light.position.distance_squared(eye);
    let mut lights: Vec<_> = lights.iter().collect();
    lights.sort_by(|a, b| far(a).total_cmp(&far(b)));
    lights.truncate(MAX_POINT_LIGHTS);
    lights
}

fn on_texel(centre: Vec3, radius: f32, facing: Mat4) -> Vec3 {
    let texel = 2.0 * radius / f32::from(SHADOW_SIDE);
    let at = facing.transform_vector3(centre);
    let held = (at / texel).round() * texel;
    let aside = (held - at).truncate().extend(0.0);
    centre + facing.transpose().transform_vector3(aside)
}

/// The way to the sun that shadows are cast from: straight up for a direction of no length.
pub fn sunward(towards: Vec3) -> Vec3 {
    towards.normalize_or(Vec3::Y)
}

fn cascades(
    view_proj: Mat4,
    towards: Vec3,
    slices: [(f32, f32); CASCADES],
    backoff: f32,
) -> [Mat4; CASCADES] {
    let inverse = view_proj.inverse();
    let edges = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| {
        let near = inverse.project_point3(Vec3::new(x, y, 0.0));
        (near, inverse.project_point3(Vec3::new(x, y, 1.0)) - near)
    });
    let towards = sunward(towards);
    let up = if (-0.99..=0.99).contains(&towards.y) {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let facing = look_at_mat4(Vec3::ZERO, -towards, up);
    let balls = slices.map(|(from, to)| {
        let corners: Vec<Vec3> = edges
            .iter()
            .flat_map(|&(near, along)| {
                let reach = along.length();
                [from, to].map(|metres| near + along * (metres / reach).min(1.0))
            })
            .collect();
        let centre = corners.iter().sum::<Vec3>() / 8.0;
        let radius = corners
            .iter()
            .map(|corner| corner.distance(centre))
            .fold(0.0, f32::max)
            .ceil();
        (on_texel(centre, radius, facing), radius)
    });
    let deepest = balls.map(|(centre, radius)| radius - centre.dot(towards));
    let deepest = deepest.into_iter().fold(f32::MIN, f32::max);
    balls.map(|(centre, radius)| {
        let eye = centre + towards * (radius + backoff);
        let view = look_at_mat4(eye, centre, up);
        let depth = eye.dot(towards) + deepest;
        directx::orthographic(-radius, radius, -radius, radius, 0.0, depth) * view
    })
}

#[cfg(test)]
mod tests;
