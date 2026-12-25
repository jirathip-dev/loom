use super::{BEND, LYING, SIZE, TO, drawn, fibres, view};
use crate::stage::{self, assert_alike, ball, gpu, plush};
use loom_render::{Figure, Gpu, Instance, LampShadows, Mat4, PointLight, Scene, Vec3};
use plush::Plush;

fn lamplit(plush: &Plush, figure: Figure) -> Scene {
    let mut scene = view(plush, [figure]);
    scene.point_light(PointLight {
        position: TO + Vec3::new(-1.5, 1.0, 0.5),
        colour: [20.0; 3],
        radius: 8.0,
    });
    scene.lamp_shadows(LampShadows::default());
    scene
}

#[test]
fn a_vertex_that_is_not_finite_hides_no_rigid_figure() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let (vertices, indices) = ball(0.6);
    let whole = gpu.device.bounds(plush.ball, &[]);
    assert!(whole.is_some());
    for at in [0, 50, vertices.len() - 1] {
        for bad in [f32::NAN, f32::INFINITY] {
            let mut broken = vertices.clone();
            broken[at].at[1] = bad;
            let mesh = gpu.mesh(&broken, &indices);
            assert_eq!(gpu.device.bounds(mesh, &[]), whole, "{bad} at {at}");
            let figure = Figure {
                mesh,
                ..plush.ball(TO, true)
            };
            let coat = fibres(&mut gpu, &plush, std::slice::from_ref(&figure));
            assert!(coat > 0, "{bad} at {at}");
            let draws = gpu.render(&view(&plush, [figure])).unwrap().draws;
            assert_eq!(draws, 3, "{bad} at {at}");
        }
    }
    let nowhere = gpu.mesh(&[stage::vertex(Vec3::NAN, Vec3::Y, [0.0; 2])], &[0, 0, 0]);
    assert_eq!(gpu.device.bounds(nowhere, &[]), None);
}

#[test]
fn a_bone_that_is_not_finite_draws_at_rest() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let mut with = |at: usize, bone: Mat4| {
        let mut figure = plush.tube(LYING, BEND, true);
        figure.palette[at] = bone;
        drawn(&mut gpu, &lamplit(&plush, figure))
    };
    for at in 0..2 {
        let rested = with(at, Mat4::IDENTITY);
        for bad in [Mat4::NAN, Mat4::from_scale(Vec3::splat(f32::INFINITY))] {
            assert_alike(&with(at, bad), &rested, &format!("{bad} at {at}"));
        }
    }
}

#[test]
fn a_coat_sways_into_view_with_its_body() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let aside = Mat4::from_translation(TO - Vec3::X * 5.4);
    let figure = |sway: f32, coat: bool| Figure {
        at: Instance {
            wobble: BEND,
            sway,
            ..Instance::new(aside, [1.0; 4])
        },
        ..plush.ball(TO, coat)
    };
    let empty = drawn(&mut gpu, &view(&plush, []));
    let still = fibres(&mut gpu, &plush, &[figure(0.0, true)]);
    assert_eq!(still, 0, "out of view at rest");
    let bare = drawn(&mut gpu, &view(&plush, [figure(12.0, false)]));
    let furry = drawn(&mut gpu, &view(&plush, [figure(12.0, true)]));
    let changed = |a: &[u8], b: &[u8]| {
        let pairs = a.chunks(4).zip(b.chunks(4));
        pairs.filter(|(a, b)| a != b).count()
    };
    assert!(changed(&bare, &empty) > 500, "the body sways into view");
    assert!(changed(&furry, &bare) > 500, "and so does its coat");
}
