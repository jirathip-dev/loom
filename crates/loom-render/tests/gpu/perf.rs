use crate::effects::look;
use crate::shape::{BAKE, shape};
use crate::stage::{self, gpu, mask};
use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::{
    Decal, Emitter, Gpu, LampShadows, Look, Mat4, Material, MaterialId, Pace, Rate, Scene,
    Stylised, Triplanar, Vec2, Vec3, Vertex, Visibility,
};

const SIZE: (u32, u32) = (1920, 1080);
const WARM: usize = 30;
const FRAMES: usize = 600;
const BUDGET_MS: f32 = 16.6;

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test gpu -- --ignored perf::"]
fn two_hundred_baked_shapes_draw_at_60_fps_at_1080p() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let scene = crowd(&mut gpu)(0.0);
    let times = timed(&mut gpu, &scene, FRAMES);
    let p99 = times[FRAMES * 99 / 100];
    eprintln!(
        "200 shapes: p50 {:.2} ms, p99 {p99:.2} ms, max {:.2} ms",
        times[FRAMES / 2],
        times[FRAMES - 1]
    );
    assert!(p99 <= BUDGET_MS, "frame p99 {p99} ms");
}

fn timed(gpu: &mut Gpu, scene: &Scene, frames: usize) -> Vec<f32> {
    let frame = |_| {
        let stats = gpu.render(scene).unwrap();
        stats.cpu_ms + stats.gpu_ms
    };
    let mut times: Vec<f32> = (0..WARM + frames).map(frame).skip(WARM).collect();
    times.sort_by(f32::total_cmp);
    times
}

fn crowd(gpu: &mut Gpu) -> impl Fn(f32) -> Scene + use<> {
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
    move |across| {
        let stand = |i: u16| {
            let x = f32::from(i % 20) - 9.5 + across;
            let at = Vec3::new(x, 0.0, -f32::from(i / 20) * 1.2);
            stage::swaying(Mat4::from_translation(at), f32::from(i) * 0.37, 0.1)
        };
        let eye = stage::eye(Vec3::new(0.0, 4.0, 8.0), Vec3::new(0.0, 0.0, -5.0), SIZE);
        let light = stage::light(Vec3::new(-1.0, 1.0, 0.3), [3.0; 3]);
        let mut scene = Scene::new(eye, light, [0.4, 0.6, 0.9], [0.3; 3]);
        scene.draw(body, cloth, &(0..200).map(stand).collect::<Vec<_>>());
        scene.draw(ground, floor, &stage::once(Vec3::ZERO));
        scene
    }
}

fn materials(gpu: &mut Gpu) -> (MaterialId, MaterialId) {
    let map = fibre_map(Seed(113), 64);
    let fibre = gpu.texture(&map.rgba, map.size);
    let mut cloth = Material {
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
    };
    let soft = gpu.material(&cloth);
    (cloth.colour, cloth.sheen) = ([0.4, 0.4, 0.35], [0.0; 3]);
    (cloth.roughness, cloth.fuzz, cloth.stylised) = (0.9, 0.5, Stylised::default());
    (soft, gpu.material(&cloth))
}

