use crate::drops::{DROP, NONE, dropped, only, way};
use crate::{TICK, block, capsule, cube, drum, orb};
use loom_physics::{Bead, Drops, Kind, Landing, Piece, PieceId, Quat, Shape, Thing, Vec3, World};

fn moved(shape: Shape, at: Vec3, turn: Quat) -> (World, PieceId) {
    let mut world = World::default();
    let id = world.add(Piece::new(Kind::Moved, [shape]).placed(at, turn));
    (world, id)
}

type Pose<'a> = &'a dyn Fn(f32) -> (Vec3, Quat);

fn led(
    (world, id): &mut (World, PieceId),
    drops: &mut Drops,
    pose: Pose,
    (from, ticks): (u16, u16),
) -> Vec<Landing> {
    let mut landings = Vec::new();
    for tick in from + 1..=from + ticks {
        let (at, turn) = pose(f32::from(tick) * TICK);
        world.carry(*id, at, turn, TICK);
        world.step(TICK, &NONE);
        drops.step(TICK, world, &NONE);
        landings.extend_from_slice(drops.landings());
    }
    landings
}

fn own(world: &World, id: PieceId, at: Vec3) -> Vec3 {
    world
        .piece(id)
        .unwrap()
        .matrix()
        .inverse()
        .transform_point3(at)
}

#[test]
fn a_drop_lands_on_what_moves_and_goes_along_with_it() {
    let half = Vec3::new(0.1, 0.01, 0.1);
    for (speed, spin) in [(0.02, 0.0), (0.5, 0.0), (3.0, 0.0), (0.3, 2.0)] {
        for rough in [false, true] {
            let pose = |time: f32| {
                let turn = Quat::from_rotation_y(spin * (time - 0.1));
                (Vec3::new(speed * (time - 0.1), 1.0, 0.0), turn)
            };
            let start = pose(0.0);
            let mut scene = moved(block(half), start.0, start.1);
            let mut drops = dropped(Vec3::new(0.0, 1.06, 0.02), DROP, Vec3::ZERO);
            drops.rough = rough;
            let landings = led(&mut scene, &mut drops, &pose, (0, 30));
            let what = format!("{speed} {spin} {rough}: {landings:?}");
            assert_eq!(landings.len(), 1, "{what}");
            assert_eq!(landings[0].on, Some(Thing::Piece(scene.1)));
            assert!((landings[0].at.y - 1.01).abs() < 1e-5, "{what}");
            assert!(
                (landings[0].slide - speed).abs() < 0.06 + speed * 0.02,
                "{what}"
            );
            let from = own(&scene.0, scene.1, only(&drops).at);
            led(&mut scene, &mut drops, &pose, (30, 30));
            let bead = only(&drops);
            let to = own(&scene.0, scene.1, bead.at);
            assert!(from.distance(to) < 2e-4, "{what} {from} {to}");
            assert!((to.y - half.y).abs() < 5e-5, "{what} {to}");
            let goes = scene.0.piece(scene.1).unwrap().velocity_at(bead.at);
            assert!(
                bead.velocity.distance(goes) < 0.02 + 0.02 * speed,
                "{what} {bead:?}"
            );
        }
    }
}

#[test]
fn no_drop_gets_through_what_comes_at_it_however_fast_it_goes_and_turns() {
    let shapes = [
        orb(0.03),
        capsule(0.05, 0.01),
        block(Vec3::new(0.08, 0.005, 0.08)),
        drum(0.01, 0.06),
    ];
    let mut landed = 0;
    for i in 0..240_u16 {
        let shape = shapes[usize::from(i % 4)];
        let fast = [1.0, 8.0, 30.0, 100.0][usize::from(i / 4 % 4)];
        let spin = way(i + 7) * [0.0, 3.0, 12.0][usize::from(i / 16 % 3)];
        let meet = 0.031;
        let goes = way(i) * fast;
        let pose = |time: f32| {
            let turn = Quat::from_scaled_axis(spin * time) * Quat::from_rotation_z(f32::from(i));
            (goes * (time - meet), turn)
        };
        let start = pose(0.0);
        let mut scene = moved(shape, start.0, start.1);
        let still = Vec3::Y * 9.81 * 0.5 * meet * meet;
        let mut drops = dropped(still, DROP, Vec3::ZERO);
        drops.rough = i % 2 == 0;
        for tick in 0..6 {
            let landings = led(&mut scene, &mut drops, &pose, (tick, 1));
            landed += usize::from(!landings.is_empty() && tick < 4);
            for landing in &landings {
                assert_eq!(landing.on, Some(Thing::Piece(scene.1)));
                assert!(landing.speed <= fast + 3.0, "{i}: {landing:?}");
            }
            if !landings.is_empty() {
                break;
            }
        }
    }
    assert_eq!(landed, 240);
}

