use crate::bendy::both;
use crate::bendy_knocked::even;
use crate::{flat, free, run};
use loom_physics::{Bound, Press, Quat, Shape, Slice, Soft, SoftId, Vec3, World};
use std::f32::consts::PI;

pub(crate) fn rod() -> Soft {
    let mut rod = even(0.3, 0.01, 0.01, 6);
    rod.firmness = 1e9;
    rod
}

pub(crate) fn still() -> World {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world
}

pub(crate) fn ball(at: Vec3) -> loom_physics::Piece {
    free(Shape::Ball { radius: 0.03 }, at)
}

pub(crate) fn led(world: &mut World, id: SoftId, (from, to): (Vec3, Vec3), gives: f32) {
    for off in [from, to] {
        world.lead(id, &|at| at + Vec3::Y + off, gives);
        run(world, 1, &flat);
    }
}

#[test]
fn a_pose_that_sets_off_from_rest_does_not_pass_through_what_is_on_its_way() {
    for (name, soft) in [("a rod", rod()), ("an ear", both()[0].1.clone())] {
        for gives in [0.0, 0.02, 1.0] {
            for sleeps in [false, true] {
                let mut world = still();
                let id = world.add_soft(soft.clone());
                let hit = world.add(ball(Vec3::new(0.0, 1.05, 0.2)));
                if sleeps {
                    run(&mut world, 60, &flat);
                    assert!(world.piece(hit).unwrap().asleep());
                }
                led(&mut world, id, (Vec3::ZERO, Vec3::Z * 0.4), gives);
                let own = |press: &Press| press.soft == id && press.other == Some(hit.into());
                let press = world.presses().iter().copied().find(own);
                let which = format!("{name} that gives {gives}, {sleeps}");
                let press = press.unwrap_or_else(|| panic!("{which}: it tells of nothing"));
                assert!(press.speed > 12.0 && press.new, "{which}: {press:?}");
                let at = world.piece(hit).unwrap().centre();
                assert!(at.z > 0.4 - gives.min(0.1), "{which}: it is left at {at}");
            }
        }
    }
}

#[test]
fn a_pose_that_sets_off_from_rest_pushes_a_stuffed_thing_on_its_way() {
    let mut world = still();
    let id = world.add_soft(rod());
    let soft = Soft::stuffed([Shape::Ball { radius: 0.05 }], 0.05);
    let hit = world.add_soft(soft.placed(Vec3::new(0.0, 1.05, 0.2), Quat::IDENTITY));
    led(&mut world, id, (Vec3::ZERO, Vec3::Z * 0.4), 0.0);
    let at = world.soft(hit).unwrap().centre();
    assert!(at.z > 0.4, "it is left at {at}");
}

#[test]
fn a_pose_that_stops_short_of_a_thing_does_not_push_it() {
    for (name, soft) in [("a rod", rod()), ("an ear", both()[0].1.clone())] {
        for by in [0.014, 0.1, 0.4] {
            for short in [0.0002, 0.001, 0.005] {
                let mut world = still();
                let id = world.add_soft(soft.clone());
                world.lead(id, &|at| at + Vec3::Y, 0.0);
                run(&mut world, 1, &flat);
                let front = world.soft(id).unwrap().skin().map(|(at, _)| at.z);
                let front = front.fold(f32::MIN, f32::max);
                let from = Vec3::new(0.0, 1.05, front + by + short + 0.03);
                let near = world.add(ball(from));
                led(&mut world, id, (Vec3::ZERO, Vec3::Z * by), 0.0);
                let far = world.piece(near).unwrap().centre().distance(from);
                assert!(far < 1e-5, "{name}, {by} less {short}: it went {far}");
            }
        }
    }
}

#[test]
fn a_half_turn_in_one_step_is_made() {
    for (name, soft, long) in both() {
        for (which, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            for half in [
                Quat::from_xyzw(axis.x, axis.y, axis.z, 0.0),
                Quat::from_xyzw(-axis.x, -axis.y, -axis.z, 0.0),
                Quat::from_axis_angle(axis, PI),
                Quat::from_axis_angle(axis, -PI),
            ] {
                let marks = [0.0, 0.5, 1.0].map(|share| Vec3::Y * (long * share));
                let marks = marks.map(|at| (soft.bind(at + Vec3::X * 0.0005), at));
                let mut world = still();
                let id = world.add_soft(soft.clone());
                let mut turn = Quat::IDENTITY;
                for _ in 0..4 {
                    world.lead(id, &|at| turn * at + Vec3::Y, 0.0);
                    run(&mut world, 1, &flat);
                    for (mark, at) in &marks {
                        let there = turn * (*at + Vec3::X * 0.0005) + Vec3::Y;
                        let far = world.soft(id).unwrap().at(mark).distance(there);
                        assert!(far < 1e-4, "{name} about {which}: it is {far} off");
                    }
                    turn = half * turn;
                }
            }
        }
    }
}

type Marks = Vec<(Bound, Vec3)>;

