use loom_core::Seed;
use loom_procgen::{Bake, fibre_map, sdf_capsule, sdf_smooth_min, sdf_sphere};
use loom_render::{
    Coat, CoatId, Device, Eye, Figure, Instance, Light, Mat4, Material, MaterialId, MeshId, Scene,
    Skin, Stylised, Triplanar, Vec2, Vec3, Vertex,
};
use std::f32::consts::{FRAC_PI_4, TAU};

pub const SIZE: (u32, u32) = (1920, 1080);
const WIDE: [f32; 2] = [1920.0, 1080.0];
const SUN: Vec3 = Vec3::new(-0.9, 0.8, 0.45);
const TUBE: f32 = 0.35;
const REACH: f32 = 1.2;

pub type Named = (&'static str, Box<dyn Stage>);

/// One of the trial's two scenes: its frames, and a place on the ground in the shadow and one in the sun.
pub trait Stage {
    fn frame(&self, n: u16) -> Scene;
    fn eye(&self) -> Eye;
    fn places(&self, n: u16) -> [Vec3; 2];

    fn light(&self, image: &[u8], world: Vec3) -> u32 {
        let Eye { view, proj } = self.eye();
        let clip = proj * view * world.extend(1.0);
        let [x, y] = [clip.x / clip.w, -clip.y / clip.w].map(|part| 0.5 + 0.5 * part);
        let mut pixels = image.chunks(4).zip(0_u32..);
        let [wide, high] = WIDE;
        let met = pixels.find(|(_, n)| {
            let [column, row] = [n % SIZE.0, n / SIZE.0].map(|n| f64::from(n) + 0.5);
            (column - f64::from(x * wide)).abs() <= 0.5 && (row - f64::from(y * high)).abs() <= 0.5
        });
        met.map_or(0, |(pixel, _)| {
            pixel.iter().take(3).map(|c| u32::from(*c)).sum()
        })
    }
}

struct Close {
    tube: MeshId,
    coat: CoatId,
    cloth: MaterialId,
    floor: (MeshId, MaterialId),
}

struct Crowd {
    body: MeshId,
    cloth: MaterialId,
    floor: (MeshId, MaterialId),
}

fn swing(n: u16) -> f32 {
    (f32::from(n) * 0.1).sin()
}

fn below(place: Vec3) -> Vec3 {
    place - SUN * (place.y / SUN.y)
}

fn at(place: Vec3) -> Instance {
    Instance::new(Mat4::from_translation(place), [1.0; 4])
}

fn eye(from: Vec3, to: Vec3) -> Eye {
    let (ahead, far, near) = ((to - from).normalize(), 100.0, 0.1);
    let right = ahead.cross(Vec3::Y).normalize();
    let turn = Mat4::from_cols(
        right.extend(0.0),
        right.cross(ahead).extend(0.0),
        (-ahead).extend(0.0),
        Vec3::ZERO.extend(1.0),
    );
    let tall = 1.0 / (FRAC_PI_4 * 0.5).tan();
    let [wide, high] = WIDE;
    let deep = far / (near - far);
    Eye {
        view: turn.transpose() * Mat4::from_translation(-from),
        proj: Mat4::from_cols_array_2d(&[
            [tall * high / wide, 0.0, 0.0, 0.0],
            [0.0, tall, 0.0, 0.0],
            [0.0, 0.0, deep, -1.0],
            [0.0, 0.0, deep * near, 0.0],
        ]),
    }
}

fn sunny(eye: Eye) -> Scene {
    let light = Light {
        towards: SUN,
        colour: [3.0; 3],
    };
    Scene::new(eye, light, [0.4, 0.6, 0.9], [0.3; 3])
}

impl Stage for Close {
    fn frame(&self, n: u16) -> Scene {
        let mut scene = sunny(self.eye());
        scene.draw(self.floor.0, self.floor.1, &[at(Vec3::ZERO)]);
        let place = Mat4::from_translation(Vec3::new(0.0, 0.4, -1.4));
        let place = place * Mat4::from_scale(Vec3::splat(0.55));
        let bend = Mat4::from_rotation_z(0.9 + 0.5 * swing(n));
        scene.figure(Figure {
            mesh: self.tube,
            material: self.cloth,
            at: Instance::new(place, [1.0; 4]),
            palette: vec![Mat4::IDENTITY, bend],
            coat: Some(self.coat),
        });
        scene
    }

    fn eye(&self) -> Eye {
        eye(Vec3::new(0.0, 0.8, 0.0), Vec3::new(0.0, 0.3, -1.4))
    }

    fn places(&self, _: u16) -> [Vec3; 2] {
        let lit = Vec3::new(-0.7, 0.0, -1.9);
        [below(Vec3::new(-0.3, 0.4, -1.4)), lit]
    }
}

impl Crowd {
    fn stand(n: u16, one: u16) -> Vec3 {
        let x = f32::from(one % 20) - 9.5;
        Vec3::new(x + 0.3 * swing(n), 0.0, -f32::from(one / 20) * 1.2)
    }
}

impl Stage for Crowd {
    fn frame(&self, n: u16) -> Scene {
        let mut scene = sunny(self.eye());
        let all: Vec<_> = (0..200).map(|one| at(Self::stand(n, one))).collect();
        scene.draw(self.body, self.cloth, &all);
        scene.draw(self.floor.0, self.floor.1, &[at(Vec3::ZERO)]);
        scene
    }

    fn eye(&self) -> Eye {
        eye(Vec3::new(0.0, 4.0, 8.0), Vec3::new(0.0, 0.0, -5.0))
    }

    fn places(&self, n: u16) -> [Vec3; 2] {
        let last = Self::stand(n, 19) + Vec3::Y * 0.6;
        [below(last), Self::stand(n, 10) + Vec3::Z * 1.5]
    }
}

fn cloth(device: &mut Device, tiles: f32) -> MaterialId {
    let map = fibre_map(Seed(113), 64);
    let fibre = device.texture(&map.rgba, map.size);
    device.material(&Material {
        colour: [0.7, 0.5, 0.4],
        sheen: [0.3; 3],
        roughness: 0.8,
        fuzz: 0.4,
        fibre,
        stylised: Stylised {
            wrap: Some(0.5),
            triplanar: Some(Triplanar { tiles }),
            ..Stylised::default()
        },
    })
}

fn floor(device: &mut Device) -> (MeshId, MaterialId) {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|uv: [f32; 2]| {
        let [x, z] = uv.map(|side| side * 10.0);
        Vertex {
            at: [x, 0.0, z],
            normal: [0.0, 1.0, 0.0],
            uv,
            colour: [255; 4],
        }
    });
    let fibre = device.texture(&[128, 128, 255, 255], (1, 1));
    let plain = device.material(&Material {
        colour: [0.4, 0.4, 0.35],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.0,
        fibre,
        stylised: Stylised::default(),
    });
    (device.mesh(&corners, &[0, 3, 2, 0, 2, 1]), plain)
}

