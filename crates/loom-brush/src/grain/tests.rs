use super::*;
use crate::tests::plain::{bits, lerp, share, smooth};

#[test]
fn noise_holds_at_any_finite_place() {
    for far in [2_147_483_648., -2_147_483_648., f32::MAX, f32::MIN] {
        for (x, z) in [(far, 0.), (0., far), (far, far)] {
            let bump = noise(x, z);
            assert!((-0.5..=0.5).contains(&bump), "{bump} at {x}, {z}");
        }
    }
}

#[test]
fn noise_goes_smoothly_between_the_shares_of_the_four_whole_places_about_it() {
    for n in 0..400_i32 {
        let (column, row) = (n % 23 - 11, n / 23 - 8);
        let [across, down] = [n * 7 % 16, n * 5 % 16].map(|part| f64::from(part) / 16.);
        let at = |i, j| share(bits(column + i, row + j), 0);
        let along = |j| lerp(at(0, j), at(1, j), smooth(0., 1., across));
        let wanted = lerp(along(0), along(1), smooth(0., 1., down)) - 0.5;
        let [x, z] = [(column, across), (row, down)]
            .map(|(whole, part)| units::scalar(f64::from(whole) + part));
        let got = noise(x, z);
        assert!(
            (f64::from(got) - wanted).abs() < 1e-5,
            "{x} {z}: {got}, not {wanted}"
        );
    }
}

fn near(got: u32, from: u32, to: u32, share: f64) {
    let bytes = |colour: u32| colour.to_be_bytes().map(f64::from);
    let ends = bytes(from).into_iter().zip(bytes(to));
    for (got, (from, to)) in bytes(got).into_iter().zip(ends) {
        let under = lerp(from, to, share) - got;
        assert!(
            (-0.001..1.001).contains(&under),
            "{got}: {from} to {to} by {share}"
        );
    }
}

#[test]
fn a_blend_takes_each_channel_so_far_and_no_further_than_either_end() {
    let (from, to) = (0x0010_80f0, 0x20ff_4000);
    for step in 0..=32_u8 {
        let share = f32::from(step) / 32.;
        near(blend(from, to, share), from, to, share.into());
    }
    assert_eq!(
        [-1., 0., 1., 9.].map(|share| blend(from, to, share)),
        [from, from, to, to]
    );
}

#[test]
fn a_tone_is_lighter_for_the_high_half_of_the_shares_and_darker_for_the_low() {
    let tint = 0x0080_6040;
    for low in (0..=65_535_u32).step_by(257) {
        let off = 2. * share(low.into(), 0) - 1.;
        let to = if low > 32_767 {
            0x00ff_f0d8
        } else {
            0x0028_1a18
        };
        near(
            tone(tint, low | 0xabcd_0000, 0.5),
            tint,
            to,
            0.5 * off.abs(),
        );
    }
}