fn strip(links: u8) -> (Soft, Marks) {
    let mut strip = even(0.24, 0.08, 0.002, links);
    strip.firmness = 1e5;
    let ups = (0..=24_u8).map(|up| f32::from(up) * 0.01);
    let each = ups.flat_map(|up| [-0.04, -0.039, 0.0, 0.04].map(|aside| (aside, up)));
    let marks = each.map(|(aside, up)| Vec3::new(aside, up, 0.0));
    let marks = marks.map(|at| (strip.bind(at), at)).collect();
    (strip, marks)
}

fn leaf(links: u8) -> (Soft, Marks) {
    let cuts = [0.01, 0.12, 0.02, 0.09, 0.03, 0.01]
        .into_iter()
        .zip(0..6_u8);
    let slices = cuts.map(|(wide, i)| {
        let up = f32::from(i) * 0.05;
        Slice {
            at: Vec3::new(0.0, up, 0.03 * (up * 20.0).sin()),
            wide,
            thick: 0.004,
        }
    });
    let slices: Vec<Slice> = slices.collect();
    let mut leaf = Soft::bendy(slices.clone(), Vec3::X, 200.0, links);
    leaf.firmness = 1e6;
    let edges = slices.into_iter().flat_map(|slice| {
        let half = Vec3::new(slice.wide, 0.0, 0.0) * 0.5;
        [slice.at - half, slice.at, slice.at + half]
    });
    let marks = edges.map(|at| (leaf.bind(at), at)).collect();
    (leaf, marks)
}

fn lags((soft, marks): &(Soft, Marks), gives: f32, (axis, shift): (Vec3, Vec3)) -> f32 {
    let mut world = still();
    let id = world.add_soft(soft.clone());
    let mut most = 0.0_f32;
    for share in [0.0, 1.0, 1.0, 1.0, -1.0, -1.0] {
        let turn = Quat::from_axis_angle(axis, 0.4 * share);
        let pose = |at: Vec3| turn * at + shift * share + Vec3::Y;
        world.lead(id, &pose, gives);
        run(&mut world, 1, &flat);
        let soft = world.soft(id).unwrap();
        let far = marks.iter();
        let far = far.map(|(on, at)| soft.at(on).distance(pose(*at)));
        most = far.fold(most, f32::max);
    }
    most
}

#[test]
fn no_edge_of_a_broad_one_lags_further_than_it_may() {
    let shapes = [2, 8, 32, 64].map(|links| (links, [strip(links), leaf(links)]));
    let ways = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE.normalize()];
    for (links, each) in &shapes {
        for soft in each {
            for (gives, axis) in [0.0, 0.001, 0.01]
                .into_iter()
                .flat_map(|gives| ways.map(|axis| (gives, axis)))
            {
                for shift in [Vec3::ZERO, Vec3::new(0.05, 0.02, -0.1)] {
                    let far = lags(soft, gives, (axis, shift));
                    let which = format!("{links} links about {axis} and by {shift}");
                    assert!(far < gives + 2e-5, "{which}: {far} for {gives}");
                    assert!(far >= gives * 0.4, "{which}: only {far} for {gives}");
                }
            }
        }
    }
}

#[test]
fn air_that_is_not_told_of_lies_still() {
    for (name, soft, _) in both() {
        let thrown = |told: bool| {
            let mut soft = soft.clone().placed(Vec3::Y * 9.0, Quat::IDENTITY);
            soft.throw(Vec3::new(0.0, 1.0, 10.0), Vec3::new(3.0, 0.0, 1.0));
            let mut world = still();
            let id = world.add_soft(soft);
            for _ in 0..30 {
                if told {
                    world.blow(id, &|_| Vec3::ZERO);
                }
                run(&mut world, 1, &|_| f32::NAN);
            }
            let soft = world.soft(id).unwrap();
            (soft.velocity(), soft.centre(), soft.energy())
        };
        let (not, told) = (thrown(false), thrown(true));
        assert_eq!(not, told, "{name}");
        assert!(not.0.z < 9.0, "{name}: nothing slows it, {}", not.0);
    }
}

#[test]
fn a_rough_one_is_pushed_by_no_soft_thing_where_it_is_held() {
    let meets = |rough: bool, (up, first): (f32, bool)| {
        let mut stem = even(0.3, 0.01, 0.01, 1).held(Vec3::ZERO);
        (stem.firmness, stem.rough) = (1e9, rough);
        let shot = Soft::stuffed([Shape::Ball { radius: 0.03 }], 0.03);
        let mut shot = shot.placed(Vec3::new(0.0, up, -0.1), Quat::IDENTITY);
        shot.throw(Vec3::Z * 2.0, Vec3::ZERO);
        let mut world = still();
        let shot = if first {
            let shot = world.add_soft(shot);
            world.add_soft(stem);
            shot
        } else {
            world.add_soft(stem);
            world.add_soft(shot)
        };
        let mut told = false;
        for _ in 0..12 {
            run(&mut world, 1, &|_| f32::NAN);
            told |= !world.presses().is_empty();
        }
        (told, world.soft(shot).unwrap().velocity().z)
    };
    for first in [false, true] {
        let (told, speed) = meets(true, (0.08, first));
        assert!(!told && speed > 1.9, "{first}: its root stops it, {speed}");
        assert!(meets(false, (0.08, first)).0, "{first}: a fine one is met");
        assert!(meets(true, (0.25, first)).0, "{first}: its free end is met");
    }
}
