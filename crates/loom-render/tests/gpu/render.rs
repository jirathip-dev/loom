use crate::stage::{self, assert_alike, felt, meshes, once, shot, sum};
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_render::{
    Atmosphere, Eye, Gpu, Instance, Light, Mat4, MaterialId, MeshId, PointLight, Scene, Vec3,
    Vertex,
};
use std::f32::consts::PI;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

const SIZE: (u32, u32) = (1920, 1080);
const SKY: [f32; 3] = [0.4, 0.6, 0.9];
const RADIUS: f32 = 1.0;
const EYE: Vec3 = Vec3::new(0.0, 1.0, 6.0);
const LEFT_BALL: Vec3 = Vec3::new(-1.3, 1.0, 0.0);
const RIGHT_BALL: Vec3 = Vec3::new(1.3, 1.0, 0.0);

fn gpu() -> Option<Gpu> {
    stage::gpu(SIZE)
}

fn eye() -> Eye {
    stage::eye(EYE, EYE.with_z(0.0), SIZE)
}

fn aimed(from: Vec3, to: Vec3, far: f32) -> Eye {
    Eye {
        view: look_at_mat4(from, to, Vec3::Y),
        proj: directx::perspective(PI / 4.0, 16.0 / 9.0, far / 1000.0, far),
    }
}

fn render(gpu: &mut Gpu, sheen: f32) -> Vec<u8> {
    let [ground, ball] = meshes(gpu);
    let cloth = felt(gpu, [0.6, 0.15, 0.1], sheen, 0.4);
    let floor = felt(gpu, [0.4, 0.4, 0.35], 0.0, 0.5);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(eye(), light, SKY, [0.1, 0.1, 0.12]);
    scene.draw(ball, cloth, &[LEFT_BALL, RIGHT_BALL].map(|at| once(at)[0]));
    scene.draw(ground, floor, &once(Vec3::ZERO));
    let stats = gpu.render(&scene).unwrap();
    assert_eq!((stats.draws, stats.triangles), (2, 2 * 48 * 96 * 2 + 2));
    gpu.pixels().unwrap()
}

fn seen_from(eye: Eye, image: &[u8], world: Vec3) -> u32 {
    sum(stage::pixel(image, SIZE, &eye, world))
}

fn brightness(image: &[u8], world: Vec3) -> u32 {
    seen_from(eye(), image, world)
}

fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 3] {
    stage::texel(image, SIZE, (x, y))
}

fn on_left_ball(normal: Vec3) -> Vec3 {
    LEFT_BALL + normal.normalize() * RADIUS
}

#[test]
fn the_sunward_side_is_brighter_than_the_far_side() {
    let Some(mut gpu) = gpu() else { return };
    let image = render(&mut gpu, 0.8);
    let sunward = brightness(&image, on_left_ball(Vec3::new(-0.6, 0.0, 0.8)));
    let far = brightness(&image, on_left_ball(Vec3::new(0.6, 0.0, 0.8)));
    assert!(sunward > far + 30, "sunward {sunward}, far {far}");
}

#[test]
fn an_awaited_image_is_the_one_waited_for() {
    let Some(mut gpu) = gpu() else { return };
    let waited = render(&mut gpu, 0.8);
    let mut reading = pin!(gpu.pixels_async());
    let mut context = Context::from_waker(Waker::noop());
    let awaited = loop {
        if let Poll::Ready(image) = reading.as_mut().poll(&mut context) {
            break image.unwrap();
        }
        std::thread::yield_now();
    };
    assert!(awaited == waited);
}

#[test]
fn sheen_brightens_the_rim_at_a_grazing_angle() {
    let Some(mut gpu) = gpu() else { return };
    let toward_eye = (EYE - LEFT_BALL).normalize();
    let side = toward_eye.cross(Vec3::Y).normalize();
    let rim = on_left_ball(side * 0.95 + toward_eye * 0.3);
    let plain = brightness(&render(&mut gpu, 0.0), rim);
    let sheen = brightness(&render(&mut gpu, 1.0), rim);
    assert!(sheen > plain + 30, "with sheen {sheen}, without {plain}");
}

