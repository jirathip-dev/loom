use crate::{cube, fixed};
use loom_physics::{Shape, Vec3, World};

const BALL: Shape = Shape::Ball { radius: 0.05 };
const CAPSULE: Shape = Shape::Capsule {
    half: 0.5,
    radius: 0.3,
};

fn ways() -> impl Iterator<Item = Vec3> {
    (0..1000_u16).map(|i| {
        let (turn, up) = (f32::from(i) * 2.4, f32::from(i) / 1000.0 - 0.5);
        Vec3::new(turn.cos(), up, turn.sin()).normalize()
    })
}

fn thick(shape: Shape) -> f32 {
    match shape {
        Shape::Ball { radius } | Shape::Capsule { radius, .. } => radius,
        Shape::Block { .. } | Shape::Drum { .. } => 0.0,
    }
}

#[test]
fn a_ray_at_the_middle_of_a_round_piece_meets_it_however_far_it_set_out() {
    for shape in [BALL, Shape::Ball { radius: 0.1 }, CAPSULE] {
        for far in [1.0, 30.0, 100.0, 300.0, 1000.0] {
            let mut world = World::default();
            world.add(fixed(shape, Vec3::ZERO));
            for way in ways() {
                let struck = world.ray(way * -far, way, far * 2.0, None);
                let struck = struck.unwrap_or_else(|| panic!("{shape:?} from {far} m along {way}"));
                let long = struck.normal.length();
                assert!((long - 1.0).abs() < 1e-5, "{shape:?} from {far} m: {long}");
                let level = Vec3::new(way.x, 0.0, way.z).normalize();
                let out = if shape == CAPSULE { level } else { way };
                let off = struck.normal.distance(-out);
                assert!(off < 0.02, "{shape:?} from {far} m: {}", struck.normal);
                let core = struck.at - struck.normal * thick(shape);
                let core = core - Vec3::Y * core.y.clamp(-0.5, 0.5);
                assert!(core.length() < 0.001, "{shape:?} from {far} m: {core}");
            }
        }
    }
}

#[test]
fn a_ray_from_afar_grazes_a_ball_and_goes_by_just_beside_it() {
    for far in [30.0, 300.0] {
        let mut world = World::default();
        world.add(fixed(Shape::Ball { radius: 0.1 }, Vec3::ZERO));
        for (side, meets) in [(0.0, true), (0.08, true), (0.098, true), (0.102, false)] {
            let from = Vec3::new(-far, side, 0.0);
            let struck = world.ray(from, Vec3::X, far * 2.0, None);
            assert_eq!(struck.is_some(), meets, "{side} beside from {far} m");
            if let Some(struck) = struck {
                assert!((struck.normal.y - side * 10.0).abs() < 1e-3, "{struck:?}");
            }
        }
    }
}

#[test]
fn a_ray_does_not_meet_what_is_behind_it_or_what_it_starts_in() {
    let mut world = World::default();
    for (i, shape) in [BALL, CAPSULE, cube(0.2)].into_iter().enumerate() {
        world.add(fixed(shape, Vec3::X * [0.0, 5.0, 10.0][i]));
    }
    for x in [0.0, 5.0, 10.0] {
        for way in [Vec3::Y, Vec3::NEG_Y, Vec3::Z] {
            assert_eq!(world.ray(Vec3::X * x, way, 50.0, None), None);
            assert_eq!(world.ray(Vec3::X * x + way * 2.0, way, 50.0, None), None);
        }
    }
}
