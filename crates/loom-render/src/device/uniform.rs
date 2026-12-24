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

/// The scene as every pass reads it: bind group 0, matching the shaders (`towards[3]` time, `light[3]` point count, `ambient[3]` shadow bias scale).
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
}

impl SceneUniform {
    pub(super) fn new(scene: &Scene, aside: Option<Vec2>) -> Self {
        let eye = scene.eye.view.inverse().w_axis;
        let eye3 = Vec3::new(eye.x, eye.y, eye.z);
        let steady = scene.eye.proj * scene.eye.view;
        let view_proj = aside.map_or(steady, |by| Mat4::from_translation(by.extend(0.0)) * steady);
        let light = scene.light.towards;
        let [lr, lg, lb] = scene.light.colour;
        let [ar, ag, ab] = scene.ambient;
        let [sr, sg, sb] = scene.sky;
        let atmo = scene.atmosphere;
        let [hr, hg, hb] = atmo.horizon;
        let (count, point_pos, point_col) = pack_point_lights(&scene.point_lights, eye3);
        let scale = scene.shadow_range / DEFAULT_SHADOW_RANGE;
        let slices = BASE_SLICES.map(|(from, to)| (from * scale, to * scale));
        let backoff = BASE_BACKOFF.max(scene.shadow_range * 0.25);
        Self {
            view_proj,
            eye: eye.to_array(),
            towards: [light.x, light.y, light.z, scene.time],
            light: [lr, lg, lb, f32::from(u16::try_from(count).unwrap_or(0))],
            ambient: [ar, ag, ab, scale],
            sky: [sr, sg, sb, 0.0],
            inverse: view_proj.inverse(),
            cascades: cascades(steady, light, slices, backoff),
            horizon: [hr, hg, hb, atmo.fog_height_falloff],
            fog: [
                atmo.fog_density,
                atmo.fog_start,
                atmo.sun_glow,
                atmo.cloud_cover,
            ],
            point_pos,
            point_col,
        }
    }
}

fn pack_point_lights(
    lights: &[PointLight],
    eye: Vec3,
) -> (
    usize,
    [[f32; 4]; MAX_POINT_LIGHTS],
    [[f32; 4]; MAX_POINT_LIGHTS],
) {
    let mut ranked: Vec<(f32, &PointLight)> = lights
        .iter()
        .map(|l| (l.position.distance_squared(eye), l))
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut pos = [[0.0; 4]; MAX_POINT_LIGHTS];
    let mut col = [[0.0; 4]; MAX_POINT_LIGHTS];
    let count = ranked.len().min(MAX_POINT_LIGHTS);
    for ((p_slot, c_slot), (_, l)) in pos
        .iter_mut()
        .zip(col.iter_mut())
        .zip(ranked.into_iter().take(count))
    {
        *p_slot = [l.position.x, l.position.y, l.position.z, l.radius];
        *c_slot = [l.colour[0], l.colour[1], l.colour[2], 0.0];
    }
    (count, pos, col)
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
    let towards = towards.normalize_or(Vec3::Y);
    let up = if towards.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    slices.map(|(from, to)| {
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
        let eye = centre + towards * (radius + backoff);
        let view = look_at_mat4(eye, centre, up);
        directx::orthographic(
            -radius,
            radius,
            -radius,
            radius,
            0.0,
            2.0 * radius + backoff,
        ) * view
    })
}