#[test]
fn the_background_is_the_sky_colour() {
    let Some(mut gpu) = gpu() else { return };
    let image = render(&mut gpu, 0.8);
    let srgb = |linear: f32| {
        let encoded = if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        encoded * 255.0
    };
    for (x, y) in [(10, 10), (960, 20), (1900, 60)] {
        let got = pixel(&image, x, y);
        for (channel, linear) in SKY.iter().enumerate() {
            let diff = (f32::from(got[channel]) - srgb(*linear)).abs();
            assert!(diff <= 1.5, "({x}, {y}) is {got:?}, sky is {SKY:?}");
        }
    }
}

fn lone_ball(gpu: &mut Gpu, towards: Vec3, light: [f32; 3], with_ball: bool) -> Vec<u8> {
    let [ground, ball] = meshes(gpu);
    let felt = felt(gpu, [0.4, 0.4, 0.35], 0.0, 0.5);
    let mut scene = Scene::new(
        eye(),
        Light {
            towards,
            colour: light,
        },
        SKY,
        [1.0; 3],
    );
    scene.draw(ground, felt, &once(Vec3::ZERO));
    if with_ball {
        scene.draw(ball, felt, &once(Vec3::new(0.0, RADIUS, 0.0)));
    }
    shot(gpu, &scene)
}

#[test]
fn a_balls_shadow_falls_away_from_the_light_and_moves_with_it() {
    let Some(mut gpu) = gpu() else { return };
    let (left, right) = (Vec3::new(-1.6, 0.0, 0.0), Vec3::new(1.6, 0.0, 0.0));
    let from_left = lone_ball(&mut gpu, Vec3::new(-1.0, 1.0, 0.0), [3.0; 3], true);
    let from_right = lone_ball(&mut gpu, Vec3::new(1.0, 1.0, 0.0), [3.0; 3], true);
    let (lit, shaded) = (brightness(&from_left, left), brightness(&from_left, right));
    assert!(
        shaded + 60 < lit,
        "light from the left: left {lit}, right {shaded}"
    );
    let (lit, shaded) = (
        brightness(&from_right, right),
        brightness(&from_right, left),
    );
    assert!(
        shaded + 60 < lit,
        "light from the right: right {lit}, left {shaded}"
    );
}

#[test]
fn the_crease_under_a_ball_is_darker_with_ambient_occlusion() {
    let Some(mut gpu) = gpu() else { return };
    let crease = Vec3::new(0.0, 0.0, 0.3);
    let open = Vec3::new(3.0, 0.0, 2.0);
    let with = lone_ball(&mut gpu, Vec3::Y, [0.0; 3], true);
    let without = lone_ball(&mut gpu, Vec3::Y, [0.0; 3], false);
    let (occluded, bare) = (brightness(&with, crease), brightness(&without, crease));
    assert!(
        occluded + 30 < bare,
        "crease {occluded} with the ball, {bare} without"
    );
    let (near, far) = (brightness(&with, open), brightness(&without, open));
    assert!(
        near.abs_diff(far) <= 3,
        "open ground {near} with the ball, {far} without"
    );
}

fn render_twice(gpu: &mut Gpu, scene: &Scene, label: &str) -> Vec<u8> {
    let first = shot(gpu, scene);
    assert_alike(&first, &shot(gpu, scene), label);
    first
}

fn water_plane(alpha: u8) -> (Vec<Vertex>, Vec<u32>) {
    let corners = [(-12.0, -12.0), (12.0, -12.0), (12.0, 12.0), (-12.0, 12.0)];
    let vertices = corners
        .iter()
        .map(|&(x, z)| Vertex {
            at: [x, 0.0, z],
            normal: [0.0, 1.0, 0.0],
            uv: [x, z],
            colour: [255, 255, 255, alpha],
        })
        .collect();
    (vertices, vec![0, 3, 2, 0, 2, 1])
}

