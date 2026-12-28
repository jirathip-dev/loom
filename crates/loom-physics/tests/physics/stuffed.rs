use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{Bound, Kind, Part, Piece, PieceId, Quat, Shape, Soft, SoftId, Vec3, World};

pub(crate) const HIGH: f32 = 0.09;

fn stuffing(shape: Shape, at: Vec3, turn: Quat) -> Part {
    Part {
        shape,
        at,
        turn,
        density: 60.0,
    }
}

pub(crate) fn pillow() -> Soft {
    let half = Vec3::new(0.3, HIGH, 0.22);
    Soft::stuffed([stuffing(block(half), Vec3::ZERO, Quat::IDENTITY)], 0.08)
}

pub(crate) fn figure() -> Soft {
    let ball = |y: f32, radius: f32| stuffing(Shape::Ball { radius }, Vec3::Y * y, Quat::IDENTITY);
    let limb = |x: f32, y: f32, turn: f32| {
        let shape = Shape::Capsule {
            half: 0.09,
            radius: 0.05,
        };
        stuffing(shape, Vec3::new(x, y, 0.0), Quat::from_rotation_z(turn))
    };
    let parts = [
        ball(0.0, 0.16),
        ball(0.26, 0.13),
        limb(0.2, 0.06, 1.2),
        limb(-0.2, 0.06, -1.2),
        limb(0.1, -0.2, 0.3),
        limb(-0.1, -0.2, -0.3),
    ];
    Soft::stuffed(parts, 0.09)
}

