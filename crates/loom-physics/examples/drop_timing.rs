#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{
    Cloth, Drops, Kind, Panel, Part, Piece, PieceId, Quat, Rain, Shape, Slice, Soft, SoftId, Vec2,
    Vec3, Wetness, World,
};

const TICK: f32 = 1.0 / 60.0;
const LIVE_MS: f32 = 3.0;
const FILM_MS: f32 = 60.0;
const LIVE_SOFT_MS: f32 = 8.0;
const FILM_SOFT_MS: f32 = 250.0;
const LIVE_WET_MS: f32 = 3.0;
const FILM_WET_MS: f32 = 250.0;
const GROWS: f32 = 3.0;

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

type Placed<T> = Vec<(T, Vec3)>;

#[derive(Default)]
struct Scene {
    world: World,
    boards: Placed<PieceId>,
    pillows: Placed<SoftId>,
}

fn blade(at: Vec3) -> Soft {
    let slice = |high: f32, wide: f32| Slice {
        at: Vec3::new(high * 0.4, high, 0.0),
        wide,
        thick: 0.0005,
    };
    let mut blade = Soft::bendy(
        [slice(0.0, 0.006), slice(0.15, 0.02), slice(0.3, 0.002)],
        Vec3::Z,
        700.0,
        3,
    );
    blade.firmness = 2e9;
    blade.rough = true;
    blade.held(Vec3::ZERO).placed(at, Quat::IDENTITY)
}

fn garden() -> Scene {
    let mut garden = Scene::default();
    let world = &mut garden.world;
    for i in 0..25_u16 {
        let [x, z] = [i % 5, i / 5].map(f32::from);
        let half = Vec3::new(0.08, 0.01, 0.08);
        let at = Vec3::new(x * 0.24 - 1.1, 0.5, z * 0.4 - 0.8);
        let board = Piece::new(Kind::Moved, [Shape::Block { half }]);
        let id = world.add(board.placed(at, Quat::IDENTITY));
        garden.boards.push((id, at));
    }
    for i in 0..8_u16 {
        let [x, z] = [i % 2, i / 2].map(f32::from);
        let half = Vec3::new(0.12, 0.04, 0.1);
        let stuffing = Part {
            density: 60.0,
            ..Part::from(Shape::Block { half })
        };
        let mut pillow = Soft::stuffed([stuffing], 0.08);
        pillow.rough = true;
        let at = Vec3::new(x * 0.3 + 0.2, 0.5, z * 0.4 - 0.7);
        garden.pillows.push((world.add_soft(pillow), at));
    }
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.4, 0.0, z * 0.4));
    let of = Cloth {
        grain: 0.08,
        ..Cloth::default()
    };
    let cloth = Soft::cloth([Panel::Four(corners)], of);
    let mut cloth = corners.into_iter().fold(cloth, Soft::held);
    cloth.rough = true;
    world.add_soft(cloth.placed(Vec3::new(0.0, 1.0, 0.0), Quat::IDENTITY));
    for i in 0..200_u16 {
        let [x, z] = [i % 20, i / 20].map(f32::from);
        world.add_soft(blade(Vec3::new(x * 0.11 - 1.1, 0.0, z * 0.2 - 1.0)));
    }
    garden
}

impl Scene {
    fn step(&mut self, drops: &mut Drops, tick: u16, dt: f32) {
        let time = f32::from(tick) * dt;
        let turn = Quat::from_rotation_z((time * 3.0).sin() * 0.4);
        for (id, at) in &self.boards {
            self.world.carry(*id, *at, turn, dt);
        }
        for (id, at) in &self.pillows {
            self.world.lead(*id, &|own| *at + turn * own, 0.02);
        }
        drops.push(&mut self.world);
        self.world.step(dt, &|_| 0.0);
    }
}