fn pbr_surface(
    gpu: &mut Gpu,
    colour: [f32; 3],
    metallic: f32,
    emissive: [f32; 3],
    texture: loom_render::TextureId,
    world_tiles: f32,
) -> MaterialId {
    gpu.surface(&loom_render::PbrSurface {
        colour,
        roughness: if metallic > 0.5 { 0.25 } else { 0.85 },
        metallic,
        emissive,
        texture,
        world_tiles,
        bump: 0.6,
        hemisphere: (metallic > 0.5).then_some(loom_render::Hemisphere {
            warm: [1.1, 1.0, 0.9],
            cool: [0.5, 0.6, 0.8],
        }),
    })
}

#[test]
fn pbr_surface_renders_metallic_emissive_and_triplanar_deterministically() {
    let Some(mut gpu) = gpu() else { return };
    let map = loom_procgen::height_normal_map(32, 0.12, 0.5, |u, v| {
        0.5 + 0.5 * (u * 4.0 * PI).sin() * (v * 4.0 * PI).cos()
    });
    let detail = gpu.texture(&map.rgba, map.size);
    let [ground, sphere] = meshes(&mut gpu);

    let metal = pbr_surface(&mut gpu, [0.8, 0.6, 0.25], 0.9, [0.0; 3], detail, 2.0);
    let emissive = pbr_surface(&mut gpu, [0.05; 3], 0.0, [2.5, 0.8, 0.2], detail, 0.0);
    let floor = pbr_surface(&mut gpu, [0.2; 3], 0.0, [0.0; 3], detail, 1.0);

    let mut scene = Scene::new(
        eye(),
        Light {
            towards: Vec3::new(-1.0, 1.0, 0.3),
            colour: [0.0; 3],
        },
        [0.02; 3],
        [0.04; 3],
    );
    scene.draw(sphere, metal, &once(LEFT_BALL));
    scene.draw(sphere, emissive, &once(RIGHT_BALL));
    scene.draw(ground, floor, &once(Vec3::ZERO));

    let frame = render_twice(&mut gpu, &scene, "PBR surface scene");
    let glow = brightness(&frame, RIGHT_BALL + Vec3::Z * RADIUS);
    let dim = brightness(&frame, LEFT_BALL + Vec3::Z * RADIUS);
    assert!(
        glow > dim + 150,
        "emissive sphere {glow} should outshine unlit metal {dim}"
    );
}

fn matte_floor_scene(ground: MeshId, matte: MaterialId) -> Scene {
    let mut scene = Scene::new(
        eye(),
        Light {
            towards: Vec3::Y,
            colour: [0.0; 3],
        },
        [0.02; 3],
        [0.02; 3],
    );
    scene.draw(ground, matte, &once(Vec3::ZERO));
    scene
}

fn lamp(position: Vec3, colour: [f32; 3], radius: f32) -> PointLight {
    PointLight {
        position,
        colour,
        radius,
    }
}

#[test]
fn point_lights_illuminate_nearby_surfaces_and_cap_deterministically() {
    let Some(mut gpu) = gpu() else { return };
    let [ground, _] = meshes(&mut gpu);
    let matte = felt(&mut gpu, [0.6; 3], 0.0, 0.0);
    let dark = shot(&mut gpu, &matte_floor_scene(ground, matte));

    let mut nan_pos_scene = matte_floor_scene(ground, matte);
    nan_pos_scene.point_light(lamp(Vec3::new(f32::NAN, 1.0, 0.0), [20.0; 3], 5.0));
    assert_alike(
        &shot(&mut gpu, &nan_pos_scene),
        &dark,
        "point light with NaN position must be rejected instead of lighting the origin",
    );

    let mut lit_scene = matte_floor_scene(ground, matte);
    lit_scene.point_light(lamp(Vec3::new(-1.5, 0.8, 0.0), [8.0, 6.0, 3.0], 5.0));
    for i in 0..20 {
        let dist = 40.0 + f32::from(u16::try_from(i).unwrap()) * 5.0;
        lit_scene.point_light(lamp(Vec3::new(dist, 2.0, -dist), [1.0; 3], 3.0));
    }
    lit_scene.point_light(lamp(
        Vec3::new(f32::NAN, 1.0, 0.0),
        [f32::INFINITY, -1.0, 0.0],
        f32::NAN,
    ));
    let lit = render_twice(&mut gpu, &lit_scene, "point light render");

    let lit_near = brightness(&lit, Vec3::new(-1.5, 0.0, 0.0));
    let dark_near = brightness(&dark, Vec3::new(-1.5, 0.0, 0.0));
    let lit_far = brightness(&lit, Vec3::new(4.5, 0.0, 0.0));
    assert!(
        lit_near > dark_near + 80,
        "point light should brighten nearby floor: lit {lit_near}, dark {dark_near}"
    );
    assert!(
        lit_near > lit_far + 60,
        "point light should attenuate with distance: near {lit_near}, far {lit_far}"
    );
}

