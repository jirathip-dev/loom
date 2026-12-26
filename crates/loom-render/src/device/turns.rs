use super::CASCADES;
use glam::Mat4;

const DRIFT: f32 = 0.02;

#[derive(Default)]
pub(super) struct Turns {
    pub(super) on: bool,
    drawn: Option<[Mat4; CASCADES]>,
    at: usize,
}

impl Turns {
    pub(super) fn next(&self, cascades: &mut [Mat4; CASCADES]) -> [bool; CASCADES] {
        let mut fresh = [true; CASCADES];
        let Some(drawn) = self.drawn.filter(|_| self.on) else {
            return fresh;
        };
        let mut still = true;
        let each = cascades.iter_mut().zip(drawn).zip(&mut fresh);
        for (at, ((cascade, drawn), fresh)) in each.enumerate() {
            let moved = drawn * cascade.inverse();
            still &= moved.abs_diff_eq(Mat4::IDENTITY, DRIFT);
            if still && at != 0 && at != self.at {
                *cascade = drawn;
                *fresh = false;
            }
        }
        fresh
    }

    pub(super) fn forget(&mut self) {
        *self = Self {
            on: self.on,
            ..Self::default()
        };
    }

    pub(super) fn submitted(&mut self, drawn: Option<[Mat4; CASCADES]>) {
        self.drawn = drawn;
        self.at = self.at % (CASCADES - 1) + 1;
    }
}