#[test]
fn what_stops_short_throws_its_drops_on_and_what_sets_off_slowly_keeps_them() {
    let plate = block(Vec3::new(0.3, 0.01, 0.1));
    let far = |pose: Pose| {
        let mut scene = moved(plate, pose(0.0).0, Quat::IDENTITY);
        let mut drops = dropped(pose(0.0).0 + Vec3::Y * 0.012, DROP, Vec3::ZERO);
        led(&mut scene, &mut drops, pose, (0, 25));
        let from = own(&scene.0, scene.1, only(&drops).at).x;
        led(&mut scene, &mut drops, pose, (25, 35));
        own(&scene.0, scene.1, only(&drops).at).x - from
    };
    let slow = far(&|time: f32| {
        let time = (time - 0.1).max(0.0);
        (Vec3::X * time * time, Quat::IDENTITY)
    });
    assert!(slow.abs() < 1e-4, "{slow}");
    let stops = far(&|time: f32| (Vec3::X * time.min(0.5), Quat::IDENTITY));
    assert!(stops > 0.01, "{stops}");
    let starts = far(&|time: f32| (Vec3::X * (time - 0.5).max(0.0), Quat::IDENTITY));
    assert!((starts + stops).abs() < stops * 0.2, "{starts} {stops}");
}

#[test]
fn a_shake_throws_drops_off_and_a_slow_turn_lets_them_hang() {
    for (fast, stays) in [(2.0_f32, true), (60.0, false)] {
        let pose = |time: f32| {
            let lean = (time * fast).sin() * 0.5;
            (Vec3::Y, Quat::from_rotation_z(lean))
        };
        let mut scene = moved(cube(0.05), Vec3::Y, Quat::IDENTITY);
        let mut drops = dropped(Vec3::new(0.0, 0.9484, 0.03), DROP, Vec3::Y * 0.2);
        led(&mut scene, &mut drops, &|_| pose(0.0), (0, 5));
        assert!(only(&drops).normal.unwrap().y < -0.9);
        drops.liquid.cling = 3.0;
        led(&mut scene, &mut drops, &pose, (5, 60));
        assert_eq!(only(&drops).normal.is_some(), stays, "{:?}", only(&drops));
    }
}

#[test]
fn a_drop_stays_on_a_crate_that_falls_and_is_pressed_onto_it_as_that_lands() {
    let mut world = World::default();
    let id = world.add(Piece::new(Kind::Free, [cube(0.05)]).placed(Vec3::Y * 0.55, Quat::IDENTITY));
    let mut drops = dropped(Vec3::Y * 0.602, DROP, Vec3::NEG_Y * 0.1);
    let pull = std::mem::replace(&mut world.gravity, Vec3::ZERO);
    for tick in 0..90 {
        if tick == 10 {
            world.gravity = pull;
        }
        world.step(TICK, &crate::flat);
        drops.step(TICK, &world, &crate::flat);
        if tick > 5 {
            let bead: Bead = only(&drops);
            assert_eq!(bead.on, Some(Thing::Piece(id)), "{tick} {bead:?}");
            let top = own(&world, id, bead.at).y;
            assert!((top - 0.05).abs() < 1e-4, "{tick} {bead:?}");
        }
    }
    assert!(world.piece(id).unwrap().centre().y < 0.06);
}

#[test]
fn a_drop_tells_and_keeps_the_speed_that_what_turns_has_where_it_is() {
    for (spin, out) in [(10.0, 0.1), (-10.0, 0.1), (3.0, 0.25), (20.0, 0.02)] {
        for rough in [false, true] {
            for tilt in [0.0, 0.4] {
                let lean = Quat::from_rotation_z(tilt);
                let pose = |time: f32| (Vec3::Y, lean * Quat::from_rotation_y(spin * time));
                let plate = block(Vec3::new(0.3, 0.01, 0.3));
                let mut scene = moved(plate, Vec3::Y, lean);
                let start = Vec3::Y + lean * Vec3::new(out, 0.0112, 0.0);
                let mut drops = dropped(start, 0.0008, Vec3::ZERO);
                drops.rough = rough;
                drops.liquid.cling = 20.0;
                led(&mut scene, &mut drops, &|_| pose(0.0), (0, 5));
                led(&mut scene, &mut drops, &pose, (0, 1));
                for tick in 1..20 {
                    led(&mut scene, &mut drops, &pose, (tick, 1));
                    let bead = only(&drops);
                    let what = format!("{spin} {out} {rough} {tilt} {tick} {bead:?}");
                    assert!(bead.normal.is_some(), "{what}");
                    let goes = scene.0.piece(scene.1).unwrap().velocity_at(bead.at);
                    assert!(bead.velocity.distance(goes) < 0.01, "{what} {goes}");
                }
                let last = only(&drops);
                scene.0.remove(scene.1);
                scene.0.step(TICK, &NONE);
                drops.step(TICK, &scene.0, &NONE);
                let bead = only(&drops);
                let right = last.velocity + Vec3::NEG_Y * 9.81 * TICK;
                assert!(bead.velocity.distance(right) < 0.01, "{bead:?} {right}");
            }
        }
    }
}
