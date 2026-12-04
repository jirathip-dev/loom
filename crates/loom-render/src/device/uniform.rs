use crate::Scene;
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Vec3};

/// How many shadow cascades the sun casts, each a layer of the shadow map.
pub const CASCADES: usize = 3;
const SLICES: [(f32, f32); CASCADES] = [(0.0, 8.0), (8.0, 30.0), (30.0, 120.0)];
const BACKOFF: f32 = 60.0;

/// The scene as every pass reads it: bind group 0, byte for byte what the shaders declare.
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
}

impl SceneUniform {
    pub(super) fn new(scene: &Scene) -> Self {
        let eye = scene.eye.view.inverse().w_axis;
        let view_proj = scene.eye.proj * scene.eye.view;
        let light = scene.light.towards;
        let [lr, lg, lb] = scene.light.colour;
        let [ar, ag, ab] = scene.ambient;
        let [sr, sg, sb] = scene.sky;
        Self {
            view_proj,
            eye: eye.to_array(),
            towards: [light.x, light.y, light.z, 0.0],
            light: [lr, lg, lb, 0.0],
            ambient: [ar, ag, ab, 0.0],
            sky: [sr, sg, sb, 0.0],
            inverse: view_proj.inverse(),
            cascades: cascades(view_proj, light),
        }
    }
}

fn cascades(view_proj: Mat4, towards: Vec3) -> [Mat4; CASCADES] {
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
    SLICES.map(|(from, to)| {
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
        let eye = centre + towards * (radius + BACKOFF);
        let view = look_at_mat4(eye, centre, up);
        directx::orthographic(
            -radius,
            radius,
            -radius,
            radius,
            0.0,
            2.0 * radius + BACKOFF,
        ) * view
    })
}
