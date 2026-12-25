use crate::stage::{self, ball, eye, felt, plane};
use loom_render::{Gpu, Instance, Mat4, MaterialId, MeshId, Scene, SmoothEdges, Vec3};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_8};

const SIZE: (u32, u32) = (320, 180);
const AWAY: f32 = 6.0;
const WIDE: usize = 320;

fn set() -> Option<(Gpu, [MeshId; 2], MaterialId, f32)> {
    let mut gpu = stage::gpu(SIZE)?;
    let shapes = [ball(1.0), plane()].map(|(at, order)| gpu.mesh(&at, &order));
    let matte = felt(&mut gpu.device, [0.7, 0.6, 0.5], 0.0, 0.5);
    Some((gpu, shapes, matte, 2.0 * AWAY * FRAC_PI_8.tan() / 180.0))
}

fn before(across: f32, towards: Vec3) -> Scene {
    let from = Vec3::new(across, 0.0, AWAY);
    let sun = stage::light(towards, [3.0; 3]);
    Scene::new(eye(from, from - Vec3::Z, SIZE), sun, [0.4; 3], [0.1; 3])
}

fn changed(before: &[u8], after: &[u8], across: usize) -> usize {
    let rows = before.chunks(WIDE * 4).zip(after.chunks(WIDE * 4));
    let differ = rows.flat_map(|(before, after)| before[across * 4..].iter().zip(after));
    differ.filter(|(a, b)| a.abs_diff(**b) > 8).count()
}

#[test]
fn a_still_shadow_keeps_its_edge_while_the_eye_moves_along() {
    let Some((mut gpu, [ball, wall], matte, pixel)) = set() else {
        return;
    };
    let seen = |gpu: &mut Gpu, across: f32| {
        let mut scene = before(across * pixel, Vec3::new(0.1, 1.0, 1.0));
        let upright = Mat4::from_rotation_x(FRAC_PI_2);
        scene.draw(wall, matte, &[Instance::new(upright, [1.0; 4])]);
        scene.draw(ball, matte, &stage::once(Vec3::new(0.3, 3.0, 3.0)));
        stage::shot(gpu, &scene)
    };
    let first = seen(&mut gpu, 0.0);
    let moved: Vec<_> = (1..=8_u8)
        .map(|step| changed(&first, &seen(&mut gpu, f32::from(step)), step.into()))
        .collect();
    assert_eq!(moved, [0; 8], "bytes of the wall that changed");
}

fn contrast(image: &[u8]) -> u32 {
    let middle = image.chunks(WIDE * 4).skip(60).take(60);
    let steps = middle.flat_map(|row| row[320..960].windows(5).step_by(4));
    steps.map(|pair| u32::from(pair[0].abs_diff(pair[4]))).sum()
}

#[test]
fn smooth_edges_keep_fine_detail_sharp_while_the_eye_moves_along() {
    let Some((mut gpu, [_, wall], matte, pixel)) = set() else {
        return;
    };
    let dark = felt(&mut gpu.device, [0.02; 3], 0.0, 0.5);
    let put = |at: Vec3, wide: f32| {
        let place = Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(wide, 1.0, 1.0));
        Instance::new(place * Mat4::from_rotation_x(FRAC_PI_2), [1.0; 4])
    };
    let strip = |n: i8| put(Vec3::X * f32::from(n) * 5.0 * pixel, pixel / 8.0);
    let strips: Vec<_> = (-60..60).map(strip).collect();
    let behind = [put(Vec3::Z * -0.01, 1.0)];
    let mut sharp = |step: f32, walls: usize| {
        let mut last = Vec::new();
        for frame in 0..40_u8 {
            let mut scene = before(f32::from(frame) * step * pixel, Vec3::Z);
            scene.look(stage::look(|look| {
                look.edges = Some(SmoothEdges::default());
            }));
            scene.draw(wall, matte, &strips);
            scene.draw(wall, dark, &behind[..walls]);
            last = stage::shot(&mut gpu, &scene);
        }
        contrast(&last)
    };
    for (walls, least) in [(1, 100), (0, 95)] {
        let [still, moving] = [0.0, 0.37].map(|step| sharp(step, walls));
        assert!(
            moving * 100 >= still * least,
            "{walls} walls behind: {moving} moving, {still} still"
        );
    }
}
