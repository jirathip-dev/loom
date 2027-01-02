use crate::ground::{Height, upward};
use crate::shape::finite_or;
use crate::turn::Turn;
use crate::world::{LONGEST, NOTHING, SHORTEST, index};
use crate::{Kind, Piece, PieceId, World};
use glam::{Mat4, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

const DAMPING: f32 = 0.6;
const ROLLING: f32 = 0.015;
const UPRIGHT: f32 = 0.2;
const HARD: f32 = 12.0;
const KEPT: f32 = 0.3;
const SHOVE: f32 = 2.0;
const LARGEST: f32 = 1000.0;

/// One wheel of a car: no piece of its own, but a spring that stands on what is under it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wheel {
    /// Its hub in the body's own space when the car stands.
    pub at: Vec3,
    pub radius: f32,
    pub steers: bool,
    pub drives: bool,
    /// How far the hub is above `at` now, how far the wheel has rolled and how far it is steered, in radians.
    pub up: f32,
    pub rolled: f32,
    pub steered: f32,
    pub grounded: bool,
    /// What the ground holds it with along and across its way, in newtons.
    pub held: [f32; 2],
}

impl Wheel {
    #[must_use]
    pub const fn new(at: Vec3, radius: f32) -> Self {
        Self {
            at,
            radius,
            steers: false,
            drives: false,
            up: 0.0,
            rolled: 0.0,
            steered: 0.0,
            grounded: false,
            held: [0.0; 2],
        }
    }

    fn sane(&mut self) {
        self.radius = finite_or(self.radius, 0.0).clamp(0.0, LARGEST);
        self.rolled = finite_or(self.rolled, 0.0);
        self.held = self.held.map(|held| finite_or(held, 0.0));
    }

    fn column(&self, body: &Piece, travel: f32) -> (Vec3, f32) {
        let (at, turn) = body.place();
        let hub = at + turn.turns(self.at) + Vec3::Y * travel;
        (hub, travel * 2.0 + self.radius)
    }

    /// What its mesh is drawn with, the axle along x, on a car drawn with `body`.
    #[must_use]
    pub fn matrix(&self, body: Mat4) -> Mat4 {
        let turn = Quat::from_rotation_y(self.steered) * Quat::from_rotation_x(self.rolled);
        body * Mat4::from_rotation_translation(turn, self.at + Vec3::Y * self.up)
    }
}

/// What the driver asks for: `push` in newtons along the car, backwards if negative, `steer` in radians to its left, and `brake` from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    pub push: f32,
    pub steer: f32,
    pub brake: f32,
}

/// A body on sprung wheels that faces its own z with y up, or a cart when nothing drives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Car {
    pub body: PieceId,
    pub wheels: Vec<Wheel>,
    /// How far each hub moves up and down from where it stands, in metres.
    pub travel: f32,
    /// How fast the springs swing, in hertz: 1.5 is a soft car, 4 a hard cart.
    pub spring: f32,
    /// How well the tyres hold: 1 is a dry road, 0.3 is mud.
    pub grip: f32,
    asked: [f32; 6],
}

struct Under {
    at: Vec3,
    normal: Vec3,
    far: f32,
    on: Option<PieceId>,
}

struct Share {
    count: f32,
    mass: f32,
    dt: f32,
    gravity: Vec3,
}

fn below(world: &World, body: PieceId, from: Vec3, reach: f32, ground: Height) -> Option<Under> {
    let struck = world.ray(from, Vec3::NEG_Y, reach, Some(body));
    let struck = struck.map(|strike| Under {
        at: strike.at,
        normal: strike.normal,
        far: strike.far,
        on: Some(strike.piece),
    });
    let high = ground(Vec2::new(from.x, from.z));
    let far = from.y - high;
    let ground = (far.is_finite() && far <= reach).then(|| upward(ground, from));
    let ground = ground.flatten().map(|normal| Under {
        at: Vec3::new(from.x, high, from.z),
        normal,
        far: far.max(0.0),
        on: None,
    });
    match (struck, ground) {
        (Some(struck), Some(ground)) if ground.far < struck.far => Some(ground),
        (struck, ground) => struck.or(ground),
    }
}

