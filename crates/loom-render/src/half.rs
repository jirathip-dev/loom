const LEAST_NORMAL: f32 = 1.0 / 16_384.0;
const MOST: f32 = 65_504.0;
const STEP: f32 = 1.0 / 16_777_216.0;

pub(crate) fn from_half(bits: u16) -> f32 {
    let bits = u32::from(bits);
    let (exponent, part) = ((bits >> 10) & 0x1F, bits & 0x3FF);
    let size = if exponent == 0 {
        f32::from(u16::try_from(part).unwrap_or(0)) * STEP
    } else {
        f32::from_bits(((exponent + 112) << 23) | (part << 13))
    };
    if bits >> 15 == 1 { -size } else { size }
}

pub(crate) fn to_half(value: f32) -> u16 {
    let size = if value.is_nan() {
        0.0
    } else {
        value.abs().min(MOST)
    };
    let bits = if size < LEAST_NORMAL {
        crate::coat::whole((size / STEP).round())
    } else {
        ((size.to_bits() + 0x1000) >> 13) - (112 << 10)
    };
    let sign = u16::from(value.is_sign_negative()) << 15;
    u16::try_from(bits).unwrap_or(0) | sign
}

#[cfg(test)]
mod tests {
    use super::{from_half, to_half};

    #[test]
    fn every_finite_half_comes_back_and_a_float_goes_to_the_nearest() {
        for bits in (0..=u16::MAX).filter(|bits| (bits >> 10) & 0x1F != 0x1F) {
            assert_eq!(to_half(from_half(bits)), bits);
        }
        assert_eq!([from_half(0x3C00), from_half(0xC000)], [1.0, -2.0]);
        assert_eq!(from_half(to_half(1e9)), 65_504.0);
        assert_eq!(to_half(f32::NAN), 0);
        assert_eq!(from_half(to_half(0.1)), 0.099_975_586);
    }
}
