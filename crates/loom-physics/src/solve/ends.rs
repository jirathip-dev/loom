use super::body::Body;
use super::{Motion, Motions};
use crate::turn::Turn;
use glam::Vec3;

/// What one side of a push is.
#[derive(Clone, Copy, Debug, Default)]
pub enum End {
    #[default]
    Still,
    Fixed(Vec3),
    Piece(usize, Vec3, Vec3),
    Soft(usize, usize),
    Posed(usize, usize),
}

/// Where an end is: where it stood, and how far it has gone from there. Far out in the world the two together could not tell so short a way.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stood {
    pub at: Vec3,
    pub gone: Vec3,
}

impl From<Vec3> for Stood {
    fn from(at: Vec3) -> Self {
        let gone = Vec3::ZERO;
        Self { at, gone }
    }
}

impl Stood {
    pub fn on(self, by: Vec3) -> Self {
        Self {
            gone: self.gone + by,
            ..self
        }
    }

    pub fn to(self, other: Self) -> Vec3 {
        other.at - self.at + (other.gone - self.gone)
    }
}

/// All that moves in one step, hard and soft.
pub struct Field<'a, 'b> {
    pub motions: &'a mut Motions,
    pub bodies: &'a mut [Option<Box<dyn Body + 'b>>],
}

impl Field<'_, '_> {
    fn body(&self, at: usize) -> Option<&dyn Body> {
        let body = self.bodies.get(at)?.as_ref()?;
        Some(&**body)
    }

    /// In how many strides an end goes through a part of a step of `h`; none if it goes in one.
    pub fn strides(&self, end: End, h: f32) -> u8 {
        match end {
            End::Soft(at, _) => self.body(at).map_or(0, |body| body.strides(h)),
            End::Still | End::Fixed(_) | End::Piece(..) | End::Posed(..) => 0,
        }
    }

    /// How far apart two are once `gone` seconds of a part of a step of `h` have passed. What goes in strides is there already.
    pub fn apart_by(&self, ends: [End; 2], (gone, h): (f32, f32)) -> Vec3 {
        let [a, b] = ends.map(|end| {
            if self.strides(end, h) > 0 {
                return self.place(end);
            }
            if let End::Soft(at, hook) = end {
                let body = self.body(at);
                return body.map_or(Stood::default(), |body| body.ahead(hook, gone));
            }
            self.place(end).on(self.speed(end) * gone)
        });
        a.to(b)
    }

    /// How far a `shift` by one parts them.
    pub fn shifts(&self, ends: [End; 2], h: f32) -> f32 {
        let own = ends.into_iter().filter(|end| self.strides(*end, h) > 0);
        own.map(|end| self.moves(end, Vec3::X).x).sum()
    }

    /// Parts two at once, giving them no speed: only what goes in strides is moved.
    pub fn shift(&mut self, ends: [End; 2], by: Vec3) {
        for (end, by) in ends.into_iter().zip([-by, by]) {
            if let End::Soft(at, hook) = end
                && let Some(body) = self.bodies.get_mut(at).and_then(Option::as_mut)
            {
                body.shift(hook, by);
            }
        }
    }

    fn piece(&self, at: usize, (on, roll): (Vec3, Vec3)) -> (Motion, Vec3) {
        let motion = self.motions.get(at);
        (motion, motion.turn.turns(on) + roll)
    }

    pub fn place(&self, end: End) -> Stood {
        match end {
            End::Still => Stood::default(),
            End::Fixed(at) => at.into(),
            End::Piece(at, on, roll) => {
                let (motion, arm) = self.piece(at, (on, roll));
                (motion.at + arm).into()
            }
            End::Soft(at, hook) => {
                let body = self.body(at);
                body.map_or(Stood::default(), |body| body.place(hook))
            }
            End::Posed(at, hook) => {
                let body = self.body(at);
                body.map_or(Stood::default(), |body| body.posed(hook).0)
            }
        }
    }

    pub fn speed(&self, end: End) -> Vec3 {
        match end {
            End::Still | End::Fixed(_) => Vec3::ZERO,
            End::Piece(at, on, roll) => {
                let (motion, arm) = self.piece(at, (on, roll));
                motion.speed_at(arm)
            }
            End::Soft(at, hook) => {
                let body = self.body(at);
                body.map_or(Vec3::ZERO, |body| body.speed(hook))
            }
            End::Posed(at, hook) => {
                let body = self.body(at);
                body.map_or(Vec3::ZERO, |body| body.posed(hook).1)
            }
        }
    }

    /// How fast an end is about to go: one that a pose takes along, as fast as that makes it.
    pub fn driven(&self, end: End) -> Vec3 {
        match end {
            End::Posed(at, hook) => {
                let body = self.body(at);
                body.map_or(Vec3::ZERO, |body| body.driven(hook))
            }
            _ => self.speed(end),
        }
    }

    /// How a push on this end moves it.
    pub fn moves(&self, end: End, push: Vec3) -> Vec3 {
        match end {
            End::Still | End::Fixed(_) | End::Posed(..) => Vec3::ZERO,
            End::Piece(at, on, roll) => {
                let (motion, arm) = self.piece(at, (on, roll));
                push * motion.lightness + (motion.ease * arm.cross(push)).cross(arm)
            }
            End::Soft(at, hook) => {
                let body = self.body(at);
                body.map_or(Vec3::ZERO, |body| body.moves(hook, push))
            }
        }
    }

    fn push(&mut self, end: End, push: Vec3) {
        match end {
            End::Still | End::Fixed(_) | End::Posed(..) => {}
            End::Piece(at, on, roll) => {
                let (mut motion, arm) = self.piece(at, (on, roll));
                motion.push(push, arm);
                self.motions.set(at, motion);
            }
            End::Soft(at, hook) => {
                if let Some(body) = self.bodies.get_mut(at).and_then(Option::as_mut) {
                    body.push(hook, push);
                }
            }
        }
    }

    /// Tells each of two if the other is `firm` and holds it off.
    pub fn halt(&mut self, ends: [End; 2], [one, other]: [bool; 2]) {
        for (end, firm) in ends.into_iter().zip([other, one]) {
            if let End::Soft(at, hook) = end
                && let Some(body) = self.bodies.get_mut(at).and_then(Option::as_mut)
                && firm
            {
                body.halt(hook);
            }
        }
    }

    pub fn apart(&self, [a, b]: [End; 2]) -> Vec3 {
        self.place(a).to(self.place(b))
    }

    pub fn parting(&self, [a, b]: [End; 2]) -> Vec3 {
        self.speed(b) - self.speed(a)
    }

    pub fn give(&self, ends: [End; 2], way: Vec3) -> f32 {
        let each = ends.map(|end| self.moves(end, way).dot(way));
        each[0] + each[1]
    }

    pub fn part(&mut self, [a, b]: [End; 2], push: Vec3) {
        if push != Vec3::ZERO {
            self.push(a, -push);
            self.push(b, push);
        }
    }
}
