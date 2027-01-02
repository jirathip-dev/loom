use crate::stage::{self, SIZE, encoded, fix_exposure, gpu, once, plush};
use loom_render::{
    Cel, Figure, Gpu, Instance, LampShadows, Mat4, MaterialId, MeshId, Scene, Vec3, Vertex, outline,
};
use std::f32::consts::PI;

const COLOUR: [f32; 3] = [0.8, 0.35, 0.1];
const SHADE: [f32; 3] = [0.5, 0.6, 0.9];
const AMBIENT: f32 = 0.25;
const ASIDE: Vec3 = Vec3::new(1.0, 0.0, 0.0);

fn cel() -> Cel {
    Cel {
        colour: COLOUR,
        shade: SHADE,
        wrap: 0.0,
        ..Cel::default()
    }
}

fn lit_by(towards: Vec3, sky: f32) -> Scene {
    let eye = stage::eye(Vec3::Z * 3.0, Vec3::ZERO, SIZE);
    let sun = stage::light(towards, [(1.0 - AMBIENT) * PI; 3]);
    Scene::new(eye, sun, [sky; 3], [AMBIENT; 3])
}

fn round() -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, indices) = stage::ball(0.8);
    for v in &mut vertices {
        v.uv = [0.0; 2];
    }
    (vertices, indices)
}

fn shot_in(gpu: &mut Gpu, mut scene: Scene, of: MaterialId, own: impl Fn(&mut Vertex)) -> Vec<u8> {
    let (mut vertices, indices) = round();
    vertices.iter_mut().for_each(own);
    let mesh = gpu.mesh(&vertices, &indices);
    scene.draw(mesh, of, &once(Vec3::ZERO));
    stage::shot(gpu, &scene)
}

fn shot(gpu: &mut Gpu, of: MaterialId, own: impl Fn(&mut Vertex)) -> Vec<u8> {
    shot_in(gpu, lit_by(ASIDE, 0.0), of, own)
}

fn front(image: &[u8], at: Vec3) -> [u8; 3] {
    let eye = stage::eye(Vec3::Z * 3.0, Vec3::ZERO, SIZE);
    stage::pixel(image, SIZE, &eye, at)
}

fn figure(mesh: MeshId, material: MaterialId, angle: f32) -> Figure {
    Figure {
        mesh,
        material,
        at: Instance::new(Mat4::IDENTITY, [1.0; 4]),
        palette: plush::bent(angle),
        coat: None,
    }
}

fn is_ink(at: [u8; 3]) -> bool {
    stage::sum(at) < 60
}

fn is_sky(at: [u8; 3]) -> bool {
    stage::sum(at) > 720
}

fn seen(image: &[u8], normal: Vec3) -> [u8; 3] {
    front(image, normal.normalize() * 0.8)
}

#[track_caller]
fn assert_is(seen: [u8; 3], light: [f32; 3]) {
    for (seen, light) in seen.into_iter().zip(light) {
        let wanted = encoded(light);
        assert!(
            (f32::from(seen) - wanted).abs() < 2.5,
            "{seen}, not {wanted}"
        );
    }
}

fn shaded() -> [f32; 3] {
    [0, 1, 2].map(|k| COLOUR[k] * SHADE[k])
}

#[test]
fn a_cel_has_its_two_colours_as_painted_at_any_exposure() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = gpu.cel(&cel());
    for gain in [0.25, 1.0, 6.0] {
        fix_exposure(&mut gpu, gain);
        let image = shot(&mut gpu, own, |_| {});
        for across in [0.15, 0.4, 0.8] {
            assert_is(seen(&image, Vec3::new(across, 0.1, 1.0)), COLOUR);
            assert_is(seen(&image, Vec3::new(-across, 0.1, 1.0)), shaded());
        }
    }
}

#[test]
fn a_vertex_keeps_its_place_in_the_light_or_in_the_shade() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    for (wrap, soft) in [(0.0, 0.0), (1.0, 0.0), (0.9, 0.5), (1.0, 1.0), (0.0, 1.0)] {
        let own = gpu.cel(&Cel {
            wrap,
            soft,
            ..cel()
        });
        for (kept, wanted) in [(1.0, COLOUR), (-1.0, shaded())] {
            for towards in [ASIDE, Vec3::Z, Vec3::NEG_Z] {
                let image = shot_in(&mut gpu, lit_by(towards, 0.0), own, |v| v.uv[0] = kept);
                for across in [-0.6, 0.0, 0.6] {
                    assert_is(seen(&image, Vec3::new(across, 0.1, 1.0)), wanted);
                }
            }
        }
    }
}

