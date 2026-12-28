use crate::bendy::{BLADE, at, blade, both, both_heavier, ear, low, planted, tapered};
use crate::stuffed::{lying, pillow, top};
use crate::{TICK, block, cube, fixed, flat, free, run};
use loom_physics::{
    Kind, Part, Piece, PieceId, Press, Quat, Shape, Slice, Soft, SoftId, Thing, Vec3, World,
};
use std::f32::consts::FRAC_PI_2;

fn finger(world: &mut World, at: Vec3) -> PieceId {
    let ball = Piece::new(Kind::Moved, [Shape::Ball { radius: 0.03 }]);
    world.add(ball.placed(at, Quat::IDENTITY))
}

#[test]
fn a_finger_pushes_it_aside_and_it_swings_back() {
    for (name, soft, long) in both() {
        let (mut world, id, tip) = planted(soft, long);
        let rest = at(&world, id, &tip);
        let from = Vec3::new(0.0, long * 0.6, -0.08);
        let finger = finger(&mut world, from);
        let mut deepest = 0.0_f32;
        for tick in 1..=60_u8 {
            let by = Vec3::Z * (f32::from(tick) * 0.002);
            world.carry(finger, from + by, Quat::IDENTITY, TICK);
            run(&mut world, 1, &flat);
            let own = |press: &&Press| press.soft == id && press.other == Some(finger.into());
            let depth = world.presses().iter().find(own).map(|press| press.depth);
            deepest = deepest.max(depth.unwrap_or(0.0));
        }
        let pushed = at(&world, id, &tip).z - rest.z;
        assert!(pushed > 0.06, "{name} went {pushed} only");
        assert!(deepest > 0.04, "{name} says it bent {deepest}");
        world.remove(finger);
        run(&mut world, 1, &flat);
        assert!(!world.soft(id).unwrap().asleep(), "{name} stays bent");
        run(&mut world, 600, &flat);
        let far = at(&world, id, &tip).distance(rest);
        assert!(far < 0.006, "{name} is {far} from where it was");
        assert!(world.soft(id).unwrap().asleep(), "{name} never lies still");
    }
}

#[test]
fn it_pushes_what_is_free_and_together_they_keep_their_momentum() {
    let times = 1000.0;
    for (name, mut soft, long) in both_heavier(times) {
        soft.drag = 0.0;
        let mut soft = soft.placed(Vec3::new(0.0, 5.0, 0.0), Quat::IDENTITY);
        soft.throw(Vec3::Z * 3.0, Vec3::ZERO);
        let mass = soft.mass();
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add_soft(soft);
        let shape = Part {
            density: 500.0 * times,
            ..Shape::Ball { radius: 0.02 }.into()
        };
        let mut ball = free(shape, Vec3::new(0.0, 5.0 + long * 0.45, 0.06));
        (ball.drag, ball.spin_drag) = (0.0, 0.0);
        let ball = world.add(ball);
        run(&mut world, 60, &flat);
        let (soft, ball) = (world.soft(id).unwrap(), world.piece(ball).unwrap());
        let carried = soft.velocity() * mass + ball.velocity * ball.mass();
        let before = Vec3::Z * 3.0 * mass;
        assert!(ball.velocity.z > 0.01, "{name} {}", ball.velocity);
        assert!(
            carried.distance(before) < 0.02 * before.length(),
            "{name}: {carried} of {before}"
        );
    }
}

#[test]
fn it_does_not_pass_a_thin_wall_or_the_ground() {
    for (name, soft, _) in both() {
        for speed in [5.0, 20.0, 60.0] {
            for turn in [0.0, 0.8, 1.5] {
                let turn = Quat::from_rotation_y(turn) * Quat::from_rotation_z(turn);
                let mut world = World::default();
                let wall = block(Vec3::new(0.02, 2.0, 2.0));
                world.add(fixed(wall, Vec3::new(2.0, 1.0, 0.0)));
                let mut soft = soft.clone().placed(Vec3::Y, turn);
                soft.throw(Vec3::new(speed, -0.2 * speed, 0.0), Vec3::ZERO);
                let id = world.add_soft(soft);
                for _ in 0..240 {
                    run(&mut world, 1, &flat);
                    let soft = world.soft(id).unwrap();
                    let far = soft.skin().map(|(at, _)| at.x).fold(f32::MIN, f32::max);
                    assert!(far < 2.0, "{name} at {speed} m/s is at {far}");
                    assert!(low(soft) > -0.02, "{name} at {speed} m/s: {}", low(soft));
                }
            }
        }
    }
}

#[test]
fn it_lies_on_a_stuffed_thing_and_presses_it() {
    for (name, soft, _) in both() {
        let (mut world, below) = lying(pillow());
        let high = top(&world, below);
        let turn = Quat::from_rotation_z(FRAC_PI_2);
        let id = world.add_soft(soft.placed(Vec3::new(0.12, high + 0.2, 0.0), turn));
        let mut told = false;
        for _ in 0..600 {
            run(&mut world, 1, &flat);
            let other = |press: &Press| press.other == Some(below.into());
            let own = |press: &Press| press.other == Some(id.into());
            told |= world
                .presses()
                .iter()
                .any(|press| other(press) || own(press));
        }
        assert!(told, "{name} never told of it");
        let soft = world.soft(id).unwrap();
        assert!(soft.asleep(), "{name} never lies still");
        let up = soft.centre().y;
        assert!(
            up > high - 0.02 && up < high + 0.03,
            "{name} {up} of {high}"
        );
    }
}

