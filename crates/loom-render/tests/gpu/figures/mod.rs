mod hull;
mod scatter;

use crate::stage::{self, assert_alike, ball, pixel, plush};
use loom_render::{
    Coat, ContactShadows, Cutaway, Figure, Gpu, GpuError, Instance, LampShadows, Look, MAX_FIBRES,
    MAX_FIGURES, Mat4, PointLight, Scene, Skin, SmoothEdges, Vec3,
};
use plush::{BEND, Plush};

const SIZE: (u32, u32) = (480, 300);
const FROM: Vec3 = Vec3::new(0.0, 1.7, 5.0);
const TO: Vec3 = Vec3::new(0.0, 0.75, 0.0);
const LYING: Vec3 = Vec3::new(0.0, 0.42, 0.0);

fn drawn(gpu: &mut Gpu, scene: &Scene) -> Vec<u8> {
    gpu.render_ahead(scene).unwrap();
    gpu.pixels().unwrap()
}

fn view(plush: &Plush, figures: impl IntoIterator<Item = Figure>) -> Scene {
    let mut scene = plush.scene(FROM, TO, SIZE);
    for figure in figures {
        scene.figure(figure);
    }
    scene
}

fn differ(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 12)
}

#[test]
fn a_bent_tube_has_no_gap_and_its_shadow_bends_with_it() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let empty = drawn(&mut gpu, &view(&plush, []));
    let eye = stage::eye(FROM, TO, SIZE);
    let at = |image: &[u8], world: Vec3| pixel(image, SIZE, &eye, world);
    let along = |i: u8| f32::from(i) / 20.0;
    for (angle, up) in [(0.0, Vec3::X), (BEND, Vec3::Y)] {
        let image = drawn(&mut gpu, &view(&plush, [plush.tube(LYING, angle, false)]));
        for i in 0..=20 {
            for arm in [Vec3::NEG_X, up] {
                let on = LYING + arm * along(i);
                assert!(
                    differ(at(&image, on), at(&empty, on)),
                    "a gap at {on}, bent {angle}"
                );
            }
        }
        let sun = Vec3::new(-0.9, 0.8, 0.45);
        let shade = |tip: Vec3| {
            let ground = tip - sun * (tip.y / sun.y);
            differ(at(&image, ground), at(&empty, ground))
        };
        assert_eq!(
            shade(LYING + Vec3::Y),
            angle > 0.0,
            "the upright arm's shadow, {angle}"
        );
    }
}

#[test]
fn a_still_skinned_mesh_draws_as_the_rigid_one_does() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let (vertices, indices) = ball(0.6);
    let rigid = gpu.mesh(&vertices, &indices);
    let broken = Skin {
        joints: [3, 255, 7, 0],
        weights: [f32::NAN, 0.5, f32::INFINITY, -2.0],
    };
    let mut skins = vec![broken; vertices.len() / 2];
    skins.push(Skin::default());
    let mut bad = indices.clone();
    bad.extend([0, 1, u32::MAX, 0]);
    let soft = gpu.skinned_mesh(&vertices, &skins, &bad);
    let figure = |mesh, bone| Figure {
        mesh,
        palette: vec![bone; 300],
        ..plush.ball(TO, false)
    };
    let mut plain = view(&plush, []);
    let place = Instance::new(Mat4::from_translation(TO), [1.0; 4]);
    plain.draw(rigid, plush.cloth, &[place]);
    let wanted = drawn(&mut gpu, &plain);
    for (mesh, bone) in [
        (rigid, Mat4::NAN),
        (soft, Mat4::IDENTITY),
        (soft, Mat4::NAN),
    ] {
        let scene = view(&plush, [figure(mesh, bone)]);
        let what = format!("{mesh:?} under {bone}");
        assert_alike(&drawn(&mut gpu, &scene), &wanted, &what);
    }
    let aside = |figure: Figure| Figure {
        at: Instance::new(Mat4::from_translation(Vec3::X * 90.0), [1.0; 4]),
        ..figure
    };
    let after = [plush.tube(LYING, BEND, true), plush.ball(TO, true)].map(aside);
    let last = [figure(soft, Mat4::IDENTITY)];
    let scene = view(&plush, after.into_iter().chain(last));
    assert_alike(&drawn(&mut gpu, &scene), &wanted, "behind another figure");
    let mut nowhere = figure(soft, Mat4::IDENTITY);
    nowhere.at.place = Mat4::NAN;
    let empty = drawn(&mut gpu, &view(&plush, []));
    let unplaced = drawn(&mut gpu, &view(&plush, [nowhere]));
    assert_alike(&unplaced, &empty, "a figure nowhere");
}