#[test]
fn a_sun_that_is_out_shades_nothing_from_any_side() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = gpu.cel(&Cel {
        shine: 0.5,
        gloss: 0.5,
        ..cel()
    });
    let mut by = |towards, sun: f32, kept: f32| {
        let eye = stage::eye(Vec3::Z * 3.0, Vec3::ZERO, SIZE);
        let scene = Scene::new(eye, stage::light(towards, [sun; 3]), [0.0; 3], [1.0; 3]);
        shot_in(&mut gpu, scene, own, |v| v.uv[0] = kept)
    };
    let without = by(Vec3::Z, 0.0, 0.0);
    for towards in [Vec3::NEG_Z, ASIDE, -ASIDE, Vec3::Y] {
        let other = by(towards, 0.0, 0.0);
        stage::assert_alike(&without, &other, "another side");
        let last = by(towards, 0.003, 0.0);
        assert!(stage::apart(&without, &last).1 <= 1, "the last of the sun");
    }
    let held = by(Vec3::Z, 0.0, -1.0);
    for across in [-0.6, 0.0, 0.6] {
        let normal = Vec3::new(across, 0.1, 1.0);
        assert_is(seen(&without, normal), COLOUR);
        assert_is(seen(&held, normal), shaded());
    }
}

#[test]
fn a_shadow_that_falls_on_a_cel_gives_it_its_shade() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = gpu.cel(&cel());
    let (mut corners, order) = stage::plane();
    for v in &mut corners {
        v.uv = [0.0; 2];
    }
    let plane = gpu.mesh(&corners, &order);
    let (corners, order) = stage::ball(0.5);
    let ball = gpu.mesh(&corners, &order);
    let from = Vec3::new(0.0, 4.0, 4.0);
    let eye = stage::eye(from, Vec3::ZERO, SIZE);
    let sun = stage::light(Vec3::new(1.0, 1.0, 0.0), [(1.0 - AMBIENT) * PI; 3]);
    let flat = Instance::new(Mat4::IDENTITY, [1.0; 4]);
    for (thrown, wanted) in [(false, COLOUR), (true, shaded())] {
        let mut scene = Scene::new(eye, sun, [0.0; 3], [AMBIENT; 3]);
        scene.draw(plane, own, &[flat]);
        if thrown {
            scene.draw(ball, own, &once(Vec3::Y * 1.5));
        }
        let image = stage::shot(&mut gpu, &scene);
        let on = |x: f32, z: f32| stage::pixel(&image, SIZE, &eye, Vec3::new(x, 0.0, z));
        assert_is(on(1.6, 0.4), COLOUR);
        assert_is(on(-1.5, 0.0), wanted);
    }
}

#[test]
fn ink_throws_no_shadow_on_its_own_shape() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let (own, ink) = (gpu.cel(&cel()), gpu.cel(&Cel::ink([0.0; 3])));
    let (ball, order) = round();
    let (tube, skins, turns) = plush::tube();
    let tube: Vec<_> = (tube.into_iter())
        .map(|v| Vertex { uv: [0.0; 2], ..v })
        .collect();
    let lines = [0.01, 0.03, 0.1].map(|width| {
        let (line, turned) = outline(&ball, &order, width);
        let rigid = gpu.mesh(&line, &turned);
        let (line, turned) = outline(&tube, &turns, width);
        [rigid, gpu.skinned_mesh(&line, &skins, &turned)]
    });
    let bare = [
        gpu.mesh(&ball, &order),
        gpu.skinned_mesh(&tube, &skins, &turns),
    ];
    let mut image = |bends: bool, towards: Vec3, lamp: bool, line: Option<[MeshId; 2]>| {
        let mut scene = lit_by(towards, 1.0);
        if lamp {
            scene.point_light(stage::lamp(Vec3::new(1.0, 1.0, 2.0), [2.0; 3], 8.0));
            scene.lamp_shadows(LampShadows::default());
        }
        let drawn = [(Some(bare), own), (line, ink)];
        for (meshes, material) in drawn {
            let Some([rigid, skinned]) = meshes else {
                continue;
            };
            if bends {
                scene.figure(figure(skinned, material, 0.0));
            } else {
                scene.draw(rigid, material, &once(Vec3::ZERO));
            }
        }
        stage::shot(&mut gpu, &scene)
    };
    for bends in [false, true] {
        for (towards, lamp) in [(Vec3::Z, false), (Vec3::ONE, false), (ASIDE, true)] {
            let plain = image(bends, towards, lamp, None);
            for line in lines {
                let inked = image(bends, towards, lamp, Some(line));
                for (x, y) in [
                    (0.0, 0.0),
                    (0.2, 0.1),
                    (-0.2, 0.2),
                    (0.5, 0.0),
                    (-0.5, -0.1),
                ] {
                    let at = Vec3::new(x, y, 0.0);
                    let [plain, inked] = [&plain, &inked].map(|image| front(image, at));
                    let same = (plain.iter().zip(inked)).all(|(a, b)| a.abs_diff(b) <= 1);
                    assert!(same, "{bends} {towards} {at}: {plain:?}, inked {inked:?}");
                }
            }
        }
    }
}