pub(crate) fn both() -> [(&'static str, Soft); 2] {
    [("a pillow", pillow()), ("a figure", figure())]
}

pub(crate) fn lying(soft: Soft) -> (World, SoftId) {
    let mut world = World::default();
    let turn = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let turn = if soft.skin().any(|(at, _)| at.y > 0.2) {
        turn
    } else {
        Quat::IDENTITY
    };
    let id = world.add_soft(soft.placed(Vec3::Y * 0.2, turn));
    run(&mut world, 300, &flat);
    assert!(world.soft(id).unwrap().asleep(), "it never lay still");
    (world, id)
}

pub(crate) fn top(world: &World, id: SoftId) -> f32 {
    let skin = world.soft(id).unwrap().skin();
    skin.map(|(at, _)| at.y).fold(f32::MIN, f32::max)
}

fn low(world: &World, id: SoftId) -> f32 {
    let skin = world.soft(id).unwrap().skin();
    skin.map(|(at, _)| at.y).fold(f32::MAX, f32::min)
}

fn marks(soft: &Soft) -> Vec<(Bound, Vec3)> {
    let skin = soft.skin().map(|(at, _)| at);
    skin.map(|at| (soft.bind(at), at)).collect()
}

fn given(soft: &Soft, marks: &[(Bound, Vec3)]) -> Vec<f32> {
    let (at, turn) = soft.place();
    let far = |(on, rest): &(Bound, Vec3)| soft.at(on).distance(at + turn * *rest);
    marks.iter().map(far).collect()
}

fn finger(world: &mut World, at: Vec3) -> PieceId {
    let ball = Piece::new(Kind::Moved, [Shape::Ball { radius: 0.06 }]);
    world.add(ball.placed(at, Quat::IDENTITY))
}

#[test]
fn a_stuffed_thing_gives_where_it_is_pressed_and_springs_back() {
    for (name, soft) in both() {
        let marks = marks(&soft);
        let (mut world, id) = lying(soft);
        let soft = world.soft(id).unwrap();
        let (before, middle) = (top(&world, id), soft.centre());
        let mut at = middle.with_y(before + 0.07);
        let finger = finger(&mut world, at);
        let deep = before * 0.35;
        for _ in 0..60 {
            at.y -= (deep + 0.01) / 60.0;
            world.carry(finger, at, Quat::IDENTITY, TICK);
            run(&mut world, 1, &flat);
        }
        run(&mut world, 60, &flat);
        let soft = world.soft(id).unwrap();
        let far = given(soft, &marks);
        let most = far.iter().copied().fold(0.0, f32::max);
        let still = far.iter().filter(|far| **far < most * 0.4).count();
        assert!(most > deep * 0.5, "{name} gave {most} of {deep}");
        assert!(still * 2 > far.len(), "{name} gave all over");
        let volume = soft.volume();
        assert!(
            (volume - 1.0).abs() < 0.04,
            "{name} has {volume} of it left"
        );
        world.remove(finger);
        run(&mut world, 240, &flat);
        let soft = world.soft(id).unwrap();
        let most = given(soft, &marks).into_iter().fold(0.0, f32::max);
        assert!(most < 0.012, "{name} kept a dent of {most}");
        assert!((soft.volume() - 1.0).abs() < 0.005, "{}", soft.volume());
        assert!(soft.asleep(), "{name} never lay still again");
    }
}

#[test]
fn a_crate_sinks_deeper_into_what_is_softer_or_when_it_is_heavier() {
    let sunk = |firmness: f32, density: f32| {
        let mut soft = pillow();
        soft.firmness = firmness;
        let (mut world, id) = lying(soft);
        let before = top(&world, id);
        let load = Part {
            density,
            ..cube(0.1).into()
        };
        let load = world.add(free(load, Vec3::Y * (before + 0.11)));
        run(&mut world, 400, &flat);
        assert!(world.piece(load).unwrap().asleep(), "{firmness} {density}");
        before - (world.piece(load).unwrap().centre().y - 0.1)
    };
    let [soft, firm, heavy] = [(8e3, 1e3), (4e4, 1e3), (8e3, 3e3)].map(|(f, d)| sunk(f, d));
    assert!(firm > 0.0 && firm < soft * 0.5, "{firm} {soft}");
    assert!(heavy > soft * 1.8 && heavy < HIGH * 2.0, "{heavy} {soft}");
}

#[test]
fn hard_and_soft_push_each_other_and_keep_their_momentum() {
    for (name, soft) in both() {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let mut soft = soft.placed(Vec3::new(-0.6, 5.0, 0.03), Quat::IDENTITY);
        soft.drag = 0.0;
        soft.throw(Vec3::X * 3.0, Vec3::Y);
        let id = world.add_soft(soft);
        let mut hard = free(cube(0.1), Vec3::new(0.2, 5.02, 0.0));
        (hard.drag, hard.spin_drag) = (0.0, 0.0);
        let hard = world.add(hard);
        let carried = |world: &World| {
            let (soft, hard) = (world.soft(id).unwrap(), world.piece(hard).unwrap());
            soft.velocity() * soft.mass() + hard.velocity * hard.mass()
        };
        let before = carried(&world);
        run(&mut world, 90, &flat);
        let after = carried(&world);
        assert!(
            before.distance(after) < 0.01 * before.length(),
            "{name} {before} {after}"
        );
        let (soft, hard) = (world.soft(id).unwrap(), world.piece(hard).unwrap());
        assert!(hard.velocity.x > soft.velocity().x, "{name} went through");
        assert!(hard.velocity.x > 0.5, "{name} {}", hard.velocity);
    }
}

#[test]
fn it_turns_in_the_air_as_a_hard_thing_does() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let mut soft = pillow().placed(Vec3::Y * 5.0, Quat::IDENTITY);
    (soft.drag, soft.firmness) = (0.0, 5e4);
    soft.throw(Vec3::ZERO, Vec3::Y * 2.0);
    let id = world.add_soft(soft);
    run(&mut world, 60, &flat);
    let (_, turn) = world.soft(id).unwrap().place();
    let about = turn.to_scaled_axis();
    assert!((about.y - 2.0).abs() < 0.06, "{about}");
}

#[test]
fn two_stuffed_things_press_each_other() {
    let (mut world, below) = lying(pillow());
    let above = world.add_soft(figure().placed(Vec3::Y * 0.65, Quat::IDENTITY));
    let (mut deepest, mut told) = (0.0_f32, 0);
    for _ in 0..600 {
        run(&mut world, 1, &flat);
        let pair = world.presses().iter().filter(|press| press.other.is_some());
        let depths: Vec<f32> = pair.map(|press| press.depth).collect();
        told = told.max(depths.len());
        deepest = depths.into_iter().fold(deepest, f32::max);
    }
    assert_eq!(told, 1, "a pair is told of once a step");
    assert!(deepest > 0.03, "{deepest}");
    for id in [below, above] {
        let soft = world.soft(id).unwrap();
        assert!(soft.asleep());
        assert!(low(&world, id) > -0.01, "{}", low(&world, id));
        assert!((soft.volume() - 1.0).abs() < 0.02, "{}", soft.volume());
    }
}

