use crate::bendy::{both, ear, planted};
use crate::bendy_knocked::even;
use crate::bendy_strict::{ball, led, rod, still};
use crate::{block, free, run};
use loom_physics::{Quat, Shape, Soft, SoftId, Thing, Vec2, Vec3, World};

fn none(_: Vec2) -> f32 {
    f32::NAN
}

fn small(radius: f32, at: Vec3) -> loom_physics::Piece {
    free(Shape::Ball { radius }, at)
}

fn turns(world: &mut World, id: SoftId, about: Vec3, by: Quat) {
    let pose = |at: Vec3| by * (at - about) + about + Vec3::Y;
    world.lead(id, &pose, 0.0);
    run(world, 1, &none);
}

#[test]
fn a_pose_that_turns_off_its_way_meets_what_is_on_the_new_one() {
    let to = [Vec3::ZERO, Vec3::X * 0.8, Vec3::new(0.8, 0.0, 0.3)];
    for gives in [0.0, 0.02, 0.2, 1.0] {
        for up in [0.05, 0.15, 0.25] {
            for held in [false, true] {
                let mut rod = rod();
                if held {
                    rod.hold(Vec3::ZERO);
                }
                let mut world = still();
                let id = world.add_soft(rod);
                let from = Vec3::new(0.8, 1.0 + up, 0.15);
                let hit = world.add(ball(from));
                let mut told = false;
                for off in to {
                    world.lead(id, &|at| at + Vec3::Y + off, gives);
                    run(&mut world, 1, &none);
                    told |= !world.presses().is_empty();
                }
                let which = format!("gives {gives}, {up} up, held {held}");
                assert!(told, "{which}: it tells of nothing");
                let far = world.piece(hit).unwrap().centre().distance(from);
                assert!(far > 0.01, "{which}: it went {far}");
            }
        }
    }
}

#[test]
fn a_pose_that_has_stopped_pushes_nothing_it_never_touched() {
    for (name, soft) in [("a rod", rod()), ("an ear", both()[0].1.clone())] {
        for (gives, short) in [(0.0, 0.0002), (0.0, 0.005), (0.001, 0.005), (0.01, 0.02)] {
            for held in [false, true] {
                let mut soft = soft.clone();
                if held {
                    soft.hold(Vec3::ZERO);
                }
                let front = soft.skin().map(|(at, _)| at.z).fold(f32::MIN, f32::max);
                let from = Vec3::new(0.0, 1.05, front + 0.4 + short + 0.03);
                let mut world = still();
                let id = world.add_soft(soft);
                let near = world.add(ball(from));
                led(&mut world, id, (Vec3::ZERO, Vec3::Z * 0.4), gives);
                for tick in 0..20 {
                    let which = format!("{name} gives {gives}, {short} short, tick {tick}");
                    let presses = world.presses();
                    assert!(presses.is_empty(), "{which}: {presses:?}");
                    let far = world.piece(near).unwrap().centre().distance(from);
                    assert!(far < 1e-5, "{which}: it went {far}");
                    world.lead(id, &|at| at + Vec3::Y + Vec3::Z * 0.4, gives);
                    run(&mut world, 1, &none);
                }
            }
        }
    }
}

#[test]
fn what_sleeps_is_struck_by_a_turning_end_as_what_is_awake_is() {
    for links in [1, 2, 6] {
        for about in [Vec3::ZERO, Vec3::Y * 0.15] {
            for angle in [0.1, 0.4, -0.4, 0.8] {
                for up in [0.02, 0.1, 0.2, 0.28] {
                    let strikes = |sleeps: bool| {
                        let mut world = still();
                        let id = world.add_soft(even(0.3, 0.01, 0.01, links));
                        turns(&mut world, id, about, Quat::IDENTITY);
                        let turn = Quat::from_rotation_x(angle * 0.6);
                        let way = turn * (Vec3::Y * up - about) + about + Vec3::Y;
                        let near = (Vec3::Y * up - about).length() * f32::abs(angle) * 0.6;
                        let hit = world.add(small(0.015, way));
                        if sleeps {
                            for _ in 0..60 {
                                turns(&mut world, id, about, Quat::IDENTITY);
                            }
                            assert!(world.piece(hit).unwrap().asleep() || near < 0.03);
                        }
                        turns(&mut world, id, about, Quat::from_rotation_x(angle));
                        (near, world.piece(hit).unwrap().centre().distance(way))
                    };
                    let ((near, awake), (_, asleep)) = (strikes(false), strikes(true));
                    let which = format!("{links} links about {about} by {angle}, {up} up");
                    if near > 0.03 {
                        assert!(awake > 0.005, "{which}: it stays, {awake}");
                        assert!((awake - asleep).abs() < 1e-4, "{which}: {awake} {asleep}");
                    }
                }
            }
        }
    }
}

