#![forbid(unsafe_code)]

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Bead, Bound, Cloth, Drops, Frame, Kind, Mat4, Panel, Part, Piece, PieceId, Quat, Rain, Shape,
    Slice, Soft, SoftId, Vec2, Vec3, World,
};

const RATE: u16 = 24;
const SIDE: f32 = 360.0;

struct Drawn {
    id: SoftId,
    faces: Vec<[Bound; 3]>,
    round: f32,
    fill: &'static str,
}

#[derive(Default)]
struct Going {
    softs: Vec<Drawn>,
    boards: Vec<PieceId>,
}

type Moves = fn(&mut World, &Going, f32);

struct Scene {
    name: &'static str,
    world: World,
    going: Going,
    moves: Moves,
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
        going: Going::default(),
        moves: |_, _, _| {},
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
        going: Going::default(),
        moves: |_, _, _| {},
        drops,
        middle: Vec3::new(0.0, 0.42, 0.0),
        tall: 1.1,
        shown: [2, 6, 12, 48, 120, 239],
    }
}

fn stuffed(world: &mut World, part: Part, fill: &'static str) -> Drawn {
    let soft = Soft::stuffed([part], 0.03);
    let hard = Piece::new(Kind::Fixed, [part]);
    let mut faces = Vec::new();
    let mut round = 0.0;
    for outline in hard.outlines() {
        let points: Vec<Bound> = outline.points.iter().map(|at| soft.bind(*at)).collect();
        let corner = |at: u32| usize::try_from(at).ok().and_then(|at| points.get(at));
        let each = outline.triangles.iter().filter_map(|face| {
            let [a, b, c] = face.map(corner);
            Some([*a?, *b?, *c?])
        });
        faces.extend(each);
        round = outline.round;
    }
    Drawn {
        id: world.add_soft(soft),
        faces,
        round,
        fill,
    }
}

fn blade(world: &mut World, slices: [Slice; 3], firmness: f32, fill: &'static str) -> Drawn {
    let [first, ..] = slices;
    let mut soft = Soft::bendy(slices, Vec3::Z, 300.0, 6).held(first.at);
    soft.firmness = firmness;
    let row =
        |slice: Slice| [-0.5, 0.5].map(|side| soft.bind(slice.at + Vec3::Z * side * slice.wide));
    let rows = slices.map(row);
    let pairs = rows.iter().zip(rows.iter().skip(1));
    let faces = pairs.flat_map(|([a, b], [c, d])| [[*a, *b, *c], [*b, *c, *d]]);
    let faces = faces.collect();
    Drawn {
        id: world.add_soft(soft),
        faces,
        round: first.thick * 0.5,
        fill,
    }
}

fn shakes(world: &mut World, going: &Going, secs: f32) {
    let lean = if (2.5..3.5).contains(&secs) {
        ((secs - 2.5) * 2.0 * TAU).sin() * 0.5
    } else {
        0.0
    };
    let turn = Quat::from_rotation_z(lean);
    let pose = |own: Vec3| Vec3::Y * 0.14 + turn * own;
    for (at, drawn) in going.softs.iter().enumerate() {
        let gives = if at == 0 { 0.0 } else { 0.05 };
        world.lead(drawn.id, &pose, gives);
    }
}

fn head() -> Scene {
    let mut world = World::default();
    let ball = Part {
        density: 60.0,
        ..part(Shape::Ball { radius: 0.06 }, Vec3::ZERO, 0.0)
    };
    let mut softs = vec![stuffed(&mut world, ball, "#b98a5e")];
    for side in [-1.0, 1.0] {
        let at = |along: f32, wide: f32| Slice {
            at: Vec3::new(side * (0.045 + along), 0.04 + along * 0.6, 0.0),
            wide,
            thick: 0.004,
        };
        let ear = [at(0.0, 0.03), at(0.03, 0.04), at(0.06, 0.02)];
        softs.push(blade(&mut world, ear, 3e6, "#8a6242"));
    }
    let mut drops = Drops::default();
    let mut rain = Rain::new(
        Vec3::Y * 0.8,
        Vec2::new(0.15, 0.06),
        150.0,
        [0.0006, 0.0016],
    );
    rain.velocity = Vec3::NEG_Y * 5.0;
    drops.rain.push(rain);
    Scene {
        name: "head",
        world,
        going: Going {
            softs,
            boards: Vec::new(),
        },
        moves: shakes,
        drops,
        middle: Vec3::new(0.0, 0.14, 0.0),
        tall: 0.36,
        shown: [6, 40, 59, 63, 69, 119],
    }
}

