use super::{Air, Wind};
use crate::cases::Cases;
use crate::effects::tests::scene;
use crate::{Emitter, Instance};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::TAU;

fn air(wind: Wind, time: f32) -> Air {
    let mut scene = scene().with_time(time);
    scene.wind(wind);
    Air::new(&scene)
}

fn steady(along: Vec2, speed: f32) -> Wind {
    Wind {
        along,
        speed,
        gusts: 0.0,
    }
}

fn leaning(one: Instance) -> Vec3 {
    let own = Vec3::new(one.wobble.sin(), 0.0, one.wobble.cos()) * one.sway;
    one.place.transform_vector3(own) / one.place.y_axis.length()
}

fn plant(turn: f32, at: Vec3, scale: Vec3) -> Instance {
    let place = Mat4::from_scale_rotation_translation(scale, Quat::from_rotation_y(turn), at);
    Instance {
        sway: 0.1,
        ..Instance::new(place, [1.0; 4])
    }
}

#[test]
fn in_still_air_a_thing_swings_along_its_own_x_by_its_wobble() {
    let mut cases = Cases::new(300);
    let calm = air(Wind::default(), 3.0);
    for _ in 0..200 {
        let turn = f32::from(cases.below(100)) / 100.0 * TAU;
        let wobble = f32::from(cases.below(200)) / 10.0 - 10.0;
        let one = Instance {
            wobble,
            ..plant(turn, Vec3::ZERO, Vec3::splat(2.0))
        };
        let want = Quat::from_rotation_y(turn) * Vec3::X * wobble.sin() * 0.1;
        let got = leaning(calm.bends(one));
        assert!(got.distance(want) < 1e-5, "{wobble}: {got} for {want}");
        let stone = Instance { sway: 0.0, ..one };
        assert_eq!(calm.bends(stone), stone);
    }
}

#[test]
fn a_thing_leans_down_the_wind_however_it_is_turned_and_scaled() {
    let mut cases = Cases::new(301);
    for _ in 0..200 {
        let [way, turn] = [0, 0].map(|_| f32::from(cases.below(100)) / 100.0 * TAU);
        let speed = f32::from(cases.below(12)) + 1.0;
        let along = Vec2::from_angle(way);
        let scale = Vec3::from([0; 3].map(|_| f32::from(cases.below(8) + 1) / 4.0));
        let one = Instance {
            wobble: speed,
            ..plant(turn, Vec3::new(4.0, 1.0, -7.0), scale)
        };
        let got = leaning(air(steady(along * 3.0, speed), 9.0).bends(one));
        let swing = Quat::from_rotation_y(turn) * Vec3::X * speed.sin() * 0.1 * scale.x / scale.y;
        let push = 0.1 * speed / 1.5 / (1.0 + speed / 25.0);
        let want = swing + Vec3::new(along.x, 0.0, along.y) * push;
        assert!(got.distance(want) < 1e-5, "{scale}: {got} for {want}");
    }
    let flat = plant(0.0, Vec3::ZERO, Vec3::new(0.0, 1.0, 1.0));
    let bent = air(steady(Vec2::X, 8.0), 0.0).bends(flat);
    assert!(bent.sway.is_finite(), "no width to lean along");
}

#[test]
fn gusts_cross_the_ground_and_never_turn_the_wind_back() {
    let wind = Wind {
        along: Vec2::X,
        speed: 4.0,
        gusts: 1.0,
    };
    let lean = |time, x| leaning(air(wind, time).bends(plant(0.0, Vec3::X * x, Vec3::ONE)));
    let (mut least, mut most) = (f32::MAX, 0.0_f32);
    for step in 0..400_u16 {
        let far = lean(f32::from(step) * 0.05, 5.0).x;
        (least, most) = (least.min(far), most.max(far));
    }
    assert!((0.0..0.06).contains(&least), "{least}");
    assert!(most > 0.35 && most <= 0.46, "{most}");
    let apart = lean(1.0, 0.0).distance(lean(1.0, 9.0));
    assert!(apart > 0.01, "far apart they lean by other amounts");
    let wrapped = lean(0.0, 5.0).distance(lean(4_095.999, 5.0));
    assert!(wrapped < 0.01, "no jump where the clock wraps: {wrapped}");
}

#[test]
fn no_gust_pushes_further_than_a_wind_says_it_may() {
    let mut cases = Cases::new(302);
    let mut closest = 0.0_f32;
    for _ in 0..4_000 {
        let mut some = || f32::from(cases.below(100)) / 100.0;
        let wind = Wind {
            along: Vec2::from_angle(some() * TAU),
            speed: some() * 45.0,
            gusts: some(),
        };
        let scale = Vec3::new(some(), some(), some()) + 0.2;
        let slant = Mat4::from_scale(Vec3::new(some() + 0.2, 1.0, 1.0));
        let at = Vec3::new(some(), 0.0, some()) * 40.0;
        let one = plant(some() * TAU, at, scale);
        let one = Instance {
            place: slant * one.place,
            ..one
        };
        let bent = air(wind, some() * 900.0).bends(one);
        let lean = Vec3::new(bent.wobble.sin(), 0.0, bent.wobble.cos()) * bent.sway;
        let pushed = one.place.transform_vector3(lean).length();
        let most = wind.pushes(&one);
        assert!(pushed <= most * 1.0001, "{pushed} past {most} in {wind:?}");
        closest = closest.max(pushed / most.max(1e-6));
    }
    assert!(closest > 0.8, "no looser than it must be: {closest}");
    let bad = Wind {
        speed: f32::NAN,
        ..Wind::default()
    };
    assert_eq!(bad.pushes(&plant(0.0, Vec3::ZERO, Vec3::ONE)), 0.0);
}

#[test]
fn a_wind_that_is_no_number_is_a_still_one() {
    for bad in [f32::NAN, f32::INFINITY, -3.0] {
        let wind = Wind {
            along: Vec2::new(bad, 0.0),
            speed: bad,
            gusts: bad,
        };
        let clean = wind.sanitized();
        assert_eq!((clean.speed, clean.gusts), (0.0, 0.0), "{bad}");
        assert!(clean.along.is_normalized(), "{bad}: {}", clean.along);
    }
    assert_eq!(steady(Vec2::ZERO, 90.0).sanitized().speed, 40.0);
    assert_eq!(steady(Vec2::ZERO, 1.0).sanitized().along, Vec2::X);
}

#[test]
fn particles_drift_with_the_wind_by_their_drag() {
    let speed = air(steady(Vec2::Y, 3.0), 0.0).carries();
    assert!(speed.distance(Vec3::Z * 3.0) < 1e-6, "{speed}");
    let puff = |drag| Emitter {
        drag,
        burst: true,
        count: 1,
        life: 4.0,
        ..Emitter::smoke(1, Vec3::ZERO, 2.0)
    };
    let drift = |drag: f32| {
        let at = |wind| Vec3::from_array(puff(drag).carried(wind)[0].at);
        at(speed) - at(Vec3::ZERO)
    };
    assert_eq!(drift(0.0), Vec3::ZERO, "nothing drags on it");
    let [light, heavy] = [4.0, 0.5].map(drift);
    let want = |drag: f32| 3.0 * (2.0 - (1.0 - (-2.0 * drag).exp()) / drag);
    assert!(light.distance(Vec3::Z * want(4.0)) < 1e-3, "{light}");
    assert!(heavy.distance(Vec3::Z * want(0.5)) < 1e-3, "{heavy}");
}
