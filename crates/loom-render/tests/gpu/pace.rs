use crate::ahead::Render;
use crate::effects::look;
use crate::stage::{self, SIZE, eye};
use crate::water::{over_the_water, pond};
use loom_render::recipe::{FullscreenPass, Recipe, Shared, wgsl};
use loom_render::{
    Attach, Gpu, Look, Module as _, Pace, Rate, SHARES, SmoothEdges, Vec3, WaterReflections,
};

const SETTLED: u32 = 24;
const PIXEL: f32 = 0.037;
const HUD: &str = "
@vertex fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    if at.x >= 64.0 || at.y >= 16.0 { discard; }
    return vec4<f32>(vec3<f32>(f32((u32(at.x) + u32(at.y)) & 1u)), 1.0);
}";

fn off(a: &[u8], b: &[u8]) -> f64 {
    let [by, of] = [stage::total_apart(a, b), a.len().try_into().unwrap()];
    f64::from(u32::try_from(by).unwrap()) / f64::from(u32::try_from(of).unwrap())
}

fn first_pictures(look: Look, shares: &[f32], forgets: bool) {
    let Some(pond) = pond() else { return };
    let scene = pond.scene(over_the_water(), look, true);
    let mut gpu = pond.gpu;
    (gpu.modules.exposure.min, gpu.modules.exposure.max) = (1.0 / 64.0, 64.0);
    let mut before = stage::after(&mut gpu, &scene, SETTLED);
    for share in shares {
        gpu.render_scale(*share);
        if forgets {
            gpu.resize(SIZE);
        }
        let first = stage::shot(&mut gpu, &scene);
        let settled = stage::after(&mut gpu, &scene, SETTLED);
        let [from, to_come] = [&before, &settled].map(|other| off(other, &first));
        let [now, then] = [&first, &before].map(|image| off(image, &vec![0; image.len()]));
        let brighter = (now - then).abs();
        let told = format!("{share}: {from} from before, {to_come} to come, {brighter} brighter");
        let between = from < 0.6 && to_come < 0.3 && brighter < 0.15;
        assert!(if forgets { to_come > 0.4 } else { between }, "{told}");
        before = settled;
    }
}

#[test]
fn a_new_share_does_not_flash() {
    first_pictures(Look::default(), &[0.85, 0.7, 0.85, 1.0], false);
    first_pictures(look::whole(), &[0.85, 0.7, 0.85], false);
}

#[test]
fn a_new_share_keeps_the_smoothing_and_the_mirror_of_the_frames_before() {
    let edges = stage::look(|look| look.edges = Some(SmoothEdges::default()));
    let mirror = stage::look(|look| look.reflections = Some(WaterReflections::default()));
    for look in [edges, mirror] {
        first_pictures(look, &[0.85, 0.7], false);
        first_pictures(look, &[0.85], true);
    }
}

#[test]
fn a_new_share_does_not_flash_while_the_eye_moves() {
    let Some(mut pond) = pond() else { return };
    let (mut last, mut apart) = (Vec::new(), Vec::new());
    for frame in 0..30_u8 {
        if frame == 20 {
            pond.gpu.render_scale(0.85);
        }
        let at = Vec3::X * f32::from(frame) * PIXEL;
        let eye = eye(at + Vec3::new(0.0, 3.0, 8.0), at, SIZE);
        let scene = pond.scene(eye, look::whole(), true);
        let image = stage::shot(&mut pond.gpu, &scene);
        apart.push(off(&last, &image));
        last = image;
    }
    let [usual, most] =
        [10..20, 20..30].map(|part| apart[part].iter().copied().fold(0.0, f64::max));
    assert!(most < usual * 1.3, "{apart:?}");
}

#[test]
fn a_hud_drawn_after_the_tone_is_the_same_at_every_share() {
    let Some(pond) = pond() else { return };
    let scene = pond.scene(over_the_water(), Look::default(), true);
    let mut gpu = pond.gpu;
    let output = gpu.output();
    let recipe = Recipe::fullscreen("hud", wgsl("hud", &[HUD]), gpu.format(output));
    let mut hud = FullscreenPass::new(&gpu, &[], Shared::Nothing, recipe);
    let mut shot = |share: f32| {
        gpu.render_scale(share);
        let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
        gpu.modules.record(&mut frame);
        hud.record(&mut frame, Attach::keep(output), &[]);
        frame.submit_ahead().unwrap();
        gpu.pixels().unwrap()
    };
    for share in SHARES.into_iter().chain([0.85, 1.0]) {
        let image = shot(share);
        for (y, x) in (0..16).flat_map(|y| (0..64).map(move |x| (y, x))) {
            let want = [if (x + y) % 2 == 1 { 255 } else { 0 }; 3];
            assert_eq!(stage::at(&image, x, y), want, "{x}, {y} at {share}");
        }
    }
}

#[test]
fn a_kept_pace_knows_the_real_cost_of_each_frame_and_draws_the_same_picture() {
    let Some(pond) = pond() else { return };
    let scene = pond.scene(over_the_water(), Look::default(), true);
    let mut gpu = pond.gpu;
    let plain = stage::after(&mut gpu, &scene, 3);
    assert!(gpu.cost().is_none() && gpu.pace().is_none());
    gpu.keep_pace(Some(Pace::new(Rate::Thirty, 1.0)));
    let ways: [(bool, Render); 2] = [(false, Gpu::render_ahead), (true, Gpu::render)];
    for (in_turn, render) in ways {
        let mut known = 0;
        for _ in 0..150 {
            render(&mut gpu, &scene).unwrap();
            known += u32::from(gpu.cost().is_some_and(|cost| cost.gpu_ms > Some(0.0)));
        }
        assert!(known >= 140, "{known} of 150");
        let cost = gpu.cost().unwrap();
        assert_eq!(cost.in_turn, in_turn);
        let all = [Some(cost.cpu_ms), cost.gpu_ms, Some(cost.lasted_ms)];
        assert!(all.iter().all(|ms| *ms > Some(0.0)), "{cost:?}");
    }
    stage::assert_alike(&gpu.pixels().unwrap(), &plain, "with a pace");
    gpu.keep_pace(None);
    stage::assert_alike(&stage::shot(&mut gpu, &scene), &plain, "without again");
}
