use crate::drops::facet::{Seen, entered, front, leaves, near, seen};
use glam::Vec3;

fn plate(high: f32, aside: f32) -> [Vec3; 3] {
    let at = |x: f32, z: f32| Vec3::new(x - aside, high, z - aside);
    [at(0.0, 0.0), at(0.0, 4.0), at(4.0, 0.0)]
}

#[test]
fn a_point_goes_in_through_the_front_only_and_where_that_is() {
    let down = Vec3::NEG_Y * 2.0;
    for (high, aside, by, right) in [
        (-1.0, 1.0, down, Some(0.5)),
        (-2.0, 1.0, down, Some(1.0)),
        (-0.5, 1.0, down, Some(0.25)),
        (-2.5, 1.0, down, None),
        (-1.0, 1.0, -down, None),
        (1.0, 1.0, -down, None),
        (1.0, 1.0, down, None),
        (0.0, 1.0, down, Some(0.0)),
        (1e-5, 1.0, down, Some(0.0)),
        (1.1e-5, 1.0, down, None),
        (-1.0, 1.0, Vec3::X, None),
        (0.0, 1.0, Vec3::X, None),
        (-1.0, 3.0, down, None),
        (-1.0, -1.0, down, None),
        (-1.0, -1.0, Vec3::new(4.0, -2.0, 4.0), Some(0.5)),
        (-1.0, 0.0, down, Some(0.5)),
    ] {
        let told = entered(plate(high, aside), by);
        assert_eq!(told, right, "{high} {aside} {by}");
    }
}

#[test]
fn a_point_sees_what_of_a_triangle_is_nearest_and_from_which_side() {
    let all = plate(-2.0, 1.0);
    assert_eq!(front(all), Vec3::Y);
    let right = Seen {
        shares: [0.5, 0.25, 0.25],
        far: 2.0,
        way: Vec3::Y,
        before: 2.0,
    };
    assert_eq!(seen(all, near(all)), right);
    let below = plate(2.0, 1.0);
    let told = seen(below, near(below));
    assert_eq!((told.before, told.way), (-2.0, Vec3::NEG_Y));
    let on = plate(0.0, 1.0);
    let told = seen(on, near(on));
    assert_eq!((told.far, told.way), (0.0, Vec3::Y));
    assert!(told.before.is_sign_positive());
}

#[test]
fn a_line_up_goes_out_or_in_through_what_is_over_it_once() {
    let turned = |high: f32, x: f32, y: f32| {
        [(0.0, 0.0), (5.0, 1.0), (2.0, 7.0)].map(|(a, b)| Vec3::new(a - x, b - y, high))
    };
    for high in [3.0, -3.0] {
        let over = i32::from(high > 0.0);
        for (x, y, within) in [
            (2.0, 2.0, 1),
            (0.5, 1.0, 1),
            (4.0, 1.5, 1),
            (2.0, 6.0, 1),
            (3.0, 0.5, 0),
            (0.5, 3.0, 0),
            (4.5, 3.0, 0),
            (-1.0, -1.0, 0),
            (6.0, 1.0, 0),
            (2.0, 8.0, 0),
        ] {
            let [a, b, c] = turned(high, x, y);
            let right = over * within;
            for own in [[a, b, c], [b, c, a], [c, a, b]] {
                assert_eq!(leaves(own), right, "{high} {x} {y}");
            }
            for own in [[a, c, b], [c, b, a], [b, a, c]] {
                assert_eq!(leaves(own), -right, "{high} {x} {y}");
            }
        }
    }
    let steep = [
        Vec3::new(-1.0, -1.0, -5.0),
        Vec3::new(3.0, -1.0, 5.0),
        Vec3::new(-1.0, 3.0, 5.0),
    ];
    assert_eq!(leaves(steep), 0);
    assert_eq!(leaves(steep.map(|at| at + Vec3::Z * 0.5)), 1);
    let [a, b, c] = steep.map(|at| at + Vec3::Z * 0.5);
    assert_eq!(leaves([b, a, c]), -1);
}

#[test]
fn a_line_through_the_edge_two_share_goes_out_once_and_what_is_on_it_is_not_under_it() {
    let nodes = [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)];
    let square = |high: f32, x: f32, y: f32| nodes.map(|(a, b)| Vec3::new(a - x, b - y, high));
    let over = |[a, b, c, d]: [Vec3; 4]| {
        let ways = [[[a, b, c], [a, c, d]], [[a, b, d], [b, c, d]]];
        ways.map(|way| way.into_iter().map(leaves).sum::<i32>())
    };
    for step in -7..8_i8 {
        let off = f32::from(step) * 0.25;
        for (x, y) in [(off, off), (off, -off), (off, 0.5)] {
            assert_eq!(over(square(1.0, x, y)), [1, 1], "{x} {y}");
            let [a, b, c, d] = square(1.0, x, y);
            assert_eq!(over([d, c, b, a]), [-1, -1], "{x} {y}");
            for high in [0.0, -1.0] {
                let [a, b, c, d] = square(high, x, y);
                assert_eq!(over([a, b, c, d]), [0, 0], "{x} {y}");
                assert_eq!(over([d, c, b, a]), [0, 0], "{x} {y}");
            }
        }
    }
    let round: Vec<Vec3> = (0..6_u8)
        .map(|at| {
            let turn = f32::from(at) * std::f32::consts::FRAC_PI_3;
            Vec3::new(turn.cos(), turn.sin(), 1.0)
        })
        .collect();
    let fan = (0..6).map(|at| leaves([Vec3::Z, round[at], round[(at + 1) % 6]]));
    assert_eq!(fan.sum::<i32>(), 1, "through the corner that all share");
    for off in [-0.5, 0.0, 0.5] {
        let [a, b] = [-1.0, 1.0].map(|x| Vec3::new(x + off, 0.0, 1.0));
        let [upper, lower] = [1.0, -1.0].map(|y| Vec3::new(off, y, 1.0));
        let both = leaves([a, b, upper]) + leaves([b, a, lower]);
        assert_eq!(both, 1, "through a level edge {off}");
    }
    let upright = [Vec3::new(0.0, -1.0, 0.0), Vec3::Y, Vec3::Z];
    assert_eq!(leaves(upright), 0);
}