fn roughness(image: &[u8], empty: &[u8]) -> usize {
    let wide = usize::try_from(SIZE.0).unwrap() * 4;
    let top = |x: usize| {
        let rows = image.chunks(wide).zip(empty.chunks(wide));
        rows.map(|(a, b)| (a[x * 4], b[x * 4]))
            .position(|(a, b)| a.abs_diff(b) > 12)
    };
    let tops: Vec<usize> = (wide / 8 - 50..wide / 8 + 50).map_while(top).collect();
    assert_eq!(tops.len(), 100, "the ball fills the middle columns");
    tops.windows(3)
        .map(|run| (run[0] + run[2]).abs_diff(2 * run[1]))
        .sum()
}

#[test]
fn a_coat_roughens_the_outline_and_its_mask_keeps_an_area_bare() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let from = TO + Vec3::Z * 2.4;
    let scene = |figures: Vec<Figure>| {
        let mut scene = plush.scene(from, TO, SIZE);
        for figure in figures {
            scene.figure(figure);
        }
        scene
    };
    let empty = drawn(&mut gpu, &scene(vec![]));
    let bare = drawn(&mut gpu, &scene(vec![plush.ball(TO, false)]));
    let coated = scene(vec![plush.ball(TO, true)]);
    let furry = drawn(&mut gpu, &coated);
    assert_alike(&furry, &drawn(&mut gpu, &coated), "the same input");
    let (smooth, rough) = (roughness(&bare, &empty), roughness(&furry, &empty));
    assert!(rough * 2 > smooth * 3, "bare {smooth}, coated {rough}");
    let eye = stage::eye(from, TO, SIZE);
    let changed = |towards: Vec3| {
        let on = |i: u8| TO + (towards + Vec3::X * f32::from(i) * 0.01).normalize() * 0.6;
        let at = |image: &[u8], i| pixel(image, SIZE, &eye, on(i));
        (0..20).filter(|&i| at(&bare, i) != at(&furry, i)).count()
    };
    assert_eq!(changed(Vec3::Z), 0, "the masked front");
    assert!(changed(Vec3::new(0.0, 1.0, 0.4)) > 10, "the coated top");
}

fn fibres(gpu: &mut Gpu, plush: &Plush, figures: &[Figure]) -> u32 {
    let mut count = |coat: bool| {
        let figures = figures.iter().cloned();
        let scene = view(
            plush,
            figures.map(|figure| Figure {
                coat: figure.coat.filter(|_| coat),
                ..figure
            }),
        );
        gpu.render(&scene).unwrap().triangles
    };
    count(true) - count(false)
}

#[test]
fn fibres_thin_with_size_on_screen_and_never_pass_the_cap() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let mut fibres = |figures: Vec<Figure>| fibres(&mut gpu, &plush, &figures);
    let ahead = |far: f32| plush.ball(FROM + (TO - FROM).normalize() * far, true);
    let near = fibres(vec![ahead(0.5)]);
    assert_eq!(
        usize::try_from(near).unwrap(),
        plush.ball_roots * 8,
        "whole when close"
    );
    let levels = [1.5, 3.0, 5.0, 10.0].map(|far| fibres(vec![ahead(far)]));
    assert!(levels.is_sorted_by(|a, b| a > b), "{levels:?}");
    assert_eq!(fibres(vec![ahead(40.0)]), 0, "none when far");
    assert_eq!(fibres(vec![ahead(-5.0)]), 0, "none behind the eye");
    let crowd = fibres(vec![ahead(0.5); 60]) / 8;
    assert!((MAX_FIBRES / 2..=MAX_FIBRES).contains(&crowd), "{crowd}");
}

#[test]
fn figures_join_every_pass_that_draws_the_scene() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let mut scene = view(
        &plush,
        [plush.tube(LYING, BEND, true), plush.ball(TO, true)],
    );
    let drew = |gpu: &mut Gpu, scene: &Scene| {
        gpu.render(scene).unwrap();
        let lines = gpu.device.recorded().iter();
        let kept =
            lines.filter(|line| ["figures", "shadow", "prepass", "lit"].contains(&line.pass));
        kept.map(|line| (line.pass, line.draws)).collect::<Vec<_>>()
    };
    let wanted = [
        ("figures", 3),
        ("shadow", 3),
        ("shadow", 3),
        ("shadow", 3),
        ("prepass", 5),
        ("lit", 5),
    ];
    assert_eq!(drew(&mut gpu, &scene), wanted);
    scene.cutaway(Cutaway {
        points: vec![TO],
        ..Cutaway::default()
    });
    scene.look(Look {
        contact: Some(ContactShadows::default()),
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    });
    assert_eq!(
        drew(&mut gpu, &scene),
        wanted,
        "through the effects' pipelines"
    );
    let bare = view(&plush, [plush.ball(TO, false)]);
    let passes = drew(&mut gpu, &bare);
    assert!(passes.iter().all(|line| line.0 != "figures"), "{passes:?}");
    let many = view(&plush, vec![plush.ball(TO, false); MAX_FIGURES + 9]);
    let stats = gpu.render(&many).unwrap();
    assert_eq!(usize::try_from(stats.draws).unwrap(), MAX_FIGURES + 1);
    gpu.device.free_coat(plush.ball_coat);
    let error = gpu.render(&view(&plush, [plush.ball(TO, true)]));
    assert_eq!(error, Err(GpuError::UnknownCoat(plush.ball_coat)));
}

