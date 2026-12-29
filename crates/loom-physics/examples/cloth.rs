#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::Path;

use loom_physics::{Cloth, Kind, Part, Piece, PieceId, Quat, Shape, Soft, SoftId, Vec3, World};

const TICK: f32 = 1.0 / 60.0;
const WIDE: f32 = 300.0;
const HIGH: f32 = 300.0;

struct Scene {
    name: &'static str,
    world: World,
    cloth: SoftId,
    rest: Vec<Vec3>,
    hard: Vec<(PieceId, Vec<Shape>)>,
    scale: f32,
    shown: &'static [u16],
    moves: fn(&mut World, SoftId, PieceId, f32),
}

fn walk(secs: f32) -> (Vec3, Quat) {
    let along = if secs < 3.0 { secs * 0.5 } else { 1.5 };
    let turn = (secs - 1.5).clamp(0.0, 0.8) * 3.0;
    (Vec3::X * (along - 0.75), Quat::from_rotation_y(1.57 + turn))
}

fn cape() -> Scene {
    let mut world = World::default();
    let body = [
        Part::from(Shape::Capsule {
            half: 0.28,
            radius: 0.13,
        }),
        Part {
            at: Vec3::Y * 0.52,
            ..Part::from(Shape::Ball { radius: 0.12 })
        },
    ];
    let (at, turn) = walk(0.0);
    let shapes = body.map(|part| part.shape).to_vec();
    let body = world.add(Piece::new(Kind::Moved, body).placed(at + Vec3::Y * 0.45, turn));
    let neck = [-0.1_f32, 0.0, 0.1].map(|x| Vec3::new(x, 0.77, -0.15));
    let hem = [-0.26_f32, 0.0, 0.26].map(|x| Vec3::new(x, 0.12, -0.24));
    let halves = [[0, 1], [1, 2]].map(|[a, b]: [usize; 2]| {
        let of = |row: &[Vec3; 3], at: usize| row.get(at).copied().unwrap_or_default();
        [of(&neck, a), of(&neck, b), of(&hem, b), of(&hem, a)]
    });
    let mut soft = Soft::cloth(
        halves,
        Cloth {
            grain: 0.045,
            weight: 0.25,
            ..Cloth::default()
        },
    );
    let top = soft.places().iter().copied().filter(|at| at.y > 0.769);
    let top: Vec<Vec3> = top.collect();
    top.into_iter().for_each(|at| soft.hold(at));
    let rest = soft.places().to_vec();
    Scene {
        name: "cape",
        cloth: world.add_soft(soft.placed(at, turn)),
        world,
        rest,
        hard: vec![(body, shapes)],
        scale: 260.0,
        shown: &[0, 30, 60, 90, 120, 150, 210, 330],
        moves: |world, cloth, body, secs| {
            let (at, turn) = walk(secs);
            world.carry(body, at + Vec3::Y * 0.45, turn, TICK);
            world.lead(cloth, &|own| at + turn * own, f32::INFINITY);
            let gust = if secs > 3.2 && secs < 4.6 { 5.0 } else { 0.0 };
            world.blow(cloth, &|at| {
                turn * Vec3::Z * gust * (1.0 + (at.y * 9.0).sin() * 0.4)
            });
        },
    }
}

fn blanket() -> Scene {
    let mut world = World::default();
    let mut hard = Vec::new();
    let mut add = |world: &mut World, kind: Kind, shape: Shape, at: Vec3, turn: f32| {
        let piece = Piece::new(kind, [shape]).placed(at, Quat::from_rotation_y(turn));
        hard.push((world.add(piece), vec![shape]));
    };
    let crate_ = Shape::Block {
        half: Vec3::new(0.14, 0.18, 0.14),
    };
    add(
        &mut world,
        Kind::Free,
        crate_,
        Vec3::new(-0.2, 0.18, -0.05),
        0.4,
    );
    let ball = Shape::Ball { radius: 0.1 };
    add(
        &mut world,
        Kind::Free,
        ball,
        Vec3::new(0.16, 0.1, 0.27),
        0.0,
    );
    let filling = Part {
        density: 60.0,
        ..Part::from(Shape::Block {
            half: Vec3::new(0.17, 0.07, 0.13),
        })
    };
    let mut pillow = Soft::stuffed([filling], 0.08);
    pillow.firmness = 8000.0;
    world.add_soft(pillow.placed(Vec3::new(0.22, 0.08, -0.1), Quat::from_rotation_y(-0.3)));
    let corners = [(-0.6, -0.5), (0.6, -0.5), (0.6, 0.5), (-0.6, 0.5)];
    let sheet = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    let soft = Soft::cloth(
        [sheet],
        Cloth {
            thick: 0.003,
            weight: 0.4,
            bend: 2e-4,
            grain: 0.045,
        },
    );
    let rest = soft.places().to_vec();
    Scene {
        name: "blanket",
        cloth: world.add_soft(soft.placed(Vec3::Y * 0.55, Quat::from_rotation_x(0.12))),
        world,
        rest,
        hard,
        scale: 215.0,
        shown: &[0, 12, 18, 24, 36, 60, 120, 400],
        moves: |_, _, _, _| {},
    }
}

struct Page<'a> {
    scene: &'a Scene,
    left: f32,
    look: Quat,
    marks: Vec<(f32, String)>,
}

fn pick(all: &[Vec3], face: [u32; 3]) -> [Vec3; 3] {
    face.map(|at| {
        let at = usize::try_from(at).ok().and_then(|at| all.get(at));
        at.copied().unwrap_or_default()
    })
}

