use glam::camera::rh;
use loom_render::{
    Eye, Gpu, Instance, Light, Mat4, MaterialId, MeshId, PbrSurface, Scene, Vec3, Vertex,
};

const SIDES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::X),
    (Vec3::NEG_Z, Vec3::X),
];
const CORNERS: [(f32, f32); 4] = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];

/// A cube one metre across and a matte surface: all that the example games are drawn with.
#[derive(Clone, Copy)]
pub struct Cubes {
    cube: MeshId,
    matte: MaterialId,
}

/// A box at `at`, `size` metres large.
pub fn block(at: Vec3, size: Vec3, [red, green, blue]: [f32; 3]) -> Instance {
    let place = Mat4::from_translation(at) * Mat4::from_scale(size);
    Instance::new(place, [red, green, blue, 1.0])
}

impl Cubes {
    pub fn new(gpu: &mut Gpu) -> Self {
        let corners = SIDES.iter().flat_map(|(out, up)| {
            let along = up.cross(*out);
            CORNERS.map(|(x, y)| Vertex {
                at: (*out * 0.5 + along * x + *up * y).to_array(),
                normal: out.to_array(),
                uv: [x + 0.5, 0.5 - y],
                colour: [255; 4],
            })
        });
        let corners: Vec<Vertex> = corners.collect();
        let sides = (0..6_u32).flat_map(|side| [0, 1, 2, 0, 2, 3].map(|corner| side * 4 + corner));
        let sides: Vec<u32> = sides.collect();
        let texture = gpu.texture(&[128, 128, 255, 255], (1, 1));
        Self {
            cube: gpu.mesh(&corners, &sides),
            matte: gpu.surface(&PbrSurface {
                colour: [1.0; 3],
                roughness: 0.8,
                metallic: 0.0,
                emissive: [0.0; 3],
                texture,
                world_tiles: 0.0,
                bump: 0.0,
                hemisphere: None,
            }),
        }
    }

    /// The boxes in daylight, seen from `from` by an eye that looks at `to`.
    pub fn scene(&self, gpu: &Gpu, (from, to): (Vec3, Vec3), boxes: &[Instance]) -> Scene {
        let [width, height] = <[u32; 2]>::from(gpu.shown()).map(f64::from);
        let eye = Eye {
            view: rh::view::look_at_mat4(from, to, Vec3::Y),
            proj: rh::proj::directx::perspective(0.8, aspect(width / height), 0.1, 200.0),
        };
        let sun = Light {
            towards: Vec3::new(-0.5, 1.0, 0.4),
            colour: [2.4, 2.3, 2.1],
        };
        let mut scene = Scene::new(eye, sun, [0.45, 0.62, 0.8], [0.35; 3]);
        scene.draw(self.cube, self.matte, boxes);
        scene
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a picture's width over its height is well within an f32"
)]
fn aspect(ratio: f64) -> f32 {
    ratio as f32
}
