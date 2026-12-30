pub fn encoded(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

pub fn light(encoded: f32) -> f32 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::{encoded, light};

    #[test]
    fn every_byte_comes_back_from_linear_light() {
        for byte in 0..=u8::MAX {
            let share = f32::from(byte) / 255.0;
            let back = encoded(light(share)) * 255.0;
            assert!((back - f32::from(byte)).abs() < 0.001, "{byte}: {back}");
        }
        assert!((light(0.5) - 0.214_041).abs() < 1e-5);
    }

    proptest::proptest! {
        #[test]
        fn prop_light_and_its_encoding_undo_each_other_and_only_rise(
            one in 0.0..=1.0_f32,
            other in 0.0..=1.0_f32,
        ) {
            proptest::prop_assert!((encoded(light(one)) - one).abs() < 1e-5);
            proptest::prop_assert!((light(encoded(one)) - one).abs() < 1e-5);
            for change in [encoded, light] {
                let (low, high) = (change(one.min(other)), change(one.max(other)));
                proptest::prop_assert!(low <= high && low >= 0.0 && high <= 1.0);
            }
        }
    }
}
