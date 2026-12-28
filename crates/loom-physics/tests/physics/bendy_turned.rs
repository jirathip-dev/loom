use crate::bendy::tapered;
use crate::bendy_knocked::even;
use crate::bendy_strict::still;
use crate::{TICK, cube, fixed, free, run};
use loom_physics::{Hold, Kind, Piece, Quat, Shape, Slice, Soft, SoftId, Vec2, Vec3, World};
use std::f32::consts::FRAC_PI_2;

fn none(_: Vec2) -> f32 {
    f32::NAN
}

fn small(radius: f32, at: Vec3) -> Piece {
    free(Shape::Ball { radius }, at)
}

fn sheet(wide: f32, links: u8) -> Soft {
    let mut sheet = even(0.3, wide, 0.004, links);
    sheet.firmness = 1e9;
    sheet
}

fn turned(world: &mut World, id: SoftId, turn: Quat, gives: f32) {
    world.lead(id, &|at| turn * at, gives);
    run(world, 1, &none);
}

#[test]
fn a_joint_far_from_a_sweeping_pose_breaks_at_the_same_jolt() {
    let holds = |strength: f32, (sweeps, substeps): (bool, u8)| {
        let mut world = still();
        world.substeps = substeps;
        let id = world.add_soft(sheet(0.3, 6));
        let ball = world.add(small(0.01, Vec3::new(0.0, 0.14, 0.1)));
        let far = Vec3::X * 10.0;
        let post = world.add(fixed(cube(0.1), far));
        let load = world.add(free(cube(0.1), far + Vec3::X * 0.2));
        let at = far + Vec3::X * 0.1;
        let weld = world.join([post, load], at, Vec3::X, Hold::Weld);
        let weld = weld.unwrap();
        world.joint_mut(weld).unwrap().strength = Some(strength);
        turned(&mut world, id, Quat::IDENTITY, 0.0);
        world.push(load, Vec3::X, far + Vec3::X * 0.2);
        let turn = if sweeps { FRAC_PI_2 } else { 0.0 };
        let before = world.piece(ball).unwrap().centre();
        turned(&mut world, id, Quat::from_rotation_y(turn), 0.0);
        let gone = world.piece(ball).unwrap().centre().distance(before);
        assert_eq!(gone > 0.01, sweeps, "the ball went {gone}");
        world.joint(weld).is_some()
    };
    for substeps in [1, 4, 16] {
        for sweeps in [false, true] {
            for (strength, whole) in [(200.0, true), (75.0, true), (45.0, false)] {
                let own = holds(strength, (sweeps, substeps));
                let which = format!("{strength} N in {substeps} substeps, sweeps {sweeps}");
                assert_eq!(own, whole, "{which}");
            }
        }
    }
}

#[test]
fn a_first_pose_that_turns_no_edge_too_far_goes_there_and_misses_nothing() {
    for links in [1, 2, 3, 12] {
        for (gives, goes) in [(0.06, true), (0.05, false)] {
            let push = |first: bool| {
                let mut world = still();
                let held = sheet(0.08, links).held(Vec3::ZERO).held(Vec3::Y * 0.3);
                let id = world.add_soft(held);
                let from = Vec3::new(0.02, 0.07, -0.02);
                let hit = world.add(small(0.005, from));
                if first {
                    turned(&mut world, id, Quat::IDENTITY, gives);
                }
                turned(&mut world, id, Quat::from_rotation_y(FRAC_PI_2), gives);
                world.piece(hit).unwrap().centre().distance(from)
            };
            let which = format!("{links} links that give {gives}");
            assert!(push(true) > 0.01, "{which}: it went {}", push(true));
            let at_once = push(false);
            assert_eq!(at_once > 0.01, goes, "{which}: at once it went {at_once}");
        }
    }
}

fn shot_at(soft: Soft, from: Vec3) -> (bool, Vec3) {
    let mut world = still();
    world.add_soft(soft.held(Vec3::ZERO).held(Vec3::Y * 0.3));
    let mut shot = small(0.005, from);
    shot.velocity = Vec3::Z;
    let shot = world.add(shot);
    let mut told = false;
    for _ in 0..12 {
        run(&mut world, 1, &none);
        told |= !world.presses().is_empty();
    }
    (told, world.piece(shot).unwrap().centre())
}

