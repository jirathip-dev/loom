#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Cloth, Drops, Flow, Kind, Panel, Part, Piece, PieceId, Quat, Shape, Slice, Soak, Soft, Tap,
    Thing, Vec2, Vec3, Water, Wetness, World,
};

const SIDE: f32 = 360.0;
const WIDE: f32 = 0.034;
const THICK: f32 = 0.005;

struct Scene {
    name: &'static str,
    world: World,
    water: Water,
    drops: Drops,
    wetness: Wetness,
    jug: Option<PieceId>,
    ground: fn(Vec2) -> f32,
    rate: f32,
    middle: Vec3,
    tall: f32,
    shuts: u16,
    shown: [u16; 6],
}

fn block(half: Vec3, at: Vec3) -> Part {
    Part {
        at,
        density: 2500.0,
        ..Part::from(Shape::Block { half })
    }
}

fn cup(high: f32, kind: Kind) -> Piece {
    let out = WIDE + 2.0 * THICK;
    let side = WIDE + THICK;
    let long = Vec3::new(THICK, high * 0.5, out);
    let across = Vec3::new(WIDE, high * 0.5, THICK);
    let up = Vec3::Y * high * 0.5;
    let floor = block(Vec3::new(out, THICK, out), Vec3::NEG_Y * THICK);
    Piece::new(
        kind,
        [
            floor,
            block(long, up + Vec3::X * side),
            block(long, up - Vec3::X * side),
            block(across, up + Vec3::Z * side),
            block(across, up - Vec3::Z * side),
        ],
    )
}

fn table() -> Scene {
    let mut world = World::default();
    let foot = Vec3::Y * 2.0 * THICK;
    world.add(cup(0.06, Kind::Free).placed(foot, Quat::IDENTITY));
    let light = Part {
        density: 250.0,
        ..Part::from(Shape::Ball { radius: 0.013 })
    };
    let ball = Piece::new(Kind::Free, [light]);
    world.add(ball.placed(foot + Vec3::Y * 0.014, Quat::IDENTITY));
    let at = Vec3::new(-0.07, 0.11, 0.0);
    let jug = world.add(cup(0.08, Kind::Moved).placed(at, Quat::IDENTITY));
    let mut water = Water::live();
    let mut wetness = Wetness::live();
    wetness.other = Soak::hard();
    let form = block(Vec3::new(WIDE, 0.019, WIDE), at + Vec3::Y * 0.019);
    water.fill(form, Vec3::ZERO, &world, &|_| 0.0);
    Scene {
        name: "table",
        world,
        water,
        drops: Drops::live(),
        wetness,
        jug: Some(jug),
        ground: |_| 0.0,
        rate: 60.0,
        middle: Vec3::new(-0.03, 0.13, 0.0),
        tall: 0.32,
        shuts: u16::MAX,
        shown: [0, 70, 100, 130, 170, 260],
    }
}

fn leaf() -> Soft {
    let slice = |x: f32, wide: f32| Slice {
        at: Vec3::X * x,
        wide,
        thick: 0.001,
    };
    let slices = [slice(0.0, 0.008), slice(0.05, 0.05), slice(0.12, 0.006)];
    let mut leaf = Soft::bendy(slices, Vec3::Z, 500.0, 5);
    leaf.firmness = 8e7;
    leaf.held(Vec3::ZERO)
}

fn garden() -> Scene {
    let mut world = World::default();
    world.add_soft(leaf().placed(Vec3::new(-0.13, 0.15, 0.0), Quat::from_rotation_z(-0.15)));
    let wood = Part {
        density: 450.0,
        ..Part::from(Shape::Block {
            half: Vec3::new(0.02, 0.008, 0.012),
        })
    };
    let wood = Piece::new(Kind::Free, [wood]);
    world.add(wood.placed(Vec3::new(0.015, 0.012, 0.0), Quat::IDENTITY));
    let corners = [(0.04, -0.03), (0.12, -0.03), (0.12, 0.03), (0.04, 0.03)];
    let corners = corners.map(|(x, z)| Vec3::new(x, 0.03 + (x - 0.04) * 0.6, z));
    let of = Cloth {
        grain: 0.012,
        ..Cloth::default()
    };
    let cloth = corners.iter().skip(1).take(2).copied();
    let cloth = cloth.fold(Soft::cloth([Panel::Four(corners)], of), Soft::held);
    world.add_soft(cloth);
    let mut water = Water::new(0.004);
    let from = Vec3::new(-0.08, 0.25, 0.0);
    water.taps.push(Tap::new(from, 0.007, Vec3::NEG_Y * 0.7));
    Scene {
        name: "garden",
        world,
        water,
        drops: Drops::default(),
        wetness: Wetness::default(),
        jug: None,
        ground: |at| (at.length_squared() * 3.0).min(0.06),
        rate: 24.0,
        middle: Vec3::new(0.0, 0.12, 0.0),
        tall: 0.32,
        shuts: 30,
        shown: [2, 6, 12, 24, 36, 72],
    }
}

