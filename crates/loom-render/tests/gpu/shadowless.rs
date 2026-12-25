use crate::modules::{DEFAULT_LIST, SIZE, ran, two_draws};
use crate::stage::{self, once, sum};
use loom_render::recipe::{Casters, DEPTH, Recipe, pipeline, wgsl};
use loom_render::{
    Attach, Gpu, Instance, LampShadows, Light, MaterialId, MeshId, PointLight, Scene, TargetSpec,
    Vec3,
};

type Put = fn(&mut Scene, MeshId, MaterialId, &[Instance]);

const PUTS: [Put; 2] = [Scene::draw, Scene::draw_shadowless];
const ABOVE: Vec3 = Vec3::new(0.0, 7.0, 7.0);

fn ball_over_floor(gpu: &mut Gpu, sun: f32, put: Put) -> Scene {
    let [floor, ball] = stage::meshes(gpu);
    let grey = stage::felt(gpu, [0.5; 3], 0.0, 0.0);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.0),
        colour: [sun; 3],
    };
    let eye = stage::eye(ABOVE, Vec3::ZERO, SIZE);
    let mut scene = Scene::new(eye, light, [0.1; 3], [0.2; 3]);
    scene.draw(floor, grey, &once(Vec3::ZERO));
    put(&mut scene, ball, grey, &once(Vec3::Y));
    scene
}

fn lamp(scene: &mut Scene) {
    scene.point_light(PointLight {
        position: Vec3::new(-2.5, 2.0, 0.0),
        colour: [12.0; 3],
        radius: 12.0,
    });
    scene.lamp_shadows(LampShadows::default());
}

fn draws(gpu: &Gpu, pass: &str) -> u32 {
    let own = gpu.recorded().iter().filter(|line| line.pass == pass);
    own.map(|line| line.draws).sum()
}

#[test]
fn a_shadowless_draw_is_in_the_eyes_passes_and_in_no_shadow_pass() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let nothing: Put = |_, _, _, _| {};
    let [casting, shadowless, bare] = [PUTS[0], PUTS[1], nothing].map(|put| {
        let mut scene = ball_over_floor(&mut gpu, 3.0, put);
        lamp(&mut scene);
        gpu.render(&scene).unwrap();
        ["prepass", "lit", "shadow", "lamps"].map(|pass| draws(&gpu, pass))
    });
    assert_eq!(casting[..2], [2, 2]);
    assert_eq!(shadowless[..2], [2, 2]);
    assert_eq!(shadowless[2..], bare[2..], "only the floor casts");
    assert!(casting[2] > bare[2] && casting[3] > bare[3], "{casting:?}");
}

#[test]
fn a_shadowless_draw_leaves_the_list_of_passes_as_it_was() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    let [_, ball] = stage::meshes(&mut gpu);
    let grey = stage::felt(&mut gpu, [0.5; 3], 0.0, 0.0);
    scene.draw_shadowless(ball, grey, &once(Vec3::ZERO));
    gpu.render(&scene).unwrap();
    let mut want = DEFAULT_LIST;
    for line in &mut want {
        line.3 += u32::from(["prepass", "lit"].contains(&line.0));
    }
    assert_eq!(ran(&gpu.device), want);
}

#[test]
fn a_modules_own_shadow_map_leaves_it_out_and_a_second_eye_does_not() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = ball_over_floor(&mut gpu, 3.0, Scene::draw_shadowless);
    let casters = Casters::new(gpu.device.wgpu(), "own", 1);
    let map = gpu
        .device
        .target(TargetSpec::fixed("own", DEPTH, (64, 64), 1));
    let output = gpu.device.output();
    let shader = "@vertex fn vs_main() -> @builtin(position) vec4<f32> { return vec4<f32>(0.0); }
        @fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(0.0); }";
    let recipe = Recipe::fullscreen("eye", wgsl("eye", &[shader]), gpu.device.format(output));
    let seen = pipeline(gpu.device.wgpu(), recipe);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    let matrix = frame.scene().view_proj;
    casters.record(&mut frame, map, [(matrix, None)]);
    frame.submit().unwrap();
    assert_eq!(draws(&gpu, "own"), 1);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    let mut pass = frame.pass("eye", Some(Attach::clear(output)), None);
    pass.set_pipeline(&seen);
    pass.draw_through(matrix);
    drop(pass);
    frame.submit().unwrap();
    assert_eq!(draws(&gpu, "eye"), 2);
}

#[test]
fn a_shadowless_ball_darkens_no_floor_under_the_sun_or_a_lamp() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let eye = stage::eye(ABOVE, Vec3::ZERO, SIZE);
    for (sun, behind) in [(3.0, 1.2), (0.0, 2.2)] {
        let [casting, shadowless] = PUTS.map(|put| {
            let mut scene = ball_over_floor(&mut gpu, sun, put);
            if sun == 0.0 {
                lamp(&mut scene);
            }
            let image = stage::shot(&mut gpu, &scene);
            sum(stage::pixel(&image, SIZE, &eye, Vec3::X * behind))
        });
        assert!(
            casting + 40 < shadowless,
            "sun {sun}: {casting} behind a caster, {shadowless} behind none"
        );
    }
}
