use crate::stage::{self, assert_alike, ball, eye, pixel, plane, sum};
use loom_render::recipe::HDR;
use loom_render::{
    Cutaway, DefaultModules, Gpu, Instance, Light, Mat4, Material, MaterialId, MeshId, Module as _,
    PbrSurface, Scene, Stylised, TargetSpec, Vec2, Vec3, Visibility,
};

const SIZE: (u32, u32) = (320, 180);
const FROM: Vec3 = Vec3::new(0.0, 2.0, 6.0);
const FAR: Vec3 = Vec3::new(0.0, 0.5, -8.5);
const BALL: u32 = 48 * 96 * 2;

fn matte(gpu: &mut Gpu) -> MaterialId {
    let fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    gpu.material(&Material {
        colour: [0.7, 0.6, 0.5],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.5,
        fibre,
        stylised: Stylised::default(),
    })
}

fn made(gpu: &mut Gpu) -> (MeshId, MeshId, MaterialId) {
    let [(ball, balls), (ground, floors)] = [ball(0.5), plane()];
    let matte = matte(gpu);
    (gpu.mesh(&ball, &balls), gpu.mesh(&ground, &floors), matte)
}

fn stage(gpu: &mut Gpu, towards: Vec3, balls: &[Vec3]) -> Scene {
    let made = made(gpu);
    placed(made, (FROM, Vec3::ZERO), towards, balls)
}

fn placed(
    (ball, ground, matte): (MeshId, MeshId, MaterialId),
    (from, at): (Vec3, Vec3),
    towards: Vec3,
    balls: &[Vec3],
) -> Scene {
    let sun = Light {
        towards,
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(eye(from, at, SIZE), sun, [0.4, 0.6, 0.9], [0.1; 3]);
    let at = |place: &Vec3| Instance::new(Mat4::from_translation(*place), [1.0; 4]);
    scene.draw(ground, matte, &[at(&Vec3::ZERO)]);
    scene.draw(ball, matte, &balls.iter().map(at).collect::<Vec<_>>());
    scene
}

fn triangles(gpu: &Gpu, pass: &str) -> Vec<u32> {
    let own = gpu.recorded().iter().filter(|line| line.pass == pass);
    own.map(|line| line.triangles).collect()
}

fn recorded(towards: Vec3, balls: &[Vec3]) -> Gpu {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = stage(&mut gpu, towards, balls);
    gpu.render(&scene).unwrap();
    gpu
}

#[test]
fn only_what_the_eye_sees_is_drawn() {
    let behind = Vec3::new(0.0, 0.5, 20.0);
    let gpu = recorded(Vec3::Y, &[Vec3::Y * 0.5, behind]);
    for pass in ["prepass", "lit"] {
        assert_eq!(triangles(&gpu, pass), [2 + BALL], "{pass}");
    }
}

#[test]
fn a_caster_near_the_eye_is_drawn_into_one_cascade() {
    let gpu = recorded(Vec3::Y, &[Vec3::new(0.0, 0.5, 2.0)]);
    let balls: Vec<u32> = triangles(&gpu, "shadow").iter().map(|n| n / BALL).collect();
    assert_eq!(balls, [1, 0, 0]);
}

#[test]
fn a_caster_whose_shadow_falls_out_of_sight_is_not_drawn() {
    let behind = [Vec3::new(0.0, 2.0, 9.0)];
    let cast = |towards| {
        let gpu = recorded(towards, &behind);
        triangles(&gpu, "shadow").iter().any(|n| *n >= BALL)
    };
    assert!(
        !cast(Vec3::new(0.0, 0.3, -1.0)),
        "the light sends it away from the view"
    );
    assert!(
        cast(Vec3::new(0.0, 0.3, 1.0)),
        "the light sends it into the view"
    );
}

#[test]
fn a_ball_above_the_view_still_shades_the_ground_in_it() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let (ball, ground, matte) = made(&mut gpu);
    let texture = gpu.texture(&[255; 4], (1, 1));
    let surface = gpu.surface(&PbrSurface {
        colour: [0.7, 0.6, 0.5],
        roughness: 0.9,
        metallic: 0.0,
        emissive: [0.0; 3],
        texture,
        world_tiles: 0.0,
        bump: 0.0,
        hemisphere: None,
    });
    let mut shade = |towards: Vec3, material, balls: &[Vec3]| {
        let made = (ball, ground, material);
        let scene = placed(made, (FROM, Vec3::ZERO), towards, balls);
        gpu.render(&scene).unwrap();
        let view = eye(FROM, Vec3::ZERO, SIZE);
        sum(pixel(&gpu.pixels().unwrap(), SIZE, &view, Vec3::ZERO))
    };
    let above = Vec3::Y * 12.0;
    let cases = [(Vec3::Y, matte), (Vec3::Y, surface), (Vec3::ZERO, surface)];
    for (towards, material) in cases {
        let [bare, shaded] = [&[][..], &[above]].map(|balls| shade(towards, material, balls));
        assert!(
            shaded * 2 < bare,
            "sun {towards}: bare {bare}, shaded {shaded}"
        );
    }
}