impl Car {
    #[must_use]
    pub const fn new(body: PieceId, wheels: Vec<Wheel>) -> Self {
        Self {
            body,
            wheels,
            travel: 0.12,
            spring: 2.5,
            grip: 1.0,
            asked: [0.0; 6],
        }
    }

    fn sane(&mut self, ask: Drive) -> Drive {
        self.travel = finite_or(self.travel, 0.0).clamp(0.001, LARGEST);
        self.spring = finite_or(self.spring, 2.5).clamp(0.1, 8.0);
        self.grip = finite_or(self.grip, 1.0).clamp(0.0, LARGEST);
        Drive {
            push: finite_or(ask.push, 0.0) + 0.0,
            steer: finite_or(ask.steer, 0.0) + 0.0,
            brake: finite_or(ask.brake, 0.0).clamp(0.0, 1.0),
        }
    }

    fn asks_anew(&mut self, ask: Drive) -> bool {
        let asked = [
            ask.push,
            ask.steer,
            ask.brake,
            self.travel,
            self.spring,
            self.grip,
        ];
        let before = std::mem::replace(&mut self.asked, asked);
        ask.push != 0.0 || asked.map(f32::to_bits) != before.map(f32::to_bits)
    }

    fn lifted(&self, world: &World) -> bool {
        let Some(body) = world.piece(self.body).filter(|body| body.asleep()) else {
            return false;
        };
        let moves = |id: PieceId, piece: &Piece| id != self.body && piece.stirs();
        self.wheels.iter().any(|wheel| {
            let (hub, reach) = wheel.column(body, self.travel);
            world.nearest(hub, Vec3::NEG_Y, reach, &moves).is_some()
        })
    }

    /// Pushes the car on for one tick: call it before `World::step` with the same `dt` and ground.
    pub fn drive(&mut self, world: &mut World, ask: Drive, dt: f32, ground: Height) {
        let dt = finite_or(dt, 0.0).min(LONGEST);
        let count = u16::try_from(self.wheels.len()).unwrap_or(u16::MAX);
        if count == 0 || dt < SHORTEST {
            return;
        }
        let ask = self.sane(ask);
        world.rouse_leaning();
        if self.asks_anew(ask) || self.lifted(world) {
            world.stir(self.body);
        }
        let Some(body) = world.piece(self.body) else {
            return;
        };
        if body.asleep() || body.kind != Kind::Free {
            return;
        }
        let share = Share {
            count: f32::from(count),
            mass: body.mass() / f32::from(count),
            dt,
            gravity: world.pull(),
        };
        let driving = self.wheels.iter().filter(|wheel| wheel.drives).count();
        let driving = u16::try_from(driving).unwrap_or(u16::MAX).max(1);
        let push = ask.push / f32::from(driving);
        let mut pushes = Vec::with_capacity(self.wheels.len());
        for wheel in &mut self.wheels {
            wheel.sane();
            let from = body.place();
            let (hub, reach) = wheel.column(body, self.travel);
            let upright = from.1.turns(Vec3::Y).y > UPRIGHT;
            let under = below(world, self.body, hub, reach, ground).filter(|_| upright);
            wheel.steered = if wheel.steers { ask.steer } else { 0.0 };
            wheel.grounded = under.is_some();
            let push = if wheel.drives { push } else { 0.0 };
            let Some(under) = under else {
                wheel.up = -self.travel;
                wheel.held = [0.0; 2];
                continue;
            };
            let tyre = Tyre {
                body,
                other: under.on.and_then(|on| world.piece(on)),
                under: &under,
                share: &share,
            };
            wheel.up = (wheel.radius + self.travel - under.far).clamp(-self.travel, self.travel);
            let lift = tyre.lift(wheel, self.travel, self.spring);
            let by = tyre.roll(wheel, (push, ask.brake), lift, self.grip);
            pushes.push((under.on, under.at, under.normal * lift + by));
        }
        world.stand(self.body, pushes);
    }
}

