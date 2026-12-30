use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{DVec4, Mat4, Vec3, Vec4};

use super::super::{Ball, Eyed, Sight};
use crate::cases::Cases;
use crate::device::runs::Bits;
use crate::device::uniform::{CASCADES, SceneUniform, sunward};
use crate::effects::tests::some;
use crate::{Eye, Light, Scene};

const CLEAR: f64 = 1e-3;

struct Told {
    miss: f64,
    hold: f64,
}

fn told(plane: Vec4, side: f32, by: Vec4, ball: Ball) -> Told {
    let plane = (by * side + plane).as_dvec4();
    let ahead = plane.dot(ball.centre.as_dvec3().extend(1.0));
    let reach = f64::from(ball.radius) * plane.truncate().length();
    Told {
        miss: ahead + reach,
        hold: ahead - reach,
    }
}

fn sides(matrix: Mat4, side: f32, ball: Ball) -> [(Told, DVec4); 6] {
    let [x, y, z, w] = [0, 1, 2, 3].map(|row| matrix.row(row));
    let own = |plane: Vec4, side, by: Vec4| (told(plane, side, by, ball), (by + plane).as_dvec4());
    [
        own(x, side, w),
        own(-x, side, w),
        own(y, side, w),
        own(-y, side, w),
        own(z, 0.0, Vec4::ZERO),
        own(-z, 1.0, w),
    ]
}

fn missed(all: &[(Told, DVec4)]) -> f64 {
    let each = all.iter().map(|(told, _)| told.miss);
    each.fold(f64::INFINITY, f64::min)
}

fn one_by_one(scene: &SceneUniform, ball: Ball) -> Option<(bool, [bool; CASCADES])> {
    let along = -sunward(Vec4::from_array(scene.towards).truncate()).as_dvec3();
    let eye = sides(scene.view_proj, 1.0, ball);
    let away = eye
        .iter()
        .filter(|(_, plane)| plane.truncate().dot(along) <= 0.0);
    let crosses = away
        .map(|(told, _)| told.miss)
        .fold(f64::INFINITY, f64::min);
    let maps = scene.cascades.map(|map| missed(&sides(map, 1.0, ball)));
    let held = scene.cascades.map(|map| {
        let each = sides(map, 0.96, ball).map(|(told, _)| told.hold);
        each.into_iter().fold(f64::INFINITY, f64::min)
    });
    let seen = missed(&eye);
    let mut all = [seen, crosses].into_iter().chain(maps).chain(held);
    let cast = |at: usize| {
        let nearer = held.iter().take(at).any(|held| *held > 0.0);
        crosses > 0.0 && maps[at] > 0.0 && !nearer
    };
    let sure = all.all(|told| told.abs() > CLEAR);
    sure.then(|| (seen > 0.0, [0, 1, 2].map(cast)))
}

fn yes(bits: &Bits, at: usize) -> bool {
    bits.four(at / 4) >> (at % 4) & 1 == 1
}

#[test]
fn what_is_seen_and_what_casts_a_shadow_is_what_one_ball_at_a_time_says() {
    let mut cases = Cases::new(206);
    let mut found = [0; 5];
    for case in 0..300 {
        let from = some(&mut cases, 10.0) + Vec3::Y * 12.0;
        let eye = Eye {
            view: look_at_mat4(from, from + some(&mut cases, 5.0) + Vec3::X * 6.0, Vec3::Y),
            proj: directx::perspective(0.9, 1.6, 0.1, 300.0),
        };
        let light = Light {
            towards: cases.pick(&[Vec3::Y, Vec3::ONE, Vec3::new(3.0, 0.4, -1.0), Vec3::ZERO]),
            colour: [1.0; 3],
        };
        let scene = Scene::new(eye, light, [0.0; 3], [0.0; 3]);
        let scene = SceneUniform::new(&scene, None);
        let balls: Vec<_> = (0..cases.below(150))
            .map(|_| Ball {
                centre: from + some(&mut cases, 60.0),
                radius: cases.pick(&[0.0, 0.05, 0.4, 3.0, 12.0]),
                top: 0.0,
            })
            .collect();
        let eyed = Eyed::new(&scene, &balls);
        let through = Sight::through(scene.view_proj).sees(&balls);
        let thrown = eyed.casts(&scene, &balls);
        for (at, ball) in balls.iter().enumerate() {
            let Some((seen, cast)) = one_by_one(&scene, *ball) else {
                continue;
            };
            let got = (
                yes(&eyed.seen, at),
                thrown.each_ref().map(|bits| yes(bits, at)),
            );
            assert_eq!(got, (seen, cast), "case {case}: {ball:?}");
            assert_eq!(yes(&through, at), seen, "case {case}: {ball:?}");
            let [near, middle, far] = cast;
            let told = [seen, near, middle, far, !seen && cast.contains(&true)];
            for (found, told) in found.iter_mut().zip(told) {
                *found += u32::from(told);
            }
        }
    }
    assert!(found.iter().all(|found| *found > 200), "{found:?}");
}

#[test]
fn a_ball_whose_place_or_size_is_no_number_is_drawn() {
    let eye = Eye {
        view: Mat4::IDENTITY,
        proj: directx::perspective(0.9, 1.6, 0.1, 300.0),
    };
    let light = Light {
        towards: Vec3::Y,
        colour: [1.0; 3],
    };
    let scene = SceneUniform::new(&Scene::new(eye, light, [0.0; 3], [0.0; 3]), None);
    let ball = |x, radius| Ball {
        centre: Vec3::new(x, 0.0, -5.0),
        radius,
        top: 0.0,
    };
    let balls = [ball(f32::NAN, 1.0), ball(0.0, f32::NAN), ball(900.0, 1.0)];
    let eyed = Eyed::new(&scene, &balls);
    assert_eq!(eyed.seen.four(0) & 0b111, 0b011);
    for cast in eyed.casts(&scene, &balls) {
        assert_eq!(cast.four(0) & 0b111, 0b011);
    }
}