fn wide_atmosphere_eye() -> Eye {
    Eye {
        view: look_at_mat4(
            Vec3::new(0.0, 2.0, 12.0),
            Vec3::new(0.0, 8.0, -30.0),
            Vec3::Y,
        ),
        proj: directx::perspective(PI / 3.0, 16.0 / 9.0, 0.1, 200.0),
    }
}

fn atmosphere_scene(ground: MeshId, floor: MaterialId, atmo: Atmosphere, time: f32) -> Scene {
    let light = Light {
        towards: Vec3::new(0.1, 0.35, -0.9).normalize(),
        colour: [3.0, 2.8, 2.5],
    };
    let mut scene = Scene::new(wide_atmosphere_eye(), light, [0.18, 0.38, 0.72], [0.15; 3])
        .with_atmosphere(atmo)
        .with_time(time);
    scene.draw(
        ground,
        floor,
        &[Instance::new(
            Mat4::from_translation(Vec3::new(0.0, -1.0, -70.0))
                * Mat4::from_scale(Vec3::splat(6.0)),
            [1.0; 4],
        )],
    );
    scene
}

fn atmosphere_floor(gpu: &mut Gpu) -> (MeshId, MaterialId) {
    (meshes(gpu)[0], felt(gpu, [0.15, 0.18, 0.12], 0.0, 0.0))
}

#[test]
fn atmosphere_renders_horizon_haze_and_sky_gradient() {
    let Some(mut gpu) = gpu() else { return };
    let (ground, floor) = atmosphere_floor(&mut gpu);
    let clear = render_twice(
        &mut gpu,
        &atmosphere_scene(ground, floor, Atmosphere::clear_day(), 0.0),
        "fixed-time atmosphere",
    );
    let flat = shot(
        &mut gpu,
        &atmosphere_scene(ground, floor, Atmosphere::none(), 0.0),
    );
    assert_ne!(
        pixel(&clear, 960, 120),
        pixel(&flat, 960, 120),
        "atmosphere sky should differ from flat sky"
    );
    let (gx, gy) = stage::place(SIZE, &wide_atmosphere_eye(), Vec3::new(0.0, -1.0, -70.0));
    let (hazed_ground, bare_ground) = (pixel(&clear, gx, gy)[2], pixel(&flat, gx, gy)[2]);
    assert!(
        hazed_ground > bare_ground + 8,
        "distant ground should pick up horizon haze: hazed blue {hazed_ground}, bare {bare_ground}"
    );
}

fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

fn total_abs_diff(a: &[u8], b: &[u8]) -> u64 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum()
}

#[test]
fn atmosphere_drifts_clouds_with_time_and_handles_faint_cover() {
    let Some(mut gpu) = gpu() else { return };
    let (ground, floor) = atmosphere_floor(&mut gpu);
    let clouds = |cloud_cover| Atmosphere {
        cloud_cover,
        ..Atmosphere::clear_day()
    };
    let overcast = clouds(0.75);
    let early_clouds = render_twice(
        &mut gpu,
        &atmosphere_scene(ground, floor, overcast, 0.0),
        "fixed-time overcast sky",
    );
    let later_clouds = shot(&mut gpu, &atmosphere_scene(ground, floor, overcast, 50.0));
    let drifted = early_clouds
        .iter()
        .zip(&later_clouds)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        drifted > 5_000,
        "advancing time should drift clouds across the sky ({drifted} bytes changed)"
    );

    assert_alike(
        &shot(&mut gpu, &atmosphere_scene(ground, floor, overcast, 4096.0)),
        &early_clouds,
        "clouds at t=4096 s must match t=0 s",
    );
    let before_wrap = shot(
        &mut gpu,
        &atmosphere_scene(ground, floor, overcast, 4096.0 - 1.0 / 60.0),
    );
    let wrap_jump = max_channel_diff(&before_wrap, &early_clouds);
    assert!(
        wrap_jump <= 2,
        "clouds must wrap seamlessly at 4096 s without popping (max channel diff {wrap_jump})"
    );

    let faint = atmosphere_scene(ground, floor, clouds(0.05), 5.0);
    assert_eq!(shot(&mut gpu, &faint).len(), 1920 * 1080 * 4);
}

