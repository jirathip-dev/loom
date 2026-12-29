#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Bead, Drops, Frame, Kind, Mat4, Part, Piece, Quat, Rain, Shape, Vec2, Vec3, World,
};

const RATE: u16 = 24;
const SIDE: f32 = 360.0;

struct Scene {
    name: &'static str,
    world: World,
    drops: Drops,
    middle: Vec3,
    tall: f32,
    shown: [u16; 6],
}

fn part(shape: Shape, at: Vec3, lean: f32) -> Part {
    Part {
        at,
        turn: Quat::from_rotation_z(lean),
        ..Part::from(shape)
    }
}

fn nose() -> Scene {
    let mut world = World::default();
    let head = part(Shape::Ball { radius: 0.05 }, Vec3::ZERO, 0.0);
    let snout = Shape::Capsule {
        half: 0.012,
        radius: 0.009,
    };
    let snout = part(snout, Vec3::new(0.055, 0.0, 0.0), 1.2);
    let still = Piece::new(Kind::Fixed, [head, snout]);
    world.add(still.placed(Vec3::Y * 0.12, Quat::IDENTITY));
    let mut drops = Drops::default();
    drops.add(Vec3::new(0.062, 0.21, 0.0), 0.0019, Vec3::ZERO);
    let from = Vec3::new(0.062, 0.21, 0.0);
    drops
        .rain
        .push(Rain::new(from, Vec2::splat(0.002), 1.5, [0.0012, 0.0018]));
    Scene {
        name: "nose",
        world,
        drops,
        middle: Vec3::new(0.02, 0.1, 0.0),
        tall: 0.24,
        shown: [2, 5, 24, 60, 90, 118],
    }
}

fn roof() -> Scene {
    let mut world = World::default();
    let board = Shape::Block {
        half: Vec3::new(0.26, 0.01, 0.2),
    };
    let halves =
        [1.0, -1.0].map(|side: f32| part(board, Vec3::new(side * 0.22, 0.0, 0.0), side * -0.5));
    let roof = Piece::new(Kind::Fixed, halves);
    world.add(roof.placed(Vec3::Y * 0.55, Quat::IDENTITY));
    let half = Vec3::new(0.1, 0.12, 0.1);
    let crate_ = Piece::new(Kind::Free, [Shape::Block { half }]);
    world.add(crate_.placed(Vec3::new(-0.52, half.y, 0.0), Quat::IDENTITY));
    let drum = Shape::Drum {
        half: 0.09,
        radius: 0.07,
    };
    let drum = Piece::new(Kind::Free, [drum]);
    world.add(drum.placed(Vec3::new(0.5, 0.09, 0.0), Quat::IDENTITY));
    let mut drops = Drops::live();
    let mut rain = Rain::new(Vec3::Y * 1.4, Vec2::new(0.8, 0.2), 500.0, [0.0008, 0.002]);
    rain.velocity = Vec3::NEG_Y * 7.0;
    drops.rain.push(rain);
    drops.wind = Vec3::X * 0.8;
    Scene {
        name: "roof",
        world,
        drops,
        middle: Vec3::new(0.0, 0.42, 0.0),
        tall: 1.1,
        shown: [2, 6, 12, 48, 120, 239],
    }
}

fn dot(svg: &mut String, at: (f32, f32), look: [f32; 3], fill: &str) {
    let [wide, high, turn] = look;
    let (x, y) = at;
    let _ = write!(
        svg,
        "<ellipse rx='{wide:.2}' ry='{high:.2}' fill='{fill}' transform='translate({x:.2} {y:.2}) rotate({turn:.1})'/>"
    );
}

impl Scene {
    fn page(&self, at: Vec3, left: f32) -> (f32, f32) {
        let off = (at - self.middle) * SIDE / self.tall;
        (left + SIDE * 0.5 + off.x, SIDE * 0.5 - off.y)
    }

