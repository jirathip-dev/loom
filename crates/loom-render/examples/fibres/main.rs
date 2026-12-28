#![forbid(unsafe_code)]

mod film;
mod kinds;
mod shapes;

use std::error::Error;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::{
    Eye, Fibres, Figure, Gpu, Instance, Light, Look, Mat4, Material, MaterialId, Scene,
    SmoothEdges, Stylised, Vec2, Vec3, Wind, Worn,
};
use shapes::Shape;

const SIZE: (u32, u32) = (1280, 720);
const SETTLES: u8 = 24;

struct Studio {
    gpu: Gpu,
    cloth: MaterialId,
    out: PathBuf,
}

fn scene(from: Vec3, to: Vec3) -> Scene {
    let eye = Eye {
        view: look_at_mat4(from, to, Vec3::Y),
        proj: directx::perspective(0.6, 16.0 / 9.0, 0.05, 200.0),
    };
    let light = Light {
        towards: Vec3::new(-0.6, 0.75, 0.55).normalize(),
        colour: [2.7, 2.5, 2.2],
    };
    let mut scene = Scene::new(eye, light, [0.42, 0.52, 0.62], [0.26, 0.28, 0.32])
        .with_shadow_range(12.0)
        .with_time(2.0);
    scene.look(Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    });
    scene
}

fn picture(file: &Path, pixels: &[u8]) -> io::Result<()> {
    let (wide, high) = SIZE;
    let body = u32::try_from(pixels.len()).map_err(io::Error::other)?;
    let head = [
        54 + body,
        0,
        54,
        40,
        wide,
        high.wrapping_neg(),
        1 | 32 << 16,
        0,
        body,
    ];
    let mut bytes = b"BM".to_vec();
    bytes.extend(head.iter().flat_map(|part| part.to_le_bytes()));
    bytes.extend([0; 16]);
    let turned = pixels.as_chunks::<4>().0.iter();
    bytes.extend(turned.flat_map(|[red, green, blue, _]| [*blue, *green, *red, 255]));
    std::fs::write(file, bytes)
}

impl Studio {
    fn figure(&mut self, shape: &Shape, fibres: &Fibres, at: Vec3) -> Figure {
        let Shape { vertices, indices } = shape;
        let roots = fibres.coat.roots(vertices, indices, &[]);
        Figure {
            mesh: self.gpu.mesh(vertices, indices),
            material: self.cloth,
            at: Instance::new(Mat4::from_translation(at), [1.0; 4]),
            palette: Vec::new(),
            coat: Some(self.gpu.fibres(fibres, &roots)),
        }
    }

    fn shoot(&mut self, name: &str, scene: &Scene) -> Result<(), Box<dyn Error>> {
        for _ in 0..SETTLES {
            self.gpu.render(scene)?;
        }
        let start = Instant::now();
        let stats = self.gpu.render(scene)?;
        let took = start.elapsed().as_secs_f32() * 1e3;
        let file = self.out.join(name).with_extension("bmp");
        picture(&file, &self.gpu.pixels()?)?;
        let triangles = stats.triangles;
        writeln!(
            io::stdout(),
            "{}: {triangles} triangles, {took:.1} ms",
            file.display()
        )?;
        Ok(())
    }

    fn things(&mut self) -> Result<(), Box<dyn Error>> {
        let mut scene = scene(Vec3::new(0.0, 0.55, 2.05), Vec3::new(0.0, 0.17, 0.0));
        let floor = shapes::ball(60.0, [150, 145, 138]);
        let floor = self.gpu.mesh(&floor.vertices, &floor.indices);
        let under = Instance::new(Mat4::from_translation(Vec3::Y * -60.0), [1.0; 4]);
        scene.draw(floor, self.cloth, &[under]);
        let wool = Fibres::wool();
        let row = [
            (shapes::ball(0.19, [150, 98, 60]), kinds::fur(), -0.93),
            (shapes::ball(0.19, [225, 128, 72]), wool, -0.31),
            (shapes::ball(0.19, [70, 118, 140]), kinds::felt(), 0.31),
        ];
        for (shape, fibres, x) in row {
            let figure = self.figure(&shape, &fibres, Vec3::new(x, 0.2, 0.0));
            scene.figure(figure);
        }
        let thread = shapes::wound(0.13, 0.03, 5.0, [190, 60, 70]);
        let figure = self.figure(&thread, &kinds::yarn(), Vec3::X * 0.93);
        scene.figure(figure);
        self.shoot("things", &scene)
    }

    fn ground(&mut self, name: &str, wind: Wind, worn: &[Worn]) -> Result<(), Box<dyn Error>> {
        let mut scene = scene(Vec3::new(0.05, 1.25, 2.35), Vec3::new(0.0, 0.0, 0.25));
        scene.wind(wind);
        let (low, high) = (Vec2::new(-1.9, -1.9), Vec2::new(1.9, 1.7));
        let moss = shapes::ground(low, Vec2::new(-0.1, high.y), [70, 88, 30]);
        let grass = shapes::ground(Vec2::new(-0.1, low.y), high, [62, 92, 34]);
        for (shape, fibres) in [(moss, kinds::moss()), (grass, kinds::grass())] {
            let figure = self.figure(&shape, &fibres, Vec3::ZERO);
            scene.figure(figure.worn(worn.iter().copied()));
        }
        self.shoot(name, &scene)
    }
}

fn steps() -> Vec<Worn> {
    let step = |x: f32, z: f32, pressed: f32, wet: f32, radius: f32| Worn {
        at: Vec3::new(x, shapes::hill(Vec2::new(x, z)), z),
        radius,
        pressed,
        wet,
    };
    let (moss, grass) = (kinds::moss(), kinds::grass());
    let walk = (0..4_u8).flat_map(|i| {
        let far = f32::from(i);
        let side = if i % 2 == 0 { 0.09 } else { -0.09 };
        let z = 1.1 - 0.5 * far;
        [
            step(-0.75 + side, z, moss.risen(1.0, far * 8.0), 0.0, 0.17),
            step(0.75 + side, z, grass.risen(1.0, far * 1.5), 0.0, 0.22),
        ]
    });
    let wet = [(-0.95, -0.75), (0.3, 0.8)].map(|(x, z)| step(x, z, 0.0, 1.0, 0.5));
    walk.chain(wet).collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = std::env::args().nth(1).unwrap_or("target/fibres".into());
    std::fs::create_dir_all(&out)?;
    for (name, pair) in film::pairs() {
        film::write(&Path::new(&out).join(name), &pair)?;
    }
    let mut gpu = Gpu::offscreen(SIZE)?;
    let fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let cloth = gpu.material(&Material {
        colour: [0.8; 3],
        sheen: [0.05; 3],
        roughness: 0.9,
        fuzz: 0.3,
        fibre,
        stylised: Stylised {
            wrap: Some(0.4),
            ..Stylised::default()
        },
    });
    let mut studio = Studio {
        gpu,
        cloth,
        out: out.into(),
    };
    let breeze = Wind {
        along: Vec2::new(1.0, 0.3),
        speed: 7.0,
        gusts: 0.8,
    };
    studio.things()?;
    studio.ground("ground-still", Wind::default(), &[])?;
    studio.ground("ground-worn", Wind::default(), &steps())?;
    studio.ground("ground-wind", breeze, &steps())
}