fn shade([red, green, blue]: [f32; 3], out: Vec3) -> String {
    let light = Vec3::new(-0.4, 0.75, 0.55).normalize();
    let lit = 0.5 + 0.5 * out.dot(light).max(0.0);
    let [red, green, blue] = [red, green, blue].map(|own| own * lit * 100.0);
    format!("rgb({red:.0}%,{green:.0}%,{blue:.0}%)")
}

impl Scene {
    fn step(&mut self, number: u16) {
        let dt = 1.0 / self.rate;
        if let Some(jug) = self.jug {
            let share = (f32::from(number) * dt / 2.0).min(1.0);
            let turn = Quat::from_rotation_z(-1.9 * share);
            let at = Vec3::new(-0.07, 0.11, 0.0);
            let lip = Vec3::new(WIDE, 0.08, 0.0);
            let at = at + (lip - turn * lip) * share;
            self.world.carry(jug, at, turn, dt);
        }
        if number == self.shuts {
            self.water.taps.clear();
        }
        self.world.step(dt, &self.ground);
        self.water.step(dt, &mut self.world, &self.ground);
        self.drops.step(dt, &self.world, &self.ground);
        self.wetness
            .step(dt, &mut self.drops, &self.world, &self.ground);
        self.water.mix(&mut self.drops);
        self.wetness.dip(&mut self.water, &self.world, &self.ground);
    }

    fn page(&self, at: Vec3, corner: Vec2) -> (f32, f32) {
        let off = (at - self.middle) * SIDE / self.tall;
        (corner.x + SIDE * 0.5 + off.x, corner.y + SIDE * 0.5 - off.y)
    }

    fn things(&self, corner: Vec2) -> Vec<(f32, String)> {
        let mut all = Vec::new();
        for (_, piece) in self.world.pieces() {
            let place = piece.matrix();
            let clear = if piece.kind == Kind::Moved || piece.mass() > 0.1 {
                0.12
            } else {
                1.0
            };
            for outline in piece.outlines() {
                let stroke = (outline.round * 2.0 * SIDE / self.tall).max(0.5);
                for face in &outline.triangles {
                    let ends = face.map(|at| {
                        let at = usize::try_from(at).ok();
                        at.and_then(|at| outline.points.get(at)).copied()
                    });
                    let [Some(a), Some(b), Some(c)] = ends else {
                        continue;
                    };
                    let [a, b, c] = [a, b, c].map(|at| place.transform_point3(at));
                    let out = (b - a).cross(c - a).normalize_or_zero();
                    let fill = shade([0.72, 0.55, 0.38], out);
                    let [(a, b), (c, d), (e, f)] = [a, b, c].map(|at| self.page(at, corner));
                    let near = piece.centre().z;
                    all.push((near, format!(
                        "<path d='M{a:.1} {b:.1}L{c:.1} {d:.1}L{e:.1} {f:.1}Z' fill='{fill}' stroke='{fill}' stroke-width='{stroke:.1}' stroke-linejoin='round' stroke-linecap='round' opacity='{clear}'/>"
                    )));
                }
            }
        }
        for (id, soft) in self.world.softs() {
            let wet = self.wetness.stains();
            let wet = !wet.on(Some(Thing::Soft(id))).is_empty();
            let colour = if wet {
                [0.2, 0.5, 0.25]
            } else {
                [0.35, 0.7, 0.35]
            };
            for (at, out) in soft.skin() {
                let (x, y) = self.page(at, corner);
                let fill = shade(colour, out);
                let own = format!("<circle cx='{x:.1}' cy='{y:.1}' r='2.5' fill='{fill}'/>");
                all.push((at.z, own));
            }
        }
        all
    }

