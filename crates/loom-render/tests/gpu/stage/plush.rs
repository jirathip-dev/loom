use super::{ball, eye, plane, vertex};
use loom_render::{
    Coat, CoatId, EnvironmentLight, Figure, Gpu, Hemisphere, Instance, Light, Look, Mat4, Material,
    MaterialId, MeshId, Rim, Scene, Skin, Stylised, Triplanar, Vec3, Vertex,
};
use std::f32::consts::{FRAC_PI_2, TAU};

pub const COAT: Coat = Coat {
    length: 0.042,
    width: 0.0052,
    curl: 0.7,
    lean: 0.6,
    density: 13_000.0,
    seed: 7,
};
const RADIUS: f32 = 0.35;
const REACH: f32 = 1.2;

/// A closed tube along x from -REACH to REACH whose two bones meet in the middle.
pub fn tube() -> (Vec<Vertex>, Vec<Skin>, Vec<u32>) {
    let (rows, around) = (64u16, 64u16);
    let (mut vertices, mut skins, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for row in 0..=rows {
        let along = f32::from(row) / f32::from(rows) * 2.0 - 1.0;
        let x = along * REACH;
        let end = REACH - RADIUS;
        let past = ((x.abs() - end) / RADIUS).clamp(0.0, 1.0);
        let round = (1.0 - past * past).sqrt();
        for step in 0..around {
            let turn = f32::from(step) / f32::from(around) * TAU;
            let out = Vec3::new(0.0, turn.cos(), turn.sin());
            let normal = out * round + Vec3::X * past * x.signum();
            let at = out * round * RADIUS + Vec3::X * x;
            vertices.push(vertex(at, normal, [x, turn]));
            let second = (x / 0.5 + 0.5).clamp(0.0, 1.0);
            let second = second * second * (3.0 - 2.0 * second);
            skins.push(Skin {
                joints: [0, 1, 0, 0],
                weights: [1.0 - second, second, 0.0, 0.0],
            });
        }
    }
    let wide = u32::from(around);
    for row in 0..u32::from(rows) {
        for step in 0..wide {
            let next = (step + 1) % wide;
            let [a, b] = [row * wide + step, row * wide + next];
            indices.extend([a, b, a + wide, b, b + wide, a + wide]);
        }
    }
    (vertices, skins, indices)
}

/// Bends the tube's second bone by `angle` about z, at the joint.
pub fn bent(angle: f32) -> Vec<Mat4> {
    vec![Mat4::IDENTITY, Mat4::from_rotation_z(angle)]
}

pub struct Plush {
    pub cloth: MaterialId,
    pub floor: MaterialId,
    pub ground: MeshId,
    pub tube: MeshId,
    pub tube_coat: CoatId,
    pub ball: MeshId,
    pub ball_coat: CoatId,
    pub ball_roots: usize,
}

/// The mask of a ball that is bare over the part that faces +z.
pub fn bare_front(vertices: &[Vertex]) -> Vec<f32> {
    vertices
        .iter()
        .map(|v| ((0.80 - v.normal[2]) / 0.12).clamp(0.0, 1.0))
        .collect()
}

pub fn plush(gpu: &mut Gpu) -> Plush {
    let map = loom_procgen::fibre_map(loom_core::Seed(113), 64);
    let fibre = gpu.texture(&map.rgba, map.size);
    let mut cloth = Material {
        colour: [0.42, 0.33, 0.28],
        sheen: [0.05; 3],
        roughness: 0.9,
        fuzz: 0.5,
        fibre,
        stylised: Stylised {
            wrap: Some(0.5),
            hemisphere: Some(Hemisphere {
                warm: [1.1, 1.05, 1.0],
                cool: [0.8, 0.75, 0.75],
            }),
            rim: Some(Rim {
                colour: [1.0, 0.9, 0.8],
                strength: 0.5,
            }),
            triplanar: Some(Triplanar { tiles: 3.0 }),
        },
    };
    let soft = gpu.material(&cloth);
    cloth.colour = [0.42, 0.36, 0.30];
    cloth.stylised = Stylised::default();
    cloth.fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let floor = gpu.material(&cloth);
    let (vertices, indices) = plane();
    let ground = gpu.mesh(&vertices, &indices);
    let (mut vertices, skins, indices) = tube();
    for v in &mut vertices {
        if v.at[0].abs() > 0.8 {
            v.colour = [255, 250, 240, 255];
        } else {
            v.colour = [120, 112, 110, 255];
        }
    }
    let tube = gpu.skinned_mesh(&vertices, &skins, &indices);
    let tube_coat = gpu.coat(&COAT, &COAT.roots(&vertices, &indices, &[]));
    let (vertices, indices) = ball(0.6);
    let ball = gpu.mesh(&vertices, &indices);
    let roots = COAT.roots(&vertices, &indices, &bare_front(&vertices));
    Plush {
        cloth: soft,
        floor,
        ground,
        tube,
        tube_coat,
        ball,
        ball_coat: gpu.coat(&COAT, &roots),
        ball_roots: roots.len(),
    }
}

impl Plush {
    pub fn scene(&self, from: Vec3, to: Vec3, size: (u32, u32)) -> Scene {
        let light = Light {
            towards: Vec3::new(-0.9, 0.8, 0.45),
            colour: [2.6, 2.4, 2.1],
        };
        let mut scene = Scene::new(eye(from, to, size), light, [0.30, 0.36, 0.44], [0.13; 3])
            .with_shadow_range(40.0);
        let still = Instance::new(Mat4::IDENTITY, [1.0; 4]);
        scene.draw(self.ground, self.floor, &[still]);
        scene.look(Look {
            environment: Some(EnvironmentLight::default()),
            ..Look::default()
        });
        scene
    }

    pub fn tube(&self, at: Vec3, angle: f32, coat: bool) -> Figure {
        Figure {
            mesh: self.tube,
            material: self.cloth,
            at: Instance::new(Mat4::from_translation(at), [1.0; 4]),
            palette: bent(angle),
            coat: coat.then_some(self.tube_coat),
        }
    }

    pub fn ball(&self, at: Vec3, coat: bool) -> Figure {
        Figure {
            mesh: self.ball,
            material: self.cloth,
            at: Instance::new(Mat4::from_translation(at), [1.0; 4]),
            palette: Vec::new(),
            coat: coat.then_some(self.ball_coat),
        }
    }
}

pub const BEND: f32 = FRAC_PI_2;
