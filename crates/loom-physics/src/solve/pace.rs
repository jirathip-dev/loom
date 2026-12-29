use super::Step;
use glam::Vec3;
use serde::{Deserialize, Serialize};

const HERTZ: f32 = 60.0;
const REMEMBERED: f32 = 0.02;
const STIFFENS: f32 = 2.0;

fn share(dt: f32, over: f32) -> f32 {
    dt / (dt + over)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pace {
    within: f32,
    hertz: f32,
}

impl Pace {
    pub const fn hertz(self) -> f32 {
        self.hertz
    }

    pub fn change(&mut self, step: &Step) -> bool {
        let limit = HERTZ.min(0.25 / step.h);
        let rise = (limit - self.hertz) * share(step.dt(), STIFFENS);
        self.hertz = if self.hertz > 0.0 {
            limit.min(self.hertz + rise)
        } else {
            limit
        };
        let before = std::mem::replace(&mut self.within, step.h);
        before > 0.0 && before.to_bits() != step.h.to_bits()
    }
}

/// The force of late, once a step gave `impulse` in its last part.
pub fn of_late(before: Option<Vec3>, impulse: Vec3, step: &Step) -> Vec3 {
    let now = impulse / step.h;
    before.map_or(now, |before| before.lerp(now, share(step.dt(), REMEMBERED)))
}

#[cfg(test)]
mod tests {
    use super::{Pace, Step, Vec3};

    #[test]
    fn it_stiffens_by_and_by_when_the_parts_of_a_step_get_shorter() {
        let mut pace = Pace::default();
        for (h, wanted) in [(1.0, (false, 0.25)), (0.25, (true, 0.625))] {
            let (count, gravity) = (8, Vec3::ZERO);
            let changed = pace.change(&Step { h, count, gravity });
            assert_eq!((changed, pace.hertz()), wanted);
        }
    }
}