#[test]
fn nothing_however_small_goes_through_a_broad_one() {
    for (links, wide, thick) in [
        (64, 0.08, 0.002),
        (12, 0.08, 0.002),
        (2, 0.08, 0.002),
        (6, 0.3, 0.004),
    ] {
        for (radius, speed) in [(0.006, 1.0), (0.003, 0.5), (0.006, 8.0), (0.02, 3.0)] {
            for aside in [0.0, 0.1, 0.25, 0.4, 0.7, 0.9] {
                for up in [0.04, 0.147] {
                    let mut strip = even(0.3, wide, thick, links);
                    strip.firmness = 1e9;
                    let strip = strip.held(Vec3::ZERO).held(Vec3::Y * 0.3);
                    let mut world = still();
                    world.add_soft(strip);
                    let from = Vec3::new(aside * wide * 0.5, up, -0.05);
                    let mut shot = small(radius, from);
                    shot.velocity = Vec3::Z * speed;
                    let shot = world.add(shot);
                    let mut told = false;
                    for _ in 0..30 {
                        run(&mut world, 1, &none);
                        told |= !world.presses().is_empty();
                    }
                    let at = world.piece(shot).unwrap().centre();
                    let which = format!(
                        "{links} links {wide} wide, {radius} at {speed}, {aside} aside, {up} up"
                    );
                    assert!(told && at.z < 0.0, "{which}: {told}, it is at {at}");
                }
            }
        }
    }
}

fn spread(count: u16, by: u16) -> impl Iterator<Item = [f32; 4]> {
    (0..count).map(move |i| {
        [7, 11, 17, 29].map(|step| f32::from((i * step + step) % by) / f32::from(by) * 2.0 - 1.0)
    })
}

#[test]
fn a_ball_that_comes_aslant_and_rolls_does_not_go_through_a_broad_one() {
    for (links, wide, thick) in [
        (1, 0.03, 0.001),
        (3, 0.2, 0.002),
        (6, 0.08, 0.002),
        (64, 0.08, 0.006),
    ] {
        for [aside, up, slant, size] in spread(83, 83) {
            let mut strip = even(0.3, wide, thick, links);
            strip.firmness = 1e10;
            let ends = [0.0, 0.15, 0.3].map(|up| Vec3::Y * up);
            let strip = ends.into_iter().fold(strip, Soft::held);
            let mut world = still();
            world.add_soft(strip);
            let radius = 0.009 + size * 0.006;
            let way = Vec3::new(slant, aside * 0.8, 1.0).normalize();
            let to = Vec3::new(aside * wide * 0.45, 0.15 + up * 0.13, 0.0);
            let mut shot = small(radius, to - way * (0.03 + radius / way.z));
            shot.velocity = way * (1.5 + size.abs() * 6.0);
            let shot = world.add(shot);
            for _ in 0..12 {
                run(&mut world, 1, &none);
                let at = world.piece(shot).unwrap().centre();
                let over = at.x.abs() < wide * 0.45 && (0.01..0.29).contains(&at.y);
                let which = format!("{links} links {wide} wide, {radius} along {way} to {to}");
                assert!(!over || at.z < 0.002, "{which}: it is at {at}");
            }
        }
    }
}

#[test]
fn what_is_small_lies_still_on_a_leaf_wherever_it_is_laid() {
    for aside in [0.0, 0.004, 0.01, 0.015, 0.019] {
        for half in [Vec3::splat(0.006), Vec3::new(0.03, 0.01, 0.03)] {
            let mut leaf = even(0.3, 0.08, 0.002, 8);
            (leaf.firmness, leaf.damping) = (1e9, 10.0);
            let leaf = leaf.held(Vec3::ZERO).held(Vec3::Y * 0.3);
            let mut world = World::default();
            let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            world.add_soft(leaf.placed(Vec3::Y, turn));
            let from = Vec3::new(aside, 1.003 + half.y, 0.14);
            let laid = world.add(free(block(half), from));
            run(&mut world, 400, &none);
            let laid = world.piece(laid).unwrap();
            let far = laid.centre().distance(from);
            assert!(
                laid.asleep() && far < 0.006,
                "{aside} {half}: it went {far}"
            );
        }
    }
}

