#[path = "../../loom-procgen/tests/shape/mod.rs"]
mod shape;
mod stage;

use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::{
    ContactShadows, Cutaway, Decal, DepthOfField, Emitter, EnvironmentLight, Gpu, Instance,
    LampShadows, Light, LightBounce, Look, Mat4, Material, MaterialId, PointLight, Scene,
    SmoothEdges, Stylised, SunShafts, Triplanar, Vec2, Vec3, Vertex, Visibility,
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
    let scene = crowd(&mut gpu);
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
        "200 shapes: p50 {:.2} ms, p99 {p99:.2} ms, max {:.2} ms",
        times[FRAMES / 2],
        times[FRAMES - 1]
    );
    assert!(p99 <= BUDGET_MS, "frame p99 {p99} ms");
}

fn crowd(gpu: &mut Gpu) -> Scene {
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
    let (cloth, floor) = materials(gpu);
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
    scene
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

type Finish = (&'static str, fn(&mut Scene));

const FINISHES: [Finish; 13] = [
    ("nothing", |_| {}),
    ("environment light", |scene| {
        finish(scene, |look| {
            look.environment = Some(EnvironmentLight::default());
        });
    }),
    ("contact shadows", |scene| {
        finish(scene, |look| look.contact = Some(ContactShadows::default()));
    }),
    ("light bounce", |scene| {
        finish(scene, |look| look.bounce = Some(LightBounce::default()));
    }),
    ("sun shafts", |scene| {
        finish(scene, |look| look.shafts = Some(SunShafts::default()));
    }),
    ("soft occlusion", |scene| {
        finish(scene, |look| look.soft_occlusion = true);
    }),
    ("smooth edges", |scene| {
        finish(scene, |look| look.edges = Some(SmoothEdges::default()));
    }),
    ("depth of field", |scene| {
        finish(scene, |look| look.focus = Some(DepthOfField::default()));
    }),
    ("64 decals", |scene| {
        for i in 0..64u8 {
            let at = Vec3::new(f32::from(i % 8) * 2.0 - 7.0, 0.0, f32::from(i / 8) * -1.5);
            scene.decal(Decal::ground(at, Vec2::ONE, 0.5, 0.0, [0.5, 0.1, 0.1, 1.0]));
        }
    }),
    ("cutaway", |scene| {
        scene.cutaway(Cutaway {
            points: vec![Vec3::new(0.0, 0.0, -5.0)],
            ..Cutaway::default()
        });
    }),
    ("visibility mask", |scene| {
        let texels = vec![Visibility::SEEN; 256 * 256];
        let mask = Visibility::new(texels, (256, 256), Vec2::splat(-10.0), Vec2::splat(20.0));
        scene.visibility(mask.unwrap());
    }),
    ("4 lamps, no shadow", lamps),
    ("4 lamps with shadows", |scene| {
        lamps(scene);
        scene.lamp_shadows(LampShadows::default());
    }),
];

fn finish(scene: &mut Scene, set: fn(&mut Look)) {
    let mut look = Look::default();
    set(&mut look);
    scene.look(look);
}

fn whole(scene: &mut Scene) {
    scene.look(Look {
        environment: Some(EnvironmentLight::default()),
        contact: Some(ContactShadows::default()),
        bounce: Some(LightBounce::default()),
        shafts: Some(SunShafts::default()),
        soft_occlusion: true,
        edges: Some(SmoothEdges::default()),
        focus: Some(DepthOfField::default()),
    });
}

fn lamps(scene: &mut Scene) {
    for x in [-6.0, -2.0, 2.0, 6.0] {
        scene.point_light(PointLight {
            position: Vec3::new(x, 2.0, -4.0),
            colour: [4.0; 3],
            radius: 5.0,
        });
    }
}

fn fires(scene: &mut Scene) {
    for i in 0..20u8 {
        let at = Vec3::new(f32::from(i % 5) * 3.0 - 6.0, 0.5, f32::from(i / 5) * -2.0);
        scene.emitter(Emitter::fire(i.into(), at, 5.0));
        scene.emitter(Emitter::smoke(i.into(), at, 9.0));
    }
}

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test perf -- --ignored --nocapture"]
fn each_effect_costs_this_much_at_1080p() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let mut bare = 0.0;
    let more: [Finish; 2] = [("20 fires and smokes", fires), ("the whole look", whole)];
    for (name, set) in FINISHES.into_iter().chain(more) {
        let mut scene = crowd(&mut gpu);
        set(&mut scene);
        let mut times: Vec<f32> = (0..WARM + 200)
            .map(|_| {
                let stats = gpu.render(&scene).unwrap();
                stats.cpu_ms + stats.gpu_ms
            })
            .skip(WARM)
            .collect();
        times.sort_by(f32::total_cmp);
        let p50 = times[times.len() / 2];
        if name == "nothing" {
            bare = p50;
        }
        eprintln!("{name}: p50 {p50:.2} ms, {:+.2} ms", p50 - bare);
        assert!(p50 <= 2.0 * BUDGET_MS, "{name}: {p50} ms");
    }
}

const DESK: (u32, u32) = (1440, 900);

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test perf -- --ignored --nocapture"]
fn a_coat_costs_this_much_at_1440_by_900() {
    let Some(mut gpu) = stage::gpu(DESK) else {
        return;
    };
    let plush = stage::plush::plush(&mut gpu);
    let from = Vec3::new(0.0, 0.8, 0.0);
    let crowd = |count: u8, far: f32, coat: bool| {
        let mut scene = plush.scene(from, from - Vec3::Z, DESK);
        for i in 0..count {
            let aside = f32::from(i % 6) - f32::from(count.min(6) - 1) * 0.5;
            let back = far + f32::from(i / 6) * 1.2;
            let mut figure = plush.tube(Vec3::ZERO, stage::plush::BEND, coat);
            figure.at.place = Mat4::from_translation(Vec3::new(aside, 0.4, -back))
                * Mat4::from_scale(Vec3::splat(0.55));
            scene.figure(figure);
        }
        scene
    };
    for (name, count, far) in [("one close", 1, 1.4), ("12 at mid distance", 12, 6.0)] {
        let kinds = [(0, false), (count, false), (count, true)];
        let costs = kinds.map(|(count, coat)| {
            let scene = crowd(count, far, coat);
            let mut runs: Vec<_> = (0..WARM + 300)
                .map(|_| gpu.render(&scene).unwrap())
                .skip(WARM)
                .collect();
            runs.sort_by(|a, b| a.gpu_ms.total_cmp(&b.gpu_ms));
            runs[runs.len() / 2]
        });
        let [empty, bare, coated] = costs;
        eprintln!(
            "{name}: nothing {:.2} ms, bent {:+.2} ms, coat {:+.2} ms of GPU for {} triangles; CPU {:.2} ms",
            empty.gpu_ms,
            bare.gpu_ms - empty.gpu_ms,
            coated.gpu_ms - bare.gpu_ms,
            coated.triangles - bare.triangles,
            coated.cpu_ms,
        );
        assert!(coated.gpu_ms <= BUDGET_MS, "{name}: {coated:?}");
    }
}
