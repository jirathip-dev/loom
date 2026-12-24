#[cfg(kani)]
mod proofs;

/// A sound's position: full volume within `near`, silent from `far` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: [f32; 3],
    pub near: f32,
    pub far: f32,
}

/// Where the ears are and which way is right of them, at any length.
#[derive(Clone, Copy, Debug, PartialEq)]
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
        let ([ax, ay, az], [bx, by, bz]) = (place.at, self.at);
        let away = [(ax, bx), (ay, by), (az, bz)].map(|(a, b)| f64::from(a) - f64::from(b));
        let right = self.right.map(f64::from);
        let (distance, length) = (dot(away, away).sqrt(), dot(right, right).sqrt());
        let near = f64::from(place.near).max(0.0);
        let far = f64::from(place.far).max(near);
        let kept = kept(distance, near, far);
        let side = if distance > 0.0 && length > 0.0 {
            dot(away, right) / (length * distance.max(near))
        } else {
            0.0
        };
        (narrow(kept * kept), narrow(side.clamp(-1.0, 1.0)))
    }
}

fn kept(distance: f64, near: f64, far: f64) -> f64 {
    if distance <= near {
        1.0
    } else if distance >= far {
        0.0
    } else {
        (far - distance) / (far - near)
    }
}

fn dot([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> f64 {
    ax * bx + ay * by + az * bz
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "both callers' values lie within [-1, 1]"
)]
const fn narrow(value: f64) -> f32 {
    value as f32
}
