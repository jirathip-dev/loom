use super::{BEND, LYING, SIZE, TO, drawn, fibres, view};
use crate::stage::{self, alike, assert_alike, ball, plush};
use loom_render::{Figure, Gpu, Instance, LampShadows, Mat4, PointLight, Scene, Vec3, Vertex};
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
fn a_rigid_mesh_ignores_its_figures_palette() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let wanted = drawn(&mut gpu, &lamplit(&plush, plush.ball(TO, true)));
    let bare = drawn(&mut gpu, &lamplit(&plush, plush.ball(TO, false)));
    assert!(!alike(&wanted, &bare), "the coat shows");
    let bounds = gpu.device.bounds(plush.ball, &[]);
    assert!(bounds.is_some());
    for bone in [
        Mat4::from_translation(Vec3::X * 100.0),
        Mat4::from_scale(Vec3::ZERO),
        Mat4::from_scale(Vec3::splat(50.0)),
    ] {
        let figure = Figure {
            palette: vec![bone; 3],
            ..plush.ball(TO, true)
        };
        let image = drawn(&mut gpu, &lamplit(&plush, figure));
        assert_alike(&image, &wanted, &format!("under {bone}"));
        assert_eq!(gpu.device.bounds(plush.ball, &[bone]), bounds, "{bone}");
    }
}

#[test]
fn a_coat_on_a_mesh_too_large_to_bind_draws_only_the_body() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let limit = gpu.device.wgpu().limits().max_storage_buffer_binding_size;
    let most = usize::try_from(limit).unwrap() / size_of::<Vertex>();
    let (mut vertices, indices) = ball(0.6);
    let last = *vertices.last().unwrap();
    for (count, grows) in [(most, true), (most + 1, false)] {
        vertices.resize(count, last);
        let figure = Figure {
            mesh: gpu.mesh(&vertices, &indices),
            ..plush.ball(TO, true)
        };
        let coat = fibres(&mut gpu, &plush, std::slice::from_ref(&figure));
        assert_eq!(coat > 0, grows, "{count} vertices");
        let stats = gpu.render(&view(&plush, [figure])).unwrap();
        let body = usize::try_from(stats.triangles - coat).unwrap();
        assert_eq!(body, indices.len() / 3 + 2, "the body and the ground");
    }
}

#[test]
fn bones_the_mesh_does_not_use_leave_its_coat_alone() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let (vertices, mut skins, indices) = plush::tube();
    for skin in &mut skins {
        skin.joints = [0, 5, 0, 0];
    }
    let gapped = gpu.skinned_mesh(&vertices, &skins, &indices);
    let tube = plush.tube(LYING, BEND, true);
    let wanted = fibres(&mut gpu, &plush, std::slice::from_ref(&tube));
    assert!(wanted > 0);
    let [first, second] = plush::bent(BEND)[..] else {
        panic!("the tube has two bones");
    };
    for scale in [0.0, 50.0] {
        let spare = Mat4::from_scale(Vec3::splat(scale));
        let mut longer = vec![first, second];
        longer.extend([spare; 14]);
        let between = vec![first, spare, spare, spare, spare, second];
        for (mesh, palette) in [(plush.tube, longer), (gapped, between)] {
            let figure = Figure {
                mesh,
                palette,
                ..tube.clone()
            };
            let found = fibres(&mut gpu, &plush, &[figure]);
            assert_eq!(found, wanted, "{mesh:?}, spare bones at scale {scale}");
        }
    }
    let short = |palette| Figure {
        palette,
        ..tube.clone()
    };
    let half = Mat4::from_scale(Vec3::splat(0.5));
    let padded = fibres(&mut gpu, &plush, &[short(vec![half, Mat4::IDENTITY])]);
    assert!(padded < wanted, "smaller bones, shorter fibres");
    assert_eq!(fibres(&mut gpu, &plush, &[short(vec![half])]), padded);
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
fn a_bone_that_is_not_finite_rests_in_the_box_as_it_does_when_drawn() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let straight = gpu.device.bounds(plush.tube, &[]);
    assert!(straight.is_some());
    let bent = plush::bent(BEND);
    let mut one_number = Mat4::IDENTITY;
    one_number.w_axis.y = f32::NEG_INFINITY;
    for bad in [
        Mat4::NAN,
        Mat4::from_scale(Vec3::splat(f32::INFINITY)),
        one_number,
    ] {
        for at in 0..bent.len() {
            let [mut broken, mut rested] = [bent.clone(), bent.clone()];
            broken[at] = bad;
            rested[at] = Mat4::IDENTITY;
            let wanted = gpu.device.bounds(plush.tube, &rested);
            assert!(wanted.is_some());
            assert_eq!(
                gpu.device.bounds(plush.tube, &broken),
                wanted,
                "{bad} at {at}"
            );
            let figure = |palette| Figure {
                palette,
                ..plush.tube(LYING, BEND, true)
            };
            let grown = fibres(&mut gpu, &plush, &[figure(rested)]);
            assert!(grown > 0);
            assert_eq!(
                fibres(&mut gpu, &plush, &[figure(broken)]),
                grown,
                "{bad} at {at}"
            );
        }
        assert_eq!(gpu.device.bounds(plush.tube, &[bad; 2]), straight, "{bad}");
    }
}

#[test]
fn a_bone_that_is_not_finite_draws_at_rest() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let mut with = |at: usize, bone: Mat4| {
        let mut figure = plush.tube(LYING, BEND, true);
        figure.palette[at] = bone;
        drawn(&mut gpu, &lamplit(&plush, figure))
    };
    for at in 0..2 {
        let rested = with(at, Mat4::IDENTITY);
        for bad in [Mat4::NAN, Mat4::from_scale(Vec3::splat(f32::INFINITY))] {
            assert!(with(at, bad) == rested, "{bad} at {at}");
        }
    }
}

#[test]
fn a_coat_sways_into_view_with_its_body() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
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
