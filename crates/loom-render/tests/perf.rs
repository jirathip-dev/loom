#[path = "../../loom-procgen/tests/shape/mod.rs"]
mod shape;
mod stage;

use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::{
    Gpu, Instance, Light, Mat4, Material, MaterialId, Scene, Stylised, Triplanar, Vec3, Vertex,
};
use shape::{BAKE, shape};

const SIZE: (u32, u32) = (1920, 1080);
const WARM: usize = 30;
const FRAMES: usize = 600;
const BUDGET_MS: f32 = 16.6;

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test perf -- --ignored"]
fn two_hundred_baked_shapes_draw_at_60_fps_at_1080p() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let mesh = BAKE.mesh(&shape).unwrap();
    let vertices: Vec<Vertex> = (0..mesh.at.len())
        .map(|i| Vertex {
            at: mesh.at[i].to_array(),
            normal: mesh.normal[i].to_array(),
            uv: mesh.uv[i].to_array(),
            colour: mesh.colour[i],
        })
        .collect();
    let triangles = mesh.index.len() / 3;
    assert!((3000..=5000).contains(&triangles), "{triangles}");
    let body = gpu.mesh(&vertices, &mesh.index);
    let (vertices, indices) = stage::plane();
    let ground = gpu.mesh(&vertices, &indices);
    let (cloth, floor) = materials(&mut gpu);
    let crowd: Vec<Instance> = (0..200u16)
        .map(|i| {
            let at = Vec3::new(f32::from(i % 20) - 9.5, 0.0, -f32::from(i / 20) * 1.2);
            let mut one = Instance::new(Mat4::from_translation(at), [1.0; 4]);
            one.wobble = f32::from(i) * 0.37;
            one.sway = 0.1;
            one
        })
        .collect();
    let eye = stage::eye(Vec3::new(0.0, 4.0, 8.0), Vec3::new(0.0, 0.0, -5.0), SIZE);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(eye, light, [0.4, 0.6, 0.9], [0.3; 3]);
    scene.draw(body, cloth, &crowd);
    scene.draw(ground, floor, &[Instance::new(Mat4::IDENTITY, [1.0; 4])]);
    let mut times: Vec<f32> = (0..WARM + FRAMES)
        .map(|_| {
            let stats = gpu.render(&scene).unwrap();
            stats.cpu_ms + stats.gpu_ms
        })
        .skip(WARM)
        .collect();
    times.sort_by(f32::total_cmp);
    let p99 = times[FRAMES * 99 / 100];
    eprintln!(
        "{triangles} triangles a shape, 200 shapes: p50 {:.2} ms, p99 {p99:.2} ms, max {:.2} ms",
        times[FRAMES / 2],
        times[FRAMES - 1]
    );
    assert!(p99 <= BUDGET_MS, "frame p99 {p99} ms");
}

fn materials(gpu: &mut Gpu) -> (MaterialId, MaterialId) {
    let map = fibre_map(Seed(113), 64);
    let fibre = gpu.texture(&map.rgba, map.size);
    let cloth = gpu.material(&Material {
        colour: [0.7, 0.5, 0.4],
        sheen: [0.3; 3],
        roughness: 0.8,
        fuzz: 0.4,
        fibre,
        stylised: Stylised {
            wrap: Some(0.5),
            triplanar: Some(Triplanar { tiles: 8.0 }),
            ..Stylised::default()
        },
    });
    let floor = gpu.material(&Material {
        colour: [0.4, 0.4, 0.35],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.5,
        fibre,
        stylised: Stylised::default(),
    });
    (cloth, floor)
}