#[test]
fn a_lamp_sees_the_bent_mesh() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let lamp = Vec3::new(-3.7, 1.6, 0.0);
    let mut lit = |angle: f32| {
        let mut scene = view(&plush, [plush.tube(LYING - Vec3::X * 1.5, angle, true)]);
        scene.point_light(PointLight {
            position: lamp,
            colour: [60.0; 3],
            radius: 12.0,
        });
        scene.lamp_shadows(LampShadows::default());
        drawn(&mut gpu, &scene)
    };
    let (straight, up) = (lit(0.0), lit(BEND));
    let eye = stage::eye(FROM, TO, SIZE);
    let behind = Vec3::new(2.5, 0.0, 0.0);
    let bright = |image: &[u8]| stage::sum(pixel(image, SIZE, &eye, behind));
    assert!(
        bright(&up) + 60 < bright(&straight),
        "the raised arm shades the ground"
    );
}

#[test]
fn a_cutaway_opens_a_wall_a_body_and_its_coat_but_nothing_drawn_whole() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plush = plush::plush(&mut gpu);
    let [wall, ball] = [Vec3::new(1.4, 1.2, 0.0), Vec3::new(-1.9, 1.3, 0.0)];
    let empty = drawn(&mut gpu, &view(&plush, []));
    let mut shot = |thick: f32, whole: bool, radius: f32| {
        let mut scene = view(&plush, []);
        let size = Mat4::from_scale(Vec3::new(1.0, 1.5, thick));
        let slab = Instance::new(Mat4::from_translation(wall) * size, [1.0; 4]);
        scene.draw(plush.ball, plush.cloth, &[slab][..usize::from(thick > 0.0)]);
        let tube = plush.tube(LYING - Vec3::X * 0.7, BEND, true);
        let balls = [Instance::new(Mat4::from_translation(ball), [1.0; 4])];
        if whole {
            scene.figure_whole(tube);
            scene.draw_whole(plush.ball, plush.cloth, &balls);
        } else {
            scene.figure(tube);
            scene.draw(plush.ball, plush.cloth, &balls);
        }
        scene.cutaway(Cutaway {
            points: vec![Vec3::NEG_Z * 3.0],
            radius,
            ..Cutaway::default()
        });
        drawn(&mut gpu, &scene)
    };
    let (bare, closed) = (shot(0.0, true, 0.0), shot(0.2, true, 0.0));
    let (kept, cut) = (shot(0.2, true, 5.0), shot(0.2, false, 5.0));
    let eye = stage::eye(FROM, TO, SIZE);
    let apart = |a: &[u8], b: &[u8], on| differ(pixel(a, SIZE, &eye, on), pixel(b, SIZE, &eye, on));
    assert!(apart(&closed, &bare, wall) && !apart(&kept, &bare, wall));
    let shown = |image: &[u8]| {
        let pairs = image.chunks(4).zip(empty.chunks(4));
        pairs.take(480 * 110).filter(|(a, b)| a != b).count()
    };
    let (left, all) = (shown(&cut), shown(&closed));
    assert!(left * 50 < all, "{left} of {all} unmarked pixels stay");
    assert!(shot(0.0, true, 5.0) == bare, "a marked one lost a pixel");
    assert!(shot(0.0, false, 0.0) == bare, "a mark with no cutaway");
}

#[test]
fn the_picking_box_follows_the_palette() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let plush = plush::plush(&mut gpu);
    let straight = gpu.device.bounds(plush.tube, &[]).unwrap();
    let up = gpu.device.bounds(plush.tube, &plush::bent(BEND)).unwrap();
    assert!(
        straight.max.x > 1.15 && straight.max.y < 0.4,
        "{straight:?}"
    );
    assert!(up.max.y > 1.15 && up.max.x < 0.6, "{up:?}");
    let empty = gpu.skinned_mesh(&[], &[], &[]);
    assert_eq!(gpu.device.bounds(empty, &[]), None);
    let nothing = gpu.coat(&Coat::default(), &[]);
    let figure = Figure {
        mesh: empty,
        coat: Some(nothing),
        ..plush.ball(TO, false)
    };
    assert_eq!(gpu.render(&view(&plush, [figure])).unwrap().draws, 1);
}
