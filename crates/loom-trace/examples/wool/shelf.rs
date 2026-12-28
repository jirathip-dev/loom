use loom_film::{Camera, Film, FilmError, Shot};
use loom_render::{
    Coat, CoatId, DepthOfField, EnvironmentLight, Figure, Gpu, Instance, Light, Look, Mat4,
    Material, MaterialId, MeshId, PbrSurface, PointLight, Scene, Skin, Stylised, TextureId, Vec3,
    Vertex, Water,
};

use crate::number::real;

const STEPS: u32 = 24;

pub(crate) struct Shelf {
    ball: MeshId,
    skin: MeshId,
    table: MeshId,
    dish: MeshId,
    coat: CoatId,
    wood: MaterialId,
    gold: MaterialId,
    wool: MaterialId,
    water: MaterialId,
}

fn vertex(at: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

fn side(ways: [Vec3; 3], corners: &mut Vec<Vertex>, order: &mut Vec<u32>) {
    let [out, right, up] = ways;
    let row = STEPS + 1;
    for y in 0..row {
        for x in 0..row {
            let [across, along] = [x, y].map(|n| real(n) / real(STEPS) * 2.0 - 1.0);
            let first = u32::try_from(corners.len()).unwrap_or(u32::MAX);
            if x < STEPS && y < STEPS {
                order.extend([0, 1, row, row, 1, row + 1].map(|n| first + n));
            }
            let way = (out + right * across + up * along).normalize();
            corners.push(vertex(way * 0.5, way));
        }
    }
}

fn ball() -> (Vec<Vertex>, Vec<u32>) {
    let (mut corners, mut order) = (Vec::new(), Vec::new());
    for out in [Vec3::X, Vec3::Y, Vec3::Z] {
        let right = Vec3::new(out.z, out.x, out.y);
        for out in [out, -out] {
            side([out, right, out.cross(right)], &mut corners, &mut order);
        }
    }
    (corners, order)
}

fn varnished(colour: [f32; 3], roughness: f32, metallic: f32, texture: TextureId) -> PbrSurface {
    PbrSurface {
        texture,
        metallic,
        roughness,
        colour,
        hemisphere: None,
        emissive: [0.0; 3],
        bump: 0.0,
        world_tiles: 0.0,
    }
}

impl Shelf {
    pub(crate) fn new(gpu: &mut Gpu) -> Self {
        let flat = gpu.texture(&[128, 128, 255, 255], (1, 1));
        let (corners, order) = ball();
        let one = Skin {
            joints: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let coat = Coat {
            length: 0.07,
            width: 0.003,
            density: 60_000.0,
            wool: 0.05,
            ..Coat::default()
        };
        let roots = coat.roots(&corners, &order, &[]);
        let table = [(-0.5, -0.5), (-0.5, 0.5), (0.5, 0.5), (0.5, -0.5)];
        let table = table.map(|(x, z)| vertex(Vec3::new(x, 0.0, z), Vec3::Y));
        let deep = table.map(|corner| Vertex {
            colour: [255, 255, 255, 90],
            ..corner
        });
        Self {
            ball: gpu.mesh(&corners, &order),
            skin: gpu.skinned_mesh(&corners, &vec![one; corners.len()], &order),
            table: gpu.mesh(&table, &[0, 1, 2, 0, 2, 3]),
            dish: gpu.mesh(&deep, &[0, 1, 2, 0, 2, 3]),
            coat: gpu.coat(&coat, &roots),
            wood: gpu.surface(&varnished([0.42, 0.26, 0.15], 0.35, 0.0, flat)),
            gold: gpu.surface(&varnished([0.95, 0.68, 0.3], 0.25, 1.0, flat)),
            wool: gpu.material(&Material {
                colour: [0.75, 0.3, 0.12],
                sheen: [0.05; 3],
                roughness: 0.95,
                fuzz: 0.5,
                fibre: flat,
                stylised: Stylised::default(),
            }),
            water: gpu.water(&Water::default()),
        }
    }

    fn set(&self, scene: &mut Scene, at: f32) {
        let stood = |place: Vec3, size: Vec3| {
            Instance::new(
                Mat4::from_translation(place) * Mat4::from_scale(size),
                [1.0; 4],
            )
        };
        let table = stood(Vec3::ZERO, Vec3::new(30.0, 1.0, 30.0));
        scene.draw(self.table, self.wood, &[table]);
        let dish = stood(Vec3::new(1.5, 0.02, 1.2), Vec3::new(1.6, 1.0, 1.0));
        scene.draw(self.dish, self.water, &[dish]);
        let rolled = Vec3::new(1.2 * at - 2.4, 0.35, -0.6);
        let gold = stood(rolled, Vec3::ONE * 0.7);
        scene.draw(self.ball, self.gold, &[gold]);
        let hop = (at * 3.0).sin().abs() * 0.3;
        scene.figure(Figure {
            mesh: self.skin,
            material: self.wool,
            at: stood(Vec3::new(0.0, 0.57 + hop, 0.4), Vec3::ONE),
            palette: vec![Mat4::from_rotation_z(at)],
            coat: Some(self.coat),
        });
    }
}

pub(crate) fn film(size: (u32, u32)) -> Result<Film<Shelf>, FilmError> {
    let shot = Shot::new("shelf", 2.0, |_, shelf: &mut Shelf, now| {
        let camera = Camera::new(Vec3::new(0.3, 1.5, 4.6), Vec3::new(0.2, 0.55, 0.0));
        let sun = Light {
            towards: Vec3::new(-0.7, 0.9, 0.6),
            colour: [2.6, 2.3, 1.9],
        };
        let (sky, ambient) = ([0.55, 0.62, 0.7], [0.28, 0.3, 0.33]);
        let mut scene = Scene::new(camera.eye(now.aspect), sun, sky, ambient);
        scene = scene.with_time(now.clock());
        shelf.set(&mut scene, now.at);
        scene.point_light(PointLight {
            position: Vec3::new(-1.8, 1.0, 0.8),
            colour: [2.5, 1.2, 0.4],
            radius: 3.0,
        });
        scene.look(Look {
            environment: Some(EnvironmentLight::default()),
            focus: Some(DepthOfField {
                distance: 4.3,
                range: 1.2,
                blur: 0.006,
            }),
            ..Look::default()
        });
        scene
    });
    Film::new(size, 24, vec![shot])
}
