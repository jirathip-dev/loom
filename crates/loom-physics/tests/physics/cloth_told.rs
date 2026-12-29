use crate::cloth::{coarse, sheet};
use crate::cloth_sure::pinned;
use crate::{cube, flat, free, run};
use loom_physics::{
    Cloth, Kind, Part, Piece, Press, Quat, Shape, Slice, Soft, SoftId, Thing, Vec3, World,
};

fn between(world: &World, id: SoftId, other: Thing) -> Option<Press> {
    let told = |press: &&Press| {
        let same = [Some(Thing::Soft(press.soft)), press.other];
        same.contains(&Some(id.into())) && same.contains(&Some(other))
    };
    world.presses().iter().find(told).copied()
}

fn news(world: &mut World, (id, other): (SoftId, Thing), ticks: u16) -> usize {
    let each = (0..ticks).filter(|_| {
        run(world, 1, &flat);
        between(world, id, other).is_some_and(|press| press.new)
    });
    each.count()
}

fn shelf(rough: bool) -> (World, SoftId) {
    let mut soft = pinned(sheet(0.6, 0.6, coarse()));
    soft.rough = rough;
    let mut world = World::default();
    let id = world.add_soft(soft.placed(Vec3::Y * 0.5, Quat::IDENTITY));
    (world, id)
}

const ON: Vec3 = Vec3::new(0.33, 0.52, 0.33);

fn lie_on(world: &mut World) -> Vec<(&'static str, Thing)> {
    let stick = [0.0, 0.05].map(|x| Slice {
        at: Vec3::X * x,
        wide: 0.006,
        thick: 0.006,
    });
    let patch = Cloth {
        grain: 0.02,
        ..Cloth::default()
    };
    let at = |x: f32, z: f32| ON + Vec3::new(x, 0.0, z);
    vec![
        (
            "a small ball",
            world.add(free(Shape::Ball { radius: 0.005 }, ON)).into(),
        ),
        (
            "a wide ball",
            world
                .add(free(Shape::Ball { radius: 0.05 }, at(-0.2, 0.05)))
                .into(),
        ),
        ("a crate", world.add(free(cube(0.01), at(0.1, 0.0))).into()),
        (
            "a stuffed ball",
            world
                .add_soft(
                    Soft::stuffed([Shape::Ball { radius: 0.01 }], 0.02)
                        .placed(at(-0.1, -0.1), Quat::IDENTITY),
                )
                .into(),
        ),
        (
            "a stick",
            world
                .add_soft(
                    Soft::bendy(stick, Vec3::Z, 500.0, 1).placed(at(0.0, 0.1), Quat::IDENTITY),
                )
                .into(),
        ),
        (
            "a patch",
            world
                .add_soft(sheet(0.02, 0.02, patch).placed(at(0.1, -0.1), Quat::IDENTITY))
                .into(),
        ),
    ]
}

#[test]
fn what_lies_on_it_is_new_once_and_again_once_it_was_gone() {
    for rough in [false, true] {
        let count = lie_on(&mut shelf(rough).0).len();
        for own in 0..count {
            let (mut world, id) = shelf(rough);
            let (name, thing) = lie_on(&mut world)[own];
            let first = news(&mut world, (id, thing), 60);
            assert_eq!(first, 1, "{name}, rough {rough}: first told");
            let up = Vec3::Y * 0.05;
            match thing {
                Thing::Piece(piece) => {
                    let at = world.piece(piece).unwrap().centre();
                    world.put(piece, at + up, Quat::IDENTITY);
                }
                Thing::Soft(soft) => {
                    let (at, turn) = world.soft(soft).unwrap().place();
                    world.soft_mut(soft).unwrap().put(at + up, turn);
                }
            }
            let again = news(&mut world, (id, thing), 60);
            assert_eq!(again, 1, "{name}, rough {rough}: told again");
        }
    }
}

