#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{Kind, Piece, Quat, Shape, Vec3, World};

const TICK: f32 = 1.0 / 60.0;
const BUSY_MS: f32 = 8.0;
const CALM_MS: f32 = 1.0;

fn heap() -> World {
    let mut world = World::default();
    let shape = Shape::Block {
        half: Vec3::splat(0.25),
    };
    for i in 0..500_u16 {
        let [x, y, z] = [i % 10, i / 100, i / 10 % 10].map(f32::from);
        let lean = f32::from(i % 7) * 0.02;
        let at = Vec3::new(x * 0.55 + lean, 0.3 + y * 0.55, z * 0.55 - lean);
        world.add(Piece::new(Kind::Free, [shape]).placed(at, Quat::IDENTITY));
    }
    world
}

fn fastest(world: &mut World, ticks: u16) -> f32 {
    let times = (0..ticks).map(|_| {
        let start = Instant::now();
        world.step(TICK, &|_| 0.0);
        start.elapsed().as_secs_f32() * 1e3
    });
    times.fold(f32::MAX, f32::min)
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let mut world = heap();
    for (name, settle, limit) in [("awake", 10, BUSY_MS), ("asleep", 1200, CALM_MS)] {
        fastest(&mut world, settle);
        let took = fastest(&mut world, 15);
        let awake = world.pieces().filter(|(_, piece)| !piece.asleep()).count();
        writeln!(
            out,
            "500 crates {name}, {awake} up: {took:.2} ms a step at best, limit {limit} ms"
        )?;
        if took > limit || awake != if name == "awake" { 500 } else { 0 } {
            return Err(io::Error::other("the step is over its budget"));
        }
    }
    Ok(())
}
