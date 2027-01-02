use crate::inertia::{Ease, Inertia};
use crate::puts;
use crate::shape::{
    FIRMEST, FURTHEST, Part, Placed, Shape, at_most, finite_or, held_in, sound_part, unit,
};
use crate::solve::FASTEST;
use crate::turn::Turn;
use glam::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

const ROUGHEST: f32 = 1000.0;
const CARRIED: f32 = 1e9;
const SPUN: f32 = 1e4;
const WRUNG: f32 = 1e22;

/// Names one piece of one world; it names nothing once the piece is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PieceId {
    pub(crate) slot: u32,
    pub(crate) born: u32,
}

/// What moves a piece: nothing, the caller, or what happens to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Fixed,
    Moved,
    Free,
}

/// How a piece's outside behaves: 0 friction is ice, 1 `bounce` gives back all the speed, and `rolling` is what slows a round thing down.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub friction: f32,
    pub bounce: f32,
    pub rolling: f32,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            friction: 0.6,
            bounce: 0.0,
            rolling: 0.04,
        }
    }
}

impl Surface {
    pub(crate) fn sound(self) -> Self {
        Self {
            friction: finite_or(self.friction, 0.6).clamp(0.0, ROUGHEST),
            bounce: finite_or(self.bounce, 0.0).clamp(0.0, 1.0),
            rolling: finite_or(self.rolling, 0.0).clamp(0.0, ROUGHEST),
        }
    }
}

/// One rigid thing, made of parts that never move against each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// Change it at any time: only a free piece has weight, and one made free again has the weight it had.
    pub kind: Kind,
    pub surface: Surface,
    /// Metres and radians a second.
    pub velocity: Vec3,
    pub spin: Vec3,
    /// The share of its speed and of its spin it loses to the air, a second.
    pub drag: f32,
    pub spin_drag: f32,
    pub(crate) parts: Vec<Part>,
    pub(crate) middle: Vec3,
    pub(crate) at: Vec3,
    pub(crate) turn: Quat,
    lightness: f32,
    ease: Ease,
    pub(crate) reach: f32,
    pub(crate) pressed: Vec3,
    pub(crate) wrung: Vec3,
    pub(crate) still: f32,
    pub(crate) asleep: Option<u32>,
    pub(crate) put: bool,
    #[serde(default)]
    pub(crate) puts: u32,
    #[serde(default)]
    pub(crate) turned: Vec3,
    pub(crate) felt: Surface,
}

impl Piece {
    /// A piece of `parts` at rest where its own space is the world's; one without parts is a small ball.
    #[must_use]
    pub fn new<P: Into<Part>>(kind: Kind, parts: impl IntoIterator<Item = P>) -> Self {
        let mut parts: Vec<Part> = parts
            .into_iter()
            .map(|part| sound_part(part.into()))
            .collect();
        if parts.is_empty() {
            parts.push(sound_part(Shape::Ball { radius: 0.05 }.into()));
        }
        let weighed: Vec<(f32, Vec3)> = parts
            .iter()
            .map(|part| {
                let (volume, spread) = part.shape.volume_and_spread();
                (volume * part.density, spread)
            })
            .collect();
        let mass: f32 = weighed.iter().map(|(mass, _)| mass).sum();
        let each = || parts.iter().zip(&weighed);
        let middle = each().map(|(p, (mass, _))| p.at * *mass).sum::<Vec3>() / mass;
        let mut inertia = Inertia::default();
        for (part, (mass, spread)) in each() {
            inertia.add(*mass, *spread, (part.at - middle, part.turn));
        }
        for part in &mut parts {
            part.at -= middle;
        }
        let reach = parts
            .iter()
            .map(|part| part.at.length() + part.shape.reach())
            .fold(0.0, f32::max);
        Self {
            kind,
            surface: Surface::default(),
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            drag: 0.02,
            spin_drag: 0.05,
            parts,
            middle,
            at: middle,
            turn: Quat::IDENTITY,
            lightness: finite_or(1.0 / mass, 0.0),
            ease: inertia.ease(),
            reach,
            pressed: Vec3::ZERO,
            wrung: Vec3::ZERO,
            still: 0.0,
            asleep: None,
            put: true,
            puts: puts::NONE,
            turned: Vec3::ZERO,
            felt: Surface::default(),
        }
    }

    /// Puts it at `at`, turned by `turn`.
    #[must_use]
    pub fn placed(mut self, at: Vec3, turn: Quat) -> Self {
        self.put(at, turn);
        self
    }

    #[must_use]
    pub fn with_surface(mut self, surface: Surface) -> Self {
        self.surface = surface;
        self
    }

    pub(crate) fn put(&mut self, at: Vec3, turn: Quat) {
        if let Some(turn) = unit(turn).filter(|_| at.is_finite()) {
            self.turn = turn;
            self.at = held_in(at + self.turn.turns(self.middle));
            self.put = true;
            self.puts = puts::NONE;
        }
    }

