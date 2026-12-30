#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "an example stops at its first error and prints what it drew"
)]

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::{
    Eye, FrameStats, Gpu, Instance, LampShadows, Light, Look, Mat4, Material, MaterialId, MeshId,
    PointLight, Scene, SmoothEdges, Stylised, Vec3, Vertex,
};

const SIZE: (u32, u32) = (1280, 720);

struct Place {
    kinds: u16,
    copies: u16,
    wide: f32,
    rows: bool,
    sways: bool,
    edges: bool,
    lamps: u8,
}

const HOME: Place = Place {
    kinds: 60,
    copies: 20,
    wide: 10.0,
    rows: false,
    sways: false,
    edges: false,
    lamps: 0,
};

fn place(name: &str) -> Option<Place> {
    let farm = Place {
        kinds: 40,
        copies: 250,
        wide: 60.0,
        rows: true,
        ..HOME
    };
    Some(match name {
        "home" => HOME,
        "farm" => farm,
        "scattered" => Place {
            rows: false,
            ..farm
        },
        "room" => Place {
            kinds: 100,
            copies: 6,
            lamps: 3,
            ..HOME
        },
        "smooth-home" => Place {
            edges: true,
            ..HOME
        },
        "smooth-farm" => Place {
            edges: true,
            ..farm
        },
        "swaying-farm" => Place {
            sways: true,
            ..farm
        },
        _ => return None,
    })
}

fn tetrahedron(gpu: &mut Gpu, side: f32) -> MeshId {
    let corners = [
        [1.0, 1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
    ];
    let corner = |at: [f32; 3]| Vertex {
        at: at.map(|part| part * side),
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        colour: [255; 4],
    };
    gpu.mesh(&corners.map(corner), &[0, 1, 2, 0, 3, 1, 0, 2, 3, 1, 3, 2])
}

fn paint(gpu: &mut Gpu, red: f32) -> MaterialId {
    let fibre = gpu.texture(&[255; 4], (1, 1));
    gpu.material(&Material {
        colour: [red, 0.5, 0.5],
        sheen: [0.0; 3],
        roughness: 0.5,
        fuzz: 0.1,
        fibre,
        stylised: Stylised::default(),
    })
}

impl Place {
    fn at(&self, kind: u16, copy: u16) -> Vec3 {
        let share = |step: f32, from: f32| (from * step).fract() - 0.5;
        if self.rows {
            let (field, row) = (f32::from(kind), f32::from(copy / 25));
            let corner = Vec3::new(field % 8.0 - 4.0, 0.0, (field / 8.0).floor() - 2.5);
            let along = Vec3::new(f32::from(copy % 25) / 25.0, 0.0, row / 10.0);
            return (corner + along) * Vec3::new(self.wide / 8.0, 0.0, self.wide / 5.0);
        }
        let own = f32::from(kind * self.copies + copy) + 1.0;
        let across = Vec3::new(share(0.618_034, own), 0.0, share(0.754_878, own));
        across * self.wide + Vec3::Y * (share(0.569_84, own) + 0.5) * 2.0
    }

    fn scene(&self, kinds: &[(MeshId, MaterialId)], frame: u16) -> Scene {
        let time = f32::from(frame) / 60.0;
        let from = Vec3::new(time, 3.0, self.wide * 0.4);
        let eye = Eye {
            view: look_at_mat4(from, Vec3::X * time, Vec3::Y),
            proj: directx::perspective(0.9, 16.0 / 9.0, 0.1, 300.0),
        };
        let sun = Light {
            towards: Vec3::new(0.4, 1.0, 0.3),
            colour: [3.0; 3],
        };
        let mut scene = Scene::new(eye, sun, [0.4, 0.6, 0.9], [0.2; 3]).with_time(time);
        for (&(mesh, material), kind) in kinds.iter().zip(0..) {
            let copy = |copy| {
                let place = Mat4::from_translation(self.at(kind, copy));
                let mut one = Instance::new(place, [1.0; 4]);
                if self.sways {
                    (one.sway, one.wobble) = (0.1, time + f32::from(copy));
                }
                one
            };
            let all: Vec<_> = (0..self.copies).map(copy).collect();
            scene.draw(mesh, material, &all);
        }
        scene.look(Look {
            edges: self.edges.then(SmoothEdges::default),
            ..Look::default()
        });
        if self.lamps > 0 {
            for lamp in 0..self.lamps {
                let x = f32::from(lamp) * 3.0 - 3.0;
                scene.point_light(PointLight {
                    position: Vec3::new(x, 2.0, 0.0),
                    colour: [4.0; 3],
                    radius: 5.0,
                });
            }
            scene.lamp_shadows(LampShadows::default());
        }
        scene
    }
}

#[inline(never)]
fn steady_frame(gpu: &mut Gpu, scene: &Scene) -> FrameStats {
    gpu.render(scene).unwrap()
}

fn main() {
    let mut told = std::env::args().skip(1);
    let place = told.next().and_then(|name| place(&name)).unwrap();
    let frames: u16 = told.next().unwrap().parse().unwrap();
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let kinds: Vec<_> = (0..place.kinds)
        .map(|kind| {
            let side = 0.1 + f32::from(kind % 7) * 0.05;
            let mesh = tetrahedron(&mut gpu, side);
            (mesh, paint(&mut gpu, side))
        })
        .collect();
    let times = (0..frames).map(|frame| {
        let scene = place.scene(&kinds, frame);
        let stats = steady_frame(&mut gpu, &scene);
        [stats.cpu_ms, stats.cpu_ms + stats.gpu_ms]
    });
    let [cpu, all] = times.reduce(|[a, b], [c, d]| [a.min(c), b.min(d)]).unwrap();
    let draws = gpu.recorded().iter().map(|line| line.draws).sum::<u32>();
    let passes = gpu.recorded().len();
    println!("{passes} passes, {draws} draws, {cpu:.3} ms until handed over, {all:.3} ms in all");
}