#[test]
fn what_is_thrown_up_and_falls_back_is_new_again() {
    let (mut world, id) = shelf(false);
    let ball = world.add(free(Shape::Ball { radius: 0.005 }, ON));
    assert_eq!(news(&mut world, (id, ball.into()), 60), 1);
    world.piece_mut(ball).unwrap().velocity = Vec3::Y * 2.0;
    assert_eq!(news(&mut world, (id, ball.into()), 90), 1);
}

fn sagging(mass: f32, turn: Quat, led: Option<f32>) -> [f32; 2] {
    let mut soft = sheet(1.0, 1.0, coarse());
    let brink = |at: &Vec3| [at.x, at.z].into_iter().any(|on| on < 0.001 || on > 0.999);
    for at in soft
        .places()
        .iter()
        .copied()
        .filter(brink)
        .collect::<Vec<Vec3>>()
    {
        soft.hold(at);
    }
    soft.damping = 20.0;
    let mut world = World::default();
    world.gravity = turn * (Vec3::NEG_Y * 9.81);
    let at = turn * Vec3::Y;
    let id = world.add_soft(soft.placed(at, turn));
    let radius = 0.1;
    let volume = 4.0 / 3.0 * std::f32::consts::PI * radius * radius * radius;
    let ball = Part {
        density: mass / volume,
        ..Shape::Ball { radius }.into()
    };
    let ball = world.add(free(ball, turn * Vec3::new(0.5, 1.0 + radius, 0.5)));
    let mut depth = 0.0;
    for _ in 0..200 {
        if let Some(gives) = led {
            world.lead(id, &|own| turn * own + at, gives);
        }
        run(&mut world, 1, &|_| f32::NEG_INFINITY);
        if let Some(press) = between(&world, id, ball.into()) {
            depth = press.depth;
        }
    }
    let up = (turn.inverse() * world.piece(ball).unwrap().centre()).y;
    [depth, 1.0 + radius - up]
}

#[test]
fn it_tells_how_far_it_is_pressed_in_however_it_is_turned_or_led() {
    let turns = [
        Quat::IDENTITY,
        Quat::from_rotation_x(1.2),
        Quat::from_rotation_z(3.0),
    ];
    for turn in turns {
        for led in [None, Some(1.0), Some(f32::INFINITY)] {
            let [light, heavy] = [0.5, 2.0].map(|mass| sagging(mass, turn, led));
            for [depth, sank] in [light, heavy] {
                assert!(sank > 0.01, "sank {sank}, led {led:?}");
                assert!(
                    (depth - sank).abs() < 0.015,
                    "{depth} for {sank}, led {led:?}, {turn}"
                );
            }
            assert!(heavy[0] > light[0] * 1.2, "{light:?} {heavy:?}");
        }
    }
}

#[test]
fn what_lies_flat_is_pressed_in_by_next_to_nothing() {
    let mut world = World::default();
    let id = world.add_soft(
        sheet(1.0, 1.0, coarse()).placed(Vec3::new(3.0, 0.01, 2.0), Quat::from_rotation_y(0.7)),
    );
    let load = world.add(free(cube(0.15), Vec3::new(3.5, 0.2, 2.2)));
    let mut told = 0;
    for tick in 0..60 {
        run(&mut world, 1, &flat);
        if let Some(press) = between(&world, id, load.into()).filter(|_| tick > 8) {
            told += 1;
            assert!(press.depth < 0.005, "{} deep", press.depth);
        }
    }
    assert!(told > 0);
}

#[test]
fn drawn_over_a_ball_it_tells_how_far_that_holds_it_out() {
    let mut world = World::default();
    let ball = Piece::new(Kind::Fixed, [Shape::Ball { radius: 0.15 }]);
    let ball = world.add(ball.placed(Vec3::Y * 0.4, Quat::IDENTITY));
    let id = world
        .add_soft(sheet(0.6, 0.6, coarse()).placed(Vec3::new(-0.3, 0.57, -0.3), Quat::IDENTITY));
    run(&mut world, 40, &flat);
    let press = between(&world, id, ball.into()).unwrap();
    assert!(
        press.normal.y > 0.8 && press.depth > 0.05 && press.depth < 0.4,
        "{press:?}"
    );
}
