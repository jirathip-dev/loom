use super::body::Body;
use super::{Motion, Motions};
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

    fn piece(&self, at: usize, (on, roll): (Vec3, Vec3)) -> (Motion, Vec3) {
        let motion = self.motions.get(at);
        (motion, motion.turn * on + roll)
    }

    pub fn place(&self, end: End) -> Vec3 {
        match end {
            End::Still => Vec3::ZERO,
            End::Fixed(at) => at,
            End::Piece(at, on, roll) => {
                let (motion, arm) = self.piece(at, (on, roll));
                motion.at + arm
            }
            End::Soft(at, hook) => {
                let body = self.body(at);
                body.map_or(Vec3::ZERO, |body| body.place(hook))
            }
            End::Posed(at, hook) => {
                let body = self.body(at);
                body.map_or(Vec3::ZERO, |body| body.posed(hook).0)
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

    pub fn apart(&self, [a, b]: [End; 2]) -> Vec3 {
        self.place(b) - self.place(a)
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