#[test]
fn a_broad_one_that_is_led_misses_nothing_however_small_on_its_way() {
    for soft in [ear(), even(0.24, 0.08, 0.002, 8)] {
        for gives in [0.0, 0.01] {
            for [aside, up, back, size] in spread(61, 61) {
                let first = Vec3::X * (back * 0.8);
                let last = first + Vec3::Z * 0.4;
                let radius = 0.011 + size * 0.007;
                let from = Vec3::new(aside * 0.02, 1.11 + up * 0.09, 0.15 + size * 0.05);
                let mut world = still();
                let id = world.add_soft(soft.clone());
                let hit = world.add(small(radius, first + from));
                let mut told = false;
                for off in [Vec3::ZERO, first, last] {
                    world.lead(id, &|at| at + Vec3::Y + off, gives);
                    run(&mut world, 1, &none);
                    told |= !world.presses().is_empty();
                }
                let far = world.piece(hit).unwrap().centre().distance(first + from);
                assert!(
                    told && far > 0.01,
                    "{gives}, {radius} at {from}: {told} {far}"
                );
            }
        }
    }
}

fn arc(at: Vec3) -> Vec3 {
    let (sin, cos) = (at.y / 0.2).sin_cos();
    Vec3::new(at.x, (0.2 - at.z) * sin, 0.2 - (0.2 - at.z) * cos) + Vec3::Y
}

#[test]
fn a_curved_pose_is_met_where_it_is_held_and_at_every_link() {
    for wide in [0.01, 0.08] {
        for links in [1, 2, 8, 64] {
            for held in [false, true] {
                let mut strip = even(0.3, wide, 0.002, links);
                if held {
                    strip.hold(Vec3::ZERO);
                    strip.hold(Vec3::Y * 0.3);
                }
                let marks = (0..=links).flat_map(|i| {
                    let up = 0.3 * f32::from(i) / f32::from(links);
                    [-0.5, 0.0, 0.5].map(|aside| Vec3::new(aside * wide, up, 0.0))
                });
                let marks: Vec<_> = marks.map(|at| (strip.bind(at), at)).collect();
                let mut world = still();
                let id = world.add_soft(strip);
                for _ in 0..3 {
                    world.lead(id, &arc, 0.0);
                    run(&mut world, 1, &none);
                    for (on, at) in &marks {
                        let far = world.soft(id).unwrap().at(on).distance(arc(*at));
                        assert!(far < 1e-5, "{links} links, {wide}, {at}: {far} off");
                    }
                }
            }
        }
    }
}

#[test]
fn a_rough_one_that_is_led_stops_nothing_at_the_root_it_is_led_by() {
    let passes = |held: bool, stuffed: bool| {
        let mut stem = even(0.3, 0.01, 0.01, 1);
        (stem.firmness, stem.rough) = (1e9, true);
        if held {
            stem.hold(Vec3::ZERO);
        }
        let mut world = still();
        let id = world.add_soft(stem);
        let at = Vec3::new(0.0, 0.08, -0.1);
        let shot = if stuffed {
            let shot = Soft::stuffed([Shape::Ball { radius: 0.03 }], 0.03);
            let mut shot = shot.placed(at, Quat::IDENTITY);
            shot.throw(Vec3::Z * 2.0, Vec3::ZERO);
            Thing::Soft(world.add_soft(shot))
        } else {
            let mut shot = ball(at);
            shot.velocity = Vec3::Z * 2.0;
            Thing::Piece(world.add(shot))
        };
        for _ in 0..12 {
            world.lead(id, &|at| at, 0.05);
            run(&mut world, 1, &none);
        }
        match shot {
            Thing::Soft(id) => world.soft(id).unwrap().velocity().z,
            Thing::Piece(id) => world.piece(id).unwrap().velocity.z,
        }
    };
    for stuffed in [false, true] {
        for held in [false, true] {
            let speed = passes(held, stuffed);
            assert!(speed > 1.9, "{held} {stuffed}: its root stops it, {speed}");
        }
    }
}

#[test]
fn air_that_is_told_of_no_more_wakes_nothing_that_slept_in_still_air() {
    for (name, soft, long) in both() {
        let sleeps = |speed: f32| {
            let (mut world, id, _) = planted(soft.clone(), long);
            for _ in 0..400 {
                world.blow(id, &|_| Vec3::Z * speed);
                run(&mut world, 1, &none);
            }
            assert!(world.soft(id).unwrap().asleep(), "{name} at {speed}");
            let before = world.soft(id).unwrap().centre();
            run(&mut world, 3, &none);
            let soft = world.soft(id).unwrap();
            assert!(soft.asleep() != (soft.centre() != before), "{name}");
            soft.asleep()
        };
        assert!(sleeps(0.0) && sleeps(0.05), "{name} wakes for no change");
        assert!(!sleeps(2.0), "{name} sleeps on when its wind falls");
    }
}
