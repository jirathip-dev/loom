use glam::{Vec2, Vec3};
use loom_app::FollowCamera;

const OPEN: fn(Vec3, Vec3, f32) -> f32 = |_, _, far| far;

fn settled(target: Vec3) -> FollowCamera {
    let mut camera = FollowCamera::new(target, 0.0, 4.0);
    for _ in 0..240 {
        camera.follow(target, 1.0 / 60.0, OPEN);
    }
    camera
}

#[test]
fn it_sits_behind_and_above_and_looks_at_the_target() {
    let target = Vec3::new(3.0, 1.0, -2.0);
    let camera = settled(target);
    let at = camera.at();
    assert!((at.distance(target) - 4.0).abs() < 1e-3);
    assert!(at.y > target.y && at.z > target.z);
    let seen = camera.eye(1.5).view.transform_point3(target);
    assert!(seen.x.abs() < 1e-3 && seen.y.abs() < 1e-3 && seen.z < 0.0);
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
fn a_wall_brings_the_eye_in_at_once_and_lets_it_out_slowly() {
    let mut camera = settled(Vec3::ZERO);
    camera.follow(Vec3::ZERO, 1.0 / 60.0, |_, _, _| 1.2);
    assert!((camera.back() - 1.2).abs() < 1e-5);
    camera.follow(Vec3::ZERO, 1.0 / 60.0, OPEN);
    assert!(camera.back() > 1.2 && camera.back() < 1.8);
}

#[test]
fn in_a_pit_the_eye_rises_over_the_edge_and_comes_down_again_outside() {
    let mut camera = settled(Vec3::ZERO);
    let pitch = camera.behind().y;
    let pit = |from: Vec3, way: Vec3, far: f32| {
        let flat = Vec2::new(way.x, way.z).length().max(1e-6);
        let wall = 1.0 / flat;
        let over = from.y + way.y * wall > 1.0;
        if over { far } else { wall.min(far) }
    };
    for _ in 0..12 {
        camera.follow(Vec3::ZERO, 1.0 / 60.0, pit);
    }
    assert!(camera.back() > 1.6, "over the edge soon: {}", camera.back());
    for _ in 0..108 {
        camera.follow(Vec3::ZERO, 1.0 / 60.0, pit);
    }
    assert!(camera.back() > 3.5, "{}", camera.back());
    assert!(camera.behind().y > 0.7 && camera.behind().y < 0.99);
    for _ in 0..240 {
        camera.follow(Vec3::ZERO, 1.0 / 60.0, OPEN);
    }
    assert!((camera.behind().y - pitch).abs() < 1e-3);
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
fn a_target_far_away_is_caught_up_with() {
    let mut camera = settled(Vec3::ZERO);
    let far = Vec3::new(100.0, 0.0, 0.0);
    camera.follow(far, 1.0 / 60.0, OPEN);
    assert!(camera.target().distance(far) <= 1.5 + 1e-4);
}
