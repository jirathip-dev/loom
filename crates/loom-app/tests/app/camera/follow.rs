use std::f32::consts::PI;

use glam::{DVec3, Vec2, Vec3};
use loom_app::FollowCamera;

use super::{CASES, between, point};
use crate::cases::Cases;

const OPEN: fn(Vec3, Vec3, f32) -> f32 = |_, _, far| far;

fn settled(target: Vec3) -> FollowCamera {
    let mut camera = FollowCamera::new(target, 0.0, 4.0);
    for _ in 0..240 {
        camera.follow(target, 1.0 / 60.0, OPEN);
    }
    camera
}

#[test]
fn the_stick_moves_the_way_the_screen_shows() {
    let mut camera = settled(Vec3::ZERO);
    for turn in [0.0, 0.7, 2.0, -1.4] {
        camera.turn(turn, 0.0);
        camera.follow(Vec3::ZERO, 1.0 / 60.0, OPEN);
        let view = camera.eye(1.0).view;
        let seen = |stick: Vec2| {
            let way = camera.steer(stick);
            view.transform_vector3(Vec3::new(way.x, 0.0, way.y))
        };
        let (right, ahead) = (seen(Vec2::X), seen(Vec2::Y));
        assert!(right.x > 0.99, "{right}");
        assert!(ahead.z < -0.5 && ahead.x.abs() < 1e-3, "{ahead}");
    }
    assert!(camera.steer(Vec2::splat(1.0)).length() <= 1.0 + 1e-6);
    assert_eq!(camera.steer(Vec2::splat(f32::NAN)), Vec2::ZERO);
}

#[test]
fn it_never_flips_over_or_holds_a_broken_number() {
    let mut camera = settled(Vec3::ZERO);
    for by in [50.0, -50.0, f32::NAN, f32::INFINITY] {
        camera.turn(by, by);
        camera.follow(Vec3::splat(by), by, |_, _, _| f32::NAN);
        assert!(camera.at().is_finite() && camera.yaw.abs() <= 3.2);
        assert!(camera.behind().y < 0.99 && camera.eye(1.0).view.is_finite());
    }
}

#[test]
fn a_turn_of_any_size_leaves_it_the_same_way_within_half_a_circle() {
    let circle = f64::from(2.0 * PI);
    for from in [0.0, 1.25, -3.0, 1e30, f32::MAX, f32::MIN] {
        for by in [1e6, -1e6, 1e30, -1e30, f32::MAX, f32::MIN] {
            let mut camera = FollowCamera::new(Vec3::ZERO, from, 4.0);
            let mut want = f64::from(from) % circle;
            for _ in 0..3 {
                camera.turn(by, 0.0);
                want += f64::from(by) % circle;
                let off = f64::from(camera.yaw) - want;
                let off = off - circle * (off / circle).round();
                assert!(
                    camera.yaw.abs() <= PI + 1e-6 && off.abs() < 1e-5,
                    "{from} by {by}: {}, not {want}",
                    camera.yaw
                );
                assert!(camera.at().is_finite());
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Pit {
    wall: f32,
    top: f32,
}

impl Pit {
    fn clear(self, from: Vec3, way: Vec3, far: f32) -> f32 {
        let wall = self.wall / way.with_y(0.0).length();
        let over = from.y + way.y * wall > self.top;
        if over { far } else { wall.min(far) }
    }
}

struct Plain {
    yaw: f64,
    pitch: f64,
    target: DVec3,
    lift: f64,
    back: f64,
}

impl Plain {
    fn behind(&self, lift: f64) -> DVec3 {
        let up = (self.pitch + lift).min(1.35);
        DVec3::new(
            -self.yaw.sin() * up.cos(),
            up.sin(),
            self.yaw.cos() * up.cos(),
        )
    }

    fn follow(&mut self, goal: DVec3, dt: f64, wanted: f32, pit: Pit) {
        let left = |rate: f64| (-rate * dt).exp();
        let lag = (self.target - goal) * DVec3::new(left(18.0), left(9.0), left(18.0));
        self.target = goal + lag * (1.5 / lag.length()).min(1.0);
        let free = |plain: &Self, lift| {
            let way = plain.behind(lift).as_vec3();
            f64::from(pit.clear(plain.target.as_vec3(), way, wanted).max(0.35))
        };
        let clears = |lift: &f64| free(self, *lift) >= f64::from(wanted.min(1.8));
        let rise = (0..6)
            .map(|i| f64::from(i) * 0.2)
            .find(clears)
            .unwrap_or(0.0);
        let rate = if rise > self.lift { 24.0 } else { 5.0 };
        self.lift = rise + (self.lift - rise) * left(rate);
        let free = free(self, self.lift);
        self.back = free + (self.back - free).min(0.0) * left(4.0);
    }
}

#[test]
fn it_follows_as_a_plain_account_of_its_lag_its_lift_and_its_reach_says() {
    let mut cases = Cases::new(1981);
    let (mut lifted, mut near) = (0, 0);
    for _ in 0..CASES {
        let start = point(&mut cases, -5.0, 5.0).extend(0.0);
        let (yaw, wanted) = (
            between(&mut cases, -3.0, 3.0),
            between(&mut cases, 0.6, 6.0),
        );
        let mut camera = FollowCamera::new(start, yaw, wanted);
        let mut plain = Plain {
            yaw: yaw.into(),
            pitch: 0.35,
            target: start.as_dvec3(),
            lift: 0.0,
            back: wanted.into(),
        };
        let (mut goal, mut pit) = (
            start,
            Pit {
                wall: 9.0,
                top: 9.0,
            },
        );
        for tick in 0..40 {
            if tick % 10 == 0 {
                goal += point(&mut cases, -2.0, 2.0).extend(1.0);
                let (wall, top) = (between(&mut cases, 0.1, 3.0), between(&mut cases, 0.0, 3.0));
                pit = Pit {
                    wall,
                    top: goal.y + top,
                };
                let turn = point(&mut cases, -1.0, 1.0);
                camera.turn(turn.x * 5.0, turn.y);
                plain.yaw += f64::from(turn.x * 5.0);
                plain.pitch = (plain.pitch + f64::from(turn.y)).clamp(-0.45, 1.35);
            }
            let dt = cases.pick(&[0.016, 0.05, 0.2]);
            camera.follow(goal, dt, |from, way, far| pit.clear(from, way, far));
            plain.follow(goal.as_dvec3(), dt.into(), wanted, pit);
            let behind = plain.behind(plain.lift);
            let at = plain.target + behind * plain.back;
            assert!(camera.target().as_dvec3().distance(plain.target) < 1e-3);
            assert!((f64::from(camera.back()) - plain.back).abs() < 1e-3);
            assert!(camera.behind().as_dvec3().distance(behind) < 1e-4);
            assert!(camera.at().as_dvec3().distance(at) < 1e-3 && camera.yaw.abs() < PI + 1e-3);
            let seen = camera.eye(1.5).view.transform_point3(camera.target());
            assert!((seen + Vec3::Z * camera.back()).length() < 1e-3, "{seen}");
            lifted += u32::from(plain.lift > 0.1);
            near += u32::from(plain.back < f64::from(wanted) * 0.9);
        }
    }
    assert!(lifted > 1_000 && near > 1_000, "{lifted} {near}");
}
