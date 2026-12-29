use glam::DVec2;

const ROUNDING: f64 = 1.2e-7;
const TERMS: u8 = 24;
/// How much of a whole step or drop may be missing for it to count as whole. It is only what the sums of a long run are off by.
pub const SURE: f64 = 1e-9;

/// The seconds of a step or of the rest of one, and how many before its end it is broken off.
#[derive(Clone, Copy, Debug)]
pub struct Time {
    pub h: f64,
    pub stop: f64,
}

/// The simplest fraction that `of` may stand for, as 1/60 or 0.7, which it can only come near to. So sums of it do not drift.
pub fn exact(of: f32) -> f64 {
    let of = f64::from(of);
    let (mut over, mut under) = ((1.0, 0.0), (0.0, 1.0));
    let mut rest = of;
    for _ in 0..TERMS {
        let whole = rest.floor();
        over = (whole * over.0 + over.1, over.0);
        under = (whole * under.0 + under.1, under.0);
        let near = over.0 / under.0;
        if (near - of).abs() <= of.abs() * ROUNDING {
            return near;
        }
        rest = (rest - whole).recip();
    }
    of
}

pub fn short(of: f64) -> f32 {
    DVec2::splat(of).as_vec2().x
}

/// Saves a long number by its bits, as not every format reads back the last digit.
pub mod bits {
    use serde::{Deserialize, Deserializer, Serializer};

    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde hands it over so")]
    pub fn serialize<S: Serializer>(of: &f64, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_u64(of.to_bits())
    }

    pub fn deserialize<'a, D: Deserializer<'a>>(from: D) -> Result<f64, D::Error> {
        u64::deserialize(from).map(f64::from_bits)
    }
}
