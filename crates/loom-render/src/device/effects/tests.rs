use glam::{Mat4, Vec2, Vec3};

use super::{EffectsUniform, Features, JITTERS, LAMP_AXES, Shared, jitter};
use crate::device::{Device, SceneUniform};
use crate::effects::tests::scene;
use crate::{LampShadows, Look, PointLight, Scene, Visibility, WaterReflections};

fn made(scene: &Scene) -> EffectsUniform {
    EffectsUniform::new(scene, &SceneUniform::new(scene, None))
}

fn lamp(n: u16) -> PointLight {
    PointLight {
        position: Vec3::new(f32::from(n), 2.0, 3.0),
        colour: [1.0; 3],
        radius: 5.0,
    }
}

#[test]
fn a_scene_with_no_effect_has_only_its_eyes_axes() {
    let mut turned = scene();
    turned.eye.view = Mat4::from_rotation_y(0.5) * Mat4::from_rotation_x(0.25);
    let made = made(&turned);
    let back = turned.eye.view.inverse();
    let mut want: EffectsUniform = bytemuck::Zeroable::zeroed();
    want.right = back.transform_vector3(Vec3::X).extend(0.0).to_array();
    want.up = back.transform_vector3(Vec3::Y).extend(0.0).to_array();
    assert_eq!(made, want);
    assert_eq!(
        made.features(false, 0, Look::default()),
        Features::default()
    );
    assert!(!Features::default().relit());
}

#[test]
fn water_reflections_are_handed_on_and_relight_the_scene() {
    let mut scene = scene();
    let (strength, reach) = (0.25, 7.0);
    scene.look(Look {
        reflections: Some(WaterReflections { strength, reach }),
        ..Look::default()
    });
    let made = made(&scene);
    assert_eq!(made.mirror, [strength, reach, 0.0, 0.0]);
    assert!(made.features(false, 0, scene.look).relit());
}

#[test]
fn a_lamps_faces_are_square_corners_that_together_see_all_round_it() {
    for (near, radius, plane) in [(0.25, 5.0, 0.25), (9.0, 5.0, 2.5), (9.0, 0.01, 0.05)] {
        let mut scene = scene();
        scene.point_light(PointLight { radius, ..lamp(1) });
        scene.lamp_shadows(LampShadows { count: 1, near });
        let far = f32::max(radius, 0.1);
        let made = made(&scene);
        let from = lamp(1).position;
        for (cast, (along, up)) in made.lamps.iter().zip(LAMP_AXES) {
            let seen = |way: Vec3| cast.project_point3(from + way);
            let (nearest, farthest) = (seen(along * plane), seen(along * far));
            assert!(nearest.length() < 1e-4, "{along}: {nearest}");
            assert!(farthest.distance(Vec3::Z) < 1e-4, "{along}: {farthest}");
            let edge = seen((along + up) * far);
            assert!((edge.y - 1.0).abs() < 1e-4 && edge.x.abs() < 1e-4, "{edge}");
            let side = seen((along + along.cross(up)) * far);
            assert!((side.x - 1.0).abs() < 1e-4 && side.y.abs() < 1e-4, "{side}");
        }
    }
}

fn mirrored(index: u16, base: u16) -> f64 {
    let digits = (0..16).map(|n| index / base.pow(n).max(1) % base);
    let digits = digits.take(if base == 2 { 15 } else { 10 });
    (1..)
        .zip(digits)
        .map(|(n, digit)| f64::from(digit) / f64::from(base).powi(n))
        .sum()
}

#[test]
fn a_jitter_steps_evenly_inside_its_pixel() {
    for phase in 0..=JITTERS {
        for (wide, high) in [(1, 1), (320, 180), (0, 9)] {
            let got = jitter(phase, (wide, high)).as_dvec2();
            let [x, y] = [(2, wide), (3, high)]
                .map(|(base, side)| (mirrored(phase, base) - 0.5) * 2.0 / f64::from(side.max(1)));
            assert!(
                (got.x - x).abs() < 1e-6 && (got.y - y).abs() < 1e-6,
                "{phase}: {got}"
            );
        }
    }
    let huge = jitter(1, (u32::MAX, 1));
    assert_eq!(huge.x, 0.0);
}

#[test]
fn a_mask_is_kept_while_its_size_is_and_made_anew_with_another() {
    let device = Device::recording((8, 8)).unwrap();
    let mut shared = Shared::new(&device.wgpu, &device.white);
    let values = made(&scene());
    let mut groups = Vec::new();
    for side in [2_u32, 2, 4] {
        let texels = vec![0; usize::try_from(side * side).unwrap()];
        let mask = Visibility::new(texels, (side, side), Vec2::ZERO, Vec2::ONE);
        shared.write(&device.wgpu, &device.queue, &values, mask.as_ref());
        groups.push(shared.group.clone());
    }
    assert_eq!(groups[0], groups[1]);
    assert_ne!(groups[1], groups[2]);
}
