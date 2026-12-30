use glam::{Vec2, Vec3};
use loom_app::{FollowCamera, Pacer};
use proptest::collection::vec;
use proptest::prelude::*;
use std::f32::consts::PI;

fn number(most: f32) -> impl Strategy<Value = f32> {
    prop_oneof![6 => -most..most, 1 => proptest::num::f32::ANY]
}

fn step(most: f32) -> impl Strategy<Value = Vec3> {
    [-most..most, -1.0..1.0_f32, -most..most].prop_map(Vec3::from)
}

proptest! {
    #[test]
    fn prop_the_eye_of_a_follow_camera_never_goes_past_what_is_clear(
        start in (number(50.0), number(20.0)),
        frames in vec(((number(3.0), number(1.0)), step(1.0), 0.0..0.1_f32, vec(0.0..12.0_f32, 6)), 1..40),
        stick in [number(2.0), number(2.0)],
    ) {
        let mut target = Vec3::ZERO;
        let mut camera = FollowCamera::new(target, start.0, start.1);
        for ((yaw, pitch), by, dt, clear) in frames {
            camera.turn(yaw, pitch);
            target += by;
            let before = camera.back();
            let clear = |way: Vec3| {
                let part = ((way.y + 1.0) * 3.0).clamp(0.0, 5.9);
                clear.iter().zip(1_u8..).find(|(_, next)| part < f32::from(*next)).map_or(0.0, |(own, _)| *own)
            };
            camera.follow(target, dt, |_, way, most| clear(way).min(most));
            let wanted = camera.distance.max(0.5);
            let free = clear(camera.behind()).clamp(0.35, wanted);
            prop_assert!(camera.back() <= free + 1e-4, "{} is past {free}", camera.back());
            prop_assert!(camera.back() >= before.min(free) - 1e-4);
            prop_assert!((0.35..=wanted + 1e-4).contains(&camera.back()));
            prop_assert!(camera.target().distance(target) <= 1.501);
            prop_assert!((-PI - 1e-4..=PI + 1e-4).contains(&camera.yaw));
            prop_assert!((camera.at().distance(camera.target()) - camera.back()).abs() < 1e-2);
            prop_assert!(camera.at().is_finite() && camera.eye(1.5).view.is_finite());
            let steered = camera.steer(Vec2::from(stick));
            prop_assert!(steered.is_finite() && steered.length() <= 1.0001);
        }
    }

    #[test]
    fn prop_a_pacer_gives_each_tick_once_however_the_time_is_cut(
        rate in 1..240_u32,
        frames in vec(0.0..0.03_f32, 1..80),
        speed in 0..3_u32,
    ) {
        let mut pacer = Pacer::new(rate);
        let (mut ticks, mut time, mut is_late) = (0_u32, 0.0_f64, false);
        for dt in frames {
            let now = pacer.add(dt, speed);
            is_late |= f64::from(dt) * f64::from(speed) * f64::from(rate) >= 7.0;
            ticks += now;
            time += f64::from(dt) * f64::from(speed);
            prop_assert!(now <= 8 && (0.0..=1.0).contains(&pacer.alpha()));
        }
        prop_assume!(!is_late);
        let told = f64::from(ticks) + f64::from(pacer.alpha());
        prop_assert!((told - time * f64::from(rate)).abs() < 1e-2, "{told} ticks in {time} s");
    }
}
