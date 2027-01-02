use crate::stage::plush::{Plush, plush};
use crate::stage::{self, SIZE, once};
use loom_render::{
    Caster, CasterCoat, Device, Gpu, GpuError, MeshId, RAYS, Scene, Vec3, Wanted, wgpu,
};

fn set() -> (Gpu, Plush) {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush(&mut gpu);
    (gpu, plush)
}

fn lent(gpu: &mut Gpu, scene: &Scene) -> (Vec<Caster>, Vec<CasterCoat>) {
    let frame = gpu.device.frame(scene).unwrap().unwrap();
    (frame.casters(), frame.caster_coats())
}

#[test]
fn a_frame_lends_what_casts_a_shadow_and_nothing_else() {
    let (mut gpu, plush) = set();
    let from = Vec3::new(0.0, 2.0, 5.0);
    let mut scene = plush.scene(from, Vec3::ZERO, SIZE, []);
    let behind = Vec3::Z * 9.0;
    let two = [once(Vec3::Y)[0], once(behind)[0]];
    scene.draw(plush.ball, plush.cloth, &two);
    scene.draw_shadowless(plush.tube, plush.cloth, &once(Vec3::Y));
    let (bodies, coats) = lent(&mut gpu, &scene);
    let meshes: Vec<_> = bodies.iter().map(|own| own.mesh).collect();
    assert_eq!(meshes, [plush.ground, plush.ball]);
    assert_eq!(bodies[1].places, two, "also one behind the eye");
    assert!(coats.is_empty());
    let (corners, indices) = stage::ball(0.6);
    let corners = u32::try_from(corners.len()).unwrap();
    let count = u32::try_from(indices.len()).unwrap();
    assert_eq!((&bodies[1].rows, bodies[1].count), (&(0..corners), count));
    assert!(bodies.iter().all(|own| own.whole && !own.skinned));
}

#[test]
fn a_figure_is_lent_as_its_bones_bend_it_and_its_coat_with_its_place() {
    let (mut gpu, plush) = set();
    let from = Vec3::new(0.0, 2.0, 5.0);
    let places = [-1.0, 1.0].map(Vec3::splat);
    let figures = places.map(|at| plush.tube(at, 0.4, at.x > 0.0));
    let scene = plush.scene(from, Vec3::ZERO, SIZE, figures);
    let (bodies, coats) = lent(&mut gpu, &scene);
    let [_, first, second] = &bodies[..] else {
        panic!("the floor and two figures, not {bodies:?}");
    };
    assert!(first.skinned && second.skinned);
    assert_eq!(
        first.rows.end, second.rows.start,
        "each has rows of its own"
    );
    assert_eq!(first.corners, second.corners);
    let [coat] = &coats[..] else {
        panic!("one coat, not {coats:?}");
    };
    assert_eq!((coat.mesh, coat.place), (plush.tube, once(places[1])[0]));
    assert!(coat.fibres.len() > 100 && coat.segments >= 1);
    let drawn = gpu.render(&scene).unwrap().triangles;
    let fibres = coat.fibres.len() * usize::try_from(coat.segments).unwrap() * 2;
    assert!(u64::from(drawn) > u64::try_from(fibres).unwrap());
}

#[test]
fn a_coat_is_lent_with_its_own_body_and_as_many_pieces_as_are_drawn() {
    let (mut gpu, plush) = set();
    let from = Vec3::new(0.0, 2.0, 5.0);
    let [bald, coated] = [false, true].map(|coat| {
        let figure = plush.tube(Vec3::ONE, 0.4, coat);
        plush.scene(from, Vec3::ZERO, SIZE, [figure])
    });
    let (_, coats) = lent(&mut gpu, &coated);
    let [coat] = &coats[..] else {
        panic!("one coat, not {coats:?}");
    };
    assert_eq!(coat.mesh, plush.tube);
    let [bald, coated] = [bald, coated].map(|scene| gpu.render(&scene).unwrap().triangles);
    let fibres = u32::try_from(coat.fibres.len()).unwrap();
    assert_eq!(coated - bald, fibres * coat.segments * 2);
}

#[test]
fn a_mesh_whose_numbers_name_no_corner_is_lent_as_not_whole() {
    let (mut gpu, plush) = set();
    let corner = stage::vertex(Vec3::ZERO, Vec3::Y, [0.0; 2]);
    let whole = |gpu: &mut Gpu, indices: &[u32]| {
        let mesh = gpu.mesh(&[corner; 3], indices);
        let mut scene = plush.scene(Vec3::ONE, Vec3::ZERO, SIZE, []);
        scene.draw(mesh, plush.cloth, &once(Vec3::ZERO));
        lent(gpu, &scene).0[1].whole
    };
    assert!(whole(&mut gpu, &[0, 1, 2]));
    assert!(!whole(&mut gpu, &[0, 1, 3]));
    assert!(!whole(&mut gpu, &[u32::MAX, 1, 2]));
}

#[test]
fn a_device_holds_a_mesh_until_it_is_freed() {
    let (mut gpu, plush) = set();
    assert!(gpu.holds(plush.ball) && gpu.holds(plush.tube));
    gpu.free(plush.ball);
    assert!(!gpu.holds(plush.ball) && gpu.holds(plush.tube));
    let (other, _) = stage::plane();
    let mut small = Gpu::recording(SIZE).unwrap();
    let far: MeshId = (0..9).map(|_| gpu.mesh(&other, &[])).last().unwrap();
    small.mesh(&other, &[]);
    assert!(!small.holds(far), "one of another device");
}

#[test]
fn a_device_is_opened_with_what_the_caller_makes_of_our_wishes() {
    let ours = Device::recording(SIZE).unwrap();
    assert!(!ours.wgpu().features().contains(RAYS));
    let more = Device::recording_with(SIZE, |gpu, ours| {
        assert!(gpu.features().contains(RAYS) && !ours.required_features.contains(RAYS));
        let required_features = ours.required_features | wgpu::Features::DEPTH_CLIP_CONTROL;
        Wanted {
            required_features,
            ..ours
        }
    });
    let features = more.unwrap().wgpu().features();
    assert!(features.contains(wgpu::Features::DEPTH_CLIP_CONTROL));
}

#[test]
fn what_the_gpu_lacks_is_an_error_and_no_panic() {
    let asked = Device::offscreen_with(SIZE, |_, ours| Wanted {
        required_limits: wgpu::Limits::unlimited(),
        ..ours
    });
    let why = asked.map(|_| ()).unwrap_err();
    assert!(
        matches!(why, GpuError::NoDevice(_) | GpuError::NoAdapter(_)),
        "{why}"
    );
}
