#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Bound, Cloth, Damp, Drops, Kind, Panel, Part, Piece, Quat, Rain, Shape, Soak, Soft, Stain,
    Stains, Thing, Vec2, Vec3, Wetness, World,
};

const RATE: u16 = 24;
const SIDE: f32 = 360.0;
const SPREAD: f32 = 2.399_963;

type Colour = [f32; 3];

struct Drawn {
    on: Option<Thing>,
    places: Vec<(Vec3, Vec3)>,
    binds: Vec<Bound>,
    colour: Colour,
    rough: f32,
    fibres: Option<f32>,
    size: f32,
}

struct Scene {
    name: &'static str,
    world: World,
    drops: Drops,
    wetness: Wetness,
    drawn: Vec<Drawn>,
    middle: Vec3,
    tall: f32,
    rains: u16,
    shown: [u16; 6],
}

fn round(count: u16) -> impl Iterator<Item = Vec3> {
    (0..count).map(move |at| {
        let up = 1.0 - (f32::from(at) + 0.5) * 2.0 / f32::from(count);
        let flat = (1.0 - up * up).sqrt();
        let way = Vec2::from_angle(f32::from(at) * SPREAD) * flat;
        Vec3::new(way.x, up, way.y)
    })
}

fn rain(from: Vec3, wide: Vec2, rate: f32, sizes: [f32; 2], velocity: Vec3) -> Rain {
    let mut rain = Rain::new(from, wide, rate, sizes);
    rain.velocity = velocity;
    rain
}

fn fur(world: &mut World) -> Drawn {
    let ball = Part {
        density: 60.0,
        ..Part::from(Shape::Ball { radius: 0.06 })
    };
    let head = Soft::stuffed([ball], 0.03);
    let places: Vec<(Vec3, Vec3)> = round(6000).map(|way| (way * 0.06, way)).collect();
    let binds = places.iter().map(|(at, _)| head.bind(*at)).collect();
    let id = world.add_soft(head.placed(Vec3::Y * 0.06, Quat::IDENTITY));
    Drawn {
        on: Some(id.into()),
        places,
        binds,
        colour: [0.76, 0.55, 0.36],
        rough: 0.9,
        fibres: Some(0.007),
        size: 0.0012,
    }
}

fn nose(world: &mut World) -> Drawn {
    let nose = Piece::new(Kind::Fixed, [Shape::Ball { radius: 0.012 }]);
    let nose = world.add(nose.placed(Vec3::new(0.0, 0.07, 0.062), Quat::IDENTITY));
    Drawn {
        on: Some(nose.into()),
        places: round(1500).map(|way| (way * 0.012, way)).collect(),
        binds: Vec::new(),
        colour: [0.22, 0.16, 0.15],
        rough: 0.6,
        fibres: None,
        size: 0.0014,
    }
}

fn head() -> Scene {
    let mut world = World::default();
    let (fur, nose) = (fur(&mut world), nose(&mut world));
    let mut drops = Drops::default();
    let from = Vec3::new(0.0, 0.5, 0.02);
    let sizes = [0.0008, 0.0017];
    let fall = Vec3::NEG_Y * 4.0;
    drops
        .rain
        .push(rain(from, Vec2::splat(0.05), 260.0, sizes, fall));
    let mut wetness = Wetness::default();
    let felt = Soak {
        grain: 0.004,
        holds: 0.0004,
        soaks: 0.001,
        dries: 1.2e-5,
        ..Soak::default()
    };
    wetness.make(fur.on, felt);
    let glaze = Soak {
        grain: 0.003,
        ..Soak::hard()
    };
    wetness.make(nose.on, glaze);
    Scene {
        name: "head",
        world,
        drops,
        wetness,
        drawn: vec![fur, nose],
        middle: Vec3::Y * 0.065,
        tall: 0.17,
        rains: 96,
        shown: [6, 30, 60, 96, 400, 900],
    }
}

fn face(corner: Vec3, sides: [Vec3; 2], count: u16) -> Vec<(Vec3, Vec3)> {
    let out = sides[1].cross(sides[0]).normalize();
    let share = |at: u16| (f32::from(at) + 0.5) / f32::from(count);
    let row = |j: u16| (0..count).map(move |i| corner + sides[0] * share(i) + sides[1] * share(j));
    (0..count).flat_map(row).map(|at| (at, out)).collect()
}

fn sheet(world: &mut World) -> Drawn {
    let corners = [(-0.2, 0.62), (0.2, 0.62), (0.2, 0.3), (-0.2, 0.3)];
    let corners = corners.map(|(x, y)| Vec3::new(x - 0.27, y, (0.62 - y) * 0.5));
    let of = Cloth {
        grain: 0.04,
        ..Cloth::default()
    };
    let [a, b, _, d] = corners;
    let cloth = [a, b]
        .into_iter()
        .fold(Soft::cloth([Panel::Four(corners)], of), Soft::held);
    let sheet = face(a, [b - a, d - a], 60);
    let binds = sheet.iter().map(|(at, _)| cloth.bind(*at)).collect();
    Drawn {
        on: Some(world.add_soft(cloth).into()),
        places: sheet,
        binds,
        colour: [0.80, 0.36, 0.30],
        rough: 0.8,
        fibres: None,
        size: 0.0075,
    }
}

