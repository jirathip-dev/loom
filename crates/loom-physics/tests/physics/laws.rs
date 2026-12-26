use crate::joints::doll;
use crate::{TICK, cube, fixed, flat, free, run};
use loom_physics::{Kind, Mat4, Piece, Quat, Rope, Shape, Vec2, Vec3, World};

fn heap() -> World {
    let mut world = World::default();
    world.add(fixed(cube(0.5), Vec3::new(0.3, 0.5, 0.1)));
    for i in 0..30_u8 {
        let (n, layer) = (f32::from(i % 5), f32::from(i / 5));
        let at = Vec3::new(n * 0.45 - 1.0, 1.5 + layer * 0.7, (n * 1.7) % 1.0);
        let shape = match i % 4 {
            0 => cube(0.2),
            1 => Shape::Ball { radius: 0.22 },
            2 => Shape::Capsule {
                half: 0.2,
                radius: 0.12,
            },
            _ => Shape::Drum {
                half: 0.25,
                radius: 0.2,
            },
        };
        let turn = Quat::from_rotation_x(n) * Quat::from_rotation_z(layer);
        world.add(free(shape, at).placed(at, turn));
    }
    doll(&mut world, Vec3::new(1.4, 1.2, 0.4));
    let [from, to] = [Vec3::new(-2.0, 2.0, 0.0), Vec3::new(-1.0, 2.0, 0.6)];
    let hook = world.add(fixed(cube(0.05), from));
    let load = world.add(free(cube(0.1), to));
    let rope = Rope::default();
    rope.hang(&mut world, (hook, Some(load)), [from, to]);
    world
}

fn bits(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

#[test]
fn the_same_run_gives_the_same_bits() {
    let (mut one, mut other) = (heap(), heap());
    run(&mut one, 240, &flat);
    run(&mut other, 240, &flat);
    assert_eq!(bits(&one), bits(&other));
}

#[test]
fn a_saved_world_goes_on_as_if_it_had_not_stopped() {
    let mut straight = heap();
    run(&mut straight, 90, &flat);
    let mut resumed: World = serde_json::from_str(&bits(&straight)).unwrap();
    run(&mut straight, 120, &flat);
    run(&mut resumed, 120, &flat);
    assert_eq!(bits(&straight), bits(&resumed));
}

fn energy(world: &World) -> f32 {
    let each = world
        .pieces()
        .map(|(_, piece)| piece.energy() + piece.mass() * 9.81 * piece.centre().y);
    each.sum()
}

#[test]
fn a_heap_settles_out_of_nothing_above_the_ground_and_never_gains_energy() {
    let mut world = heap();
    let mut most = energy(&world);
    for tick in 0..1200 {
        world.step(TICK, &flat);
        let now = energy(&world);
        assert!(now <= most * 1.01, "tick {tick}: {most} became {now}");
        most = most.min(now);
    }
    for (_, piece) in world.pieces() {
        assert!(piece.centre().y > 0.01, "{}", piece.centre());
        assert!(piece.centre().length() < 20.0, "{}", piece.centre());
    }
    for (_, piece) in world.pieces().filter(|(_, piece)| !piece.asleep()) {
        assert_eq!(piece.kind, Kind::Fixed, "awake at {}", piece.centre());
    }
}

#[test]
fn pieces_that_meet_in_the_air_keep_their_momentum() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let mut left = free(cube(0.3), Vec3::new(-1.0, 10.0, 0.05));
    let mut right = free(Shape::Ball { radius: 0.2 }, Vec3::new(1.0, 10.1, 0.0));
    (left.velocity, right.velocity) = (Vec3::X * 3.0, Vec3::X * -5.0);
    for piece in [&mut left, &mut right] {
        (piece.drag, piece.spin_drag) = (0.0, 0.0);
    }
    world.add(left);
    world.add(right);
    let carried = |world: &World| -> Vec3 {
        let each = world
            .pieces()
            .map(|(_, piece)| piece.velocity * piece.mass());
        each.sum()
    };
    let before = carried(&world);
    run(&mut world, 60, &flat);
    let after = carried(&world);
    assert!(
        before.distance(after) < 0.01 * before.length(),
        "{before} {after}"
    );
    let speeds: Vec<f32> = world.pieces().map(|(_, p)| p.velocity.x).collect();
    assert!(speeds[1] > speeds[0], "they parted: {speeds:?}");
}

#[test]
fn what_is_not_a_number_never_gets_in() {
    let (nan, bad) = (f32::NAN, Vec3::splat(f32::NAN));
    let mut world = World::default();
    let mut odd = Piece::new(
        Kind::Free,
        [Shape::Block {
            half: Vec3::new(nan, -1.0, f32::INFINITY),
        }],
    );
    (odd.velocity, odd.spin, odd.drag) = (bad, bad, nan);
    let odd = world.add(odd.placed(bad, Quat::from_xyzw(nan, 0.0, 0.0, 0.0)));
    let id = world.add(free(cube(0.2), Vec3::new(4.0, 0.2, 0.0)));
    world.push(id, bad, Vec3::ZERO);
    world.put(id, bad, Quat::IDENTITY);
    world.gravity = bad;
    world.step(nan, &flat);
    world.step(TICK, &|at: Vec2| {
        if at.x > 4.0 { nan } else { f32::INFINITY }
    });
    world.step(1e9, &flat);
    world.gravity = Vec3::Y * -9.81;
    run(&mut world, 30, &flat);
    for id in [odd, id] {
        let matrix: Mat4 = world.piece(id).unwrap().matrix();
        assert!(matrix.is_finite(), "{matrix}");
    }
}

#[test]
fn neighbours_that_only_just_meet_do_not_keep_each_other_awake() {
    for gap in [0.0, 0.004, 0.008, 0.012, 0.016, 0.02, 0.03] {
        let mut world = World::default();
        world.add(free(cube(0.25), Vec3::new(0.0, 0.25, 0.0)));
        run(&mut world, 10, &flat);
        world.add(free(cube(0.25), Vec3::new(0.5 + gap, 0.25, 0.0)));
        run(&mut world, 120, &flat);
        let up = world.pieces().filter(|(_, piece)| !piece.asleep()).count();
        assert_eq!(up, 0, "a gap of {gap}");
    }
}

#[test]
fn a_steady_press_carries_a_crate_against_its_weight_for_one_step_only() {
    let mut world = World::default();
    let id = world.add(free(cube(0.25), Vec3::Y * 2.0));
    for _ in 0..120 {
        let piece = world.piece(id).unwrap();
        let (weight, at) = (Vec3::Y * 9.81 * piece.mass(), piece.centre());
        world.press(id, weight, at);
        run(&mut world, 1, &flat);
    }
    let at = world.piece(id).unwrap().centre();
    assert!((at.y - 2.0).abs() < 0.001, "{at}");
    run(&mut world, 30, &flat);
    assert!(world.piece(id).unwrap().centre().y < 1.0);
}
