#![forbid(unsafe_code)]

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Bound, Kind, Part, Piece, PieceId, Quat, Shape, Slice, Soft, SoftId, Vec3, World,
};

const TICK: f32 = 1.0 / 60.0;
const WIDE: f32 = 300.0;
const HIGH: f32 = 300.0;
const ACROSS: [f32; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0];

struct Drawn {
    id: SoftId,
    rows: Vec<Vec<Bound>>,
    hue: u16,
}

struct Scene {
    name: &'static str,
    world: World,
    drawn: Vec<Drawn>,
    ball: PieceId,
    radius: f32,
    scale: f32,
    shown: &'static [u16],
    moves: fn(&mut World, &[Drawn], PieceId, f32),
}

fn sheet(soft: &Soft, slices: &[Slice], across: Vec3, cuts: &[f32]) -> Vec<Vec<Bound>> {
    let fine = slices
        .iter()
        .zip(slices.iter().skip(1))
        .flat_map(|(one, next)| {
            [0.0, 0.25, 0.5, 0.75, 1.0].map(|share| {
                let wide = one.wide + (next.wide - one.wide) * share;
                (one.at.lerp(next.at, share), wide)
            })
        });
    let row = |(at, wide): (Vec3, f32)| {
        let each = cuts.iter().map(|cut| at + across * (cut * wide * 0.5));
        each.map(|at| soft.bind(at)).collect()
    };
    fine.map(row).collect()
}

fn round(kind: Kind, radius: f32, density: f32, at: Vec3) -> Piece {
    let ball = Part {
        density,
        ..Part::from(Shape::Ball { radius })
    };
    Piece::new(kind, [ball]).placed(at, Quat::IDENTITY)
}

fn head(secs: f32) -> (Vec3, Quat) {
    let shakes = if secs < 1.0 {
        (secs * TAU * 1.5).sin() * 0.7
    } else {
        0.0
    };
    let nods = if (1.0..1.5).contains(&secs) {
        ((secs - 1.0) * TAU).sin() * 0.6
    } else {
        0.0
    };
    let turn = Quat::from_rotation_y(shakes) * Quat::from_rotation_x(nods);
    (Vec3::Y * 0.45, turn)
}

fn ears() -> Scene {
    let mut world = World::default();
    let (at, _) = head(0.0);
    let ball = world.add(round(Kind::Moved, 0.13, 500.0, at));
    let drawn = [-1.0_f32, 1.0].map(|side| {
        let ear = [
            (0.1, 0.09, 0.04, 0.014),
            (0.145, 0.1, 0.06, 0.013),
            (0.18, 0.07, 0.08, 0.012),
            (0.2, 0.0, 0.08, 0.01),
            (0.205, -0.12, 0.03, 0.008),
        ];
        let ear = ear.map(|(x, y, wide, thick)| Slice {
            at: Vec3::new(x * side, y, 0.0),
            wide,
            thick,
        });
        let mut soft = Soft::bendy(ear, Vec3::Z, 100.0, 10);
        soft.firmness = 3e5;
        let [root, ..] = ear;
        let rows = sheet(&soft, &ear, Vec3::Z, &ACROSS);
        let id = world.add_soft(soft.held(root.at).placed(at, Quat::IDENTITY));
        Drawn { id, rows, hue: 25 }
    });
    Scene {
        name: "ears",
        world,
        drawn: drawn.into(),
        ball,
        radius: 0.13,
        scale: 420.0,
        shown: &[0, 10, 20, 30, 40, 70, 82, 150],
        moves: |world, ears, ball, secs| {
            let (at, turn) = head(secs);
            world.carry(ball, at, turn, TICK);
            for ear in ears {
                world.lead(ear.id, &|own| at + turn * own, 0.12);
            }
        },
    }
}

fn meadow() -> Scene {
    let mut world = World::default();
    let mut drawn = Vec::new();
    for i in 0..360_u16 {
        let [x, z] = [i % 24, i / 24].map(f32::from);
        let turn = f32::from(i * 37 % 101) * 0.6;
        let long = 0.16 + f32::from(i * 53 % 89) * 0.0014;
        let blade = [(0.0, 0.006, 6e-4), (0.5, 0.005, 5e-4), (1.0, 0.001, 2e-4)];
        let blade = blade.map(|(share, wide, thick)| Slice {
            at: Vec3::new(0.0, long * share, long * 0.25 * share * share),
            wide,
            thick,
        });
        let mut soft = Soft::bendy(blade, Vec3::X, 700.0, 6);
        (soft.firmness, soft.rough) = (1.5e9, true);
        let rows = sheet(&soft, &blade, Vec3::X, &[-1.0, 1.0]);
        let aside = Vec3::new(turn.sin(), 0.0, turn.cos()) * 0.016;
        let at = Vec3::new(x * 0.04 - 0.45, 0.0, z * 0.04 - 0.3) + aside;
        let id = world.add_soft(
            soft.held(Vec3::ZERO)
                .placed(at, Quat::from_rotation_y(turn)),
        );
        drawn.push(Drawn { id, rows, hue: 95 });
    }
    let mut ball = round(Kind::Free, 0.07, 900.0, Vec3::new(-0.7, 0.07, 0.05));
    ball.velocity = Vec3::X * 1.8;
    Scene {
        name: "meadow",
        ball: world.add(ball),
        world,
        drawn,
        radius: 0.07,
        scale: 260.0,
        shown: &[0, 12, 24, 36, 48, 75, 180, 400],
        moves: |world, blades, _, secs| {
            let gust = if secs < 3.0 {
                1.0 + (secs * 4.0).sin()
            } else {
                0.0
            };
            for blade in blades {
                let wind = |at: Vec3| Vec3::X * gust * (1.5 + (at.x * 6.0 - secs * 5.0).sin());
                world.blow(blade.id, &wind);
            }
        },
    }
}