impl Page<'_> {
    fn flat(&self, at: Vec3) -> (f32, f32) {
        let x = self.left + WIDE * 0.5 + at.x * self.scene.scale;
        (x, HIGH - 55.0 - at.y * self.scene.scale)
    }

    fn fill(&mut self, corners: [Vec3; 3], hue: u16, back: bool) {
        let [a, b, c] = corners.map(|at| self.look * at);
        let out = (b - a).cross(c - a).normalize_or_zero();
        let light = 32.0 + 42.0 * out.dot(Vec3::new(0.4, 0.75, 0.5).normalize()).abs();
        let [p, q, r] = [a, b, c].map(|at| {
            let (x, y) = self.flat(at);
            format!("{x:.1},{y:.1}")
        });
        let hue = format!("hsl({hue},45%,{light:.0}%)");
        let deep = if back {
            a.z.min(b.z).min(c.z)
        } else {
            (a.z + b.z + c.z) / 3.0
        };
        let mark = format!(
            "<polygon points='{p} {q} {r}' fill='{hue}' stroke='{hue}' stroke-width='.5'/>"
        );
        self.marks.push((deep, mark));
    }

    fn rod(&mut self, ends: [Vec3; 2], radius: f32) {
        let [from, to] = ends.map(|at| self.look * at);
        let ((x, y), (u, v)) = (self.flat(from), self.flat(to));
        let mark = format!(
            "<line x1='{x:.1}' y1='{y:.1}' x2='{u:.1}' y2='{:.1}' stroke='hsl(210,35%,60%)' stroke-width='{:.1}' stroke-linecap='round'/>",
            v + 0.01,
            radius * 2.0 * self.scene.scale
        );
        self.marks.push((from.z.min(to.z) - 0.01, mark));
    }

    fn hard(&mut self) {
        let scene = self.scene;
        for (id, shapes) in &scene.hard {
            let Some(piece) = scene.world.piece(*id) else {
                continue;
            };
            for (outline, shape) in piece.outlines().zip(shapes) {
                let points = outline.points.iter();
                let points = points.map(|at| piece.matrix().transform_point3(*at));
                let points: Vec<Vec3> = points.collect();
                match shape {
                    Shape::Ball { radius } | Shape::Capsule { radius, .. } => {
                        if let (Some(from), Some(to)) = (points.first(), points.last()) {
                            self.rod([*from, *to], *radius);
                        }
                    }
                    Shape::Block { .. } | Shape::Drum { .. } => {
                        for face in &outline.triangles {
                            self.fill(pick(&points, *face), 210, true);
                        }
                    }
                }
            }
        }
    }

    fn soft(&mut self) {
        for (_, soft) in self.scene.world.softs() {
            for face in soft.faces() {
                self.fill(pick(soft.places(), *face), 8, false);
            }
            for (at, _) in soft.skin().filter(|_| soft.faces().is_empty()) {
                let at = self.look * at;
                let (x, y) = self.flat(at);
                let mark =
                    format!("<circle cx='{x:.1}' cy='{y:.1}' r='7' fill='hsl(45,60%,70%)'/>");
                self.marks.push((at.z - 0.06, mark));
            }
        }
    }
}

fn draw(svg: &mut String, scene: &Scene, left: f32) {
    let mut page = Page {
        scene,
        left,
        look: Quat::from_rotation_x(0.45) * Quat::from_rotation_y(-0.35),
        marks: Vec::new(),
    };
    page.hard();
    page.soft();
    page.marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    svg.extend(page.marks.into_iter().map(|(_, mark)| mark));
}

fn stretch(scene: &Scene) -> f32 {
    let Some(soft) = scene.world.soft(scene.cloth) else {
        return 0.0;
    };
    let long = |all: &[Vec3], a: u32, b: u32| {
        let at = |node: u32| usize::try_from(node).ok().and_then(|at| all.get(at));
        at(a).zip(at(b)).map_or(1.0, |(a, b)| a.distance(*b))
    };
    let sides = soft
        .faces()
        .iter()
        .flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)]);
    let each = sides.map(|(a, b)| long(soft.places(), a, b) / long(&scene.rest, a, b));
    each.fold(0.0, f32::max) - 1.0
}

fn film(out: &mut impl Write, scene: &mut Scene) -> io::Result<String> {
    writeln!(
        out,
        "{}, followed by {} places",
        scene.name,
        scene.rest.len()
    )?;
    let mut svg = String::new();
    let mut left = 0.0;
    let first = scene.hard.first().map(|(id, _)| *id);
    for tick in 0..=scene.shown.last().copied().unwrap_or(0) {
        if let Some(first) = first {
            (scene.moves)(&mut scene.world, scene.cloth, first, f32::from(tick) * TICK);
        }
        scene.world.step(TICK, &|_| 0.0);
        if scene.shown.contains(&tick) {
            let presses = scene.world.presses().iter();
            let presses = presses.filter(|press| press.soft == scene.cloth).count();
            let sleeps = scene.world.soft(scene.cloth).is_some_and(Soft::asleep);
            writeln!(
                out,
                "  tick {tick:3}: stretched by {:.1} % at most, on {presses} things{}",
                stretch(scene) * 100.0,
                if sleeps { ", asleep" } else { "" }
            )?;
            draw(&mut svg, scene, left);
            left += WIDE;
        }
    }
    Ok(format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{left}' height='{HIGH}'><rect width='100%' height='100%' fill='#f4f1ea'/>{svg}</svg>"
    ))
}

fn main() -> io::Result<()> {
    let folder = std::env::args().nth(1);
    for mut scene in [cape(), blanket()] {
        let picture = film(&mut io::stdout().lock(), &mut scene)?;
        if let Some(folder) = &folder {
            let file = Path::new(folder).join(scene.name).with_extension("svg");
            std::fs::write(file, picture)?;
        }
    }
    Ok(())
}
