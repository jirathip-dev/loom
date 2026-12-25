use glam::{Mat4, Vec3};

use super::{Atmosphere, Instance, PointLight, sanitize_shadow_range, sanitize_time};
use crate::cases::Cases;
use crate::effects::tests::scene;
use crate::{MaterialId, MeshId};

#[test]
fn a_clock_wraps_at_4096_seconds_and_keeps_its_place() {
    let mut cases = Cases::new(198);
    for _ in 0..2_000 {
        let turns = f32::from(cases.below(500)) - 250.0;
        let into = f32::from(cases.below(4_096 * 8)) / 8.0;
        assert_eq!(sanitize_time(turns * 4_096.0 + into), into);
    }
    let most = 4_096.0 * 16_777_216.0_f32;
    assert_eq!(sanitize_time(most.next_down()), 0.0);
    for lost in [
        most,
        -most,
        most * 3.0,
        f32::NAN,
        f32::INFINITY,
        -1e-9,
        -1e-45,
    ] {
        assert_eq!(sanitize_time(lost), 0.0, "{lost}");
    }
    assert_eq!([-1.0, 81_920_008.0].map(sanitize_time), [4_095.0, 8.0]);
}

#[test]
fn a_shadow_range_is_kept_in_reach_and_a_broken_one_is_the_default() {
    let asked = [50.0, 1.0, 12.0, 9_999.0, 0.0, -3.0, f32::NAN, f32::INFINITY];
    let kept = [50.0, 12.0, 12.0, 2_000.0, 120.0, 120.0, 120.0, 120.0];
    assert_eq!(asked.map(sanitize_shadow_range), kept);
}

#[test]
fn a_scene_keeps_what_shines_and_what_is_drawn() {
    let lamp = |position, colour, radius| PointLight {
        position,
        colour,
        radius,
    };
    let mut scene = scene().with_time(4_097.5).with_shadow_range(80.0);
    assert_eq!((scene.time, scene.shadow_range), (1.5, 80.0));
    assert_eq!(scene.atmosphere, Atmosphere::none());
    let at = Vec3::new(1.0, 2.0, 3.0);
    for none in [
        lamp(Vec3::NAN, [1.0; 3], 1.0),
        lamp(at, [0.0, -1.0, f32::NAN], 1.0),
        lamp(at, [1.0; 3], 0.0),
        lamp(at, [1.0; 3], f32::INFINITY),
    ] {
        scene.point_light(none);
    }
    assert_eq!(scene.point_lights.len(), 0);
    scene.point_light(lamp(at, [0.0, -1.0, 7.0], 2.0));
    assert_eq!(scene.point_lights, [lamp(at, [0.0, 0.0, 7.0], 2.0)]);
    let copy = Instance {
        blink: 9.0,
        ..Instance::new(Mat4::IDENTITY, [1.0; 4])
    };
    scene.draw(MeshId(3), MaterialId(4), &[copy, copy]);
    let [draw] = &scene.draws[..] else {
        panic!("one draw")
    };
    assert_eq!((draw.mesh, draw.material), (MeshId(3), MaterialId(4)));
    assert_eq!(draw.instances, [copy.sanitized(); 2]);
}