type Finish = (&'static str, fn(&mut Scene, &mut Look));

const FINISHES: [Finish; 13] = [
    ("nothing", |_, _| {}),
    ("environment light", |_, look| start(&mut look.environment)),
    ("contact shadows", |_, look| start(&mut look.contact)),
    ("light bounce", |_, look| start(&mut look.bounce)),
    ("sun shafts", |_, look| start(&mut look.shafts)),
    ("soft occlusion", |_, look| look.soft_occlusion = true),
    ("smooth edges", |_, look| start(&mut look.edges)),
    ("depth of field", |_, look| start(&mut look.focus)),
    ("64 decals", |scene, _| {
        for i in 0..64u8 {
            let at = Vec3::new(f32::from(i % 8) * 2.0 - 7.0, 0.0, f32::from(i / 8) * -1.5);
            scene.decal(Decal::ground(at, Vec2::ONE, 0.5, 0.0, [0.5, 0.1, 0.1, 1.0]));
        }
    }),
    ("cutaway", |scene, _| {
        scene.cutaway(stage::cut(Vec3::new(0.0, 0.0, -5.0)));
    }),
    ("visibility mask", |scene, _| {
        let texels = vec![Visibility::SEEN; 256 * 256];
        scene.visibility(mask(texels, (256, 256), -10.0, 20.0));
    }),
    ("4 lamps, no shadow", |scene, _| lamps(scene)),
    ("4 lamps with shadows", |scene, _| {
        lamps(scene);
        scene.lamp_shadows(LampShadows::default());
    }),
];

fn start<T: Default>(part: &mut Option<T>) {
    *part = Some(T::default());
}

fn lamps(scene: &mut Scene) {
    for x in [-6.0, -2.0, 2.0, 6.0] {
        scene.point_light(stage::lamp(Vec3::new(x, 2.0, -4.0), [4.0; 3], 5.0));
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
#[ignore = "a timing for the Mini: cargo test -p loom-render --test gpu -- --ignored perf:: --nocapture"]
fn each_effect_costs_this_much_at_1080p() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let mut bare = 0.0;
    let more: [Finish; 2] = [
        ("20 fires and smokes", |scene, _| fires(scene)),
        ("the whole look", |_, look| *look = look::whole()),
    ];
    for (name, set) in FINISHES.into_iter().chain(more) {
        let mut scene = crowd(&mut gpu)(0.0);
        let look = stage::look(|look| set(&mut scene, look));
        scene.look(look);
        let times = timed(&mut gpu, &scene, 200);
        let p50 = times[times.len() / 2];
        if name == "nothing" {
            bare = p50;
        }
        eprintln!("{name}: p50 {p50:.2} ms, {:+.2} ms", p50 - bare);
        assert!(p50 <= 2.0 * BUDGET_MS, "{name}: {p50} ms");
    }
}

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test gpu -- --ignored perf:: --nocapture"]
fn smooth_edges_cost_this_much_on_what_moves_at_1080p() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let shapes = crowd(&mut gpu);
    let plush = stage::plush::plush(&mut gpu);
    let coated = |across: f32| {
        let figures = (0..12_u8).map(|i| {
            let aside = f32::from(i % 6) - 2.5 + across;
            let at = Vec3::new(aside, 0.4, -6.0 - f32::from(i / 6) * 1.2);
            let mut figure = plush.tube(at, across + 0.5, true);
            figure.at.place *= Mat4::from_scale(Vec3::splat(0.55));
            figure
        });
        plush.scene(Vec3::Y * 0.8, Vec3::new(0.0, 0.8, -1.0), SIZE, figures)
    };
    if !gpu.time_passes() {
        return;
    }
    let kinds: [(&str, &dyn Fn(f32) -> Scene); 2] =
        [("200 shapes", &shapes), ("12 coated figures", &coated)];
    for (what, made) in kinds {
        for (how, step) in [("still", 0.0), ("moving", 0.0475)] {
            let mut frame = |n: u16| {
                let mut scene = made(f32::from(n % 20) * step);
                scene.look(stage::smooth());
                let cpu = gpu.render(&scene).unwrap().cpu_ms;
                let spent = |pass: &str| {
                    let own = gpu.pass_times().iter().filter(|time| time.pass == pass);
                    own.map(|time| time.ms).sum::<f32>()
                };
                let all = gpu.pass_times().iter().map(|time| time.ms).sum();
                [spent("settle"), spent("motion"), all, cpu]
            };
            let [settle, motion, all, cpu] = middles((0..330).map(&mut frame).skip(WARM));
            eprintln!(
                "{what} {how}: settle {settle:.3} ms, motion {motion:.3} ms, every pass {all:.2} ms; CPU {cpu:.2} ms"
            );
            assert!(all <= 2.0 * BUDGET_MS, "{what} {how}: {all} ms");
        }
    }
}

const DESK: (u32, u32) = (1440, 900);

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test gpu -- --ignored perf:: --nocapture"]
fn a_coat_costs_this_much_at_1440_by_900() {
    let Some(mut gpu) = gpu(DESK) else { return };
    let plush = stage::plush::plush(&mut gpu);
    let from = Vec3::new(0.0, 0.8, 0.0);
    let crowd = |count: u8, far: f32, coat: bool| {
        let figures = (0..count).map(|i| {
            let aside = f32::from(i % 6) - f32::from(count.min(6) - 1) * 0.5;
            let back = far + f32::from(i / 6) * 1.2;
            let mut figure = plush.tube(Vec3::ZERO, stage::plush::BEND, coat);
            figure.at.place = Mat4::from_translation(Vec3::new(aside, 0.4, -back))
                * Mat4::from_scale(Vec3::splat(0.55));
            figure
        });
        plush.scene(from, from - Vec3::Z, DESK, figures)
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

fn middles<const N: usize>(runs: impl Iterator<Item = [f32; N]>) -> [f32; N] {
    let runs: Vec<_> = runs.collect();
    std::array::from_fn(|part| {
        let mut times: Vec<f32> = runs.iter().map(|run| run[part]).collect();
        times.sort_by(f32::total_cmp);
        times[times.len() / 2]
    })
}

fn shares_cost(size: (u32, u32)) {
    let Some(mut gpu) = gpu(size) else { return };
    let mut scene = crowd(&mut gpu)(0.0);
    fires(&mut scene);
    lamps(&mut scene);
    scene.look(look::whole());
    gpu.keep_pace(Some(Pace::new(Rate::Thirty, 1.0)));
    timed(&mut gpu, &scene, 1);
    gpu.keep_pace(None);
    for share in [1.0, 0.85, 0.7, 0.85, 1.0] {
        gpu.render_scale(share);
        let mut took = |_| {
            let stats = gpu.render(&scene).unwrap();
            [stats.gpu_ms, stats.cpu_ms]
        };
        let [first, rest] = [took(0), middles((0..200).map(took))];
        let more = [first[0] - rest[0], first[1] - rest[1]];
        eprintln!("{size:?} at {share}: GPU and CPU {rest:.2?} ms, the first frame {more:+.2?} ms");
    }
    for how in ["not measured", "for a pace", "by time_passes"] {
        gpu.keep_pace((how == "for a pace").then(|| Pace::new(Rate::Thirty, 1.0)));
        if how == "by time_passes" && !gpu.time_passes() {
            return;
        }
        let took = |_| {
            let stats = gpu.render_ahead(&scene).unwrap();
            [stats.cpu_ms + stats.gpu_ms, stats.cpu_ms]
        };
        let rest = middles((0..WARM + 200).map(took).skip(WARM));
        eprintln!("{size:?} {how}: frames drawn ahead and their CPU {rest:.3?} ms");
    }
}

#[test]
#[ignore = "a timing for the Mini: cargo test -p loom-render --test gpu -- --ignored perf:: --nocapture"]
fn each_share_and_knowing_a_frame_s_cost_take_this_much() {
    shares_cost(DESK);
    shares_cost((2560, 1600));
}