fn bar(wide: f32, thick: f32, firmness: f32) -> Soft {
    let slices = [-0.15, 0.15].map(|x| Slice {
        at: Vec3::X * x,
        wide,
        thick,
    });
    let mut bar = Soft::bendy(slices, Vec3::Z, 400.0, 8);
    bar.firmness = firmness;
    bar
}

#[test]
fn one_lies_across_another_wherever_they_cross() {
    for (wide, thick, firmness) in [(0.05, 0.01, 1e6), (0.005, 5e-4, 5e9)] {
        for off in [0.0, 0.02, 0.0375] {
            let mut world = World::default();
            let mut under = bar(wide, thick, firmness).placed(Vec3::Y, Quat::IDENTITY);
            under.hold(Vec3::X * -0.15);
            under.hold(Vec3::X * 0.15);
            let under = world.add_soft(under);
            let turn = Quat::from_rotation_y(FRAC_PI_2);
            let over = bar(wide, thick, firmness).placed(Vec3::new(off, 1.02, 0.0), turn);
            let over = world.add_soft(over);
            run(&mut world, 600, &flat);
            let [under, over] = [under, over].map(|id| world.soft(id).unwrap());
            let up = over.centre().y;
            assert!(up > 0.9, "{wide} {off}: it fell through, to {up}");
            assert!(over.asleep() && under.asleep(), "{wide} {off}");
        }
    }
}

#[test]
fn it_bends_with_the_wind_more_in_more_of_it_and_broadside_most() {
    for (name, soft, long) in both() {
        let leans = |wind: Vec3| {
            let (mut world, id, tip) = planted(soft.clone(), long);
            let rest = at(&world, id, &tip);
            for _ in 0..400 {
                world.blow(id, &|_| wind);
                run(&mut world, 1, &flat);
            }
            assert!(world.soft(id).unwrap().asleep(), "{name} in {wind}");
            let by = at(&world, id, &tip) - rest;
            run(&mut world, 2, &flat);
            assert!(!world.soft(id).unwrap().asleep(), "{name}: the wind fell");
            run(&mut world, 600, &flat);
            let far = at(&world, id, &tip).distance(rest);
            assert!(far < 0.006, "{name} stays {far} aside");
            by
        };
        let [breeze, wind] = [1.0, 3.0].map(|speed| leans(Vec3::Z * speed).z);
        assert!(breeze > 0.002 && wind > breeze * 3.0, "{breeze} {wind}");
        assert!(leans(Vec3::Z * -3.0).z < -0.01, "{name}");
        let edge = leans(Vec3::X * 3.0).x;
        assert!(edge.abs() < wind * 0.1, "{name} {edge} {wind}");
    }
}

#[test]
fn a_steady_wind_lets_it_sleep_and_a_gust_wakes_it() {
    let (mut world, id, _) = planted(blade(), BLADE);
    let blow = |world: &mut World, speed: f32, ticks: u16| {
        for _ in 0..ticks {
            world.blow(id, &|_| Vec3::Z * speed);
            run(world, 1, &flat);
        }
        world.soft(id).unwrap().asleep()
    };
    assert!(blow(&mut world, 0.01, 1), "that is no wind");
    assert!(blow(&mut world, 2.0, 400));
    assert!(blow(&mut world, 2.05, 100), "that is the same wind");
    assert!(!blow(&mut world, 4.0, 2));
    assert!(blow(&mut world, 4.0, 400));
    world.blow(id, &|_| Vec3::NAN);
    run(&mut world, 1, &flat);
    assert!(world.soft(id).unwrap().centre().is_finite());
}

#[test]
fn a_stuffed_thing_goes_with_the_wind_by_its_drag() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let mut soft = pillow().placed(Vec3::Y, Quat::IDENTITY);
    soft.drag = 2.0;
    let id = world.add_soft(soft);
    for _ in 0..240 {
        world.blow(id, &|_| Vec3::X * 3.0);
        run(&mut world, 1, &|_| f32::NAN);
    }
    let speed = world.soft(id).unwrap().velocity();
    assert!(speed.distance(Vec3::X * 3.0) < 0.05, "{speed}");
}

fn sewn(soft: Soft, kind: Kind) -> (World, PieceId, SoftId) {
    let mut world = World::default();
    let head = Piece::new(kind, [cube(0.06)]);
    let head = world.add(head.placed(Vec3::Y * 1.94, Quat::IDENTITY));
    let id = world.add_soft(soft.placed(Vec3::Y * 2.0, Quat::IDENTITY));
    for off in [Vec3::X, -Vec3::X, Vec3::Z] {
        let at = Vec3::Y * 2.0 + off * 0.02;
        world.sew(head, id, at).unwrap();
    }
    (world, head, id)
}