#[test]
fn a_fixed_exposure_is_measured_only_until_it_is_reached() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = stage(&mut gpu, Vec3::Y, &[]);
    let passes = |gpu: &mut Gpu| {
        gpu.render(&scene).unwrap();
        triangles(gpu, "exposure").len()
    };
    assert_eq!((passes(&mut gpu), passes(&mut gpu)), (2, 2), "a free one");
    (gpu.modules.exposure.min, gpu.modules.exposure.max) = (2.0, 2.0);
    assert_eq!(passes(&mut gpu), 2, "on its way");
    for _ in 0..200 {
        passes(&mut gpu);
    }
    assert_eq!(passes(&mut gpu), 0, "there");
    (gpu.modules.exposure.min, gpu.modules.exposure.max) = (1.0, 1.0);
    assert_eq!(passes(&mut gpu), 2, "a new one");
}

#[test]
fn an_exposure_fixed_at_what_a_free_one_was_let_reach_is_still_measured() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = stage(&mut gpu, Vec3::Y, &[]);
    gpu.render(&scene).unwrap();
    gpu.modules.exposure.min = gpu.modules.exposure.max;
    gpu.render(&scene).unwrap();
    assert_eq!(triangles(&gpu, "exposure").len(), 2);
}

#[test]
fn a_fixed_exposure_is_reached_while_a_mask_hides_the_view() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let open = stage(&mut gpu, Vec3::Y, &[]);
    let mut hidden = stage(&mut gpu, Vec3::Y, &[]);
    let unseen = vec![Visibility::UNSEEN];
    hidden.visibility(Visibility::new(unseen, (1, 1), Vec2::ZERO, Vec2::ONE).unwrap());
    let ground = |gpu: &mut Gpu| {
        gpu.render(&open).unwrap();
        let view = eye(FROM, Vec3::ZERO, SIZE);
        sum(pixel(&gpu.pixels().unwrap(), SIZE, &view, Vec3::ZERO))
    };
    let fix = |gpu: &mut Gpu, gain: f32| {
        (gpu.modules.exposure.min, gpu.modules.exposure.max) = (gain, gain);
    };
    let pass = |gpu: &mut Gpu, scene: &Scene, frames: u32| {
        for _ in 0..frames {
            gpu.render(scene).unwrap();
        }
    };
    let once = ground(&mut gpu);
    fix(&mut gpu, 4.0);
    pass(&mut gpu, &open, 200);
    let want = ground(&mut gpu);
    assert!(once + 60 < want, "{once} at 1x, {want} at 4x");
    for unseen in [110, 200] {
        fix(&mut gpu, 1.0);
        pass(&mut gpu, &open, 200);
        assert!(ground(&mut gpu).abs_diff(once) <= 3, "back at 1x");
        fix(&mut gpu, 4.0);
        pass(&mut gpu, &hidden, unseen);
        pass(&mut gpu, &open, 200 - unseen);
        let got = ground(&mut gpu);
        assert!(
            got.abs_diff(want) <= 3,
            "{unseen} unseen frames: {got} for {want}"
        );
    }
}

