use crate::drops::motion::Motion;
use glam::{DVec3, Quat, Vec3};

const TURN: f32 = 1.0;

fn spun() -> Motion {
    let to = (Vec3::X * 2.0, Quat::from_rotation_y(TURN));
    Motion::new((Vec3::ZERO, Quat::IDENTITY), to).unwrap()
}

fn near(one: Vec3, other: Vec3) {
    assert!(one.distance(other) < 1e-6, "{one} {other}");
}

#[test]
fn it_goes_and_turns_evenly_from_where_it_was_to_where_it_is() {
    let goes = spun();
    for when in [0.0, 0.25, 0.5, 1.0] {
        let (at, turn) = goes.at(when);
        near(at.as_vec3(), Vec3::X * (2.0 * when));
        near(turn * Vec3::X, Quat::from_rotation_y(TURN * when) * Vec3::X);
        let place = DVec3::new(f64::from(2.0 * when), 0.0, 3.0);
        near(
            goes.speed(place, when),
            Vec3::new(2.0 + 3.0 * TURN, 0.0, 0.0),
        );
    }
    let still = (Vec3::X, Quat::IDENTITY);
    assert_eq!(Motion::new(still, still), None);
    let back = Quat::from_rotation_y(6.0);
    let goes = Motion::new(still, (Vec3::X, back)).unwrap();
    let half = Quat::from_rotation_y((6.0 - std::f32::consts::TAU) * 0.5);
    near(goes.at(0.5).1 * Vec3::X, half * Vec3::X);
}

#[test]
fn a_place_of_it_is_taken_along_and_turned() {
    let (at, turn) = spun().carries(DVec3::X * 1.5, [0.25, 0.75]);
    let by = Quat::from_rotation_y(0.5 * TURN);
    near(at.as_vec3(), Vec3::X * 1.5 + by * Vec3::X);
    near(turn * Vec3::Z, by * Vec3::Z);
}

#[test]
fn turning_adds_no_more_to_its_speed_than_it_says() {
    let told = spun().bends((DVec3::X * 3.0, 0.5), Vec3::Y * 3.0, 0.5);
    assert!((told - 3.5).abs() < 1e-6, "{told}");
}

#[test]
fn a_place_of_what_turns_is_drawn_to_its_middle_the_more_the_further_out_it_is() {
    let goes = spun();
    for out in [0.0, 1.0, 3.0] {
        let place = DVec3::new(1.0, 0.5, out);
        let right = DVec3::Z * -out;
        near(goes.leans(place, 0.5), right.as_vec3() * TURN * TURN);
    }
}
