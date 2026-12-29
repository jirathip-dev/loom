use crate::bound::Bound;
use crate::grain::{hash, rand};
use glam::{DVec3, Mat3, Mat4, Vec3};
use loom_render::{Instance, Vertex, Wind};

#[test]
fn a_reach_is_the_furthest_corner_of_the_box_and_all_the_wind_may_add() {
    let vertex = |at| Vertex {
        at,
        normal: [0., 1., 0.],
        uv: [0.; 2],
        colour: [255; 4],
    };
    let mut furthest = [0; 4];
    for case in 0..600 {
        let part = |n: i32| rand(hash(case, n)) * 4. - 2.;
        let places = [0, 3, 6].map(|n| [part(n), part(n + 1), part(n + 2)]);
        let bound = Bound::of(&places.map(vertex));
        let turn = [10, 13, 16].map(|n| Vec3::new(part(n), part(n + 1), part(n + 2)));
        let place = Mat4::from_translation(Vec3::new(5., 6., 7.))
            * Mat4::from_mat3(Mat3::from_cols(turn[0], turn[1], turn[2]));
        let one = Instance {
            sway: part(20),
            ..Instance::new(place, [1.; 4])
        };
        let wind = Wind {
            speed: part(21).abs() * 9.,
            ..Wind::default()
        };
        let half = |axis: usize| {
            let own = places.iter().filter_map(|at| at.get(axis));
            own.map(|n| f64::from(n.abs())).fold(0., f64::max)
        };
        let [x, y, z] = [0, 1, 2].map(|n| place.col(n).truncate().as_dvec3() * half(n));
        let corners = [x + y + z, x + y - z, x - y + z, x - y - z].map(DVec3::length);
        let still = corners.into_iter().fold(0., f64::max);
        for (corner, count) in corners.iter().zip(&mut furthest) {
            *count += i32::from(*corner >= still);
        }
        let top = places.map(|[_, y, _]| f64::from(y));
        let top = top.into_iter().fold(0., f64::max);
        let swing = f64::from(one.sway.abs()) * place.x_axis.truncate().as_dvec3().length();
        let wanted = still + (swing + f64::from(wind.pushes(&one))) * top.powi(2);
        let got = f64::from(bound.reach(&one, wind));
        assert!(
            (got - wanted).abs() < 1e-4 * (1. + wanted),
            "{case}: {got}, not {wanted}"
        );
    }
    assert!(furthest.iter().all(|count| *count > 60), "{furthest:?}");
}
