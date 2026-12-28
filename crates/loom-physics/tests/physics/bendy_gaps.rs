use crate::bendy_knocked::even;
use crate::bendy_strict::{rod, still};
use crate::{TICK, flat, free, run};
use loom_physics::{Piece, Press, Quat, Shape, Slice, Soft, Vec2, Vec3, World};
use std::f32::consts::{FRAC_PI_2, PI};

fn none(_: Vec2) -> f32 {
    f32::NAN
}

fn small(radius: f32, at: Vec3) -> Piece {
    free(Shape::Ball { radius }, at)
}

fn sheet(wide: f32, thick: f32, links: u8) -> Soft {
    let mut sheet = even(0.3, wide, thick, links);
    sheet.firmness = 1e9;
    sheet
}

fn swept(soft: &Soft, gives: f32, (angle, share, far): (f32, f32, f32), sleeps: bool) -> [f32; 2] {
    let mut world = still();
    let marks = [-0.15, 0.15].map(|x| soft.bind(Vec3::new(x, 0.14, 0.0)));
    let id = world.add_soft(soft.clone());
    let from = Quat::from_rotation_y(angle * share) * (Vec3::X * far) + Vec3::Y * 1.14;
    let hit = world.add(small(0.01, from));
    for _ in 0..if sleeps { 60 } else { 1 } {
        world.lead(id, &|at| at + Vec3::Y, gives);
        run(&mut world, 1, &none);
    }
    assert_eq!(world.piece(hit).unwrap().asleep(), sleeps);
    let turn = Quat::from_rotation_y(angle);
    let mut least = f32::MAX;
    for tick in 0..20 {
        world.lead(id, &|at| turn * at + Vec3::Y, gives);
        run(&mut world, 1, &none);
        let own = |press: &Press| press.other == Some(hit.into()) && press.new;
        let told = world
            .presses()
            .iter()
            .any(|press| own(press) && press.speed > 1.0);
        assert!(told || tick > 0, "it tells of nothing");
        let [one, other] = marks.map(|mark| world.soft(id).unwrap().at(&mark));
        let across = (other - one).normalize();
        let off = world.piece(hit).unwrap().centre() - (one + other) * 0.5;
        if off.dot(across).abs() > 0.13 {
            break;
        }
        least = least.min(off.dot(across.cross(Vec3::Y)) * -angle.signum());
    }
    [world.piece(hit).unwrap().centre().distance(from), least]
}

#[test]
fn a_pose_that_turns_sweeps_along_what_is_off_the_straight_way() {
    for links in [1, 6, 64] {
        let soft = sheet(0.3, 0.004, links);
        for angle in [FRAC_PI_2, -FRAC_PI_2, PI, -PI] {
            for share in [0.25, 0.5, 0.75] {
                for far in [0.05, 0.125] {
                    for (gives, sleeps) in [(0.0, false), (0.02, true), (0.1, false)] {
                        let [gone, least] = swept(&soft, gives, (angle, share, far), sleeps);
                        let which =
                            format!("{links} links by {angle}, {far} out at {share}, {gives}");
                        assert!(gone > 0.03, "{which}: it went {gone}");
                        assert!(least > -0.002, "{which}: it is {least} before it");
                    }
                }
            }
        }
    }
}

#[test]
fn a_step_that_a_pose_turns_far_in_is_the_same_for_all_else() {
    let mut calls = Vec::new();
    for (angle, beside) in [(0.0, false), (PI, false), (PI, true)] {
        let mut world = World::default();
        let id = world.add_soft(sheet(0.3, 0.004, 6));
        let far = world.add(free(crate::cube(0.1), Vec3::X * 50.0 + Vec3::Y * 5.0));
        if beside {
            world.add(small(0.01, Vec3::new(0.0, 1.1, 0.1)));
        }
        let lies = world.add_soft(
            Soft::stuffed([Shape::Ball { radius: 0.1 }], 0.1)
                .placed(Vec3::X * 9.0 + Vec3::Y * 5.0, Quat::IDENTITY),
        );
        world.lead(id, &|at| at + Vec3::Y, 0.0);
        run(&mut world, 1, &flat);
        let weight = Vec3::Y * 9.81 * world.piece(far).unwrap().mass();
        let turn = Quat::from_rotation_y(angle);
        let before = [
            world.piece(far).unwrap().velocity,
            world.soft(lies).unwrap().velocity(),
        ];
        world.soft_mut(lies).unwrap().drag = 5.0;
        world.lead(id, &|at| turn * at + Vec3::Y, 0.0);
        world.blow(lies, &|_| Vec3::X * 6.0);
        let at = world.piece(far).unwrap().centre();
        world.press(far, weight + Vec3::X * 60.0, at);
        let count = std::cell::Cell::new(0);
        world.step(TICK, &|_| {
            count.set(count.get() + 1);
            0.0
        });
        calls.push(count.get());
        let after = [
            world.piece(far).unwrap().velocity,
            world.soft(lies).unwrap().velocity(),
        ];
        let by = after[0] - before[0];
        let mass = world.piece(far).unwrap().mass();
        assert!(
            (by - Vec3::X * 60.0 * TICK / mass).length() < 1e-3,
            "{angle}: it is pressed by {by}"
        );
        let by = after[1].x - before[1].x;
        assert!(
            (by - 6.0 * 5.0 * TICK).abs() < 0.05,
            "{angle}: it is blown by {by}"
        );
        assert_eq!(world.substeps, 4);
    }
    assert!(
        calls[1] < calls[0] * 2 && calls[2] > calls[1] * 5,
        "{calls:?}"
    );
}

