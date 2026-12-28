#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Bound, Hold, Kind, Outline, Part, Piece, PieceId, Quat, Shape, Soft, SoftId, Vec3, World,
};

const TICK: f32 = 1.0 / 60.0;
const WIDE: f32 = 300.0;
const SCALE: f32 = 150.0;
const DOTS: u16 = 24;

struct Drawn {
    id: SoftId,
    dots: Vec<(Bound, Bound)>,
}

fn part(shape: Shape, at: Vec3, turn: Quat, density: f32) -> Part {
    Part {
        shape,
        at,
        turn,
        density,
    }
}

fn dots(part: Part) -> Vec<(Vec3, Vec3)> {
    let around = |i: u16| f32::from(i) / f32::from(DOTS);
    match part.shape {
        Shape::Block { half } => {
            let faces = [
                (Vec3::X, Vec3::Y, Vec3::Z),
                (Vec3::Y, Vec3::Z, Vec3::X),
                (Vec3::Z, Vec3::X, Vec3::Y),
            ];
            let each = faces.into_iter().flat_map(|(out, u, v)| {
                let all = (0..=DOTS).flat_map(move |i| (0..=DOTS).map(move |j| (i, j)));
                all.flat_map(move |(i, j)| {
                    let across = u * (around(i) * 2.0 - 1.0) + v * (around(j) * 2.0 - 1.0);
                    [out, -out].map(|out| ((out + across) * half, out))
                })
            });
            each.collect()
        }
        Shape::Ball { radius } | Shape::Capsule { radius, .. } | Shape::Drum { radius, .. } => {
            let line = Outline::from(part).points;
            let ends = [line.first(), line.last()].map(|at| at.copied().unwrap_or(part.at));
            let rings = (0..=DOTS).flat_map(|i| (0..DOTS).map(move |j| (i, j)));
            rings
                .map(|(i, j)| {
                    let up = around(i) * 2.0 - 1.0;
                    let turn = Quat::from_rotation_y(around(j) * std::f32::consts::TAU);
                    let flat = turn * Vec3::X * (1.0 - up * up).max(0.0).sqrt();
                    let out = part.turn * (flat + Vec3::Y * up);
                    let along = ends[1].lerp(ends[0], around(i));
                    (along + out * radius, out)
                })
                .collect()
        }
    }
}

fn add(world: &mut World, soft: Soft, parts: &[Part]) -> Drawn {
    let bind = |(at, out): (Vec3, Vec3)| (soft.bind(at), soft.bind(at - out * 0.01));
    let dots = parts.iter().flat_map(|part| dots(*part)).map(bind);
    let dots = dots.collect();
    Drawn {
        id: world.add_soft(soft),
        dots,
    }
}

fn pillow() -> (World, Drawn, PieceId) {
    let half = Vec3::new(0.32, 0.09, 0.22);
    let parts = [part(
        Shape::Block { half },
        Vec3::ZERO,
        Quat::IDENTITY,
        50.0,
    )];
    let mut world = World::default();
    let mut soft = Soft::stuffed(parts, 0.07).placed(Vec3::Y * 0.1, Quat::IDENTITY);
    soft.firmness = 5000.0;
    let drawn = add(&mut world, soft, &parts);
    let shape = Shape::Block {
        half: Vec3::splat(0.1),
    };
    let load = part(shape, Vec3::ZERO, Quat::IDENTITY, 1200.0);
    let load = Piece::new(Kind::Free, [load]);
    let load = world.add(load.placed(Vec3::new(0.05, 0.6, 0.0), Quat::from_rotation_y(0.4)));
    (world, drawn, load)
}

fn figure() -> (World, Drawn) {
    let limb = |x: f32, y: f32, turn: f32, half: f32| {
        let shape = Shape::Capsule { half, radius: 0.05 };
        part(
            shape,
            Vec3::new(x, y, 0.0),
            Quat::from_rotation_z(turn),
            70.0,
        )
    };
    let round =
        |y: f32, radius: f32| part(Shape::Ball { radius }, Vec3::Y * y, Quat::IDENTITY, 70.0);
    let parts = [
        round(0.0, 0.15),
        round(0.25, 0.13),
        limb(0.2, 0.04, 1.2, 0.09),
        limb(-0.2, 0.04, -1.2, 0.09),
        limb(0.1, -0.2, 0.3, 0.1),
        limb(-0.1, -0.2, -0.3, 0.1),
        limb(0.09, 0.4, -0.4, 0.05),
        limb(-0.09, 0.4, 0.4, 0.05),
    ];
    let mut world = World::default();
    let mut soft = Soft::stuffed(parts, 0.08);
    soft.firmness = 8000.0;
    let mut soft = soft.placed(Vec3::new(-0.35, 0.95, 0.0), Quat::from_rotation_z(-0.7));
    soft.throw(Vec3::X * 0.8, Vec3::Z * -2.0);
    let drawn = add(&mut world, soft, &parts);
    let fixed = |half: Vec3, at: Vec3| {
        Piece::new(Kind::Fixed, [Shape::Block { half }]).placed(at, Quat::IDENTITY)
    };
    world.add(fixed(Vec3::new(0.2, 0.12, 0.4), Vec3::new(-0.3, 0.12, 0.0)));
    let post = world.add(fixed(Vec3::splat(0.03), Vec3::new(0.7, 0.85, 0.0)));
    let board = Shape::Block {
        half: Vec3::new(0.35, 0.03, 0.2),
    };
    let board = Piece::new(Kind::Free, [board]);
    let board = world.add(board.placed(Vec3::new(1.05, 0.85, 0.0), Quat::IDENTITY));
    let hinge = Hold::Hinge {
        limits: None,
        speed: 0.0,
        torque: 0.0,
    };
    world.join([post, board], Vec3::new(0.7, 0.85, 0.0), Vec3::Z, hinge);
    (world, drawn)
}