fn storm(mut drops: Drops, mut scene: Scene) -> (f32, usize) {
    let mut rain = Rain::new(Vec3::Y * 2.0, Vec2::splat(1.2), 1500.0, [0.0008, 0.002]);
    rain.velocity = Vec3::NEG_Y * 7.0;
    drops.rain.push(rain);
    let mut times = Vec::new();
    for tick in 0..361_u16 {
        scene.step(&mut drops, tick, TICK);
        let start = Instant::now();
        drops.step(TICK, &scene.world, &|_| 0.0);
        if tick >= 300 {
            times.push(start.elapsed().as_secs_f32() * 1e3);
        }
    }
    times.sort_by(f32::total_cmp);
    let middle = times.get(30).copied().unwrap_or(f32::INFINITY);
    (middle, drops.beads().count())
}

fn within(drops: Drops, scene: Scene, over: &str, limit: f32) -> io::Result<f32> {
    let kind = if drops.rough { "live" } else { "for a film" };
    let (took, count) = storm(drops, scene);
    writeln!(
        io::stdout(),
        "{count} drops in rain, {kind}, over {over}: {took:.2} ms a step, limit {limit} ms"
    )?;
    if took > limit {
        return Err(io::Error::other("the step is over its budget"));
    }
    Ok(took)
}

fn soaks(live: bool, mut scene: Scene, over: &str, limit: f32) -> io::Result<()> {
    let (mut drops, mut wetness, dt) = if live {
        (Drops::live(), Wetness::live(), TICK)
    } else {
        (Drops::default(), Wetness::default(), 1.0 / 24.0)
    };
    let mut rain = Rain::new(Vec3::Y * 2.0, Vec2::splat(1.2), 1500.0, [0.0008, 0.002]);
    rain.velocity = Vec3::NEG_Y * 7.0;
    drops.rain.push(rain);
    let mut times = Vec::new();
    let [first, last] = if live { [180, 240] } else { [24_u16, 32] };
    for tick in 0..last {
        scene.step(&mut drops, tick, dt);
        drops.step(dt, &scene.world, &|_| 0.0);
        let start = Instant::now();
        wetness.step(dt, &mut drops, &scene.world, &|_| 0.0);
        if tick >= first {
            times.push(start.elapsed().as_secs_f32() * 1e3);
        }
    }
    let four = |four: &[f32]| four.iter().sum::<f32>() * 0.25;
    let mut means: Vec<f32> = times.chunks(4).map(four).collect();
    means.sort_by(f32::total_cmp);
    let middle = means.get(means.len() / 2);
    let took = middle.copied().unwrap_or(f32::INFINITY);
    let kind = if live { "live" } else { "for a film" };
    writeln!(
        io::stdout(),
        "{} wet places under {} drops, {kind}, over {over}: {took:.2} ms a step, limit {limit} ms",
        wetness.stains().each().len(),
        drops.beads().count()
    )?;
    if took > limit {
        return Err(io::Error::other("what is wet is over its budget"));
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let still = |crates: u16| Scene {
        world: yard(crates),
        ..Scene::default()
    };
    let few = within(Drops::live(), still(50), "50 crates", LIVE_MS)?;
    let many = within(Drops::live(), still(500), "500 crates", LIVE_MS)?;
    within(Drops::default(), still(500), "500 crates", FILM_MS)?;
    let moving = "25 boards, 8 pillows, a cloth and 200 blades that move";
    within(Drops::live(), garden(), moving, LIVE_SOFT_MS)?;
    within(Drops::default(), garden(), moving, FILM_SOFT_MS)?;
    soaks(true, still(500), "500 crates", LIVE_WET_MS)?;
    soaks(true, garden(), moving, LIVE_WET_MS)?;
    soaks(false, still(500), "500 crates", FILM_WET_MS)?;
    soaks(false, garden(), moving, FILM_WET_MS)?;
    if many > few * GROWS {
        return Err(io::Error::other("ten times the crates cost too much more"));
    }
    Ok(())
}
