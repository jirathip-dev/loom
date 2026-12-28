use loom_trace::{TraceError, Tracer, wgpu};
use wgpu::BufferUsages;

use super::{MOST_SAMPLES, Stage, copied, developed, memory, view};
use crate::BALLS;
use crate::tests::words;
use crate::tree::{floats, held, place, placed, run, shape, smaller};
use crate::vector::{add, cross, dot, mul, sub, unit};
use crate::wool::Fibres;

fn tracer() -> Option<Tracer> {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    let opened = Tracer::open();
    if let Err(why) = &opened {
        let fine = !must || matches!(why, TraceError::NoRays(_));
        assert!(fine, "LOOM_GPU=required, but: {why}");
        eprintln!("wool test skipped: {why}");
    }
    opened.ok()
}

fn numbers(bytes: &[u8]) -> Vec<[f32; 4]> {
    let words = bytes.as_chunks::<4>().0;
    let numbers: Vec<f32> = words.iter().map(|n| f32::from_le_bytes(*n)).collect();
    numbers.as_chunks::<4>().0.to_vec()
}

fn told(
    tracer: &Tracer,
    scene: Option<&wgpu::Tlas>,
    body: &str,
    asked: &[[f32; 4]],
) -> Vec<[f32; 4]> {
    let source = format!(
        "{}
        fn ordered(low: vec2<f32>, high: vec2<f32>, x: vec2<f32>) -> vec2<f32> {{
            return select(vec2<f32>(-9.0), smoothstep(low, high, x), low < high);
        }}
        @group(0) @binding(7) var<storage, read> asks: array<vec4<f32>>;
        @group(0) @binding(8) var<storage, read_write> tells: array<vec4<f32>>;
        @compute @workgroup_size(1)
        fn tell(@builtin(global_invocation_id) id: vec3<u32>) {{ let ask = asks[id.x]; {body} }}",
        include_str!("../film.wgsl").replace("smoothstep(", "ordered(")
    );
    let device = &tracer.device;
    let shader = wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    };
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &device.create_shader_module(shader),
        entry_point: Some("tell"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bytes = floats(asked);
    let asks = held(tracer, &bytes, BufferUsages::STORAGE);
    let tells = held(
        tracer,
        &bytes,
        BufferUsages::STORAGE | BufferUsages::COPY_SRC,
    );
    let scene = scene.map(|scene| (0, scene.as_binding()));
    let buffers = [
        (7, asks.as_entire_binding()),
        (8, tells.as_entire_binding()),
    ];
    let entries: Vec<_> = scene
        .into_iter()
        .chain(buffers)
        .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
        .collect();
    let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    run(tracer, |work| {
        let mut pass = work.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(u32::try_from(asked.len()).unwrap(), 1, 1);
    })
    .unwrap();
    numbers(&copied(tracer, &tells).unwrap())
}

fn drawn(tracer: &Tracer, wool: &[Fibres; 2], shapes: &[wgpu::Blas; 2]) -> Vec<u8> {
    let ask = words("width=96 height=54").unwrap();
    let scene = placed(tracer, shapes).unwrap();
    let stage = Stage::new(tracer, &scene, wool, &view(&ask, wool, 0).unwrap(), 96 * 54);
    stage.sample(tracer, ask.size).unwrap();
    copied(tracer, &stage.film).unwrap()
}

#[test]
fn no_scene_loses_a_shape_that_was_just_made_smaller() {
    let Some(tracer) = tracer() else { return };
    let wool = crate::balls(200);
    let shapes = wool.each_ref().map(|wool| shape(&tracer, wool).unwrap());
    let small = || shapes.each_ref().map(|big| smaller(&tracer, big).unwrap());
    let waited = small();
    run(&tracer, |_| {}).unwrap();
    let whole = drawn(&tracer, &wool, &waited);
    let lost = (0..100).filter(|_| drawn(&tracer, &wool, &small()) != whole);
    assert_eq!(lost.count(), 0, "of 100 scenes drew another picture");
}

