use super::{Bead, Soft};
use crate::meet::{STEPS, Spot};
use crate::ray::cast;
use crate::shape::Placed;
use glam::Vec3;

pub const NEAR: f32 = 0.02;
const FACING: f32 = 0.2;

#[derive(Clone, Copy)]
pub struct Ball {
    pub at: Vec3,
    pub by: Vec3,
    pub radius: f32,
    pub out: Vec3,
}

impl Ball {
    pub fn faces(&self, way: Vec3) -> bool {
        self.out.dot(way) > FACING
    }

    pub fn placed(&self) -> Placed {
        Placed::Round {
            from: self.at,
            to: self.at,
            radius: self.radius,
        }
    }

    pub fn skin(&self) -> Placed {
        let at = self.at + self.out * self.radius;
        Placed::Round {
            from: at,
            to: at,
            radius: 0.0,
        }
    }

    fn held(&self, solid: &Placed, side: Vec3) -> Option<Spot> {
        let at = self.at + self.out * self.radius;
        let gap = at.dot(side) - solid.level(side);
        let from = at + side * (NEAR - gap);
        let (far, _) = cast(solid, from, -side)?;
        (far < NEAR - gap).then(|| Spot::here(at - side * (gap * 0.5), side, gap))
    }

    pub fn on(&self, solid: &Placed, side: Option<Vec3>, meet: Meet) -> Vec<Spot> {
        let mut spots = meet(&self.placed());
        if spots.is_empty() {
            return spots;
        }
        let mut skin = Vec::new();
        let side = side.or_else(|| {
            skin = meet(&self.skin());
            let clear = skin.iter().find(|spot| spot.gap > 0.0);
            clear.map(|spot| spot.normal)
        });
        let on_it = |spot: &Spot| side.is_none_or(|side| spot.normal.dot(side) > 0.0);
        spots.retain(|spot| on_it(spot) && self.faces(-spot.normal));
        if !spots.is_empty() {
            return spots;
        }
        if skin.is_empty() {
            skin = meet(&self.skin());
        }
        if !skin.iter().any(on_it)
            && let Some(held) = side.and_then(|side| self.held(solid, side))
        {
            return vec![held];
        }
        skin
    }
}

pub type Meet<'a> = &'a dyn Fn(&Placed) -> Vec<Spot>;

pub struct View {
    pub balls: Vec<Ball>,
    pub stir: f32,
    pub bounds: [Vec3; 2],
}

impl View {
    pub fn of(soft: &Soft, dt: f32) -> Self {
        let ball = |bead: &Bead| {
            let out = soft.out(bead);
            Ball {
                at: soft.at(&bead.on) - out * bead.radius,
                by: bead.on.blend(&soft.speeds) * dt,
                radius: bead.radius,
                out,
            }
        };
        let balls: Vec<Ball> = soft.beads.iter().map(ball).collect();
        let whole = soft.velocity() * dt;
        let stir = balls.iter().map(|ball| ball.by.distance(whole));
        let stir = stir.fold(0.0, f32::max);
        let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let bounds = balls.iter().fold(start, |[low, high], ball| {
            let round = Vec3::splat(ball.radius + NEAR + stir) + ball.by.abs() * STEPS;
            [low.min(ball.at - round), high.max(ball.at + round)]
        });
        Self {
            balls,
            stir,
            bounds,
        }
    }
    /// Those of its balls that are near the box between two corners.
    pub fn near(&self, [low, high]: [Vec3; 2]) -> impl Iterator<Item = &Ball> {
        self.balls.iter().filter(move |ball| {
            let round = Vec3::splat(ball.radius + NEAR);
            ball.at.cmpge(low - round).all() && ball.at.cmple(high + round).all()
        })
    }

    /// Whether the two are no more than a hair apart.
    pub fn touches(&self, other: &Self) -> bool {
        self.near(other.bounds).any(|ball| {
            let apart = |other: &Ball| other.at.distance(ball.at) - other.radius - ball.radius;
            other.balls.iter().any(|other| apart(other) <= NEAR)
        })
    }
}

/// The box in which a soft piece that lies still is met.
pub fn bounds(soft: &Soft) -> [Vec3; 2] {
    View::of(soft, 0.0).bounds
}