#[test]
fn it_holds_on_a_gentle_slope() {
    let slope = |at: loom_physics::Vec2| at.x * 0.3;
    let mut world = World::default();
    let turn = Quat::from_rotation_z(0.3_f32.atan());
    let id = world.add_soft(pillow().placed(turn * Vec3::Y * (HIGH + 0.01), turn));
    run(&mut world, 30, &slope);
    let before = world.soft(id).unwrap().centre();
    run(&mut world, 300, &slope);
    let soft = world.soft(id).unwrap();
    assert!(soft.centre().distance(before) < 0.02, "{}", soft.centre());
    assert!(soft.asleep());
}

#[test]
fn it_does_not_pass_a_thin_wall() {
    for (name, soft) in both() {
        for speed in [5.0, 20.0, 60.0] {
            let mut world = World::default();
            let wall = block(Vec3::new(0.02, 2.0, 2.0));
            world.add(fixed(wall, Vec3::new(2.0, 1.0, 0.0)));
            let mut soft = soft.clone().placed(Vec3::Y, Quat::from_rotation_y(0.5));
            soft.throw(Vec3::X * speed, Vec3::ZERO);
            let id = world.add_soft(soft);
            run(&mut world, 180, &flat);
            let soft = world.soft(id).unwrap();
            let far = soft.skin().map(|(at, _)| at.x).fold(f32::MIN, f32::max);
            assert!(far < 2.0, "{name} at {speed} m/s is at {far}");
            assert!((soft.volume() - 1.0).abs() < 0.02, "{}", soft.volume());
        }
    }
}

#[test]
fn a_heavy_weight_flattens_it_and_it_still_comes_back() {
    for (name, soft) in both() {
        let marks = marks(&soft);
        let (mut world, id) = lying(soft);
        let load = Part {
            density: 2e4,
            ..cube(0.15).into()
        };
        let at = world.soft(id).unwrap().centre().with_y(0.8);
        let load = world.add(free(load, at));
        for _ in 0..240 {
            run(&mut world, 1, &flat);
            let soft = world.soft(id).unwrap();
            assert!(soft.energy() < 60.0, "{name} has {} J", soft.energy());
        }
        world.remove(load);
        run(&mut world, 300, &flat);
        let soft = world.soft(id).unwrap();
        let most = given(soft, &marks).into_iter().fold(0.0, f32::max);
        assert!(most < 0.015, "{name} kept a dent of {most}");
    }
}

#[test]
fn from_the_softest_to_the_firmest_it_gains_no_energy_and_lies_still() {
    for (firmness, dt) in [
        (1e3, TICK),
        (1e5, TICK),
        (1e7, TICK),
        (1e4, 0.05),
        (1e4, 0.004),
    ] {
        for (name, mut soft) in both() {
            soft.firmness = firmness;
            soft = soft.placed(Vec3::Y * 0.6, Quat::from_rotation_z(0.4));
            let mut world = World::default();
            let id = world.add_soft(soft);
            let whole = |world: &World| {
                let soft = world.soft(id).unwrap();
                soft.energy() + soft.mass() * 9.81 * soft.centre().y
            };
            let most = whole(&world);
            let mut left = 6.0;
            while left > 0.0 {
                world.step(dt, &flat);
                left -= dt;
                let now = whole(&world);
                assert!(
                    now < most * 1.02,
                    "{name} {firmness} {dt}: {most} became {now}"
                );
            }
            let soft = world.soft(id).unwrap();
            assert!(
                soft.asleep(),
                "{name} {firmness} {dt} has {} J",
                soft.energy()
            );
        }
    }
}

#[test]
fn steps_of_changing_length_stir_nothing_up() {
    for firmness in [1e3, 1e5] {
        for lengths in [[0.016, 0.004], [0.03, 0.004]] {
            let mut world = World::default();
            world.gravity = Vec3::ZERO;
            let mut soft = pillow();
            soft.firmness = firmness;
            soft.throw(Vec3::ZERO, Vec3::new(1.0, 0.5, 0.3));
            let id = world.add_soft(soft);
            let before = world.soft(id).unwrap().energy();
            for dt in lengths.repeat(150) {
                world.step(dt, &|_| f32::NAN);
            }
            let after = world.soft(id).unwrap().energy();
            assert!(
                after < before,
                "{firmness} {lengths:?}: {after} J of {before}"
            );
        }
    }
}
