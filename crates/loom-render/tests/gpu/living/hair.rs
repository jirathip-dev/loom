use super::{eye, flat, seen, skin};
use crate::stage::{self, SIZE, gpu, once, pane};
use crate::weather::{DRY, SNOWY, WET};
use loom_render::{Flesh, Hair, LampShadows, MeshId, Scene, Vec3};
use std::f32::consts::FRAC_PI_2;

const LOCK: Hair = Hair {
    colour: [0.1; 3],
    roughness: 0.3,
    shine: 1.0,
};

fn lock(gpu: &mut loom_render::Gpu) -> MeshId {
    let corner = |x: f32, y: f32| stage::vertex(Vec3::new(x, y, 0.0), Vec3::Z, [y, x * 0.5 + 0.5]);
    let corners = [
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
    ];
    gpu.mesh(&corners, &[0, 1, 2, 0, 2, 3, 2, 1, 0, 3, 2, 0])
}

#[test]
fn hair_shines_when_the_light_turns_round_the_strand_and_not_along_it() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let lock = lock(&mut gpu);
    let [dull, bright] = [0.0, 1.0].map(|shine| gpu.hair(&Hair { shine, ..LOCK }));
    for lamp in [false, true] {
        let mut shine = |x: f32, y: f32| {
            let towards = Vec3::new(x, y, 1.0);
            let [dull, bright] = [dull, bright].map(|own| {
                let sun = stage::light(towards, [if lamp { 0.0 } else { 3.0 }; 3]);
                let mut scene = Scene::new(eye(Vec3::ZERO), sun, [0.0; 3], [0.0; 3]);
                if lamp {
                    let at = towards.normalize() * 2.0;
                    scene.point_light(stage::lamp(at, [4.7; 3], 30.0));
                    scene.lamp_shadows(LampShadows::default());
                }
                scene.draw(lock, own, &once(Vec3::ZERO));
                gpu.render(&scene).unwrap();
                stage::sum(seen(&gpu.pixels().unwrap(), Vec3::Z))
            });
            bright.saturating_sub(dull)
        };
        let round = [-1.0, 1.0].map(|y| shine(0.0, y));
        let along = [-1.5, 1.5].map(|x| shine(x, 0.0));
        let least = round.into_iter().min().unwrap();
        let what = format!("{round:?} {along:?}, lamp {lamp}");
        assert!(along.iter().all(|along| least > along * 3 + 15), "{what}");
    }
}

fn strip(gpu: &mut loom_render::Gpu, curve: f32, to_tip: bool, lean: f32) -> MeshId {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for row in 0u8..=32 {
        let along = f32::from(row) / 32.0;
        let out = bow(along);
        for side in [-0.05, 0.05] {
            let at = (out - Vec3::Z) * curve + Vec3::Y * side;
            let root = if to_tip { along } else { 1.0 - along };
            let normal = (out + Vec3::Y * lean).normalize();
            vertices.push(stage::vertex(at, normal, [0.0, root]));
        }
        let a = u32::from(row) * 2;
        if row < 32 {
            indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
    }
    gpu.mesh(&vertices, &indices)
}

fn bow(along: f32) -> Vec3 {
    let turn = (along - 0.5) * FRAC_PI_2;
    Vec3::new(turn.sin(), 0.0, turn.cos())
}

#[test]
fn a_strip_of_hair_shines_alike_from_both_of_its_sides_however_it_bends() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = gpu.hair(&Hair {
        colour: [0.05; 3],
        ..LOCK
    });
    for (curve, lean) in [(0.1, 0.0), (1.0, 0.0), (1.0, 1.0), (50.0, 0.0)] {
        let mut shown = |to_tip: bool| {
            let strip = strip(&mut gpu, curve, to_tip, lean);
            let mut all = Vec::new();
            for along in [0.265, 0.5, 0.735_f32] {
                let out = bow(along);
                let at = (out - Vec3::Z) * curve;
                let strand = Vec3::new(out.z, 0.0, -out.x);
                let sun = stage::light(strand * 0.35 + Vec3::Y, [1.5; 3]);
                for side in [1.0, -1.0] {
                    let eye = stage::eye(at + out * side * 0.3, at, SIZE);
                    let mut scene = Scene::new(eye, sun, [0.0; 3], [0.0; 3]);
                    scene.draw_shadowless(strip, own, &once(Vec3::ZERO));
                    let image = stage::shot(&mut gpu, &scene);
                    all.push(stage::pixel(&image, SIZE, &eye, at)[0]);
                }
            }
            all
        };
        let [to_tip, to_root] = [true, false].map(&mut shown);
        for sides in to_tip.chunks(2).chain(to_root.chunks(2)) {
            let apart = sides[0].abs_diff(sides[1]);
            assert!(apart <= 3, "{curve} m, {lean}: {to_tip:?} {to_root:?}");
        }
        let apart = to_tip[2].abs_diff(to_root[2]);
        assert!(apart > 15, "the two highlights lie apart: {apart}");
    }
}

#[test]
fn rain_and_snow_lie_on_skin_and_hair_in_the_open_and_not_under_a_roof() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let [floor, _] = stage::meshes(&mut gpu);
    let pores = flat(&mut gpu);
    let skin = gpu.flesh(&Flesh {
        scatter: [0.3, 0.1, 0.0],
        oil: 0.5,
        ..skin(pores)
    });
    let hair = gpu.hair(&Hair {
        colour: [0.4; 3],
        ..LOCK
    });
    let cloth = stage::felt(&mut gpu, [0.3; 3], 0.0, 0.0);
    let (open, under) = (Vec3::X * -0.5, Vec3::new(3.0, 0.5, 0.0));
    let eye = stage::eye(Vec3::new(0.0, 3.0, 9.0), Vec3::ZERO, SIZE);
    let lock = lock(&mut gpu);
    for (what, own) in [("skin", skin), ("hair", hair), ("a hanging lock", hair)] {
        let mut shot = |weather, own| {
            let sun = stage::light(Vec3::new(0.3, 1.0, 1.0), [1.5; 3]);
            let mut scene = Scene::new(eye, sun, [0.2; 3], [0.2; 3]);
            let turn = if what.starts_with('a') {
                0.0
            } else {
                -FRAC_PI_2
            };
            scene.draw(
                lock,
                own,
                &[open, under].map(|at| pane(at, turn, Vec3::ONE)),
            );
            scene.draw(
                floor,
                cloth,
                &[pane(under + Vec3::Y * 2.0, 0.0, Vec3::splat(0.15))],
            );
            scene.weather(weather);
            let image = stage::shot(&mut gpu, &scene);
            [open, under].map(|at| stage::pixel(&image, SIZE, &eye, at).map(i32::from))
        };
        let [dry, wet, snowy] = [DRY, WET, SNOWY].map(|weather| shot(weather, own));
        let [soaked, sheltered] = [0, 1].map(|at| dry[at][0] - wet[at][0]);
        assert!(
            soaked > 10 && sheltered.abs() <= 2,
            "{what}: {soaked} {sheltered}"
        );
        if what.starts_with('a') {
            assert_eq!(snowy, dry, "no snow lies on what hangs straight down");
            continue;
        }
        let snow = shot(SNOWY, cloth)[0];
        let apart = [0, 1, 2].map(|i| (snowy[0][i] - snow[i]).abs());
        assert!(
            apart.iter().all(|by| *by <= 3),
            "{what}: {snowy:?}, {snow:?}"
        );
        assert!((snowy[1][0] - dry[1][0]).abs() <= 2, "{what}: {snowy:?}");
    }
}
