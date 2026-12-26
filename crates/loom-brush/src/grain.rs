use crate::units;

/// Scattered bits that always follow from the same two numbers.
#[must_use]
pub const fn hash(x: i32, z: i32) -> u32 {
    let mut v =
        x.cast_unsigned().wrapping_mul(0x931e_8875) ^ z.cast_unsigned().wrapping_mul(0x9e37_79b9);
    v = (v ^ (v >> 16)).wrapping_mul(0x85eb_ca6b);
    v = (v ^ (v >> 13)).wrapping_mul(0xc2b2_ae35);
    v ^ (v >> 16)
}

/// A number from 0 to 1 out of the low 16 bits of a hash.
#[must_use]
pub const fn rand(v: u32) -> f32 {
    units::whole(v & 0xffff) / 65535.
}

/// `t` of the way from `a` to `b`.
#[must_use]
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Rises smoothly from 0 at `a` to 1 at `b`.
#[must_use]
pub fn ramp(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Smooth noise from -0.5 to 0.5, with one bump a unit.
#[must_use]
pub fn noise(x: f32, z: f32) -> f32 {
    let (left, top) = (x.floor(), z.floor());
    let (horizontal, vertical) = (ramp(0., 1., x - left), ramp(0., 1., z - top));
    let (column, base) = (units::sample(left), units::sample(top));
    let next = column.wrapping_add(1);
    let row = |n| mix(rand(hash(column, n)), rand(hash(next, n)), horizontal);
    mix(row(base), row(base.wrapping_add(1)), vertical) - 0.5
}

/// A colour `share` of the way to another.
#[must_use]
pub fn blend(from: u32, to: u32, share: f32) -> u32 {
    let share = share.clamp(0.0, 1.0);
    let mix =
        |(a, b): (u8, u8)| units::channel(f32::from(a) + (f32::from(b) - f32::from(a)) * share);
    let mut both = from.to_be_bytes().into_iter().zip(to.to_be_bytes());
    u32::from_be_bytes(std::array::from_fn(|_| both.next().map_or(0, mix)))
}

/// A colour as one of many pieces has it: a little lighter or darker than the rest.
#[must_use]
pub fn tone(tint: u32, bits: u32, most: f32) -> u32 {
    let off = (rand(bits) - 0.5) * 2.0 * most;
    let to = if off > 0.0 { 0x00ff_f0d8 } else { 0x0028_1a18 };
    blend(tint, to, off.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_holds_at_any_finite_place() {
        for far in [2_147_483_648., -2_147_483_648., f32::MAX, f32::MIN] {
            for (x, z) in [(far, 0.), (0., far), (far, far)] {
                let bump = noise(x, z);
                assert!((-0.5..=0.5).contains(&bump), "{bump} at {x}, {z}");
            }
        }
    }
}
