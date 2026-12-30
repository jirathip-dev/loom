#[cfg(kani)]
mod proofs;

const ROUNDING: f64 = 1e-9;

/// A sound's position: full volume within `near`, silent from `far` on.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Place {
    pub at: [f32; 3],
    pub near: f32,
    pub far: f32,
}

/// Where the ears are and which way is right of them, at any length.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Listener {
    pub at: [f32; 3],
    pub right: [f32; 3],
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            at: [0.0; 3],
            right: [1.0, 0.0, 0.0],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Heard {
    pub(crate) falloff: f32,
    pub(crate) left: f32,
    pub(crate) right: f32,
}

impl Heard {
    fn panned(falloff: f32, pan: f32) -> Self {
        Self {
            falloff,
            left: falloff * ((1.0 - pan) * 0.5).sqrt(),
            right: falloff * f32::midpoint(1.0, pan).sqrt(),
        }
    }
}

impl Place {
    pub(crate) fn valid(&self) -> bool {
        let [x, y, z] = self.at;
        [x, y, z, self.near, self.far].iter().all(|v| v.is_finite())
    }

    pub(crate) fn of_many(middle: [f64; 3], spread: f64, [near, far]: [f32; 2]) -> Option<Self> {
        let at = middle.map(narrow);
        let place = Self { at, near, far };
        if spread <= 0.0 || !place.valid() {
            return Some(place);
        }
        let edge = f64::from(far.max(near).max(0.0));
        let left = edge * edge * (1.0 - ROUNDING) - spread * (1.0 + ROUNDING);
        let off = away(at.map(f64::from), middle);
        let slack = dot(off, off).sqrt() + ROUNDING * dot(middle, middle).sqrt();
        let far = narrow(left.max(0.0).sqrt() - slack).next_down();
        let near = near.min(far);
        (far > 0.0).then_some(Self { near, far, ..place })
    }
}

impl Listener {
    pub(crate) fn valid(&self) -> bool {
        self.at.iter().chain(&self.right).all(|v| v.is_finite())
    }

    pub(crate) fn hears(&self, place: Option<&Place>) -> Heard {
        let (falloff, pan) = place.map_or((1.0, 0.0), |place| self.falloff_and_pan(place));
        Heard::panned(falloff, pan)
    }

    fn falloff_and_pan(&self, place: &Place) -> (f32, f32) {
        let away = away(place.at.map(f64::from), self.at.map(f64::from));
        let right = self.right.map(f64::from);
        let (distance, length) = (dot(away, away).sqrt(), dot(right, right).sqrt());
        let near = f64::from(place.near).max(0.0);
        let far = f64::from(place.far).max(near);
        let kept = kept(distance, near, far);
        let side = dot(away, right) / (length * distance.max(near));
        let pan = if side.is_nan() {
            0.0
        } else {
            side.clamp(-1.0, 1.0)
        };
        (narrow(kept * kept), narrow(pan))
    }
}

fn kept(distance: f64, near: f64, far: f64) -> f64 {
    if distance <= near {
        1.0
    } else {
        ((far - distance) / (far - near)).max(0.0)
    }
}

fn away([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> [f64; 3] {
    [ax - bx, ay - by, az - bz]
}

fn dot([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    ax * bx + ay * by + az * bz
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a share within [-1, 1], or metres from a place and a far that were f32"
)]
const fn narrow(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests;
