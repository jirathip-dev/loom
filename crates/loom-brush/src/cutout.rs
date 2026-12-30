#[cfg(kani)]
mod proofs;

use crate::units;

/// The RGBA8 picture of something with a clear ground, from one picture of it on black and one on a bright grey or white ground. The brightest colour of the second is taken for its ground; the alpha of neither is read.
#[must_use]
pub fn cut_out(dark: &[u8], bright: &[u8]) -> Vec<u8> {
    let (dark, bright) = (dark.as_chunks::<4>().0, bright.as_chunks::<4>().0);
    let ground = bright.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).max();
    let ground = ground.map_or(255., f32::from).max(1.);
    let pairs = dark.iter().zip(bright);
    let cut = pairs.flat_map(|(dark, bright)| {
        let through = dark.iter().zip(bright).take(3);
        let through = through.map(|(a, b)| (f32::from(*b) - f32::from(*a)) / ground);
        let solid = (1. - through.fold(0., f32::max)).clamp(0., 1.);
        let alpha = units::channel((solid * 255.).round());
        if alpha == 0 {
            return [0; 4];
        }
        let [r, g, b, _] = dark.map(|c| units::channel((f32::from(c) / solid).round()));
        [r, g, b, alpha]
    });
    cut.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_hides_the_ground_is_solid_and_what_lets_it_through_is_clear() {
        let dark = [90, 60, 30, 255, 0, 0, 0, 255, 45, 30, 15, 255];
        let bright = [90, 60, 30, 255, 255, 255, 255, 255, 172, 157, 142, 255];
        let cut = cut_out(&dark, &bright);
        let [solid, clear, half] = cut.as_chunks::<4>().0 else {
            unreachable!("three pixels in, three out");
        };
        assert_eq!(solid, &[90, 60, 30, 255]);
        assert_eq!(clear, &[0, 0, 0, 0]);
        assert_eq!(half, &[90, 60, 30, 128], "half through, in its own colour");
        assert_eq!(cut_out(&[], &[]).len(), 0);
        assert_eq!(cut_out(&[0; 4], &[0; 4]).len(), 4);
    }

    #[test]
    fn a_ground_that_is_not_white_is_clear_whatever_the_alpha() {
        let dark = [0, 0, 0, 255, 40, 20, 0, 255, 90, 60, 30, 255];
        let bright = [220, 220, 220, 255, 150, 130, 110, 255, 90, 60, 30, 255];
        let cut = [0, 0, 0, 0, 80, 40, 0, 128, 90, 60, 30, 255];
        assert_eq!(cut_out(&dark, &bright), cut);
    }

    #[test]
    fn the_faintest_edge_keeps_its_own_colour() {
        let dark = [0, 0, 0, 255, 2, 0, 0, 255, 0, 1, 0, 255];
        let bright = [255, 255, 255, 255, 255, 253, 253, 255, 254, 255, 254, 255];
        let cut = [0, 0, 0, 0, 255, 0, 0, 2, 0, 255, 0, 1];
        assert_eq!(cut_out(&dark, &bright), cut);
    }
}
