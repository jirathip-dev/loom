use crate::drops::motion::Motion;
use glam::{DVec3, Quat, Vec3};
use std::f32::consts::TAU;

const TURN: f32 = 1.0;

fn spun() -> Motion {
    let to = (Vec3::X * 2.0, Quat::from_rotation_y(TURN));
    Motion::new((Vec3::ZERO, Quat::IDENTITY), to, Vec3::ZERO).unwrap()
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
    assert_eq!(Motion::new(still, still, Vec3::ZERO), None);
    let back = Quat::from_rotation_y(6.0);
    let goes = Motion::new(still, (Vec3::X, back), Vec3::ZERO).unwrap();
    let half = Quat::from_rotation_y((6.0 - std::f32::consts::TAU) * 0.5);
    near(goes.at(0.5).1 * Vec3::X, half * Vec3::X);
}

#[test]
fn it_goes_round_as_often_and_the_way_that_it_did() {
    let still = (Vec3::X, Quat::IDENTITY);
    for whole in [0.5_f32, 3.0, 4.0, 5.2, TAU, 7.0, 10.0, 12.0] {
        for way in [Vec3::Y, Vec3::NEG_Y, Vec3::new(0.6, 0.0, 0.8)] {
            for told in [whole - 0.4, whole + 0.4] {
                let to = (Vec3::X, Quat::from_scaled_axis(way * whole));
                let aside = Vec3::X * 0.3 * (whole - TAU).abs().min(1.0);
                let goes = Motion::new(still, to, way * told + aside).unwrap();
                let off = goes.turns().distance(way * whole);
                assert!(off < 2e-3, "{} for {whole} about {way}", goes.turns());
            }
        }
    }
    let little = Motion::new(still, still, Vec3::Y * 3.0);
    assert_eq!(little, None);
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

#[test]
fn it_goes_no_further_than_its_middle_and_its_turning_take_what_is_furthest_out() {
    let told = [0.0, 0.5, 3.0].map(|reach| spun().most(reach));
    for (told, right) in told.into_iter().zip([2.0, 2.5, 5.0]) {
        assert!((told - right).abs() < 1e-6, "{told}");
    }
}
