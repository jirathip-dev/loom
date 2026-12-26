use crate::{TICK, cube, free};
use loom_physics::{Vec2, Vec3, World};
use std::cell::Cell;

const SIDE: u16 = 10;

fn heap() -> World {
    let mut world = World::default();
    for i in 0..500_u16 {
        let [x, y, z] = [i % SIDE, i / (SIDE * SIDE), i / SIDE % SIDE].map(f32::from);
        let lean = f32::from(i % 7) * 0.02;
        let at = Vec3::new(x * 0.55 + lean, 0.3 + y * 0.55, z * 0.55 - lean);
        world.add(free(cube(0.25), at));
    }
    world
}

fn asked(world: &mut World, ticks: usize) -> usize {
    let count = Cell::new(0);
    let ground = |_: Vec2| {
        count.set(count.get() + 1);
        0.0
    };
    for _ in 0..ticks {
        world.step(TICK, &ground);
    }
    count.get() / ticks
}

#[test]
fn a_heap_asks_for_little_ground_and_none_asleep() {
    let mut world = heap();
    let most = asked(&mut world, 60);
    assert!(most < 30_000, "{most} places a step for 500 crates");
    for _ in 0..1200 {
        world.step(TICK, &|_| 0.0);
    }
    assert!(world.pieces().all(|(_, piece)| piece.asleep()));
    assert_eq!(asked(&mut world, 10), 0, "asleep, they look at nothing");
}

#[test]
fn a_fast_piece_asks_for_ground_along_its_way_and_no_more() {
    let falling = |speed: f32| {
        let mut world = World::default();
        let mut thing = free(cube(0.2), Vec3::Y * 500.0);
        thing.velocity = Vec3::X * speed;
        world.add(thing);
        asked(&mut world, 10)
    };
    let [slow, fast] = [0.0, 100.0].map(falling);
    assert!(slow < 40, "{slow} places a step at rest");
    assert!(fast < 400, "{fast} places a step at 100 m/s");
}
