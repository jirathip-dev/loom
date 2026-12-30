#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{Cloth, Kind, Panel, Part, Piece, Quat, Shape, Soft, Vec2, Vec3, Water, World};

const LIVE_MS: f32 = 12.0;
const LIVE_SOFT_MS: f32 = 30.0;
const FILM_MS: f32 = 5000.0;

fn block(half: Vec3, at: Vec3) -> Part {
    Part {
        at,
        ..Part::from(Shape::Block { half })
    }
}

fn pan(wide: f32, high: f32) -> Piece {
    let thick = 0.01;
    let (out, side) = (wide + 2.0 * thick, wide + thick);
    let long = Vec3::new(thick, high, out);
    let across = Vec3::new(wide, high, thick);
    let up = Vec3::Y * high;
    let parts = [
        block(Vec3::new(out, thick, out), Vec3::NEG_Y * thick),
        block(long, up + Vec3::X * side),
        block(long, up - Vec3::X * side),
        block(across, up + Vec3::Z * side),
        block(across, up - Vec3::Z * side),
    ];
    Piece::new(Kind::Fixed, parts)
}

fn balls(world: &mut World, wide: f32, high: f32) {
    for (at, density) in [(-0.5, 300.0), (0.5, 2000.0)] {
        let ball = Part {
            density,
            ..Part::from(Shape::Ball {
                radius: wide * 0.25,
            })
        };
        let at = Vec3::new(at * wide, high, 0.0);
        world.add(Piece::new(Kind::Free, [ball]).placed(at, Quat::IDENTITY));
    }
}

fn soft(world: &mut World, wide: f32, high: f32) {
    let half = wide * 0.6;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * half, 0.0, z * half));
    let of = Cloth {
        grain: 0.01,
        ..Cloth::default()
    };
    let cloth = Soft::cloth([Panel::Four(corners)], of);
    world.add_soft(cloth.placed(Vec3::Y * high, Quat::IDENTITY));
    let ball = Part {
        density: 200.0,
        ..Part::from(Shape::Ball { radius: 0.015 })
    };
    let ball = Soft::stuffed([ball], 0.012);
    world.add_soft(ball.placed(Vec3::Y * (high + 0.03), Quat::IDENTITY));
}

type Things = fn(&mut World, f32, f32);

fn within(
    (mut water, dt, ticks): (Water, f32, u16),
    (wide, deep): (f32, f32),
    (things, over): (Things, &str),
    limit: f32,
) -> io::Result<()> {
    let none = |_: Vec2| f32::NAN;
    let mut world = World::default();
    world.add(pan(wide, deep * 2.0));
    let up = Vec3::Y * deep * 0.5;
    let form = block(Vec3::new(wide, deep * 0.5, wide), up);
    let came = water.fill(form, Vec3::ZERO, &world, &none);
    things(&mut world, wide, deep + wide * 0.3);
    let mut times = Vec::new();
    for _ in 0..ticks {
        world.step(dt, &none);
        let start = Instant::now();
        water.step(dt, &mut world, &none);
        times.push(start.elapsed().as_secs_f32() * 1e3);
    }
    times.sort_by(f32::total_cmp);
    let middle = times.get(times.len() / 2);
    let took = middle.copied().unwrap_or(f32::INFINITY);
    let start = Instant::now();
    let faces = water.frame().skin.faces.len();
    let drawn = start.elapsed().as_secs_f32() * 1e3;
    let grain = water.grain();
    let kind = if water.rough { "live" } else { "for a film" };
    writeln!(
        io::stdout(),
        "{:.0} ml of water in {:.0} parts, {kind}, with {over}: {took:.1} ms a step, limit {limit} ms; {faces} triangles in {drawn:.1} ms",
        came * 1e6,
        came / (grain * grain * grain),
    )?;
    if took > limit {
        return Err(io::Error::other("the water is over its budget"));
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let tick = 1.0 / 60.0;
    let hard = "two balls";
    let soft_ones = "a cloth and a stuffed ball";
    let mut cup = Water::live();
    cup.most = 2.2e-4;
    let wide = (0.036, 0.04);
    within((cup.clone(), tick, 90), wide, (balls, hard), LIVE_MS)?;
    within((cup, tick, 90), wide, (soft, soft_ones), LIVE_SOFT_MS)?;
    let film = (Water::default(), 1.0 / 24.0, 8);
    within(film, (0.12, 0.028), (balls, hard), FILM_MS)
}
