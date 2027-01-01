use crate::stage::{
    self, SIZE, assert_alike, ball, eye, felt, fix_exposure, gpu, mask, once, pixel, plane, sum,
};
use loom_render::recipe::HDR;
use loom_render::{
    DefaultModules, Gpu, MaterialId, MeshId, Module as _, Scene, TargetSpec, Vec3, Visibility,
};

const FROM: Vec3 = Vec3::new(0.0, 2.0, 6.0);
const FAR: Vec3 = Vec3::new(0.0, 0.5, -8.5);
const BALL: u32 = 48 * 96 * 2;

fn made(gpu: &mut Gpu) -> (MeshId, MeshId, MaterialId) {
    let [(ball, balls), (ground, floors)] = [ball(0.5), plane()];
    let matte = felt(gpu, [0.7, 0.6, 0.5], 0.0, 0.5);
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
    let sun = stage::light(towards, [3.0; 3]);
    let mut scene = Scene::new(eye(from, at, SIZE), sun, [0.4, 0.6, 0.9], [0.1; 3]);
    scene.draw(ground, matte, &once(Vec3::ZERO));
    let balls: Vec<_> = balls.iter().flat_map(|&ball| once(ball)).collect();
    scene.draw(ball, matte, &balls);
    scene
}

fn waited(gpu: &mut Gpu, scene: &Scene) -> Vec<u8> {
    gpu.render(scene).unwrap();
    gpu.pixels().unwrap()
}

fn middle(image: &[u8]) -> u32 {
    let view = eye(FROM, Vec3::ZERO, SIZE);
    sum(pixel(image, SIZE, &view, Vec3::ZERO))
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
    for (z, shown) in [(-1.0, false), (1.0, true)] {
        let cast = cast(Vec3::new(0.0, 0.3, z));
        assert_eq!(cast, shown, "a light from z {z} sends it into the view");
    }
}

