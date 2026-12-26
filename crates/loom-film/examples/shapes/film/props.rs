use loom_film::{Camera, Moment};
use loom_procgen::MeshData;
use loom_render::{
    Gpu, Instance, Light, Look, Mat4, MaterialId, MeshId, PbrSurface, Scene, SmoothEdges, Vec3,
    Vertex,
};

pub(crate) const RED: [f32; 4] = [0.85, 0.16, 0.12, 1.0];
pub(crate) const BLUE: [f32; 4] = [0.1, 0.32, 0.8, 1.0];
pub(crate) const YELLOW: [f32; 4] = [0.95, 0.65, 0.08, 1.0];
const GROUND: [f32; 4] = [0.55, 0.6, 0.62, 1.0];

/// What every shot draws with: a ball and a cube one metre across, and one matte surface.
pub struct Props {
    pub ball: MeshId,
    pub cube: MeshId,
    matte: MaterialId,
}

fn mesh(gpu: &mut Gpu, round: f32) -> MeshId {
    let shape = MeshData::rounded_cube(round).unwrap_or_default();
    let corners = shape.at.iter().zip(&shape.normal).zip(&shape.uv);
    let corners = corners.map(|((at, normal), uv)| Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: uv.to_array(),
        colour: [255; 4],
    });
    gpu.mesh(&corners.collect::<Vec<_>>(), &shape.index)
}

/// A shape standing at `at`, `size` metres across.
pub fn stood(at: Vec3, turn: f32, size: f32, colour: [f32; 4]) -> Instance {
    let place = Mat4::from_translation(at) * Mat4::from_rotation_y(turn);
    Instance::new(place * Mat4::from_scale(Vec3::splat(size)), colour)
}

impl Props {
    pub fn new(gpu: &mut Gpu) -> Self {
        let texture = gpu.texture(&[128, 128, 255, 255], (1, 1));
        Self {
            ball: mesh(gpu, 0.5),
            cube: mesh(gpu, 0.08),
            matte: gpu.surface(&PbrSurface {
                colour: [1.0; 3],
                roughness: 0.7,
                metallic: 0.0,
                emissive: [0.0; 3],
                texture,
                world_tiles: 0.0,
                bump: 0.0,
                hemisphere: None,
            }),
        }
    }

    /// The ground under a clear sky with `shapes` on it.
    pub fn scene(&self, camera: Camera, now: Moment, shapes: &[(MeshId, Vec<Instance>)]) -> Scene {
        let sun = Light {
            towards: Vec3::new(-0.6, 1.0, 0.5),
            colour: [2.6, 2.4, 2.1],
        };
        let mut scene = Scene::new(camera.eye(now.aspect), sun, [0.45, 0.62, 0.8], [0.3; 3]);
        scene.look(Look {
            edges: Some(SmoothEdges::default()),
            soft_occlusion: true,
            ..Look::default()
        });
        let ground = Mat4::from_translation(Vec3::NEG_Y * 0.5);
        let ground = ground * Mat4::from_scale(Vec3::new(600.0, 1.0, 600.0));
        scene.draw(self.cube, self.matte, &[Instance::new(ground, GROUND)]);
        for (mesh, places) in shapes {
            scene.draw(*mesh, self.matte, places);
        }
        scene.with_time(now.clock())
    }
}
