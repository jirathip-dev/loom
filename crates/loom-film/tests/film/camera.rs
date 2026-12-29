use loom_film::{Camera, Move, soft};
use loom_render::Vec3;

const FROM: Camera = Camera::new(Vec3::new(0.0, 2.0, 8.0), Vec3::ZERO);
const TO: Camera = Camera {
    view: 1.2,
    ..Camera::new(Vec3::new(4.0, 1.0, 3.0), Vec3::Y)
};

#[test]
fn a_move_starts_and_stops_softly_and_never_turns_back() {
    let steps: Vec<f32> = (0..=100_u8).map(|n| soft(f32::from(n) / 100.0)).collect();
    let speeds: Vec<f32> = steps.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!((steps[0], steps[50], steps[100]), (0.0, 0.5, 1.0));
    assert!(speeds.iter().all(|speed| *speed >= 0.0));
    assert!(speeds[0] < 1e-4 && speeds[99] < 1e-4, "{speeds:?}");
    assert!(speeds[50] > 0.015);
    assert_eq!([-3.0, 7.0].map(soft), [0.0, 1.0]);
}

#[test]
fn an_ease_never_leaves_0_to_1_nor_turns_back_from_one_number_to_the_next() {
    assert!(soft(359.0 / 360.0) <= 1.0);
    let top = 1.0_f32.to_bits();
    let everywhere = (0..=top).step_by(4_999);
    let nearly_there = top - 100_000..=top;
    let half_way = 0.5_f32.to_bits() - 50_000..0.5_f32.to_bits() + 50_000;
    for shares in [
        everywhere.collect::<Vec<_>>(),
        nearly_there.collect(),
        half_way.collect(),
    ] {
        let mut before = 0.0;
        for gone in shares.into_iter().map(f32::from_bits) {
            let share = soft(gone);
            assert!((before..=1.0).contains(&share), "{gone}: {before}, {share}");
            before = share;
        }
    }
}

#[test]
fn a_move_is_still_before_it_and_after_it() {
    let glide = Move {
        from: FROM,
        to: TO,
        starts: 1.0,
        secs: 2.0,
    };
    assert_eq!([0.0, 1.0].map(|at| glide.at(at)), [FROM; 2]);
    let ended = glide.at(3.0);
    assert_eq!(ended, glide.at(9.0));
    assert!(ended.at.abs_diff_eq(TO.at, 1e-5) && ended.target.abs_diff_eq(TO.target, 1e-5));
    assert!((ended.view - TO.view).abs() < 1e-5);
    let half = glide.at(2.0);
    assert!(half.at.abs_diff_eq(Vec3::new(2.0, 1.5, 5.5), 1e-5));
    let jump = Move { secs: 0.0, ..glide };
    assert_eq!(jump.at(0.99), FROM);
    assert_eq!(jump.at(1.0), jump.at(5.0));
    assert!(jump.at(1.0).at.abs_diff_eq(TO.at, 1e-5));
}

#[test]
fn the_target_is_in_the_middle_of_the_picture_from_anywhere() {
    let straight = [Vec3::Y, Vec3::NEG_Y].map(|up| Camera::new(up * 5.0, Vec3::ZERO));
    for camera in [FROM, TO].into_iter().chain(straight) {
        let eye = camera.eye(0.5625);
        let seen = (eye.proj * eye.view).project_point3(camera.target);
        assert!(seen.truncate().length() < 1e-4, "{camera:?}: {seen}");
        assert!((0.0..1.0).contains(&seen.z), "{camera:?}: {seen}");
    }
    let nowhere = Camera::new(Vec3::ONE, Vec3::ONE).eye(1.0);
    assert!(nowhere.view.is_finite());
}

#[test]
fn up_is_the_worlds_until_the_camera_looks_a_thousandth_from_it() {
    let limit = 1.0e-6_f32;
    let mut on_the_edge = 0;
    for z in (0..40_u8).map(|n| f32::from(n) * 1.0e-5) {
        let x = (limit - z * z).sqrt().to_bits();
        for x in (x - 20..x + 20).map(f32::from_bits) {
            let ahead = Vec3::new(x, 1.0, z);
            let aside = ahead.normalize().cross(Vec3::Y).length_squared();
            on_the_edge += i32::from(aside.to_bits() == limit.to_bits());
            let view = Camera::new(Vec3::ZERO, ahead).eye(1.0).view;
            let level = view.transform_vector3(Vec3::Z).x > 0.5;
            assert_eq!(level, aside > limit, "{ahead}");
        }
    }
    assert!(on_the_edge > 0);
}

#[test]
fn a_camera_far_from_the_middle_of_the_world_looks_where_it_is_told() {
    for far in [0.0, 32_768.0, -1.0e6, 1.0e7] {
        for ahead in [
            Vec3::new(0.125, 100.0, 0.0),
            Vec3::new(1.0, -100.0, 1.0),
            Vec3::new(3.0, 4.0, -12.0),
        ] {
            let at = Vec3::X * far;
            let camera = Camera::new(at, at + ahead);
            let view = camera.eye(1.0).view;
            assert!(view.is_finite(), "{camera:?}: {view}");
            let way = (camera.target - at).normalize();
            let seen = view.transform_vector3(way);
            assert!(seen.abs_diff_eq(Vec3::NEG_Z, 1e-5), "{camera:?}: {seen}");
        }
    }
}

#[test]
fn a_view_is_as_tall_as_it_says_whatever_the_width() {
    for aspect in [0.5625, 1.0, 1.7778] {
        let eye = FROM.eye(aspect);
        let edge = Vec3::new(0.0, (FROM.view / 2.0).tan(), -1.0) * 10.0;
        let seen = eye.proj.project_point3(edge);
        assert!((seen.y - 1.0).abs() < 1e-4, "{aspect}: {seen}");
        let edge = Vec3::new(edge.y * aspect, 0.0, edge.z);
        assert!((eye.proj.project_point3(edge).x - 1.0).abs() < 1e-4);
    }
}
