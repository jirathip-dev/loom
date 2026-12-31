#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{
    Cloth, Kind, Matter, Panel, Part, Piece, Quat, Shape, Soft, SoftId, Thick, Vec2, Vec3, World,
};

const LIVE_MS: f32 = 16.0;
const FILM_MS: f32 = 5000.0;

fn part(shape: Shape, at: Vec3, density: f32) -> Part {
    Part {
        at,
        density,
        ..Part::from(shape)
    }
}

fn kinds() -> [(&'static str, Matter); 3] {
    let snow = Matter {
        density: 300.0,
        stiffness: 2e5,
        bears: 1500.0,
        rubs: 0.4,
        packs: 0.65,
        crushes: 5000.0,
        holds: 500.0,
        clings: 100.0,
    };
    let mud = Matter {
        density: 1800.0,
        stiffness: 5e5,
        bears: 3000.0,
        rubs: 0.0,
        packs: 0.0,
        crushes: 0.0,
        holds: 2000.0,
        clings: 200.0,
    };
    let dough = Matter {
        density: 1100.0,
        stiffness: 3e5,
        bears: 1000.0,
        holds: 3000.0,
        clings: 300.0,
        ..mud
    };
    [("snow", snow), ("mud", mud), ("dough", dough)]
}

fn ball(world: &mut World, top: f32) {
    let ball = Shape::Ball { radius: 0.04 };
    let ball = Piece::new(Kind::Free, [part(ball, Vec3::ZERO, 2000.0)]);
    world.add(ball.placed(Vec3::Y * (top + 0.07), Quat::IDENTITY));
}

fn cloth(world: &mut World, top: f32) {
    let half = 0.08;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * half, 0.0, z * half));
    let of = Cloth {
        grain: 0.02,
        ..Cloth::default()
    };
    let cloth = Soft::cloth([Panel::Four(corners)], of);
    world.add_soft(cloth.placed(Vec3::Y * (top + 0.03), Quat::IDENTITY));
}

fn stuffed(world: &mut World, top: f32) {
    let ball = Shape::Ball { radius: 0.04 };
    let ball = Soft::stuffed([part(ball, Vec3::ZERO, 400.0)], 0.03);
    world.add_soft(ball.placed(Vec3::Y * (top + 0.07), Quat::IDENTITY));
}

fn hand(world: &mut World, top: f32) {
    let palm = Shape::Block {
        half: Vec3::new(0.045, 0.03, 0.02),
    };
    let finger = Shape::Capsule {
        half: 0.03,
        radius: 0.012,
    };
    let finger = |x| part(finger, Vec3::new(x, -0.05, 0.0), 900.0);
    let parts = [
        part(palm, Vec3::ZERO, 900.0),
        finger(-0.036),
        finger(0.0),
        finger(0.036),
    ];
    let hand = Soft::stuffed(parts, 0.02);
    world.add_soft(hand.placed(Vec3::Y * (top + 0.12), Quat::IDENTITY));
}

fn led(world: &mut World, top: f32) {
    hand(world, top);
    lead(world, 0.0, top);
}

fn lead(world: &mut World, time: f32, top: f32) {
    let down = time.min(0.5) * 0.21;
    let up = (time - 0.75).max(0.0) * 0.21;
    let to = Vec3::Y * (top + 0.12 - down + up);
    let all: Vec<SoftId> = world.softs().map(|own| own.0).collect();
    for id in all {
        world.lead(id, &|at| at + to, 0.01);
    }
}

type Things = (&'static str, fn(&mut World, f32), fn(&mut World, f32, f32));

fn free(_: &mut World, _: f32, _: f32) {}

fn run(empty: &Thick, (dt, ticks): (f32, u16), (_, things, moves): Things) -> (Vec<f32>, Thick) {
    let flat = |_: Vec2| 0.0;
    let (mut world, mut thick) = (World::default(), empty.clone());
    let half = thick.most.cbrt() * 0.5;
    let form = Shape::Block {
        half: Vec3::splat(half + 0.002),
    };
    let form = part(form, Vec3::Y * (half + 1e-3), 1.0);
    thick.fill(form, Vec3::ZERO, &world, &flat);
    let top = 2.0 * half;
    things(&mut world, top);
    let mut times = Vec::new();
    for tick in 0..ticks {
        moves(&mut world, f32::from(tick) * dt, top);
        world.step(dt, &flat);
        let start = Instant::now();
        thick.step(dt, &mut world, &flat);
        times.push(start.elapsed().as_secs_f32() * 1e3);
    }
    (times, thick)
}

fn within(
    (empty, name): (Thick, &str),
    (dt, ticks, runs): (f32, u16, u8),
    things: Things,
    limit: f32,
) -> io::Result<bool> {
    let (mut times, thick) = run(&empty, (dt, ticks), things);
    for _ in 1..runs {
        let (again, _) = run(&empty, (dt, ticks), things);
        for (own, again) in times.iter_mut().zip(again) {
            *own = own.min(again);
        }
    }
    times.sort_by(f32::total_cmp);
    let at = |share: usize| times.get((times.len() - 1) * share / 100).copied();
    let [middle, high, worst] = [50, 90, 100].map(|share| at(share).unwrap_or(f32::INFINITY));
    let start = Instant::now();
    let faces = thick.frame().skin.faces.len();
    let drawn = start.elapsed().as_secs_f32() * 1e3;
    writeln!(
        io::stdout(),
        "{:.1} l of {name}, {:.0} mm fine, and a {}: {middle:.1} ms a step, {high:.1} in one of ten, {worst:.1} at the most, limit {limit}; {faces} triangles in {drawn:.1} ms",
        thick.volume() * 1e3,
        thick.grain() * 1e3,
        things.0,
    )?;
    Ok(worst <= limit)
}

fn main() -> io::Result<()> {
    let things: [Things; 5] = [
        ("hard ball", ball, free),
        ("cloth", cloth, free),
        ("stuffed ball", stuffed, free),
        ("soft hand", hand, free),
        ("soft hand that is led", led, lead),
    ];
    let mut all = true;
    for (name, matter) in kinds() {
        for thing in things {
            let live = Thick::live(matter);
            all &= within((live, name), (1.0 / 60.0, 90, 3), thing, LIVE_MS)?;
        }
    }
    if std::env::args().len() > 1 {
        return Ok(());
    }
    for (name, matter) in kinds() {
        for thing in [things[0], things[4]] {
            let film = Thick::new(matter, 0.01);
            all &= within((film, name), (1.0 / 24.0, 16, 1), thing, FILM_MS)?;
        }
    }
    if all {
        Ok(())
    } else {
        Err(io::Error::other("the matter is over its budget"))
    }
}