fn stone(world: &mut World) -> Drawn {
    let half = Vec3::new(0.16, 0.22, 0.05);
    let stone = Piece::new(Kind::Fixed, [Shape::Block { half }]);
    let stone = world.add(stone.placed(Vec3::new(0.27, 0.22, 0.0), Quat::IDENTITY));
    let sides = [Vec3::X * 2.0 * half.x, Vec3::NEG_Y * 2.0 * half.y];
    Drawn {
        on: Some(stone.into()),
        places: face(Vec3::new(-half.x, half.y, half.z), sides, 60),
        binds: Vec::new(),
        colour: [0.66, 0.64, 0.60],
        rough: 0.8,
        fibres: None,
        size: 0.008,
    }
}

fn yard() -> Scene {
    let mut world = World::default();
    let (cloth, stone) = (sheet(&mut world), stone(&mut world));
    let mut drops = Drops::live();
    drops.rain.push(rain(
        Vec3::new(0.0, 0.75, 0.3),
        Vec2::new(0.5, 0.1),
        1400.0,
        [0.0008, 0.0022],
        Vec3::new(0.0, -2.0, -3.0),
    ));
    drops.rain.push(rain(
        Vec3::new(0.27, 0.42, 0.2),
        Vec2::new(0.15, 0.08),
        300.0,
        [0.001, 0.0022],
        Vec3::new(0.0, -1.0, -3.0),
    ));
    let mut wetness = Wetness::live();
    let rock = Soak {
        grain: 0.01,
        holds: 0.0002,
        soaks: 2e-4,
        runs: 0.006,
        dries: 6e-6,
        ..Soak::default()
    };
    wetness.make(stone.on, rock);
    wetness.make(
        cloth.on,
        Soak {
            grain: 0.01,
            dries: 1e-5,
            ..Soak::default()
        },
    );
    wetness.make(
        None,
        Soak {
            grain: 0.03,
            holds: 0.004,
            soaks: 0.003,
            ..rock
        },
    );
    Scene {
        name: "yard",
        world,
        drops,
        wetness,
        drawn: vec![cloth, stone],
        middle: Vec3::new(0.0, 0.33, 0.0),
        tall: 1.0,
        rains: 120,
        shown: [4, 24, 72, 120, 480, 1100],
    }
}

fn hex(colour: Colour) -> String {
    let part = |own: f32| {
        format!(
            "{:02x}",
            (0_u8..=255)
                .rev()
                .find(|at| f32::from(*at) <= own * 255.0)
                .unwrap_or(0)
        )
    };
    colour
        .into_iter()
        .fold("#".to_owned(), |all, own| all + &part(own))
}

fn shaded(colour: Colour, dry: f32, damp: &Damp, out: Vec3) -> Colour {
    let light = Vec3::new(-0.4, 0.75, 0.55).normalize();
    let lit = 0.45 + 0.55 * out.dot(light).max(0.0);
    let halfway = (light + Vec3::Z).normalize();
    let rough = damp.roughness(dry);
    let tight = 2.0 / (rough * rough * rough);
    let shine =
        Vec2::splat(out.dot(halfway).max(0.0)).powf(tight).x * (1.0 - rough) * (1.0 - rough);
    colour.map(|own| (own * damp.shade() * lit + shine * 0.7).min(1.0))
}

impl Scene {
    fn page(&self, at: Vec3, corner: Vec2) -> (f32, f32) {
        let off = (at - self.middle) * SIDE / self.tall;
        (corner.x + SIDE * 0.5 + off.x, corner.y + SIDE * 0.5 - off.y)
    }

    fn stands(&self, drawn: &Drawn, at: usize) -> Option<(Vec3, Vec3)> {
        let (own, out) = *drawn.places.get(at)?;
        match drawn.on? {
            Thing::Piece(id) => {
                let place = self.world.piece(id)?.matrix();
                Some((place.transform_point3(own), place.transform_vector3(out)))
            }
            Thing::Soft(id) => {
                let here = self.world.soft(id)?.at(drawn.binds.get(at)?);
                Some((here, out))
            }
        }
    }

