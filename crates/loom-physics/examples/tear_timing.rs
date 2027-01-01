#![forbid(unsafe_code)]

use loom_physics::{Cloth, Kind, Part, Piece, Quat, Shape, Soft, Tearing, Vec3, World};
use std::io::{self, Write};
use std::time::Instant;

fn pinned(side: u16, rough: bool) -> Soft {
    let corner = |i: u16, j: u16| {
        Vec3::new(
            f32::from(i) / f32::from(side) - 0.5,
            1.0,
            f32::from(j) / f32::from(side) - 0.5,
        )
    };
    let cloth = Cloth {
        grain: 1.0 / f32::from(side),
        ..Cloth::default()
    };
    let mut sheet = Soft::cloth(
        [[
            corner(0, 0),
            corner(side, 0),
            corner(side, side),
            corner(0, side),
        ]],
        cloth,
    );
    for j in 0..=side {
        for i in [0, side] {
            sheet.hold(corner(i, j));
        }
    }
    sheet.rough = rough;
    let rule = Tearing::new(60.0).along([corner(side / 2, 0), corner(side / 2, side)], 0.4);
    sheet.tearable(rule)
}

fn fall(side: u16, rate: u16, rough: bool) -> io::Result<()> {
    let mut world = World::default();
    let sheet = pinned(side, rough);
    let count = sheet.places().len();
    world.add_soft(sheet);
    let radius = 0.08_f32;
    let density = 5.0 / (4.0 / 3.0 * std::f32::consts::PI * radius.powi(3));
    let weight = Part {
        density,
        ..Shape::Ball { radius }.into()
    };
    let ball = world.add(Piece::new(Kind::Free, [weight]).placed(Vec3::Y * 1.5, Quat::IDENTITY));
    let mut cost = [0.0_f64; 2];
    let mut ticks = [0; 2];
    let mut frame = 0.0;
    let mut slowest = 0.0_f64;
    let mut last = 0;
    for tick in 0..rate {
        let now = Instant::now();
        world.step(1.0 / f32::from(rate), &|_| 0.0);
        let ms = now.elapsed().as_secs_f64() * 1000.0;
        let split = !world.tears().is_empty();
        let which = usize::from(split);
        if let Some(peak) = cost.get_mut(which) {
            *peak = peak.max(ms);
        }
        if let Some(n) = ticks.get_mut(which) {
            *n += 1;
        }
        let current = tick * 24 / rate;
        if current != last {
            slowest = slowest.max(frame);
            frame = 0.0;
            last = current;
        }
        frame += ms;
    }
    let height = world.piece(ball).map_or(f32::NAN, |p| p.centre().y);
    let [quiet, opening] = cost;
    let [still, torn] = ticks;
    let film = slowest.max(frame);
    writeln!(
        io::stdout(),
        "{count} nodes, {rate} Hz, rough {rough}: {still} ticks without a tear up to {quiet:.3} ms, {torn} opening ticks up to {opening:.3} ms, 24 fps simulation up to {film:.3} ms/frame, ball y {height:.3} m"
    )?;
    if rough && opening > 16.0 {
        return Err(io::Error::other("rough tearing exceeded 16 ms"));
    }
    if torn == 0 || height >= 0.5 {
        return Err(io::Error::other("the ball did not tear through the sheet"));
    }
    Ok(())
}

fn cushion(rate: u16) -> io::Result<()> {
    let mut world = World::default();
    let shape = Shape::Block {
        half: Vec3::new(0.2, 0.055, 0.1),
    };
    let mut rule = Tearing::new(500.0).along([Vec3::NEG_Z * 0.10, Vec3::Z * 0.10], 0.1);
    rule.speed = 2.0;
    let cushion = Soft::stuffed([shape], 0.05).tearable(rule);
    let mass = cushion.mass();
    let id = world.add_soft(cushion);
    let mut costs = [0.0_f64; 2];
    for step in 0..rate {
        let t = f32::from(step) / f32::from(rate);
        let pose = |p: Vec3| Vec3::Y + p + Vec3::X * p.x * t;
        let now = Instant::now();
        world.lead(id, &pose, 0.0);
        world.step(1.0 / f32::from(rate), &|_| 0.0);
        let elapsed = now.elapsed().as_secs_f64() * 1000.0;
        let [quiet, opening] = &mut costs;
        let peak = if world.tears().is_empty() {
            &mut *quiet
        } else {
            &mut *opening
        };
        *peak = peak.max(elapsed);
        if let Some(tear) = world.tears().first().filter(|tear| tear.pieces.len() == 2) {
            let [left, right] = [-0.06, 0.06].map(|x| tear.piece_at(&world, Vec3::X * x));
            let total = world.softs().map(|(_, p)| p.mass()).sum::<f32>();
            if left == right || (total - mass).abs() > mass * 1e-5 {
                return Err(io::Error::other("the line or the mass was lost"));
            }
            return writeln!(
                io::stdout(),
                "cushion at {rate} Hz: split at tick {step}, peak without opening {quiet:.3} ms, opening {opening:.3} ms, {total:.3} kg"
            );
        }
    }
    Err(io::Error::other("cushion stayed whole"))
}

fn main() -> io::Result<()> {
    cushion(60)?;
    cushion(240)?;
    fall(10, 60, true)?;
    fall(20, 60, false)?;
    fall(40, 240, false)
}