fn plush(device: &mut Device) -> (MeshId, CoatId) {
    let coat = Coat {
        length: 0.042,
        width: 0.0052,
        curl: 0.7,
        lean: 0.6,
        wool: 0.0,
        density: 13_000.0,
        seed: 7,
    };
    let (rings, around) = (65_u16, 64_u16);
    let (mut corners, mut skins, mut order) = (Vec::new(), Vec::new(), Vec::new());
    for spot in 0..rings * around {
        let (ring, step) = (spot / around, spot % around);
        let x = (f32::from(ring) / f32::from(rings - 1) * 2.0 - 1.0) * REACH;
        let past = ((x.abs() - REACH + TUBE) / TUBE).clamp(0.0, 1.0);
        let round = (1.0 - past * past).sqrt();
        let (sin, cos) = (f32::from(step) / f32::from(around) * TAU).sin_cos();
        corners.push(Vertex {
            at: [x, cos * round * TUBE, sin * round * TUBE],
            normal: [past * x.signum(), cos * round, sin * round],
            uv: [x, sin],
            colour: [180, 160, 150, 255],
        });
        let second = (x + 0.5).clamp(0.0, 1.0);
        skins.push(Skin {
            joints: [0, 1, 0, 0],
            weights: [1.0 - second, second, 0.0, 0.0],
        });
        if ring + 1 < rings {
            let next = u32::from(ring * around + (step + 1) % around);
            let (own, wide) = (u32::from(spot), u32::from(around));
            order.extend([own, next, own + wide, next, next + wide, own + wide]);
        }
    }
    let roots = coat.roots(&corners, &order, &[]);
    let tube = device.skinned_mesh(&corners, &skins, &order);
    (tube, device.coat(&coat, &roots))
}

fn shape(device: &mut Device) -> Option<MeshId> {
    let bake = Bake {
        low: Vec3::new(-0.7, 0.15, -0.45),
        high: Vec3::new(0.7, 1.6, 0.45),
        cell: 0.05,
        crevice: 0.06,
    };
    let solid = |p| {
        let body = sdf_sphere(p, Vec3::Y * 0.6, 0.405);
        let head = sdf_sphere(p, Vec3::Y * 1.24, 0.32);
        let [left, right] = [-0.54, 0.54].map(|x| Vec3::new(x, 0.74, 0.0));
        let arms = sdf_capsule(p, left, right, 0.095);
        sdf_smooth_min(sdf_smooth_min(body, head, 0.11), arms, 0.08)
    };
    let made = bake.mesh(&solid).ok()?;
    let sides = made.at.iter().zip(&made.normal);
    let looks = made.uv.iter().zip(&made.colour);
    let corner = |((at, normal), (uv, colour)): ((&Vec3, &Vec3), (&Vec2, &[u8; 4]))| Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: uv.to_array(),
        colour: *colour,
    };
    let corners: Vec<_> = sides.zip(looks).map(corner).collect();
    Some(device.mesh(&corners, &made.index))
}

pub(crate) fn stages(device: &mut Device) -> Result<[Named; 2], &'static str> {
    let floor = floor(device);
    let (tube, coat) = plush(device);
    let close = Close {
        tube,
        coat,
        cloth: cloth(device, 3.0),
        floor,
    };
    let crowd = Crowd {
        body: shape(device).ok_or("the hard shape has no surface")?,
        cloth: cloth(device, 8.0),
        floor,
    };
    Ok([
        ("a coated figure, close", Box::new(close)),
        ("200 hard shapes", Box::new(crowd)),
    ])
}
