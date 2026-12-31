#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use loom_physics::{
    Kind, Matter, Mould, Outline, Part, Piece, PieceId, Quat, Shape, Soft, SoftId, Thick, Vec2,
    Vec3, World,
};

const PAGE: f32 = 400.0;
const TILT: f32 = 0.75;
const TWIST: f32 = 0.2;

enum Guest {
    Foot(PieceId),
    Hand(SoftId),
}

struct Show {
    name: &'static str,
    world: World,
    thick: Thick,
    guest: Guest,
    rate: f32,
    leaves: u16,
    shown: [u16; 6],
    wide: f32,
    colour: Vec3,
}

fn solid(shape: Shape, at: Vec3, density: f32) -> Part {
    let mut part = Part::from(shape);
    (part.at, part.density) = (at, density);
    part
}

fn slab(half: Vec3, at: Vec3, density: f32) -> Part {
    solid(Shape::Block { half }, at, density)
}

fn flat(_: Vec2) -> f32 {
    0.0
}

fn bed_of_snow() -> Show {
    let mut world = World::default();
    let half = Vec3::new(0.15, 0.06, 0.22);
    let mut thick = Thick::new(
        Matter {
            density: 300.0,
            stiffness: 2e5,
            bears: 1500.0,
            rubs: 0.4,
            packs: 0.65,
            crushes: 5000.0,
            holds: 500.0,
            clings: 100.0,
        },
        0.012,
    );
    let sides = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].map(|way| {
        let thin = Vec3::splat(0.01) + (Vec3::ONE - way.abs()) * (half + 0.01);
        slab(
            Vec3::new(thin.x, 0.06, thin.z),
            way * (half + 0.01) + Vec3::Y * 0.06,
            1.0,
        )
    });
    world.add(Piece::new(Kind::Fixed, sides));
    thick.fill(slab(half, Vec3::Y * half.y, 1.0), Vec3::ZERO, &world, &flat);
    let sole = slab(
        Vec3::new(0.035, 0.012, 0.075),
        Vec3::new(0.0, 0.0, 0.02),
        9000.0,
    );
    let toes = slab(
        Vec3::new(0.03, 0.02, 0.02),
        Vec3::new(0.0, 0.02, 0.07),
        3000.0,
    );
    let heel = slab(
        Vec3::new(0.03, 0.02, 0.028),
        Vec3::new(0.0, -0.01, -0.05),
        9000.0,
    );
    let leg = slab(
        Vec3::new(0.026, 0.08, 0.03),
        Vec3::new(0.0, 0.09, -0.03),
        9000.0,
    );
    let foot = Piece::new(Kind::Free, [sole, toes, heel, leg]);
    let turn = Quat::from_rotation_y(0.3);
    let foot = world.add(foot.placed(Vec3::Y * 0.17, turn));
    Show {
        name: "foot",
        world,
        thick,
        guest: Guest::Foot(foot),
        rate: 24.0,
        leaves: 24,
        shown: [0, 3, 8, 24, 32, 60],
        wide: 0.6,
        colour: Vec3::new(0.86, 0.91, 0.98),
    }
}

fn lump_of_dough() -> Show {
    let mut world = World::default();
    let mut thick = Thick::live(Matter {
        density: 1100.0,
        bears: 1000.0,
        holds: 3000.0,
        clings: 300.0,
        ..Matter::default()
    });
    let lump = slab(Vec3::new(0.085, 0.034, 0.085), Vec3::Y * 0.035, 1.0);
    thick.fill(lump, Vec3::ZERO, &world, &flat);
    let palm = slab(Vec3::new(0.042, 0.014, 0.035), Vec3::ZERO, 1000.0);
    let fingers = [-0.033, -0.011, 0.011, 0.033].map(|x| Part {
        turn: Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        ..solid(
            Shape::Capsule {
                half: 0.028,
                radius: 0.0095,
            },
            Vec3::new(x, 0.0, 0.055),
            1000.0,
        )
    });
    let hand = Soft::stuffed(fingers.into_iter().chain([palm]), 0.02);
    let hand = world.add_soft(hand.placed(palm_at(0), Quat::from_rotation_y(TWIST)));
    Show {
        name: "hand",
        world,
        thick,
        guest: Guest::Hand(hand),
        rate: 60.0,
        leaves: 60,
        shown: [0, 30, 59, 80, 95, 150],
        wide: 0.36,
        colour: Vec3::new(0.93, 0.83, 0.64),
    }
}

fn palm_at(number: u16) -> Vec3 {
    let down = f32::from(number.min(40)) * 0.0021;
    let up = f32::from(number.saturating_sub(60)) * 0.0025;
    Vec3::new(0.0, 0.13 - down + up, -0.02)
}

struct Sheet {
    corner: Vec2,
    scale: f32,
    all: Vec<(f32, String)>,
}

impl Sheet {
    fn put(&mut self, corners: [Vec3; 3], (colour, clear): (Vec3, f32)) {
        let view = Quat::from_rotation_x(TILT) * Quat::from_rotation_y(-0.5);
        let [a, b, c] = corners.map(|at| view * at);
        let out = (b - a).cross(c - a).normalize_or_zero();
        if out.z <= 0.0 {
            return;
        }
        let light = 0.45 + 0.55 * out.dot(Vec3::new(-0.62, 0.62, 0.48)).max(0.0);
        let [red, green, blue] = (colour * light * 255.0).to_array();
        let mut path = String::new();
        for (step, at) in ["M", "L", "L"].iter().zip([a, b, c]) {
            let [x, y] = [at.x, -at.y].map(|own| own * self.scale + PAGE * 0.5);
            let _ = write!(
                path,
                "{step}{:.1} {:.1}",
                x + self.corner.x,
                y + self.corner.y
            );
        }
        let fill = format!("rgb({red:.0},{green:.0},{blue:.0})");
        self.all.push((
            a.z + b.z + c.z,
            format!("<path d='{path}Z' fill='{fill}' stroke='{fill}' stroke-width='.5' opacity='{clear}'/>"),
        ));
    }