#[test]
fn a_frame_that_is_dropped_brings_a_fixed_exposure_no_nearer() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let scene = stage(&mut gpu, Vec3::Y, &[]);
    let mut settled = |dropped: &[usize]| {
        gpu.modules = DefaultModules::new(&mut gpu.device);
        (gpu.modules.exposure.min, gpu.modules.exposure.max) = (4.0, 4.0);
        for at in 0..300 {
            if dropped.contains(&at) {
                let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
                gpu.modules.record(&mut frame);
            }
            gpu.render(&scene).unwrap();
        }
        assert_eq!(triangles(&gpu, "exposure").len(), 0, "there");
        let view = eye(FROM, Vec3::ZERO, SIZE);
        sum(pixel(&gpu.pixels().unwrap(), SIZE, &view, Vec3::ZERO))
    };
    let want = settled(&[]);
    for dropped in [&[0][..], &[0, 1, 2], &[5]] {
        let got = settled(dropped);
        assert!(
            got.abs_diff(want) <= 3,
            "dropped before {dropped:?}: {got} for {want}"
        );
    }
}

#[test]
fn a_scene_drawn_smaller_is_enlarged_to_nearly_the_same_image() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let scene = stage(&mut gpu, Vec3::new(1.0, 1.0, 1.0), &[Vec3::Y * 0.5]);
    gpu.render(&scene).unwrap();
    let whole = gpu.pixels().unwrap();
    assert_eq!(triangles(&gpu, "enlarge").len(), 0);
    gpu.render_scale(0.75);
    assert_eq!((gpu.drawn(), gpu.shown()), ((240, 135), SIZE));
    gpu.render(&scene).unwrap();
    let enlarged = gpu.pixels().unwrap();
    assert_eq!(triangles(&gpu, "enlarge").len(), 1);
    assert_eq!(enlarged.len(), whole.len());
    let off: usize = whole
        .iter()
        .zip(&enlarged)
        .map(|(a, b)| usize::from(a.abs_diff(*b)))
        .sum();
    assert!(
        off < whole.len() * 2,
        "off by {off} over {} bytes",
        whole.len()
    );
    gpu.render_scale(1.0);
    gpu.render(&scene).unwrap();
    assert_eq!(gpu.pixels().unwrap(), whole);
}

#[test]
fn a_render_scale_that_is_no_share_is_brought_into_range() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    for (share, drawn) in [(0.0, (160, 90)), (3.0, SIZE), (f32::NAN, SIZE)] {
        gpu.render_scale(share);
        assert_eq!(gpu.drawn(), drawn, "{share}");
    }
}

#[test]
fn only_a_new_render_scale_makes_the_targets_again() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let scene = stage(&mut gpu, Vec3::Y, &[]);
    let hdr = gpu.device.target(TargetSpec::screen("kept", HDR));
    let mut kept = |share| {
        let view = |gpu: &mut Gpu| {
            let frame = gpu.device.frame(&scene).unwrap().unwrap();
            frame.view(hdr).clone()
        };
        let before = view(&mut gpu);
        gpu.render_scale(share);
        before == view(&mut gpu)
    };
    let shares = [1.0, 0.75, 0.75, 0.2, 0.5, 1.0, f32::NAN];
    let want = [true, false, true, false, true, false, true];
    assert_eq!(shares.map(&mut kept), want);
}

#[test]
fn timed_passes_are_the_recorded_ones_in_order() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let scene = stage(&mut gpu, Vec3::Y, &[Vec3::Y * 0.5]);
    gpu.render(&scene).unwrap();
    assert_eq!(gpu.pass_times(), []);
    if !gpu.time_passes() {
        return;
    }
    gpu.render(&scene).unwrap();
    let timed: Vec<&str> = gpu.pass_times().iter().map(|time| time.pass).collect();
    let drawn = gpu.recorded().iter().filter(|line| line.draws > 0);
    assert_eq!(timed, drawn.map(|line| line.pass).collect::<Vec<_>>());
    assert!(gpu.pass_times().iter().all(|time| time.ms >= 0.0));
    assert!(gpu.pass_times().iter().any(|time| time.ms > 0.0));
}