    fn picture(&self, svg: &mut String, flow: &Flow, corner: Vec2) {
        let _ = write!(
            svg,
            "<svg x='{0}' y='{1}' width='{SIDE}' height='{SIDE}' viewBox='{0} {1} {SIDE} {SIDE}'>",
            corner.x, corner.y
        );
        let mut all = self.things(corner);
        let skin = &flow.skin;
        for face in &skin.faces {
            let ends = face.map(|at| {
                let at = usize::try_from(at).ok();
                at.and_then(|at| Some((*skin.places.get(at)?, *skin.outs.get(at)?)))
            });
            let [Some((a, one)), Some((b, two)), Some((c, three))] = ends else {
                continue;
            };
            let out = (one + two + three).normalize_or_zero();
            if out.z < 0.0 {
                continue;
            }
            let near = (a.z + b.z + c.z) / 3.0;
            let fill = shade([0.45, 0.68, 0.95], out);
            let [(a, b), (c, d), (e, f)] = [a, b, c].map(|at| self.page(at, corner));
            all.push((near, format!(
                "<path d='M{a:.1} {b:.1}L{c:.1} {d:.1}L{e:.1} {f:.1}Z' fill='{fill}' stroke='{fill}' stroke-width='0.4' opacity='0.8'/>"
            )));
        }
        for bead in self.drops.beads() {
            let (x, y) = self.page(bead.at, corner);
            let size = (bead.radius * SIDE / self.tall).max(0.5);
            let own = format!("<circle cx='{x:.1}' cy='{y:.1}' r='{size:.1}' fill='#7fa9d6'/>");
            all.push((bead.at.z, own));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.iter().for_each(|(_, own)| svg.push_str(own));
        let mut line = String::new();
        for at in 0..=60_u8 {
            let x = (f32::from(at) / 60.0 - 0.5) * self.tall + self.middle.x;
            let (x, y) = self.page(Vec3::new(x, (self.ground)(Vec2::new(x, 0.0)), 0.0), corner);
            let _ = write!(line, "L{x:.1} {y:.1}");
        }
        let [low, right] = [corner.y + SIDE, corner.x + SIDE];
        let _ = write!(
            svg,
            "<path d='M{} {low}{line}L{right} {low}Z' fill='#c9bfae' opacity='0.85'/></svg>",
            corner.x
        );
    }

    fn film(&mut self, out: &mut impl Write, folder: Option<&Path>) -> io::Result<()> {
        writeln!(out, "{}", self.name)?;
        let mut svg = String::new();
        let mut places = [0.0, 1.0]
            .into_iter()
            .flat_map(|y| [0.0, 1.0, 2.0].map(|x| Vec2::new(x, y) * SIDE));
        let mut splashes = 0;
        for number in 0..=self.shown.into_iter().fold(0, u16::max) {
            self.step(number);
            splashes += self.water.splashes().len();
            let mut flow = self.water.frame();
            if let Some(folder) = folder {
                let file = folder.join(format!("{}-{number:04}.json", self.name));
                std::fs::write(&file, serde_json::to_vec(&flow)?)?;
                flow = serde_json::from_slice(&std::fs::read(&file)?)?;
            }
            if !self.shown.contains(&number) {
                continue;
            }
            let Some(corner) = places.next() else {
                break;
            };
            writeln!(
                out,
                "  frame {number:3}: {:.1} ml of water with {} triangles round it, {splashes} splashes so far, {} drops, {:.2} ml soaked in",
                self.water.volume() * 1e6,
                flow.skin.faces.len(),
                self.drops.beads().count(),
                self.wetness.volume() * 1e6,
            )?;
            self.picture(&mut svg, &flow, corner);
        }
        if let Some(folder) = folder {
            let size = format!("width='{}' height='{}'", SIDE * 3.0, SIDE * 2.0);
            let back = "<rect width='100%' height='100%' fill='#f4f1ea'/>";
            let page = format!("<svg xmlns='http://www.w3.org/2000/svg' {size}>{back}{svg}</svg>");
            std::fs::write(folder.join(format!("{}.svg", self.name)), page)?;
        }
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let folder = std::env::args().nth(1);
    let mut out = io::stdout().lock();
    for mut scene in [table(), garden()] {
        scene.film(&mut out, folder.as_ref().map(Path::new))?;
    }
    Ok(())
}