    fn outline(&mut self, own: &Outline, place: impl Fn(Vec3) -> Vec3, clear: f32) {
        for face in &own.triangles {
            let corners = face.map(|at| own.points.get(usize::try_from(at).unwrap_or(usize::MAX)));
            if let [Some(a), Some(b), Some(c)] = corners {
                let corners = [a, b, c].map(|at| place(*at));
                self.put(corners, (Vec3::new(0.75, 0.45, 0.35), clear));
            }
        }
    }
}

impl Show {
    fn step(&mut self, number: u16) {
        let dt = 1.0 / self.rate;
        let late = number.checked_sub(self.leaves);
        match (&self.guest, late) {
            (Guest::Foot(id), Some(late)) => {
                if let Some(foot) = self.world.piece_mut(*id) {
                    foot.kind = Kind::Moved;
                }
                let place = self.world.piece(*id).map(Piece::place);
                let lift = if late < 10 { 0.02 } else { 0.0 };
                if let Some((at, turn)) = place {
                    self.world.carry(*id, at + Vec3::Y * lift, turn, dt);
                }
            }
            (Guest::Hand(id), _) => {
                let turn = Quat::from_rotation_y(TWIST);
                let at = palm_at(number);
                self.world.lead(*id, &|own| turn * own + at, 0.01);
            }
            _ => {}
        }
        self.world.step(dt, &flat);
        self.thick.step(dt, &mut self.world, &flat);
    }

    fn draw(&self, frame: &Mould, corner: Vec2) -> String {
        let mut sheet = Sheet {
            corner,
            scale: PAGE / self.wide,
            all: Vec::new(),
        };
        let places = &frame.skin.places;
        for face in &frame.skin.faces {
            let each = face.map(|at| usize::try_from(at).ok().and_then(|at| places.get(at)));
            if let [Some(a), Some(b), Some(c)] = each {
                sheet.put([*a, *b, *c], (self.colour, 1.0));
            }
        }
        for (_, piece) in self.world.pieces().filter(|own| own.1.kind != Kind::Fixed) {
            let matrix = piece.matrix();
            for own in piece.outlines() {
                sheet.outline(&own, |at| matrix.transform_point3(at), 0.9);
            }
        }
        for (_, soft) in self.world.softs() {
            for (at, out) in soft.skin() {
                let side = out.any_orthonormal_vector() * 0.007;
                let up = out.cross(side);
                let [a, b, c, d] = [side, up, -side, -up].map(|own| at + own);
                for face in [[a, b, c], [a, c, d]] {
                    sheet.put(face, (Vec3::new(0.8, 0.5, 0.4), 1.0));
                }
            }
        }
        sheet.all.sort_by(|a, b| a.0.total_cmp(&b.0));
        sheet.all.into_iter().map(|own| own.1).collect()
    }

    fn deepest(frame: &Mould) -> f32 {
        let near = frame.skin.places.iter().filter(|at| at.y > 5e-3);
        let near = near.filter(|at| Vec2::new(at.x, at.z).length() < 0.03);
        near.map(|at| at.y).fold(f32::INFINITY, f32::min)
    }

    fn play(mut self, out: &mut impl Write, folder: Option<&Path>) -> io::Result<()> {
        writeln!(out, "{}", self.name)?;
        let mut drawn = String::new();
        let mut corners = (0_u8..6).map(|own| Vec2::new((own % 3).into(), (own / 3).into()) * PAGE);
        let last = self.shown.into_iter().fold(0, u16::max);
        for number in 0..=last {
            self.step(number);
            let mut frame = self.thick.frame();
            if let Some(folder) = folder {
                let path = folder.join(format!("{}-{number:03}.json", self.name));
                serde_json::to_writer(std::fs::File::create(&path)?, &frame)?;
                frame = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            }
            if self.shown.contains(&number) {
                let push: Vec3 = frame.loads.iter().map(|own| own.push).sum();
                let still = if self.thick.asleep() { ", at rest" } else { "" };
                writeln!(
                    out,
                    "  frame {number:3}: {:.1} l with {} triangles round it, {:.0} mm high in the middle, pushes by {:.0} N at {} places{still}",
                    self.thick.volume() * 1e3,
                    frame.skin.faces.len(),
                    Self::deepest(&frame) * 1e3,
                    push.length(),
                    frame.loads.len(),
                )?;
                drawn += &self.draw(&frame, corners.next().unwrap_or_default());
            }
        }
        let Some(folder) = folder else {
            return Ok(());
        };
        let [wide, high] = [PAGE * 3.0, PAGE * 2.0];
        let page = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {wide} {high}' width='{wide}' height='{high}'><path d='M0 0H{wide}V{high}H0Z' fill='#56606b'/>{drawn}</svg>"
        );
        std::fs::write(folder.join(format!("{}.svg", self.name)), page)
    }
}

fn main() -> io::Result<()> {
    let folder = std::env::args_os().nth(1);
    let folder = folder.as_deref().map(Path::new);
    let mut out = io::stdout().lock();
    bed_of_snow().play(&mut out, folder)?;
    lump_of_dough().play(&mut out, folder)
}
