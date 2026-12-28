use super::tuft::{Lock, along_skin, any_across, drift, lighter, nearest_lock, of_fibre};
use super::{Fibres, Worn};
use crate::figure::{unit, upright};
use crate::wind::Air;
use crate::{Root, Vertex};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::TAU;

const FLOCK: f32 = 2.3;
const LYING: f32 = 0.2;
pub const MOST_TILT: f32 = 0.97;
const FLATTEST: f32 = 0.98;
const IN_WIND: f32 = 0.22;
const WET_DRAW: f32 = 0.7;
const WET_DARK: f32 = 0.45;
const LEFT_STANDING: f32 = 0.15;
pub const LOOSE: f32 = 0.17;
pub const STRAY: f32 = 1.6;
const GATHER: f32 = 1.2;
const MOST_TURN: f32 = 0.6;
const LEAST_FLOCK: f32 = 1e-5;
const LEAST_WAY: f32 = 1e-6;

/// Which of a description's fibres one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Locked,
    Under,
    Stray,
    Loose,
}

/// The skin at one root, at rest.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub at: Vec3,
    pub normal: Vec3,
    face: Vec3,
    slope: Vec3,
    pub colour: Vec3,
    pub grown: f32,
}

/// How a fibre rests: its tip lies `tilt` lengths along the skin from its root.
#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub tilt: Vec3,
    /// The way its tilt goes, also for one that stands straight up.
    pub way: Vec3,
    /// Where its tip would lie if nothing drew it to its tuft.
    pub apart: Vec3,
    /// How much of the way to the middle of its tuft it is drawn, 0 to 1.
    pub drawn: f32,
    pub curl: f32,
    pub coil: f32,
    pub stands: f32,
    pub shade: f32,
}

/// One fibre at rest as the comb shader makes it.
#[derive(Clone, Copy, Debug)]
pub struct Combed {
    pub kind: Kind,
    /// Three chances of its own.
    pub chance: Vec3,
    /// How far round the skin's normal it lies, for one that lies alone.
    pub turn: f32,
    pub long: f32,
    /// Half its live ribbon's width at the root.
    pub half: f32,
    pub bend: f32,
    pub lock: Lock,
    /// From its root along the skin to the middle of the tuft that it draws to, in metres.
    pub middle: Vec3,
    /// Before anything draws, blows or presses it.
    pub still: Rest,
    pub rest: Rest,
    pub colour: Vec3,
}

/// What stands, blows and presses around fibres.
#[derive(Clone, Copy)]
pub struct Weathered<'a> {
    pub worn: &'a [Worn],
    pub air: Air,
    pub place: Mat4,
}

pub fn rise(lean: f32) -> f32 {
    1.0 + (LYING - 1.0) * lean
}

fn run(rise: f32) -> f32 {
    (1.0 - rise * rise).max(0.0).sqrt()
}

fn known_way(way: Vec3) -> Vec3 {
    if way.length() > LEAST_WAY {
        way
    } else {
        Vec3::ZERO
    }
}