#[test]
fn ink_goes_with_a_bone_and_leaves_where_it_was() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let (own, ink) = (gpu.cel(&cel()), gpu.cel(&Cel::ink([0.0; 3])));
    let (mut corners, skins, order) = plush::tube();
    for v in &mut corners {
        v.uv = [1.0, 0.0];
    }
    let (line, turned) = outline(&corners, &order, 0.06);
    let mesh = gpu.skinned_mesh(&corners, &skins, &order);
    let line = gpu.skinned_mesh(&line, &skins, &turned);
    let mut image = |inked: bool, angle: f32| {
        let mut scene = lit_by(Vec3::Z, 1.0);
        let drawn = [(mesh, own), (line, ink)];
        for (mesh, material) in drawn.into_iter().take(1 + usize::from(inked)) {
            scene.figure(figure(mesh, material, angle));
        }
        stage::shot(&mut gpu, &scene)
    };
    let angle = 0.6;
    let [bare, straight, bent] =
        [(false, 0.0), (true, 0.0), (true, angle)].map(|(i, a)| image(i, a));
    let (still, below) = (Vec3::new(-0.8, 0.383, 0.0), Vec3::new(0.8, -0.383, 0.0));
    let turned = Mat4::from_rotation_z(angle).transform_point3(below);
    let above = Mat4::from_rotation_z(angle).transform_point3(Vec3::new(0.8, 0.383, 0.0));
    assert!(bare.chunks(4).all(|p| !is_ink([p[0], p[1], p[2]])));
    for (at, before, after) in [
        (still, true, true),
        (below, true, false),
        (turned, false, true),
        (above, false, true),
    ] {
        let [was, is] = [&straight, &bent].map(|image| is_ink(front(image, at)));
        assert_eq!([was, is], [before, after], "{at}");
    }
    assert!(is_sky(front(&bent, below)), "only sky is left there");
    let covered = |image: &[u8]| image.chunks(4).filter(|p| p[0] > 200 && p[2] < 120).count();
    let [left, all] = [&straight, &bare].map(|image| covered(image));
    assert!(
        left * 100 > all * 95,
        "the line covers the shape: {left} of {all}"
    );
}

#[test]
fn ink_blinks_with_its_shape() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let (own, ink) = (gpu.cel(&cel()), gpu.cel(&Cel::ink([0.0; 3])));
    let (mut corners, order) = round();
    for v in &mut corners {
        v.colour[3] = 0;
    }
    let (line, turned) = outline(&corners, &order, 0.06);
    let mesh = gpu.mesh(&corners, &order);
    let line = gpu.mesh(&line, &turned);
    for blink in [0.0, 0.3, 0.5, 1.0] {
        let mut scene = lit_by(Vec3::Z, 1.0);
        for (mesh, material) in [(mesh, own), (line, ink)] {
            let [at] = once(Vec3::ZERO);
            scene.draw(mesh, material, &[Instance { blink, ..at }]);
        }
        let image = stage::shot(&mut gpu, &scene);
        let radius = 0.8 - 0.25 * blink;
        let edge = |past: f32| {
            let far: f32 = radius + past;
            front(&image, Vec3::X * (far / (1.0 - far * far / 9.0).sqrt()))
        };
        let [inside, line, outside] = [-0.05, 0.03, 0.1].map(edge);
        assert!(!is_ink(inside) && !is_sky(inside), "{blink}: {inside:?}");
        assert!(is_ink(line), "{blink}: {line:?} where the line is");
        assert!(is_sky(outside), "{blink}: {outside:?} past the line");
    }
}

#[test]
fn a_glow_has_the_same_colour_before_smoothed_ink_as_before_the_sky() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    gpu.modules.bloom.intensity = 0.0;
    let ink = gpu.cel(&Cel::ink([0.0; 3]));
    let ghost = stage::glass(&mut gpu, [0.0, 0.0, 0.0, 0.2], [0.5, 0.2, 0.05], 0.0);
    let [plane, ball] = stage::meshes(&mut gpu);
    for gain in [0.25, 1.0, 6.0] {
        fix_exposure(&mut gpu, gain);
        let [sky, inked] = [false, true].map(|walled| {
            let mut scene = lit_by(Vec3::Z, 0.0);
            scene.look(stage::smooth());
            if walled {
                let wall = stage::pane(Vec3::Z * -4.0, PI / 2.0, Vec3::ONE);
                scene.draw(plane, ink, &[wall]);
            }
            scene.translucent(ball, ghost, &once(Vec3::ZERO));
            gpu.cut();
            front(&stage::after(&mut gpu, &scene, 4), Vec3::ZERO)
        });
        assert!(stage::sum(sky) > 60, "the ghost shows");
        let same = (sky.iter().zip(inked)).all(|(a, b)| a.abs_diff(b) <= 2);
        assert!(
            same,
            "gain {gain}: {sky:?} over the sky, {inked:?} over ink"
        );
    }
}