fn thin((wide, thick, links): (f32, f32, u8), at: Vec3, turn: Quat) -> Soft {
    let mut thin = even(0.2, wide, thick, links);
    thin.firmness = 1e8;
    thin.placed(at - turn * (Vec3::Y * 0.1), turn)
}

const THIN: [(f32, f32, u8); 4] = [
    (0.004, 0.004, 1),
    (0.004, 0.004, 6),
    (0.05, 0.004, 24),
    (0.05, 0.002, 6),
];

#[test]
fn nothing_thin_goes_between_the_lines_of_a_broad_one() {
    for (links, wide) in [(1, 0.6), (8, 0.6), (64, 0.6), (8, 0.08)] {
        let broad = sheet(wide, 0.004, links);
        let ends = [0.0, 0.15, 0.3].map(|up| Vec3::Y * up);
        let broad = ends.into_iter().fold(broad, Soft::held);
        for form in THIN {
            for lean in [0.0, 0.5, FRAC_PI_2] {
                for aside in [0.0, 0.1, 0.3] {
                    for speed in [0.15, 1.0] {
                        let at = Vec3::new(aside * wide, 0.15, -0.02);
                        let mut thin = thin(form, at, Quat::from_rotation_z(lean));
                        thin.throw(Vec3::Z * speed, Vec3::ZERO);
                        let mut world = still();
                        world.add_soft(broad.clone());
                        let thin = world.add_soft(thin);
                        let mut told = false;
                        for _ in 0..20 {
                            run(&mut world, 1, &none);
                            told |= !world.presses().is_empty();
                        }
                        let at = world.soft(thin).unwrap().centre();
                        let which = format!("{links} links, {wide} wide, {form:?}, {lean}");
                        assert!(told && at.z < 0.0, "{which}, {aside}, {speed}: {told} {at}");
                    }
                }
            }
        }
    }
}

#[test]
fn what_is_thin_lies_still_on_a_broad_one_wherever_it_is_laid() {
    let flat = Quat::from_rotation_x(FRAC_PI_2);
    for (links, wide) in [(1, 0.6), (8, 0.6), (64, 0.6), (8, 0.08)] {
        let broad = sheet(wide, 0.004, links);
        let ends = [0.0, 0.15, 0.3].map(|up| Vec3::Y * up);
        let broad = ends.into_iter().fold(broad, Soft::held);
        for form in THIN {
            for spin in [0.0, 0.4, FRAC_PI_2] {
                for aside in [0.0, 0.1, 0.3] {
                    let mut world = World::default();
                    world.add_soft(broad.clone().placed(Vec3::Y, flat));
                    let at = Vec3::new(aside * wide, 1.02, 0.15);
                    let thin = world.add_soft(thin(form, at, Quat::from_rotation_y(spin) * flat));
                    run(&mut world, 200, &none);
                    let thin = world.soft(thin).unwrap();
                    let up = thin.centre().y;
                    let which = format!("{links} links, {wide} wide, {form:?}, {spin}, {aside}");
                    assert!(thin.asleep() && up > 0.995, "{which}: it is at {up}");
                }
            }
        }
    }
}