fn draw(svg: &mut String, world: &World, drawn: &Drawn, left: f32) {
    let look = Quat::from_rotation_x(0.25) * Quat::from_rotation_y(-0.35);
    let mut marks: Vec<(f32, String)> = Vec::new();
    let mut mark = |at: Vec3, out: Vec3, hue: u16| {
        let (at, out) = (look * at, (look * out).normalize_or_zero());
        if out.z < -0.1 {
            return;
        }
        let light = 35.0 + 45.0 * out.dot(Vec3::new(0.4, 0.8, 0.45)).max(0.0);
        let (x, y) = (left + WIDE * 0.35 + at.x * SCALE, 280.0 - at.y * SCALE);
        let dot =
            format!("<circle cx='{x:.1}' cy='{y:.1}' r='3' fill='hsl({hue},45%,{light:.0}%)'/>");
        marks.push((at.z, dot));
    };
    if let Some(soft) = world.soft(drawn.id) {
        for (on, under) in &drawn.dots {
            let at = soft.at(on);
            mark(at, at - soft.at(under), 25);
        }
    }
    for (_, piece) in world.pieces() {
        let (matrix, (_, turn)) = (piece.matrix(), piece.place());
        for outline in piece.outlines() {
            for corners in outline.triangles {
                let corner = |at: u32| {
                    let at = usize::try_from(at)
                        .ok()
                        .and_then(|at| outline.points.get(at));
                    at.copied().unwrap_or(Vec3::ZERO)
                };
                let [from, one, other] = corners.map(corner);
                let (one, other) = (one - from, other - from);
                let out = turn * one.cross(other);
                for i in 0..=DOTS {
                    for j in 0..=(DOTS - i) {
                        let [along, aside] = [i, j].map(|at| f32::from(at) / f32::from(DOTS));
                        let at = from + one * along + other * aside;
                        mark(matrix.transform_point3(at), out, 210);
                    }
                }
            }
        }
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    svg.extend(marks.into_iter().map(|(_, dot)| dot));
}

fn film(
    out: &mut impl Write,
    (name, folder): (&str, Option<&str>),
    (mut world, drawn): (World, Drawn),
    (shown, taken): (&[u16], Option<(u16, PieceId)>),
) -> io::Result<()> {
    writeln!(out, "{name}")?;
    let mut svg = String::new();
    let mut left = 0.0;
    let last = shown.last().copied().unwrap_or(0);
    for tick in 0..=last {
        if let Some((_, id)) = taken.filter(|(at, _)| *at == tick) {
            world.remove(id);
        }
        world.step(TICK, &|_| 0.0);
        for press in world
            .presses()
            .iter()
            .filter(|press| press.new && press.speed > 0.3)
        {
            writeln!(
                out,
                "  tick {tick:3}: met at {:.2}, {:.0} mm deep, at {:.1} m/s, as hard as {:.1} N s",
                press.at,
                press.depth * 1e3,
                press.speed,
                press.impulse
            )?;
        }
        if shown.contains(&tick) {
            if let Some(soft) = world.soft(drawn.id) {
                let deepest = world.presses().iter().map(|press| press.depth);
                writeln!(
                    out,
                    "  tick {tick:3}: volume {:.3}, {:.0} mm deep, {}",
                    soft.volume(),
                    deepest.fold(0.0, f32::max) * 1e3,
                    if soft.asleep() { "asleep" } else { "awake" }
                )?;
            }
            draw(&mut svg, &world, &drawn, left);
            left += WIDE;
        }
    }
    if let Some(folder) = folder {
        let mut page = String::new();
        write!(
            page,
            "<svg xmlns='http://www.w3.org/2000/svg' width='{left}' height='320'><rect width='100%' height='100%' fill='#f4f1ea'/>{svg}</svg>"
        )
        .map_err(io::Error::other)?;
        std::fs::write(Path::new(folder).join(format!("{name}.svg")), page)?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let folder = std::env::args().nth(1);
    let folder = folder.as_deref();
    let (world, drawn, load) = pillow();
    let shown = [0, 18, 24, 100, 122, 180];
    let taken = Some((120, load));
    film(
        &mut out,
        ("pillow", folder),
        (world, drawn),
        (&shown, taken),
    )?;
    let shown = [0, 14, 24, 40, 70, 240];
    film(&mut out, ("figure", folder), figure(), (&shown, None))
}
