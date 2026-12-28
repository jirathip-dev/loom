#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{Kind, Piece, Quat, Shape, Soft, Vec3, World};

const TICK: f32 = 1.0 / 60.0;
const BUSY_MS: f32 = 8.0;
const CALM_MS: f32 = 1.0;
const SOFT_MS: f32 = 1.0;
const FEW: u16 = 125;
const MANY: u16 = 1000;
const GROWS: f32 = 20.0;
const MIXED: u16 = 400;
const MORE_MS: f32 = 0.5;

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

fn cushions(count: u16, half: Vec3, grain: f32) -> World {
    let mut world = World::default();
    let floor = Shape::Block {
        half: Vec3::new(20.0, 0.1, 20.0),
    };
    let floor = Piece::new(Kind::Fixed, [floor]);
    world.add(floor.placed(Vec3::Y * -0.1, Quat::IDENTITY));
    let soft = Soft::stuffed([Shape::Block { half }], grain);
    for i in 0..count {
        let [x, z] = [i % 32, i / 32].map(f32::from);
        let at = Vec3::new(x - 16.0, half.y + 0.001, z - 16.0);
        world.add_soft(soft.clone().placed(at, Quat::IDENTITY));
    }
    world
}

fn fastest(world: &mut World, ticks: u16) -> f32 {
    fastest_with(world, ticks, &|_| ())
}

fn fastest_with(world: &mut World, ticks: u16, before: &dyn Fn(&mut World)) -> f32 {
    let times = (0..ticks).map(|_| {
        before(world);
        let start = Instant::now();
        world.step(TICK, &|_| 0.0);
        start.elapsed().as_secs_f32() * 1e3
    });
    times.fold(f32::MAX, f32::min)
}

fn one_awake(count: u16) -> f32 {
    let mut world = cushions(count, Vec3::new(0.3, 0.09, 0.22), 0.08);
    fastest(&mut world, 120);
    let Some((first, _)) = world.softs().next() else {
        return f32::INFINITY;
    };
    let took = fastest_with(&mut world, 50, &|world| {
        world.soft_mut(first);
    });
    let mut others = world.softs().filter(|(id, _)| *id != first);
    if others.all(|(_, soft)| soft.asleep()) {
        took
    } else {
        f32::INFINITY
    }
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
    let took = [FEW, MANY].map(|count| {
        let mut world = cushions(count, Vec3::splat(0.1), 0.2);
        fastest(&mut world, 240);
        let took = fastest(&mut world, 50);
        let calm = world.softs().all(|(_, soft)| soft.asleep());
        if calm { took } else { f32::INFINITY }
    });
    let [few, many] = took;
    writeln!(
        out,
        "soft cubes asleep on a floor: {few:.3} ms a step at best for {FEW}, {many:.3} for {MANY}, limit {SOFT_MS} ms and {GROWS} times as much"
    )?;
    if many > SOFT_MS || many > few * GROWS {
        return Err(io::Error::other("the step is over its budget"));
    }
    let [alone, among] = [1, MIXED].map(one_awake);
    writeln!(
        out,
        "one pillow awake: {alone:.3} ms a step at best alone, {among:.3} among {MIXED} of which the others sleep, limit {MORE_MS} ms more"
    )?;
    if among > alone + MORE_MS {
        return Err(io::Error::other("the step is over its budget"));
    }
    Ok(())
}