impl World {
    fn stand(&mut self, car: PieceId, pushes: Vec<(Option<PieceId>, Vec3, Vec3)>) {
        for (on, at, by) in pushes {
            self.lean(car, by, at);
            if by != Vec3::ZERO {
                self.leaning.push([car, on.unwrap_or(NOTHING)]);
            }
            let Some(on) = on else { continue };
            if self.piece(on).is_some_and(|on| on.mass() > 0.0) {
                self.lean(on, -by, at);
            }
        }
    }

    pub(crate) fn rouse_leaning(&mut self) {
        for i in 0..self.leaning.len() {
            if let Some(pair) = self.leaning.get(i) {
                self.rouse_pair(pair.map(|id| index(id.slot)));
            }
        }
    }

    pub(crate) fn forget_leaning(&mut self) {
        let mut leaning = std::mem::take(&mut self.leaning);
        leaning.retain(|[car, _]| self.piece(*car).is_some_and(Piece::asleep));
        self.leaning = leaning;
    }
}

struct Tyre<'a> {
    body: &'a Piece,
    other: Option<&'a Piece>,
    under: &'a Under,
    share: &'a Share,
}

impl Tyre<'_> {
    fn speed(&self) -> Vec3 {
        let at = self.under.at;
        let other = self.other.map_or(Vec3::ZERO, |on| on.velocity_at(at));
        self.body.velocity_at(at) - other
    }

    fn lift(&self, wheel: &Wheel, travel: f32, spring: f32) -> f32 {
        let rate = TAU * spring;
        let (far, normal) = (self.under.far, self.under.normal);
        let pressed = wheel.radius + travel - far;
        let slowed = 2.0 * DAMPING * rate * self.speed().dot(normal);
        let hard = (wheel.radius - far).max(0.0) * HARD / self.share.dt;
        let lift = self.share.gravity.length() + rate * rate * pressed - slowed + hard;
        let gives = self.other.map_or(0.0, |on| on.gives(self.under.at, normal));
        let most = if gives > 0.0 {
            SHOVE / (gives * self.share.dt)
        } else {
            f32::MAX
        };
        (lift.max(0.0) * self.share.mass).min(most)
    }

    fn roll(&self, wheel: &mut Wheel, (push, brake): (f32, f32), lift: f32, grip: f32) -> Vec3 {
        let (at, normal, dt) = (self.under.at, self.under.normal, self.share.dt);
        let turn = self.body.place().1 * Quat::from_rotation_y(wheel.steered);
        let flat = |way: Vec3| (way - normal * way.dot(normal)).normalize_or_zero();
        let ahead = flat(turn.turns(Vec3::Z));
        let aside = normal.cross(ahead);
        let speed = self.speed();
        let stop = |way: Vec3| {
            let give = self.body.gives(at, way) + self.other.map_or(0.0, |on| on.gives(at, way));
            let most = if give > 0.0 { 1.0 / give } else { 0.0 };
            -speed.dot(way) * most / (self.share.count * dt)
        };
        let slowed = lift * (grip * brake + if push == 0.0 { ROLLING } else { 0.0 });
        let braked = (wheel.held[0] + stop(ahead)).clamp(-slowed, slowed);
        let across = wheel.held[1] + stop(aside);
        wheel.rolled = (wheel.rolled + speed.dot(ahead) * dt / wheel.radius.max(0.01)) % TAU;
        let by = Vec2::new(push + braked, across).clamp_length_max(grip * lift);
        let keep = |held: f32, now: f32| held + (now - held) * KEPT;
        wheel.held = [
            keep(wheel.held[0], (by.x - push).clamp(-slowed, slowed)),
            keep(wheel.held[1], by.y),
        ];
        ahead * by.x + aside * by.y
    }
}