#[test]
fn a_window_is_bright_inside_and_dark_outside() {
    let Some(tracer) = tracer() else { return };
    let asked = [0.02, 0.12]
        .map(|soft| [0.5, 1.0 - soft, 1.0, 1.0 + soft, 1.5].map(|at| [at, 0.5, soft, 0.0]));
    let wanted = [1.0, 1.0, 0.5, 0.0, 0.0];
    let body = "tells[id.x] = vec4<f32>(bars(ask.xy, ask.z));";
    let bright = told(&tracer, None, body, asked.as_flattened());
    for (at, (bright, wanted)) in bright.iter().zip(wanted.iter().cycle()).enumerate() {
        let near = (bright[0] - wanted).abs() < 1e-4;
        assert!(near, "place {at}: {bright:?}, not {wanted}");
    }
}

#[test]
fn a_ray_along_a_fibre_still_leaves_as_a_unit_ray() {
    let Some(tracer) = tracer() else { return };
    let mut asked = Vec::new();
    for along in [[0.3, -0.5, 0.8], [0.0, 0.0, -1.0], [-0.9, 0.1, 0.02]].map(unit) {
        let aside = unit(cross(along, [0.36, 0.48, 0.8]));
        for lean in [0.0, 1e-7, 3e-6, 1.5e-5, 1e-3, 0.03, 0.05, 1.0] {
            for way in [1.0, -1.0] {
                let [x, y, z] = unit(add(mul(along, way), mul(aside, lean)));
                asked.push([along[0], along[1], along[2], 0.0]);
                asked.push([x, y, z, 0.0]);
            }
        }
    }
    let axes = |which: u32| {
        let body = format!(
            "if id.x % 2u == 0u {{ tells[id.x] = vec4<f32>(facing(ask.xyz, asks[id.x + 1u].xyz)[{which}], 0.0); }}"
        );
        told(&tracer, None, &body, &asked)
    };
    let [along, y, z] = [0, 1, 2].map(axes);
    for (at, ((along, y), z)) in along.iter().zip(&y).zip(&z).enumerate().step_by(2) {
        let [along, y, z] = [along, y, z].map(|[x, y, z, _]| [*x, *y, *z]);
        let skew = [dot(along, y), dot(along, z), dot(y, z)];
        let long = [along, y, z].map(|axis| dot(axis, axis) - 1.0);
        let square = skew.iter().chain(&long).all(|off| off.abs() < 1e-5);
        assert!(
            square,
            "ray {:?}: skew {skew:?}, long {long:?}",
            asked[at + 1]
        );
    }
}

#[test]
fn a_ray_is_counted_each_time_the_tree_is_searched() {
    let Some(tracer) = tracer() else { return };
    let wool = crate::balls(200);
    let shapes = wool.each_ref().map(|wool| shape(&tracer, wool).unwrap());
    let scene = placed(&tracer, &shapes).unwrap();
    let [x, y, z, _] = BALLS[0];
    let from = |least| [x, y, z + 1.0, least];
    let first = &wool[0].points;
    let middle = mul(add(place(first[7]), place(first[8])), 0.5);
    let [dx, dy, dz] = unit(sub(middle, place(from(0.0))));
    let to = |most| [dx, dy, dz, most];
    let away = [0.0, 0.0, 1.0, 9.0];
    let asked = [
        [from(0.0), to(9.0)],
        [from(0.0), away],
        [from(9.0), to(8.0)],
    ];
    let count = |any: bool| {
        let body = format!(
            "if id.x % 2u == 0u {{
                let to = asks[id.x + 1u];
                var hit = Hit(0.0, 0u, vec3<f32>(0.0), 0u, 0u);
                let got = search(ask.xyz, to.xyz, ask.w, to.w, {any}, &hit);
                tells[id.x] = vec4<f32>(f32(got), f32(asked), 0.0, 0.0);
            }}"
        );
        let told = told(&tracer, Some(&scene), &body, asked.as_flattened());
        told.into_iter()
            .step_by(2)
            .map(|[got, rays, ..]| [got, rays])
    };
    let [nearest, any] = [false, true].map(|any| count(any).collect::<Vec<_>>());
    assert_eq!(nearest, [[1.0, 2.0], [0.0, 1.0], [0.0, 0.0]], "nearest");
    assert_eq!(any, [[1.0, 1.0], [0.0, 1.0], [0.0, 0.0]], "any");
}