#[test]
fn three_seams_hold_it_fast_to_a_piece_that_moves() {
    for (name, soft, long) in both() {
        let (_, tip) = (soft.bind(Vec3::ZERO), soft.bind(Vec3::Y * long));
        let root = soft.bind(Vec3::ZERO);
        let (mut world, head, id) = sewn(soft, Kind::Moved);
        run(&mut world, 400, &flat);
        assert!(world.soft(id).unwrap().asleep(), "{name} still sways");
        let upright = at(&world, id, &tip);
        assert!(upright.y > 2.0 + long * 0.9, "{name} fell over: {upright}");
        for tick in 0..180_u8 {
            let secs = f32::from(tick) * TICK;
            let to = Vec3::new(0.2 * (secs * 6.0).sin(), 1.94, 0.0);
            world.carry(head, to, Quat::from_rotation_y(secs), TICK);
            run(&mut world, 1, &flat);
            let foot = world.piece(head).unwrap().matrix();
            let foot = foot.transform_point3(Vec3::Y * 0.06);
            let far = at(&world, id, &root).distance(foot);
            assert!(far < 0.004, "{name} came off by {far}");
        }
    }
}

#[test]
fn it_hangs_on_a_free_piece_and_falls_with_it() {
    for (name, soft, _) in both() {
        let root = soft.bind(Vec3::ZERO);
        let (mut world, head, id) = sewn(soft, Kind::Free);
        run(&mut world, 600, &flat);
        let head = world.piece(head).unwrap();
        assert!(head.asleep(), "{name} never lets it lie still");
        assert!(head.centre().y < 0.12, "{name} {}", head.centre());
        let foot = head.matrix().transform_point3(Vec3::Y * 0.06);
        assert!(at(&world, id, &root).distance(foot) < 0.004, "{name}");
    }
}

#[test]
fn two_rough_ones_do_not_meet_and_still_meet_all_else() {
    let lands = |rough: bool| {
        let mut world = World::default();
        let mut under = bar(0.05, 0.01, 1e6).placed(Vec3::Y, Quat::IDENTITY);
        under.rough = rough;
        let under = under.held(Vec3::X * -0.15).held(Vec3::X * 0.15);
        let under = world.add_soft(under);
        let mut over = bar(0.05, 0.01, 1e6).placed(Vec3::Y * 1.05, Quat::IDENTITY);
        over.rough = rough;
        let over = world.add_soft(over);
        run(&mut world, 400, &flat);
        let met = |press: &Press| matches!(press.other, Some(Thing::Soft(_)));
        assert!(!rough || !world.presses().iter().any(met));
        assert!(world.soft(under).is_some());
        world.soft(over).unwrap().centre().y
    };
    assert!(lands(false) > 0.9);
    let floor = lands(true);
    assert!((0.0..0.02).contains(&floor), "it lies at {floor}");
}

#[test]
fn a_rough_one_ends_where_a_fine_one_does() {
    for (name, soft, long) in both() {
        let leans = |rough: bool| {
            let mut soft = soft.clone();
            soft.rough = rough;
            let (mut world, id, tip) = planted(soft, long);
            for _ in 0..400 {
                world.blow(id, &|_| Vec3::Z * 3.0);
                run(&mut world, 1, &flat);
            }
            at(&world, id, &tip)
        };
        let far = leans(true).distance(leans(false));
        assert!(far < 0.004, "{name} {far}");
    }
}

#[test]
fn few_links_lean_as_far_as_many() {
    let sizes = [(0.006, 6e-4), (0.005, 5e-4), (0.003, 4e-4)];
    let leans = |links: u8| {
        let mut soft = tapered(BLADE, sizes, 700.0, links);
        soft.firmness = 5e9;
        let (mut world, id, tip) = planted(soft, BLADE);
        for _ in 0..400 {
            world.blow(id, &|_| Vec3::Z * 2.0);
            run(&mut world, 1, &flat);
        }
        at(&world, id, &tip).z
    };
    let (few, many) = (leans(3), leans(24));
    assert!((few / many - 1.0).abs() < 0.12, "{few} {many}");
}

#[test]
fn a_crate_that_falls_on_an_ear_flattens_it_and_does_not_throw_it_about() {
    let mut world = World::default();
    let turn = Quat::from_rotation_x(FRAC_PI_2);
    let id = world.add_soft(ear().placed(Vec3::Y * 0.02, turn));
    run(&mut world, 120, &flat);
    let load = world.add(free(cube(0.1), Vec3::new(0.0, 0.5, 0.1)));
    for _ in 0..300 {
        run(&mut world, 1, &flat);
        let soft = world.soft(id).unwrap();
        assert!(soft.energy() < 0.5, "it has {} J", soft.energy());
    }
    let foot = world.piece(load).unwrap().centre().y - 0.1;
    assert!((-0.001..0.03).contains(&foot), "{foot}");
}