#[test]
fn the_first_pose_goes_there_from_where_it_is() {
    for up in [0.0, 0.03, 0.15, 0.28] {
        let push = |first: bool| {
            let mut world = still();
            let rod = rod().held(Vec3::ZERO).held(Vec3::Y * 0.3);
            let id = world.add_soft(rod.placed(Vec3::Y, Quat::IDENTITY));
            let from = Vec3::new(0.0, 1.0 + up, 0.1);
            let hit = world.add(small(0.03, from));
            if first {
                world.lead(id, &|at| at + Vec3::Y, 0.3);
                run(&mut world, 1, &flat);
            }
            world.lead(id, &|at| at + Vec3::Y + Vec3::Z * 0.2, 0.3);
            run(&mut world, 1, &flat);
            assert!(!world.presses().is_empty(), "{up} up: it tells of nothing");
            world.piece(hit).unwrap().centre().distance(from)
        };
        let (at_once, after) = (push(false), push(true));
        assert!(at_once > 0.1, "{up} up: it went {at_once}");
        assert!((at_once - after).abs() < 0.01, "{up} up: {at_once} {after}");
    }
}

#[test]
fn a_broad_one_on_its_edge_stands_on_the_ground_with_few_links() {
    let sizes = [(0.06, 0.002), (0.06, 0.04), (0.06, 0.05)];
    for (links, (broad, thin)) in [1, 2, 4, 12]
        .into_iter()
        .flat_map(|l| sizes.map(|s| (l, s)))
    {
        for (swapped, rough) in [(false, false), (false, true), (true, false)] {
            let (wide, thick) = if swapped {
                (thin, broad)
            } else {
                (broad, thin)
            };
            let mut strip = even(0.3, wide, thick, links);
            (strip.firmness, strip.rough) = (1e9, rough);
            let side = if swapped { Vec3::Z } else { Vec3::X } * 0.03;
            let edges = [side, -side].into_iter();
            let edges = edges.flat_map(|at| [at, at + Vec3::Y * 0.3]);
            let edges: Vec<_> = edges.map(|at| strip.bind(at)).collect();
            let down = Quat::from_rotation_arc(side.normalize(), Vec3::Y);
            let mut world = World::default();
            let id = world.add_soft(strip.placed(Vec3::Y * 0.04, down));
            let which = format!("{links} links, {broad} by {thin}, {swapped}, {rough}");
            for tick in 0..400 {
                run(&mut world, 1, &flat);
                let soft = world.soft(id).unwrap();
                let low = edges
                    .iter()
                    .map(|on| soft.at(on).y)
                    .fold(f32::MAX, f32::min);
                assert!(low > -0.004, "{which}, {tick}: it is {low} under");
            }
            assert!(world.soft(id).unwrap().asleep(), "{which}");
        }
    }
}

#[test]
fn what_is_changed_anywhere_by_a_broad_one_wakes_it() {
    for links in [1, 8, 64] {
        let sleeps = |at: Vec3| {
            let mut world = still();
            let id = world.add_soft(sheet(0.6, 0.004, links));
            run(&mut world, 60, &none);
            assert!(world.soft(id).unwrap().asleep());
            world.wake_near(at, 0.005);
            world.soft(id).unwrap().asleep()
        };
        for aside in [0.0, 0.03, -0.11, 0.2, 0.297] {
            for up in [0.0, 0.07, 0.1501, 0.3] {
                assert!(!sleeps(Vec3::new(aside, up, 0.0)), "{links}: {aside} {up}");
            }
        }
        for far in [Vec3::new(0.31, 0.1, 0.0), Vec3::new(0.03, 0.1, 0.02)] {
            assert!(sleeps(far), "{links}: {far} is not near");
        }
    }
}

#[test]
fn it_is_met_alike_whichever_way_its_sizes_are_told() {
    for links in [1, 6, 64] {
        for aside in [0.0, 0.01, 0.025, 0.036] {
            let [one, other] = [(0.08, 0.004, Vec3::X), (0.004, 0.08, Vec3::Z)].map(|cut| {
                let (wide, thick, across) = cut;
                let ends = [0.0, 0.3].map(|up| Slice {
                    at: Vec3::Y * up,
                    wide,
                    thick,
                });
                let mut strip = Soft::bendy(ends, across, 500.0, links);
                strip.firmness = 1e9;
                let mut world = still();
                world.add_soft(strip.held(Vec3::ZERO).held(Vec3::Y * 0.3));
                let mut shot = small(0.005, Vec3::new(aside, 0.14, -0.05));
                shot.velocity = Vec3::Z;
                let shot = world.add(shot);
                for _ in 0..30 {
                    run(&mut world, 1, &none);
                }
                let at = world.piece(shot).unwrap().centre();
                assert!(at.z < 0.0, "{links} links, {wide} wide, {aside}: {at}");
                at
            });
            assert!(
                one.distance(other) < 1e-3,
                "{links}, {aside}: {one} {other}"
            );
        }
    }
}