    fn draw(&self, svg: &mut String, stains: &Stains, corner: Vec2) {
        let scale = SIDE / self.tall;
        for drawn in &self.drawn {
            for (at, (own, rest)) in drawn.places.iter().enumerate() {
                let Some((here, out)) = self.stands(drawn, at) else {
                    continue;
                };
                if out.z < 0.02 {
                    continue;
                }
                let damp = stains.at(drawn.on, *own, *rest);
                let fill = hex(shaded(drawn.colour, drawn.rough, &damp, out));
                let (x, y) = self.page(here, corner);
                let Some(long) = drawn.fibres else {
                    let size = drawn.size * scale;
                    let _ = write!(
                        svg,
                        "<rect x='{:.1}' y='{:.1}' width='{size:.1}' height='{size:.1}' fill='{fill}'/>",
                        x - size * 0.5,
                        y - size * 0.5
                    );
                    continue;
                };
                let _ = write!(
                    svg,
                    "<circle cx='{x:.1}' cy='{y:.1}' r='{:.1}' fill='{fill}'/>",
                    drawn.size * scale * 1.5
                );
                let tuft = 0.009;
                let lock = ((*own / tuft).floor() + 0.5) * tuft;
                let tip = here + (out + Vec3::NEG_Y * 0.7) * long;
                let tip = tip + (lock - *own) * (damp.soaked * 0.7);
                let (to, down) = self.page(tip, corner);
                let _ = write!(
                    svg,
                    "<path d='M{x:.1} {y:.1}L{to:.1} {down:.1}' stroke='{fill}' stroke-width='{:.1}'/>",
                    drawn.size * scale
                );
            }
        }
    }

    fn ground(&self, svg: &mut String, stains: &Stains, corner: Vec2) {
        let (_, floor) = self.page(Vec3::ZERO, corner);
        let _ = write!(
            svg,
            "<rect x='{}' y='{floor:.1}' width='{SIDE}' height='{SIDE}' fill='#c9bfae'/>",
            corner.x
        );
        for Stain {
            at, radius, damp, ..
        } in stains.on(None)
        {
            let (x, _) = self.page(*at, corner);
            let _ = write!(
                svg,
                "<rect x='{:.1}' y='{floor:.1}' width='{:.1}' height='5' fill='#3d352a' opacity='{:.2}'/>",
                x - radius * 0.5 * SIDE / self.tall,
                radius * SIDE / self.tall,
                damp.soaked * 0.3
            );
        }
    }

    fn picture(&self, svg: &mut String, stains: &Stains, corner: Vec2) {
        let _ = write!(
            svg,
            "<svg x='{0}' y='{1}' width='{SIDE}' height='{SIDE}' viewBox='{0} {1} {SIDE} {SIDE}'>",
            corner.x, corner.y
        );
        self.ground(svg, stains, corner);
        self.draw(svg, stains, corner);
        for bead in self.drops.beads() {
            let (x, y) = self.page(bead.at, corner);
            let size = (bead.radius * SIDE / self.tall).max(0.5);
            let _ = write!(
                svg,
                "<circle cx='{x:.1}' cy='{y:.1}' r='{size:.1}' fill='#7fa9d6'/>"
            );
        }
        svg.push_str("</svg>");
    }

    fn film(&mut self, out: &mut impl Write, folder: Option<&Path>) -> io::Result<()> {
        writeln!(out, "{}", self.name)?;
        let mut svg = String::new();
        let mut places = [0.0, 1.0]
            .into_iter()
            .flat_map(|y| [0.0, 1.0, 2.0].map(|x| Vec2::new(x, y) * SIDE));
        for number in 0..=self.shown.into_iter().fold(0, u16::max) {
            let dt = 1.0 / f32::from(RATE);
            if number == self.rains {
                self.drops.rain.clear();
            }
            self.world.step(dt, &|_| 0.0);
            self.drops.step(dt, &self.world, &|_| 0.0);
            self.wetness
                .step(dt, &mut self.drops, &self.world, &|_| 0.0);
            let mut stains = self.wetness.stains();
            if let Some(folder) = folder {
                let file = folder.join(format!("{}-{number:04}.json", self.name));
                std::fs::write(&file, serde_json::to_vec(&stains)?)?;
                stains = serde_json::from_slice(&std::fs::read(&file)?)?;
            }
            if !self.shown.contains(&number) {
                continue;
            }
            let Some(corner) = places.next() else {
                break;
            };
            let filmed = stains.each().iter().filter(|own| own.damp.film > 0.5);
            writeln!(
                out,
                "  frame {number:3}: {} places are wet, {} with a film, with {:.0} mm³ of water; {} drops",
                stains.each().len(),
                filmed.count(),
                self.wetness.volume() * 1e9,
                self.drops.beads().count(),
            )?;
            self.picture(&mut svg, &stains, corner);
        }
        if let Some(folder) = folder {
            let [wide, high] = [SIDE * 3.0, SIDE * 2.0];
            let page = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='{wide}' height='{high}'><rect width='100%' height='100%' fill='#f4f1ea'/>{svg}</svg>"
            );
            std::fs::write(folder.join(self.name).with_extension("svg"), page)?;
        }
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let folder = std::env::args().nth(1);
    let folder = folder.as_deref().map(Path::new);
    for mut scene in [head(), yard()] {
        scene.film(&mut io::stdout().lock(), folder)?;
    }
    Ok(())
}