#[test]
fn a_path_cut_short_by_chance_darkens_nothing() {
    let Some(tracer) = tracer() else { return };
    let paths: [[f32; 3]; 3] = [[0.5, 0.2, 0.1], [0.05, 0.1, 0.25], [3.0, 1.0, 2.0]];
    let chances = (0..1000_u16).map(|n| (f32::from(n) + 0.5) / 1000.0);
    let chances: Vec<f32> = chances.collect();
    for [r, g, b] in paths {
        let asked: Vec<_> = chances.iter().map(|chance| [r, g, b, *chance]).collect();
        for light in ["share", "gleam"] {
            let body = format!(
                "var share = ask.xyz;
                var gleam = 0.5 * ask.xyz;
                let on = spared(ask.w, &share, &gleam);
                tells[id.x] = vec4<f32>(select(vec3<f32>(0.0), {light}, on), 0.0);"
            );
            let left = told(&tracer, None, &body, &asked);
            let sum = left.into_iter().map(place).fold([0.0; 3], add);
            let before = if light == "share" { 1.0 } else { 0.5 };
            for (mean, whole) in mul(sum, 1e-3).into_iter().zip([r, g, b]) {
                let kept = mean / (whole * before);
                assert!((kept - 1.0).abs() < 1e-3, "{light} {whole}: {kept} is left");
            }
        }
    }
}

#[test]
fn memory_in_use_is_told_apart_from_memory_reserved() {
    let report = wgpu::AllocatorReport {
        allocations: Vec::new(),
        blocks: Vec::new(),
        total_allocated_bytes: 270_000_000,
        total_reserved_bytes: 512_000_000,
    };
    let line = "270 MB in use on the GPU, of 512 MB reserved";
    assert_eq!(memory(&report), line);
}

#[test]
fn grain_is_told_only_where_it_can_be_measured() {
    let film = floats(&[[1.0, 1.0, 1.0, 1.0], [3.0, 3.0, 3.0, 5.0]]);
    let grain = |film: &[u8], samples| developed(film, 2, samples).unwrap().grain;
    assert_eq!(grain(&film, 1), None);
    assert_eq!(grain(&floats(&[[0.0_f32; 4]; 2]), 4), None);
    let measured = grain(&film, 2).unwrap();
    assert!((measured - 0.5).abs() < 1e-6, "{measured}");
}

#[test]
fn the_most_samples_still_add_up() {
    const RAYS_A_BOUNCE: u32 = 4;
    let shader = include_str!("../film.wgsl");
    let bounces = shader.split_once("const BOUNCES: u32 = ").unwrap().1;
    let bounces: u32 = bounces.split_once("u;").unwrap().0.parse().unwrap();
    let rays = MOST_SAMPLES.checked_mul(bounces * RAYS_A_BOUNCE);
    assert!(rays.is_some(), "a pixel's rays do not fit a u32");
    for light in [1e-3_f32, 0.1, 0.7, 1.0 / 3.0, 59.9] {
        let sum = (0..MOST_SAMPLES).fold(0.0, |sum, _| sum + light);
        let kept = f64::from(sum) / (f64::from(light) * f64::from(MOST_SAMPLES));
        assert!((kept - 1.0).abs() < 1.0 / 256.0, "{light}: {kept} is left");
    }
}