fn swings(world: &mut World, going: &Going, secs: f32) {
    let turn = Quat::from_rotation_z((secs * 2.0).sin() * 0.35);
    for board in &going.boards {
        world.carry(
            *board,
            Vec3::new(0.38, 0.4, 0.0),
            turn,
            1.0 / f32::from(RATE),
        );
    }
}

fn awning() -> Scene {
    let mut world = World::default();
    let corners = [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.2, z * -0.12, z * 0.3 - 0.15));
    let of = Cloth {
        grain: 0.04,
        ..Cloth::default()
    };
    let cloth = corners
        .into_iter()
        .fold(Soft::cloth([Panel::Four(corners)], of), Soft::held);
    let places = cloth.places().to_vec();
    let corner = |at: u32| usize::try_from(at).ok().and_then(|at| places.get(at));
    let faces = cloth.faces().iter().filter_map(|face| {
        let [a, b, c] = face.map(corner);
        Some([*a?, *b?, *c?].map(|at| cloth.bind(at)))
    });
    let faces = faces.collect();
    let id = world.add_soft(cloth.placed(Vec3::new(-0.2, 0.6, 0.0), Quat::IDENTITY));
    let mut softs = vec![Drawn {
        id,
        faces,
        round: 0.001,
        fill: "#c25b4a",
    }];
    for number in 0..5_u8 {
        let x = f32::from(number) * 0.1 - 0.44;
        let at = |along: f32, wide: f32| Slice {
            at: Vec3::new(x + along * along * 4.0, along * 1.6, 0.0),
            wide,
            thick: 0.001,
        };
        let leaf = [at(0.0, 0.01), at(0.06, 0.03), at(0.12, 0.004)];
        softs.push(blade(&mut world, leaf, 3e8, "#5d8a4a"));
    }
    let half = Vec3::new(0.14, 0.01, 0.12);
    let board = Piece::new(Kind::Moved, [Shape::Block { half }]);
    let board = world.add(board.placed(Vec3::new(0.38, 0.4, 0.0), Quat::IDENTITY));
    let mut drops = Drops::live();
    let mut rain = Rain::new(Vec3::Y * 1.4, Vec2::new(0.6, 0.2), 500.0, [0.0008, 0.002]);
    rain.velocity = Vec3::NEG_Y * 7.0;
    drops.rain.push(rain);
    Scene {
        name: "awning",
        world,
        going: Going {
            softs,
            boards: vec![board],
        },
        moves: swings,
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

fn facet(svg: &mut String, corners: impl Iterator<Item = (f32, f32)>, thick: f32, fill: &str) {
    let _ = write!(
        svg,
        "<path fill='{fill}' stroke='{fill}' stroke-linejoin='round' stroke-linecap='round' stroke-width='{thick:.1}' d='M"
    );
    for (x, y) in corners {
        let _ = write!(svg, "{x:.1} {y:.1} ");
    }
    svg.push_str("Z'/>");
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
                    let corners = face.iter().filter_map(corner).copied();
                    facet(svg, corners, thick, "#a5654b");
                }
            }
        }
        for drawn in &self.going.softs {
            let Some(soft) = self.world.soft(drawn.id) else {
                continue;
            };
            let thick = drawn.round * 2.0 * scale + 0.5;
            for face in &drawn.faces {
                let corners = face.iter().map(|on| self.page(soft.at(on), left));
                facet(svg, corners, thick, drawn.fill);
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
            (self.moves)(&mut self.world, &self.going, f32::from(number) * dt);
            self.world.step(dt, &|_| 0.0);
            self.drops.step(dt, &self.world, &|_| 0.0);
            self.drops.push(&mut self.world);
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
    for mut scene in [nose(), roof(), head(), awning()] {
        scene.film(&mut io::stdout().lock(), folder)?;
    }
    Ok(())
}