    fn still(&self, svg: &mut String, left: f32) {
        let scale = SIDE / self.tall;
        let (_, floor) = self.page(Vec3::ZERO, left);
        let _ = write!(
            svg,
            "<rect x='{left}' y='{floor:.1}' width='{SIDE}' height='{SIDE}' fill='#c9bfae'/>"
        );
        for (_, piece) in self.world.pieces() {
            for outline in piece.outlines() {
                let place: Mat4 = piece.matrix();
                let points = outline.points.iter().map(|at| place.transform_point3(*at));
                let points: Vec<(f32, f32)> = points.map(|at| self.page(at, left)).collect();
                let thick = outline.round * 2.0 * scale + 0.5;
                for face in &outline.triangles {
                    let corner = |at: &u32| usize::try_from(*at).ok().and_then(|at| points.get(at));
                    let _ = write!(
                        svg,
                        "<path fill='#a5654b' stroke='#a5654b' stroke-linejoin='round' stroke-linecap='round' stroke-width='{thick:.1}' d='M"
                    );
                    for (x, y) in face.iter().filter_map(corner) {
                        let _ = write!(svg, "{x:.1} {y:.1} ");
                    }
                    svg.push_str("Z'/>");
                }
            }
        }
    }

    fn wet(&self, svg: &mut String, frame: &Frame, left: f32) {
        let scale = SIDE / self.tall;
        let least = |size: f32| (size * scale).max(0.6);
        for Bead {
            at,
            normal,
            wide,
            high,
            ..
        } in &frame.beads
        {
            let up = normal.unwrap_or(Vec3::Y);
            let turn = Vec2::new(up.x, up.y).angle_to(Vec2::Y).to_degrees();
            let look = [least(*wide), least(*high), turn];
            dot(svg, self.page(*at, left), look, "#2f74c0");
        }
        for landing in &frame.landings {
            let look = [least(landing.wide), 1.0, 0.0];
            dot(svg, self.page(landing.at, left), look, "#ffffff");
        }
    }

    fn film(&mut self, out: &mut impl Write, folder: Option<&Path>) -> io::Result<()> {
        writeln!(out, "{}", self.name)?;
        let mut svg = String::new();
        let mut left = 0.0;
        let (mut landed, mut burst) = (0_usize, 0_usize);
        for number in 0..=self.shown.into_iter().fold(0, u16::max) {
            let dt = 1.0 / f32::from(RATE);
            self.world.step(dt, &|_| 0.0);
            self.drops.step(dt, &self.world, &|_| 0.0);
            let mut frame = self.drops.frame();
            if let Some(folder) = folder {
                let file = folder.join(format!("{}-{number:04}.json", self.name));
                std::fs::write(&file, serde_json::to_vec(&frame)?)?;
                frame = serde_json::from_slice(&std::fs::read(&file)?)?;
            }
            landed += frame.landings.len();
            burst += frame.landings.iter().filter(|own| own.burst > 0.0).count();
            if !self.shown.contains(&number) {
                continue;
            }
            let count = |of: &dyn Fn(&&Bead) -> bool| frame.beads.iter().filter(of).count();
            writeln!(
                out,
                "  frame {number:3}: {} fall, {} lie, {} of them hang, {} run; {landed} have landed and {burst} of them burst",
                count(&|bead| bead.normal.is_none()),
                count(&|bead| bead.normal.is_some()),
                count(&|bead| bead.normal.is_some_and(|up| up.y < -0.2)),
                count(&|bead| bead.normal.is_some() && bead.velocity.length() > 0.001),
            )?;
            self.still(&mut svg, left);
            self.wet(&mut svg, &frame, left);
            left += SIDE;
        }
        if let Some(folder) = folder {
            let page = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='{left}' height='{SIDE}'><rect width='100%' height='100%' fill='#f4f1ea'/>{svg}</svg>"
            );
            std::fs::write(folder.join(self.name).with_extension("svg"), page)?;
        }
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let folder = std::env::args().nth(1);
    let folder = folder.as_deref().map(Path::new);
    for mut scene in [nose(), roof()] {
        scene.film(&mut io::stdout().lock(), folder)?;
    }
    Ok(())
}