#[test]
fn a_ball_above_the_view_still_shades_the_ground_in_it() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let (ball, ground, matte) = made(&mut gpu);
    let surface = stage::surface(&mut gpu, [0.7, 0.6, 0.5], [0.0; 3], [0.9, 0.0]);
    let mut shade = |towards: Vec3, material, balls: &[Vec3]| {
        let made = (ball, ground, material);
        let scene = placed(made, (FROM, Vec3::ZERO), towards, balls);
        middle(&waited(&mut gpu, &scene))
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
    fix_exposure(&mut gpu, 2.0);
    assert_eq!(passes(&mut gpu), 2, "on its way");
    for _ in 0..200 {
        passes(&mut gpu);
    }
    assert_eq!(passes(&mut gpu), 0, "there");
    fix_exposure(&mut gpu, 1.0);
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
    let Some(mut gpu) = gpu(SIZE) else { return };
    let open = stage(&mut gpu, Vec3::Y, &[]);
    let mut hidden = stage(&mut gpu, Vec3::Y, &[]);
    hidden.visibility(mask(vec![Visibility::UNSEEN], (1, 1), 0.0, 1.0));
    let ground = |gpu: &mut Gpu| middle(&waited(gpu, &open));
    let pass = |gpu: &mut Gpu, scene: &Scene, frames: u32| {
        for _ in 0..frames {
            gpu.render(scene).unwrap();
        }
    };
    let once = ground(&mut gpu);
    fix_exposure(&mut gpu, 4.0);
    pass(&mut gpu, &open, 200);
    let want = ground(&mut gpu);
    assert!(once + 60 < want, "{once} at 1x, {want} at 4x");
    for unseen in [110, 200] {
        fix_exposure(&mut gpu, 1.0);
        pass(&mut gpu, &open, 200);
        assert!(ground(&mut gpu).abs_diff(once) <= 3, "back at 1x");
        fix_exposure(&mut gpu, 4.0);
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
    let Some(mut gpu) = gpu(SIZE) else { return };
    let scene = stage(&mut gpu, Vec3::Y, &[]);
    let mut settled = |dropped: &[usize]| {
        gpu.modules = DefaultModules::new(&mut gpu.device);
        fix_exposure(&mut gpu, 4.0);
        for at in 0..300 {
            if dropped.contains(&at) {
                let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
                gpu.modules.record(&mut frame);
            }
            gpu.render(&scene).unwrap();
        }
        assert_eq!(triangles(&gpu, "exposure").len(), 0, "there");
        middle(&gpu.pixels().unwrap())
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
    let Some(mut gpu) = gpu(SIZE) else { return };
    let scene = stage(&mut gpu, Vec3::new(1.0, 1.0, 1.0), &[Vec3::Y * 0.5]);
    let whole = waited(&mut gpu, &scene);
    assert_eq!(triangles(&gpu, "enlarge").len(), 0);
    gpu.render_scale(0.75);
    assert_eq!((gpu.drawn(), gpu.shown()), ((240, 135), SIZE));
    let enlarged = waited(&mut gpu, &scene);
    assert_eq!(triangles(&gpu, "enlarge").len(), 1);
    assert_eq!(enlarged.len(), whole.len());
    let (off, bytes) = (stage::total_apart(&whole, &enlarged), whole.len());
    assert!(
        off < u64::try_from(bytes).unwrap() * 2,
        "off by {off} over {bytes} bytes"
    );
    gpu.render_scale(1.0);
    assert_eq!(waited(&mut gpu, &scene), whole);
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
    let Some(mut gpu) = gpu(SIZE) else { return };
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
    let last = gpu.pass_times().last().unwrap();
    assert!(last.ms > 0.0, "the end of an older frame: {last:?}");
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
    let (aside, sun) = (Vec3::X * 20.0, Vec3::ONE);
    assert_eq!(cascades(&mut gpu, o, o, up), 3);
    assert_eq!(cascades(&mut gpu, o, o, up), 3, "off");
    gpu.shadows_in_turn(true);
    assert_eq!(cascades(&mut gpu, o, o, up), 2, "on");
    assert_eq!(cascades(&mut gpu, step, step, up), 2, "a step");
    assert_eq!(cascades(&mut gpu, o, aside, up), 3, "a cut");
    assert_eq!(cascades(&mut gpu, o, aside, sun), 3, "a new sun");
    assert_eq!(cascades(&mut gpu, o, aside, sun), 2, "still");
    gpu.shadows_in_turn(false);
    assert_eq!(cascades(&mut gpu, o, aside, sun), 3, "off again");
}

#[test]
fn a_far_shadow_drawn_in_turn_is_right_within_two_frames() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let [bare, shaded] = [&[][..], &[FAR]].map(|balls| stage(&mut gpu, Vec3::ONE, balls));
    let want = [&bare, &shaded].map(|scene| waited(&mut gpu, scene));
    assert!(want[0] != want[1]);
    gpu.shadows_in_turn(true);
    for (scene, want) in [(&bare, &want[0]), (&shaded, &want[1]), (&bare, &want[0])] {
        gpu.render(scene).unwrap();
        assert!(waited(&mut gpu, scene) == *want);
    }
}

#[test]
fn a_far_shadow_keeps_its_turn_when_frames_between_are_dropped() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let [bare, shaded] = [&[][..], &[FAR]].map(|balls| stage(&mut gpu, Vec3::ONE, balls));
    let want = waited(&mut gpu, &shaded);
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
        scene.cutaway(stage::cut(Vec3::Y * 0.5));
        gpu.render(&scene).unwrap();
        let recorded = gpu.recorded().iter();
        let lines: Vec<_> = recorded.filter(|line| line.pass == "prepass").collect();
        assert_eq!(lines.len(), 1);
        (lines[0].draws, lines[0].triangles)
    };
    let (aside, both) = (Vec3::new(-3.0, 0.5, -3.0), 2 + 2 * BALL);
    assert_eq!(draws(&[aside, aside]), (2, both), "nothing hides it");
    assert_eq!(draws(&[aside, half_way]), (3, both), "one ball does");
}