fn draw(svg: &mut String, scene: &Scene, left: f32) {
    let look = Quat::from_rotation_x(0.35) * Quat::from_rotation_y(-0.3);
    let flat = |at: Vec3| {
        (
            left + WIDE * 0.5 + at.x * scene.scale,
            HIGH - 50.0 - at.y * scene.scale,
        )
    };
    let mut marks: Vec<(f32, String)> = Vec::new();
    for Drawn { id, rows, hue } in &scene.drawn {
        let Some(soft) = scene.world.soft(*id) else {
            continue;
        };
        for (low, high) in rows.iter().zip(rows.iter().skip(1)) {
            let low = low.iter().zip(low.iter().skip(1));
            for (low, high) in low.zip(high.iter().zip(high.iter().skip(1))) {
                let all = [low.0, low.1, high.1, high.0].map(|on| look * soft.at(on));
                let [a, b, c, d] = all;
                let out = (c - a).cross(d - b).normalize_or_zero();
                let light = 30.0 + 40.0 * out.dot(Vec3::new(0.4, 0.8, 0.45)).abs();
                let mut mark = String::from("<polygon points='");
                for (x, y) in all.map(flat) {
                    mark += &format!("{x:.1},{y:.1} ");
                }
                mark += &format!("' fill='hsl({hue},45%,{light:.0}%)'/>");
                marks.push((all.iter().map(|at| at.z).sum::<f32>() * 0.25, mark));
            }
        }
    }
    if let Some(ball) = scene.world.piece(scene.ball) {
        let at = look * ball.centre();
        let ((x, y), size) = (flat(at), scene.radius * scene.scale);
        let mark =
            format!("<circle cx='{x:.1}' cy='{y:.1}' r='{size:.1}' fill='hsl(210,35%,60%)'/>");
        marks.push((at.z, mark));
    }
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    svg.extend(marks.into_iter().map(|(_, mark)| mark));
}

fn film(out: &mut impl Write, folder: Option<&str>, mut scene: Scene) -> io::Result<()> {
    writeln!(out, "{}", scene.name)?;
    let mut svg = String::new();
    let mut left = 0.0;
    let tips = |scene: &Scene| -> Vec<Vec3> {
        let each = scene.drawn.iter();
        let tip = each.map(|own| Some(scene.world.soft(own.id)?.at(own.rows.last()?.first()?)));
        tip.map(Option::unwrap_or_default).collect()
    };
    let start = tips(&scene);
    for tick in 0..=scene.shown.last().copied().unwrap_or(0) {
        (scene.moves)(
            &mut scene.world,
            &scene.drawn,
            scene.ball,
            f32::from(tick) * TICK,
        );
        scene.world.step(TICK, &|_| 0.0);
        if scene.shown.contains(&tick) {
            let all = scene.world.softs();
            let up = all.filter(|(_, soft)| !soft.asleep()).count();
            let of = scene.drawn.len();
            let far = tips(&scene).into_iter().zip(&start);
            let far = far.map(|(at, from)| at.distance(*from)).fold(0.0, f32::max);
            writeln!(
                out,
                "  tick {tick:3}: a tip is {:.0} mm from where it began, {up} of {of} awake",
                far * 1e3
            )?;
            draw(&mut svg, &scene, left);
            left += WIDE;
        }
    }
    if let Some(folder) = folder {
        let mut page = String::new();
        write!(
            page,
            "<svg xmlns='http://www.w3.org/2000/svg' width='{left}' height='{HIGH}'><rect width='100%' height='100%' fill='#f4f1ea'/>{svg}</svg>"
        )
        .map_err(io::Error::other)?;
        std::fs::write(Path::new(folder).join(format!("{}.svg", scene.name)), page)?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let folder = std::env::args().nth(1);
    film(&mut out, folder.as_deref(), ears())?;
    film(&mut out, folder.as_deref(), meadow())
}
