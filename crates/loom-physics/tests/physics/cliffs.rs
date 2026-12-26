use crate::joints::centre;
use crate::{TICK, block, cube, free};
use loom_physics::{Quat, Shape, Vec2, Vec3, World};

const BALL: Shape = Shape::Ball { radius: 0.2 };
const SPEEDS: [f32; 6] = [3.0, 12.0, 15.0, 25.0, 40.0, 70.0];
const FASTER: [f32; 3] = [100.0, 150.0, 200.0];

type Hill = fn(Vec2) -> f32;

const SLANT: f32 = 0.4;
const HILLS: [(&str, Hill, f32); 4] = [
    ("wall", wall, 0.0),
    ("slanted wall", slanted, SLANT),
    ("tent", tent, 0.0),
    ("mound", mound, 0.0),
];

fn wall(at: Vec2) -> f32 {
    if (at.x - 6.0).abs() < 1.0 { 5.0 } else { 0.0 }
}

fn slanted(at: Vec2) -> f32 {
    wall(Vec2::new(at.x + at.y * SLANT, 0.0))
}

fn tent(at: Vec2) -> f32 {
    (5.0 - (at.x - 6.0).abs() * 5.0).max(0.0)
}

fn mound(at: Vec2) -> f32 {
    5.0 * (-(at.x - 6.0).powi(2) * 4.0).exp()
}

fn hits((name, hill, slant): (&str, Hill, f32), (shape, turn): (Shape, Quat), speed: f32) {
    for high in [0.21, 1.7] {
        let from = Vec3::Y * high;
        let mut piece = free(shape, from).placed(from, turn);
        piece.velocity = Vec3::X * speed;
        let mut world = World::default();
        let id = world.add(piece);
        let what = format!("{shape:?} at {speed} m/s, {high} m up, into the {name}");
        for _ in 0..90 {
            world.step(TICK, &hill);
            let at = centre(&world, id);
            let deep = hill(Vec2::new(at.x, at.z)) - at.y;
            assert!(deep < 0.06, "{what} sank {deep}");
        }
        let end = centre(&world, id);
        let over = end.y > 4.0;
        assert!(
            end.x + end.z * slant < 6.5 || over,
            "{what} came out at {end}"
        );
    }
}

#[test]
fn nothing_fast_goes_into_a_steep_ridge() {
    let drum = Shape::Drum {
        half: 0.3,
        radius: 0.2,
    };
    let capsule = Shape::Capsule {
        half: 0.3,
        radius: 0.2,
    };
    let lying = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let shapes = [
        (BALL, Quat::IDENTITY),
        (cube(0.2), Quat::IDENTITY),
        (block(Vec3::new(0.4, 0.1, 0.2)), Quat::from_rotation_y(0.5)),
        (drum, Quat::IDENTITY),
        (drum, lying),
        (capsule, lying),
    ];
    for hill in HILLS {
        for speed in SPEEDS {
            for shape in shapes {
                hits(hill, shape, speed);
            }
        }
        for speed in FASTER {
            hits(hill, (BALL, Quat::IDENTITY), speed);
        }
    }
}

#[test]
fn a_fast_ball_does_not_leave_through_the_side_of_a_pit() {
    let pit = |at: Vec2| if at.length() < 4.0 { -6.0 } else { 0.0 };
    for speed in SPEEDS.into_iter().chain(FASTER) {
        let mut world = World::default();
        let mut ball = free(BALL, Vec3::Y * -3.0);
        ball.velocity = Vec3::new(speed, -speed * 0.3, speed * 0.5);
        let id = world.add(ball);
        for _ in 0..120 {
            world.step(TICK, &pit);
            let at = centre(&world, id);
            assert!(Vec2::new(at.x, at.z).length() < 4.0, "{speed}: {at}");
            assert!(at.y > -5.95, "{speed}: {at}");
        }
    }
}

#[test]
fn a_fast_ball_is_not_held_up_by_gentle_ground() {
    let waves = |at: Vec2| 0.3 * (at.x * 0.4).sin();
    let mut world = World::default();
    let mut ball = free(BALL, Vec3::Y * 0.21);
    ball.velocity = Vec3::X * 10.0;
    let id = world.add(ball);
    for _ in 0..120 {
        world.step(TICK, &waves);
        let at = centre(&world, id);
        assert!(at.y - waves(Vec2::new(at.x, at.z)) > 0.15, "{at}");
    }
    let at = centre(&world, id);
    assert!(at.x > 13.0, "it only got to {at}");
}
