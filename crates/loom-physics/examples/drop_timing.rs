#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{Drops, Kind, Piece, Quat, Rain, Shape, Vec2, Vec3, World};

const TICK: f32 = 1.0 / 60.0;
const LIVE_MS: f32 = 3.0;
const FILM_MS: f32 = 60.0;
const GROWS: f32 = 3.0;
const CRATES: [u16; 2] = [50, 500];

fn yard(count: u16) -> World {
    let mut world = World::default();
    let half = Vec3::new(0.03, 0.04, 0.03);
    for i in 0..count {
        let [x, z] = [i % 25, i / 25].map(f32::from);
        let crate_ = Piece::new(Kind::Fixed, [Shape::Block { half }]);
        let at = Vec3::new(x - 12.0, 0.4, z - 10.0) * 0.1;
        world.add(crate_.placed(at, Quat::from_rotation_z(x * 0.1)));
    }
    world
}

fn storm(mut drops: Drops, crates: u16) -> (f32, usize) {
    let world = yard(crates);
    let mut rain = Rain::new(Vec3::Y * 2.0, Vec2::splat(1.2), 1500.0, [0.0008, 0.002]);
    rain.velocity = Vec3::NEG_Y * 7.0;
    drops.rain.push(rain);
    let mut step = || {
        let start = Instant::now();
        drops.step(TICK, &world, &|_| 0.0);
        start.elapsed().as_secs_f32() * 1e3
    };
    for _ in 0..300 {
        step();
    }
    let mut times: Vec<f32> = (0..61).map(|_| step()).collect();
    times.sort_by(f32::total_cmp);
    let middle = times.get(30).copied().unwrap_or(f32::INFINITY);
    (middle, drops.beads().count())
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let [few, many] = CRATES.map(|crates| storm(Drops::live(), crates));
    let film = storm(Drops::default(), CRATES[1]);
    for ((took, count), what, limit) in [
        (few, "live, over 50 crates", LIVE_MS),
        (many, "live, over 500 crates", LIVE_MS),
        (film, "for a film, over 500 crates", FILM_MS),
    ] {
        writeln!(
            out,
            "{count} drops in rain, {what}: {took:.2} ms a step, limit {limit} ms"
        )?;
        if took > limit {
            return Err(io::Error::other("the step is over its budget"));
        }
    }
    if many.0 > few.0 * GROWS {
        return Err(io::Error::other("ten times the crates cost too much more"));
    }
    Ok(())
}