fn smooth(low: f32, high: f32, at: f32) -> f32 {
    let t = ((at - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Rest {
    /// How far up the skin's normal its tip is, in lengths.
    pub fn rise(&self) -> f32 {
        (1.0 - self.tilt.length_squared()).max(0.0).sqrt()
    }
}

impl Skin {
    pub fn new(vertices: &[Vertex], root: &Root) -> Option<Self> {
        let slot = |i: u32| vertices.get(usize::try_from(i).ok()?);
        let [first, second, third] = root.corners.map(slot);
        let (first, second, third) = (first?, second?, third?);
        let [onto, over] = root.share;
        let mixed = |of: fn(&Vertex) -> Vec3| {
            of(first) * (1.0 - onto - over) + of(second) * onto + of(third) * over
        };
        let place = |of: &Vertex| Vec3::from_array(of.at);
        let [ahead, aside] = [second, third].map(|to| place(to) - place(first));
        let face = ahead.cross(aside);
        let [along, up] = [second, third].map(|to| to.uv[0] - first.uv[0]);
        let slope = aside.cross(face) * along + face.cross(ahead) * up;
        let [red, green, blue, _] = root.colour.map(|part| f32::from(part) / 255.0);
        Some(Self {
            at: mixed(place),
            normal: unit(mixed(|of| upright(Vec3::from_array(of.normal)))),
            face: face.normalize_or(Vec3::Y),
            slope: slope / face.length_squared().max(1e-20),
            colour: Vec3::new(red, green, blue),
            grown: root.length,
        })
    }

    fn axes(&self) -> [Vec3; 2] {
        let down = if self.normal.y.abs() > 0.94 {
            Vec3::Z
        } else {
            Vec3::NEG_Y
        };
        let across = self.normal.cross(down).normalize_or(Vec3::X);
        [across, across.cross(self.normal)]
    }

    /// The way along the skin that is `turn` round its normal.
    pub fn way(&self, turn: f32) -> Vec3 {
        let [across, onward] = self.axes();
        let comb = across * turn.sin() + onward * turn.cos();
        self.flat(comb)
    }

    fn flat(&self, comb: Vec3) -> Vec3 {
        let on_face = along_skin(comb, self.face);
        along_skin(on_face, self.normal).normalize_or(any_across(self.normal))
    }
}

fn touched(worn: &[Worn], skin: &Skin) -> (f32, f32, Vec3) {
    let mut most = (0.0, 0.0_f32, Vec3::ZERO);
    for place in worn {
        let from_middle = skin.at - place.at;
        let much = 1.0 - smooth(0.5, 1.0, from_middle.length() / place.radius);
        most.1 = most.1.max(much * place.wet);
        if much * place.pressed > most.0 {
            most.0 = much * place.pressed;
            most.2 = along_skin(from_middle, skin.normal) / place.radius;
        }
    }
    most
}

impl Weathered<'_> {
    fn push(&self, at: Vec3) -> Vec3 {
        let world = self.place.transform_point3(at);
        let Vec2 { x, y } = self.air.pushes(Vec2::new(world.x, world.z));
        let size = self.place.determinant().abs().cbrt();
        let own = self.place.inverse().transform_vector3(Vec3::new(x, 0.0, y)) * size;
        if own.length_squared().is_finite() {
            own
        } else {
            Vec3::ZERO
        }
    }
}

impl Fibres {
    fn kind(&self, chance: Vec3) -> (Kind, [f32; 3]) {
        let leaning = |rise: f32| ((1.0 - rise) / (1.0 - LYING)).clamp(0.0, 1.0);
        if chance.x >= self.under + self.strays + self.loose {
            return (Kind::Locked, [1.0, 1.0, self.coat.lean]);
        }
        if chance.x < self.under {
            return (
                Kind::Under,
                [self.short, 1.0, leaning(0.20 + 0.36 * chance.y)],
            );
        }
        if chance.x < self.under + self.strays {
            return (Kind::Stray, [STRAY, 0.72, leaning(0.30 + 0.34 * chance.y)]);
        }
        (Kind::Loose, [0.5, 0.55, leaning(0.28 + 0.38 * chance.y)])
    }

    fn lies(&self, skin: &Skin, kind: Kind, turn: f32, [chance, flock]: [f32; 2]) -> Vec3 {
        let curl = self.coat.curl;
        if kind != Kind::Locked {
            return skin.way(turn);
        }
        if let Some(thread) = self.thread {
            let [_, onward] = skin.axes();
            let along = along_skin(skin.slope, skin.normal).normalize_or(onward);
            let way = Vec2::from_angle(thread + (chance - 0.5) * curl);
            return skin.flat(along * way.x + skin.normal.cross(along) * way.y);
        }
        let sweep = (flock - 0.5) * 4.4 + (chance - 0.5) * 2.1;
        skin.way(sweep * (0.3 + 0.7 * curl))
    }

    fn leans(&self, skin: &Skin, chance: Vec3) -> (Vec3, f32, Lock) {
        let lock = nearest_lock(skin.at / self.coat.wool, skin.normal);
        let lean = lock.lean.normalize_or(any_across(skin.normal));
        let aside = skin.normal.cross(lean);
        let turn = lock.to.dot(aside) * GATHER + (chance.x - 0.5) * 0.5;
        let way = Vec2::from_angle(turn.clamp(-MOST_TURN, MOST_TURN));
        let bend = 0.1 + 0.8 * lock.bend + (chance.z - 0.5) * 0.12;
        (lean * way.x + aside * way.y, bend.clamp(0.0, 1.0), lock)
    }

    pub(crate) fn combed(&self, number: u32, skin: &Skin, around: &Weathered) -> Combed {
        let coat = self.coat;
        let (chance, sort) = (of_fibre(number, 77), of_fibre(number, 78));
        let flock = drift(skin.at / (coat.length * FLOCK).max(LEAST_FLOCK));
        let (kind, [longer, wider, lean]) = self.kind(sort);
        let varies = 0.65 + 0.70 * chance.y + 0.45 * (flock - 0.5);
        let long = coat.length * skin.grown * varies * longer;
        let turn = TAU * sort.z;
        let tuft = nearest_lock(skin.at / self.across(), skin.normal);
        let woolly = coat.wool > 0.0 && kind == Kind::Locked;
        let (direction, bend, lock) = if woolly {
            self.leans(skin, chance)
        } else {
            let way = self.lies(skin, kind, turn, [chance.x, flock]);
            (way, chance.z, tuft)
        };
        let coil = (LOOSE * coat.wool / coat.length).min(1.0);
        let tilt = direction * run(rise(lean));
        let still = Rest {
            tilt,
            way: direction,
            apart: tilt,
            drawn: 0.0,
            curl: coat.curl,
            coil: if woolly { coil } else { 0.0 },
            stands: 1.0,
            shade: 1.0,
        };
        let middle = along_skin(tuft.to, skin.normal) * self.across();
        let to = middle / long.max(1e-6);
        let rest = self.settled(&still, skin, (&tuft, to), kind, around);
        let pale = if kind == Kind::Under {
            self.pale
        } else {
            [1.0; 3]
        };
        let shade = rest.shade * (0.80 + 0.26 * chance.y + 0.14 * flock);
        Combed {
            kind,
            chance,
            turn,
            long,
            half: 0.5 * coat.width * skin.grown * wider * (0.7 + 0.6 * chance.z),
            bend,
            lock,
            middle,
            still,
            rest,
            colour: skin.colour * Vec3::from(pale) * shade,
        }
    }

    fn settled(
        &self,
        still: &Rest,
        skin: &Skin,
        (lock, to): (&Lock, Vec3),
        kind: Kind,
        around: &Weathered,
    ) -> Rest {
        let normal = skin.normal;
        let (pressed, wet, away) = touched(around.worn, skin);
        let dry = if kind == Kind::Locked {
            self.clump
        } else {
            0.0
        };
        let drawn = dry.max(wet * WET_DRAW);
        let push = around.push(skin.at) * (IN_WIND * (1.0 - self.stiff) * (1.0 - 0.6 * wet));
        let blown = still.tilt + along_skin(push, normal);
        let most = still.tilt.length().max(MOST_TILT);
        let away = known_way(away) * 2.0;
        let lies = |tilt: Vec3| {
            let tilt = tilt * (most / tilt.length().max(most));
            let flat = (tilt + away).normalize_or(still.way) * FLATTEST;
            tilt.lerp(flat, pressed)
        };
        let tilt = lies(blown + known_way(to).clamp_length_max(MOST_TILT) * drawn);
        Rest {
            tilt,
            way: tilt.normalize_or(still.way),
            apart: lies(blown),
            drawn: drawn * (1.0 - pressed),
            curl: still.curl * (1.0 - 0.6 * wet) * (1.0 - 0.7 * pressed),
            coil: still.coil * (1.0 - 0.4 * pressed).powi(2),
            stands: 1.0 + (LEFT_STANDING - 1.0) * pressed,
            shade: (1.0 + self.mottle * lighter(lock.cell)) * (1.0 - WET_DARK * wet),
        }
    }
}
