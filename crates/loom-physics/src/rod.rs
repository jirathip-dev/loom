use crate::meet::along;
use glam::Vec3;

/// A ball that goes along a line and grows evenly on its way: at its start it has `radius`, at its end `more` than that. Cut anywhere, its parts together are the same as the whole.
#[derive(Clone, Copy, Debug)]
pub struct Rod {
    pub from: Vec3,
    pub to: Vec3,
    pub radius: f32,
    pub more: f32,
}

impl Rod {
    /// One that is as thick from its start to its end.
    pub const fn even(from: Vec3, to: Vec3, radius: f32) -> Self {
        let more = 0.0;
        Self {
            from,
            to,
            radius,
            more,
        }
    }

    pub fn is_even(&self) -> bool {
        self.more.abs() <= 0.0
    }

    pub fn is_ball(&self) -> bool {
        self.from == self.to
    }

    pub fn moved(self, by: Vec3) -> Self {
        Self {
            from: self.from + by,
            to: self.to + by,
            ..self
        }
    }

    pub fn at(&self, share: f32) -> Vec3 {
        self.from + (self.to - self.from) * share
    }

    pub fn thick(&self, share: f32) -> f32 {
        self.radius + self.more * share
    }

    pub fn thickest(&self) -> f32 {
        self.radius.max(self.thick(1.0))
    }

    /// How much it grows for each metre along it: from 1 on, one of its ends holds all of it.
    pub fn leans(&self) -> f32 {
        let long = self.from.distance(self.to);
        self.more / long.max(f32::MIN_POSITIVE)
    }

    /// How far along it the ball is whose outside is nearest to `at`, from 0 to 1. Where it grows, that is not the one straight under `at`.
    pub fn under(&self, at: Vec3) -> f32 {
        if self.is_even() {
            return along(self.from, self.to, at);
        }
        let leans = self.leans();
        if leans.abs() >= 1.0 {
            return if leans.is_sign_positive() { 1.0 } else { 0.0 };
        }
        let way = self.to - self.from;
        let long = way.length();
        let way = way / long;
        let on = (at - self.from).dot(way);
        let aside = (at - self.from - way * on).length();
        let rise = (1.0 - leans * leans).max(f32::MIN_POSITIVE).sqrt();
        ((on + aside * leans / rise) / long).clamp(0.0, 1.0)
    }

    /// How far its outside is from `at`: less than nothing if that is in it.
    pub fn off(&self, at: Vec3) -> f32 {
        let share = self.under(at);
        self.at(share).distance(at) - self.thick(share)
    }
}