#[test]
fn far_cascades_take_turns_only_while_the_eye_and_the_sun_stay() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let made = made(&mut gpu);
    let cascades = |gpu: &mut Gpu, by: Vec3, to: Vec3, towards| {
        let scene = placed(made, (FROM + by, to), towards, &[Vec3::Y * 0.5]);
        gpu.render(&scene).unwrap();
        triangles(gpu, "shadow").len()
    };
    let (o, up, step) = (Vec3::ZERO, Vec3::Y, Vec3::X * 0.05);
    assert_eq!(cascades(&mut gpu, o, o, up), 3);
    assert_eq!(cascades(&mut gpu, o, o, up), 3, "off");
    gpu.shadows_in_turn(true);
    assert_eq!(cascades(&mut gpu, o, o, up), 2, "on");
    assert_eq!(cascades(&mut gpu, step, step, up), 2, "a step");
    assert_eq!(cascades(&mut gpu, o, Vec3::X * 20.0, up), 3, "a cut");
    assert_eq!(
        cascades(&mut gpu, o, Vec3::X * 20.0, Vec3::ONE),
        3,
        "a new sun"
    );
    assert_eq!(cascades(&mut gpu, o, Vec3::X * 20.0, Vec3::ONE), 2, "still");
    gpu.shadows_in_turn(false);
    assert_eq!(
        cascades(&mut gpu, o, Vec3::X * 20.0, Vec3::ONE),
        3,
        "off again"
    );
}

#[test]
fn a_far_shadow_drawn_in_turn_is_right_within_two_frames() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let [bare, shaded] = [&[][..], &[FAR]].map(|balls| stage(&mut gpu, Vec3::ONE, balls));
    let mut shown = |scene: &Scene| {
        gpu.render(scene).unwrap();
        gpu.pixels().unwrap()
    };
    let want = [&bare, &shaded].map(&mut shown);
    assert!(want[0] != want[1]);
    gpu.shadows_in_turn(true);
    for (scene, want) in [(&bare, &want[0]), (&shaded, &want[1]), (&bare, &want[0])] {
        gpu.render(scene).unwrap();
        gpu.render(scene).unwrap();
        assert!(gpu.pixels().unwrap() == *want);
    }
}

#[test]
fn a_far_shadow_keeps_its_turn_when_frames_between_are_dropped() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let [bare, shaded] = [&[][..], &[FAR]].map(|balls| stage(&mut gpu, Vec3::ONE, balls));
    gpu.render(&shaded).unwrap();
    let want = gpu.pixels().unwrap();
    gpu.shadows_in_turn(true);
    for before in [2, 3] {
        for _ in 0..before {
            gpu.render(&bare).unwrap();
        }
        for _ in 0..2 {
            let mut frame = gpu.device.frame(&shaded).unwrap().unwrap();
            gpu.modules.record(&mut frame);
            gpu.render(&shaded).unwrap();
        }
        assert_alike(
            &gpu.pixels().unwrap(),
            &want,
            &format!("after {before} bare frames"),
        );
    }
}

#[test]
fn a_cutaway_parts_only_the_draw_of_what_it_may_open() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let half_way = (FROM + Vec3::Y * 0.5) * 0.5;
    let mut draws = |balls: &[Vec3]| {
        let mut scene = stage(&mut gpu, Vec3::Y, balls);
        scene.cutaway(Cutaway {
            points: vec![Vec3::Y * 0.5],
            ..Cutaway::default()
        });
        gpu.render(&scene).unwrap();
        let recorded = gpu.recorded().iter();
        let lines: Vec<_> = recorded.filter(|line| line.pass == "prepass").collect();
        assert_eq!(lines.len(), 1);
        (lines[0].draws, lines[0].triangles)
    };
    let aside = Vec3::new(-3.0, 0.5, -3.0);
    assert_eq!(
        draws(&[aside, aside]),
        (2, 2 + 2 * BALL),
        "nothing hides it"
    );
    assert_eq!(
        draws(&[aside, half_way]),
        (3, 2 + 2 * BALL),
        "one ball does"
    );
}