#[test]
fn a_leaf_is_met_where_it_is_broad_however_few_its_links() {
    let sizes = [
        [0.01, 0.2, 0.01],
        [0.2, 0.01, 0.2],
        [0.02, 0.02, 0.2],
        [0.01, 0.1, 0.05],
    ];
    for wides in sizes {
        for links in [1, 2, 3, 4, 5, 7, 12] {
            for up in [0.02_f32, 0.1, 0.15, 0.17, 0.28] {
                let half = usize::from(up > 0.15);
                let share = up / 0.15 - if half == 1 { 1.0 } else { 0.0 };
                let wide = wides[half] + (wides[half + 1] - wides[half]) * share;
                for side in [0.0, 0.4, 0.8] {
                    let aside = wide * 0.5 * side;
                    let mut leaf = tapered(0.3, wides.map(|wide| (wide, 0.004)), 500.0, links);
                    leaf.firmness = 1e9;
                    let (told, at) = shot_at(leaf, Vec3::new(aside, up, -0.05));
                    let which = format!("{wides:?} of {links} links, {aside} aside, {up} up");
                    assert!(told && at.z < 0.0, "{which}: {told}, it is at {at}");
                }
            }
        }
    }
}

#[test]
fn a_step_in_a_leaf_or_a_bulb_on_a_stem_is_met_as_it_was_told() {
    let cut = |(up, wide): (f32, f32), thick: f32| Slice {
        at: Vec3::Y * up,
        wide,
        thick,
    };
    let step = [(0.0, 0.02), (0.15, 0.02), (0.15, 0.2), (0.3, 0.2)];
    let turned = step.map(|(up, wide)| (0.3 - up, wide));
    for links in [1, 2, 3, 7] {
        for (cuts, up) in [(step, 0.17), (turned, 0.13)] {
            let mut cuts = cuts.map(|own| cut(own, 0.004));
            cuts.sort_by(|a, b| a.at.y.total_cmp(&b.at.y));
            let mut leaf = Soft::bendy(cuts, Vec3::X, 500.0, links);
            leaf.firmness = 1e9;
            let (told, at) = shot_at(leaf, Vec3::new(0.07, up, -0.05));
            assert!(told && at.z < 0.0, "a step, {links} links: {told} {at}");
        }
        let bulb = [
            (0.0, 0.01),
            (0.1, 0.01),
            (0.15, 0.1),
            (0.2, 0.01),
            (0.3, 0.01),
        ];
        let bulb = bulb.map(|own| cut(own, own.1));
        let mut bulb = Soft::bendy(bulb, Vec3::X, 500.0, links);
        bulb.firmness = 1e9;
        let (told, at) = shot_at(bulb, Vec3::new(0.02, 0.15, -0.12));
        assert!(told && at.z < 0.0, "a bulb, {links} links: {told} {at}");
    }
}

#[test]
fn nothing_sends_it_off_faster_than_a_soft_thing_goes() {
    for links in [1, 6] {
        for rough in [false, true] {
            for far in [1.0, 4.0, 10.0] {
                let mut world = still();
                let mut sheet = sheet(0.3, links);
                sheet.rough = rough;
                let id = world.add_soft(sheet);
                let bat = Piece::new(Kind::Moved, [Shape::Ball { radius: 0.05 }]);
                let start = Vec3::new(0.0, 0.15, -0.1);
                let bat = world.add(bat.placed(start, Quat::IDENTITY));
                run(&mut world, 1, &none);
                world.carry(bat, start + Vec3::Z * far, Quat::IDENTITY, TICK);
                let mut most = 0.0_f32;
                for tick in 0..5 {
                    run(&mut world, 1, &none);
                    if tick == 0 {
                        world.carry(bat, start + Vec3::Z * far, Quat::IDENTITY, TICK);
                    }
                    most = most.max(world.soft(id).unwrap().velocity().length());
                }
                let which = format!("{links} links, rough {rough}, struck over {far} m");
                assert!((40.0..200.01).contains(&most), "{which}: it goes {most}");
            }
        }
    }
}