fn assert_water_wraps_smoothly(gpu: &mut Gpu, draw_water: impl Fn(f32) -> Scene, first: &[u8]) {
    assert_alike(
        &shot(gpu, &draw_water(4096.0)),
        first,
        "water at t=4096 s must match t=0 s",
    );
    let dt = 1.0 / 60.0;
    let after_step = shot(gpu, &draw_water(dt));
    let before_wrap = shot(gpu, &draw_water(4096.0 - dt));
    let step_diff = total_abs_diff(first, &after_step);
    let wrap_diff = total_abs_diff(&before_wrap, first);
    assert!(
        wrap_diff <= step_diff + step_diff / 4 + 1_000,
        "water must wrap seamlessly at 4096 s: wrap total diff {wrap_diff} vs 1-frame step {step_diff}"
    );
}

#[test]
fn water_animates_with_time_and_matches_at_fixed_time() {
    let Some(mut gpu) = gpu() else { return };
    let (sv, si) = water_plane(255);
    let shore_mesh = gpu.mesh(&sv, &si);
    let (mv, mi) = water_plane(128);
    let mid_mesh = gpu.mesh(&mv, &mi);
    let (dv, di) = water_plane(0);
    let deep_mesh = gpu.mesh(&dv, &di);
    let water = gpu.water(&loom_render::Water::default());
    let light = Light {
        towards: Vec3::new(-0.4, 0.7, -0.6).normalize(),
        colour: [3.0; 3],
    };
    let view = stage::eye(Vec3::new(0.0, 4.0, 9.0), Vec3::ZERO, SIZE);
    let draw_water = |mesh, time| {
        let mut s = Scene::new(view, light, SKY, [0.2; 3])
            .with_atmosphere(Atmosphere::clear_day())
            .with_time(time);
        s.draw(mesh, water, &once(Vec3::ZERO));
        s
    };

    let first = render_twice(&mut gpu, &draw_water(mid_mesh, 0.0), "fixed-time water");
    let moved = shot(&mut gpu, &draw_water(mid_mesh, 2.5));
    let changed = first.iter().zip(&moved).filter(|(a, b)| a != b).count();
    assert!(
        changed > 10_000,
        "advancing time should animate water ripples ({changed} bytes changed)"
    );
    assert_water_wraps_smoothly(&mut gpu, |t| draw_water(mid_mesh, t), &first);

    let shore_img = shot(&mut gpu, &draw_water(shore_mesh, 0.0));
    let deep_img = shot(&mut gpu, &draw_water(deep_mesh, 0.0));
    let (shore_px, mid_px, deep_px) = {
        let mid = |img| sum(pixel(img, 960, 540));
        (mid(&shore_img), mid(&first), mid(&deep_img))
    };
    assert!(
        shore_px > mid_px + 20 && mid_px > deep_px + 10,
        "water alpha bands should brighten from deep ({deep_px}) to shallow ({mid_px}) to shoreline foam ({shore_px})"
    );
}

fn shadow_stage(gpu: &mut Gpu) -> (MeshId, MeshId, MaterialId) {
    let [ground, sphere] = meshes(gpu);
    (ground, sphere, felt(gpu, [0.5; 3], 0.0, 0.0))
}

