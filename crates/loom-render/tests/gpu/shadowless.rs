use crate::effects::{Set, set};
use crate::modules::{DEFAULT_LIST, ran, recorded};
use crate::stage::{self, SIZE, once, sum};
use loom_render::recipe::{Casters, DEPTH, Recipe, pipeline, wgsl};
use loom_render::{
    Attach, Gpu, Instance, LampShadows, MaterialId, MeshId, Scene, TargetSpec, Vec3,
};

type Put = fn(&mut Scene, MeshId, MaterialId, &[Instance]);

const PUTS: [Put; 2] = [Scene::draw, Scene::draw_shadowless];

fn ball_over_floor(set: &Set, sun: f32, put: Put) -> Scene {
    let mut scene = set.ground(sun);
    put(&mut scene, set.ball, set.grey, &once(Vec3::Y));
    scene
}

fn lamp(scene: &mut Scene) {
    scene.point_light(stage::lamp(Vec3::new(-2.5, 2.0, 0.0), [12.0; 3], 12.0));
    scene.lamp_shadows(LampShadows::default());
}

fn draws(gpu: &Gpu, pass: &str) -> u32 {
    let own = gpu.recorded().iter().filter(|line| line.pass == pass);
    own.map(|line| line.draws).sum()
}

#[test]
fn a_shadowless_draw_is_in_the_eyes_passes_and_in_no_shadow_pass() {
    let mut set = Set::of(Gpu::recording(SIZE).unwrap());
    let nothing: Put = |_, _, _, _| {};
    let [casting, shadowless, bare] = [PUTS[0], PUTS[1], nothing].map(|put| {
        let mut scene = ball_over_floor(&set, 3.0, put);
        lamp(&mut scene);
        set.gpu.render(&scene).unwrap();
        ["prepass", "lit", "shadow", "lamps"].map(|pass| draws(&set.gpu, pass))
    });
    assert_eq!(casting[..2], [2, 2]);
    assert_eq!(shadowless[..2], [2, 2]);
    assert_eq!(shadowless[2..], bare[2..], "only the floor casts");
    assert!(casting[2] > bare[2] && casting[3] > bare[3], "{casting:?}");
}

#[test]
fn a_shadowless_draw_leaves_the_list_of_passes_as_it_was() {
    let (mut gpu, mut scene) = recorded();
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
    let set = Set::of(Gpu::recording(SIZE).unwrap());
    let scene = ball_over_floor(&set, 3.0, Scene::draw_shadowless);
    let mut gpu = set.gpu;
    let casters = Casters::new(gpu.device.wgpu(), "own", 1);
    let own = TargetSpec::fixed("own", DEPTH, (64, 64), 1);
    let map = gpu.device.target(own);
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
    let Some(mut set) = set() else { return };
    for (sun, behind) in [(3.0, 1.2), (0.0, 2.2)] {
        let [casting, shadowless] = PUTS.map(|put| {
            let mut scene = ball_over_floor(&set, sun, put);
            if sun == 0.0 {
                lamp(&mut scene);
            }
            sum(set.shot(&scene)(Vec3::X * behind))
        });
        stage::assert_brighter(shadowless, casting, 40, &format!("no caster, sun {sun}"));
    }
}