    pub(crate) fn lean(&mut self, force: Vec3, at: Vec3) {
        let (force, wrung) = self.levered(force, at);
        self.pressed = at_most(self.pressed + force, FIRMEST);
        self.wrung = at_most(self.wrung + wrung, WRUNG);
    }

    pub(crate) fn bear(&mut self, [push, turn]: [Vec3; 2]) {
        self.pressed = at_most(self.pressed + push, FIRMEST);
        self.wrung = at_most(self.wrung + turn, WRUNG);
    }

    pub(crate) fn let_go(&mut self) {
        (self.pressed, self.wrung) = (Vec3::ZERO, Vec3::ZERO);
    }

    pub(crate) fn push(&mut self, impulse: Vec3, at: Vec3) {
        let (impulse, wrung) = self.levered(impulse, at);
        self.velocity += impulse * self.lightness();
        self.spin += self.eased() * wrung;
        self.sane();
    }

    fn levered(&self, push: Vec3, at: Vec3) -> (Vec3, Vec3) {
        let push = at_most(push, FIRMEST);
        let arm = at_most(at - self.at, 4.0 * FURTHEST);
        (push, at_most(arm.cross(push), WRUNG))
    }

    /// Where its own origin is, and how it is turned.
    #[must_use]
    pub fn place(&self) -> (Vec3, Quat) {
        (self.at - self.turn.turns(self.middle), self.turn)
    }

    /// `place` as the matrix a mesh in the piece's own space is drawn with.
    #[must_use]
    pub fn matrix(&self) -> Mat4 {
        let (at, turn) = self.place();
        Mat4::from_rotation_translation(turn, at)
    }

    /// Its middle by weight.
    #[must_use]
    pub const fn centre(&self) -> Vec3 {
        self.at
    }

    /// Its weight in kilograms, 0 for one that nothing can push.
    #[must_use]
    pub fn mass(&self) -> f32 {
        let lightness = self.lightness();
        if lightness > 0.0 {
            1.0 / lightness
        } else {
            0.0
        }
    }

    pub(crate) fn lightness(&self) -> f32 {
        if self.kind == Kind::Free {
            self.lightness
        } else {
            0.0
        }
    }

    /// The energy of its motion, in joules.
    #[must_use]
    pub fn energy(&self) -> f32 {
        let lightness = self.lightness();
        if lightness <= 0.0 {
            return 0.0;
        }
        let turning = self.ease.turning(self.turn, self.spin);
        0.5 * self.velocity.length_squared() / lightness + 0.5 * turning
    }

    /// Whether it lies still and costs nothing until something touches it.
    #[must_use]
    pub const fn asleep(&self) -> bool {
        self.asleep.is_some()
    }

    /// How fast the point `at` of it moves.
    #[must_use]
    pub fn velocity_at(&self, at: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(at - self.at)
    }

    pub(crate) fn gives(&self, at: Vec3, way: Vec3) -> f32 {
        let turned = (at - self.at).cross(way);
        self.lightness() + turned.dot(self.eased() * turned)
    }

    pub(crate) fn eased(&self) -> Mat3 {
        self.eased_at(self.turn)
    }

    pub(crate) fn eased_at(&self, turn: Quat) -> Mat3 {
        if self.kind != Kind::Free {
            return Mat3::ZERO;
        }
        self.ease.turned(turn)
    }

    pub(crate) fn solids(&self) -> Vec<Placed> {
        let part = |part: &Part| {
            Placed::new(
                part.shape,
                self.at + self.turn.turns(part.at),
                self.turn * part.turn,
            )
        };
        self.parts.iter().map(part).collect()
    }

    pub(crate) fn stirs(&self) -> bool {
        match self.kind {
            Kind::Fixed => self.put,
            Kind::Moved => self.put || self.velocity != Vec3::ZERO || self.spin != Vec3::ZERO,
            Kind::Free => !self.asleep(),
        }
    }

    pub(crate) fn wake(&mut self) {
        self.asleep = None;
        self.still = 0.0;
    }

    pub(crate) fn sane(&mut self) {
        let [fastest, quickest] = if self.kind == Kind::Free {
            [FASTEST, SPUN]
        } else {
            [CARRIED; 2]
        };
        self.velocity = at_most(self.velocity, fastest);
        self.spin = at_most(self.spin, quickest);
        if self.kind == Kind::Fixed {
            (self.velocity, self.spin) = (Vec3::ZERO, Vec3::ZERO);
        }
        self.drag = finite_or(self.drag, 0.0).max(0.0);
        self.spin_drag = finite_or(self.spin_drag, 0.0).max(0.0);
        self.surface = self.surface.sound();
    }
}