#[test]
fn high_altitude_eye_keeps_shadows_across_far_cascades() {
    let Some(mut gpu) = gpu() else { return };
    let (ground, sphere, felt) = shadow_stage(&mut gpu);
    let far_eye = aimed(Vec3::new(0.0, 110.0, 110.0), Vec3::ZERO, 400.0);
    let mut scene = Scene::new(
        far_eye,
        Light {
            towards: Vec3::new(-1.0, 1.0, 0.0).normalize(),
            colour: [3.0; 3],
        },
        SKY,
        [0.4; 3],
    )
    .with_shadow_range(320.0);
    scene.draw(
        ground,
        felt,
        &[Instance::new(Mat4::from_scale(Vec3::splat(10.0)), [1.0; 4])],
    );
    scene.draw(
        sphere,
        felt,
        &[Instance::new(
            Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0)) * Mat4::from_scale(Vec3::splat(10.0)),
            [1.0; 4],
        )],
    );
    let frame = render_twice(&mut gpu, &scene, "far shadow-range render");
    let (lit, shaded) = (
        seen_from(far_eye, &frame, Vec3::new(-16.0, 0.0, 0.0)),
        seen_from(far_eye, &frame, Vec3::new(16.0, 0.0, 0.0)),
    );
    assert!(
        shaded + 30 < lit,
        "caller shadow_range(320) should shadow geometry past 120 m: lit {lit}, shaded {shaded}"
    );
}

#[test]
fn wide_shadow_range_scales_bias_and_keeps_far_shadows_clean() {
    let Some(mut gpu) = gpu() else { return };
    let (ground, sphere, felt) = shadow_stage(&mut gpu);
    let wide_eye = aimed(Vec3::new(0.0, 350.0, 550.0), Vec3::ZERO, 2_000.0);
    let mut wide_scene = Scene::new(
        wide_eye,
        Light {
            towards: Vec3::new(-1.0, 0.4, 0.0).normalize(),
            colour: [3.0; 3],
        },
        SKY,
        [0.05; 3],
    )
    .with_shadow_range(1_200.0);
    wide_scene.draw(
        ground,
        felt,
        &[Instance::new(Mat4::from_scale(Vec3::splat(40.0)), [1.0; 4])],
    );
    wide_scene.draw(
        sphere,
        felt,
        &[Instance::new(
            Mat4::from_translation(Vec3::new(0.0, 25.0, 0.0)) * Mat4::from_scale(Vec3::splat(25.0)),
            [1.0; 4],
        )],
    );
    let wide = render_twice(&mut gpu, &wide_scene, "wide shadow-range render");
    let (lx, ly) = stage::place(SIZE, &wide_eye, Vec3::new(-60.0, 0.0, 0.0));
    let mut lit_min = u32::MAX;
    let mut lit_max = 0u32;
    for dy in 0..9 {
        for dx in 0..9 {
            let at = sum(pixel(&wide, lx + dx - 4, ly + dy - 4));
            (lit_min, lit_max) = (lit_min.min(at), lit_max.max(at));
        }
    }
    let wide_shaded = seen_from(wide_eye, &wide, Vec3::new(65.0, 0.0, 0.0));
    assert!(
        lit_max - lit_min <= 12,
        "large shadow_range(1200) sunlit ground should stay free of self-shadow acne: spread {lit_min}..={lit_max}"
    );
    assert!(
        wide_shaded + 25 < lit_min,
        "large shadow_range(1200) should still cast far shadows: lit {lit_min}, shaded {wide_shaded}"
    );
}

#[test]
fn raised_terrain_keeps_near_cascade_shadows() {
    let Some(mut gpu) = gpu() else { return };
    let (ground, sphere, felt) = shadow_stage(&mut gpu);
    let y = 100.0;
    let raised_eye = stage::eye(EYE + Vec3::Y * y, Vec3::Y * (y + 1.0), SIZE);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.0),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(raised_eye, light, SKY, [1.0; 3]);
    scene.draw(ground, felt, &once(Vec3::new(0.0, y, 0.0)));
    scene.draw(sphere, felt, &once(Vec3::new(0.0, y + RADIUS, 0.0)));

    let frame = render_twice(&mut gpu, &scene, "raised terrain render");
    let sample = |x| seen_from(raised_eye, &frame, Vec3::new(x, y, 0.0));
    let (lit, shaded) = (sample(-1.6), sample(1.6));
    assert!(
        shaded + 60 < lit,
        "raised terrain at y={y} should keep crisp near shadows: lit {lit}, shaded {shaded}"
    );
}
