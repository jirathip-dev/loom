#[cfg(kani)]
mod proofs;

use crate::colour::encoded;
use crate::number::{byte, index};

/// A frame as it was drawn, titles and all, before a video is made of it: red, green and blue in linear light with the colours of BT.709, 0 to 1, row by row from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Raw {
    size: (u32, u32),
    pub(crate) light: Vec<[f32; 3]>,
}

fn cells((width, height): (u32, u32)) -> usize {
    index(u64::from(width) * u64::from(height))
}

impl Raw {
    /// `None` if `size` has no pixels, or `light` is not as many as it says.
    #[must_use]
    pub fn new(size: (u32, u32), light: Vec<[f32; 3]>) -> Option<Self> {
        let fits = size.0 > 0 && size.1 > 0 && light.len() == cells(size);
        fits.then_some(Self { size, light })
    }

    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        self.size
    }

    #[must_use]
    pub fn light(&self) -> &[[f32; 3]] {
        &self.light
    }

    /// How many bytes `bytes` gives for a frame of `size`.
    #[must_use]
    pub fn long(size: (u32, u32)) -> usize {
        cells(size).saturating_mul(12)
    }

    /// The frame as `ffmpeg` calls `gbrpf32le`: all of its green, then its blue, then its red, each an `f32`, low byte first.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let plane = |part: fn(&[f32; 3]) -> f32| self.light.iter().map(part);
        let green = plane(|[_, green, _]| *green);
        let blue = plane(|[.., blue]| *blue);
        let red = plane(|[red, ..]| *red);
        let mut bytes = Vec::with_capacity(Self::long(self.size));
        bytes.extend(green.chain(blue).chain(red).flat_map(f32::to_le_bytes));
        bytes
    }

    /// The frame that `bytes` gave; `None` if `size` has no pixels, or they are not as many as it needs.
    #[must_use]
    pub fn from_bytes(size: (u32, u32), bytes: &[u8]) -> Option<Self> {
        let (values, rest) = bytes.as_chunks::<4>();
        let cells = cells(size);
        if !rest.is_empty() || values.len() != cells.checked_mul(3)? {
            return None;
        }
        let (green, others) = values.split_at_checked(cells)?;
        let (blue, red) = others.split_at_checked(cells)?;
        let pixels = red.iter().zip(green).zip(blue);
        let light =
            pixels.map(|((red, green), blue)| [*red, *green, *blue].map(f32::from_le_bytes));
        Self::new(size, light.collect())
    }

    /// The frame as a video shows it and `Film::export` reads it: RGBA8 in sRGB, the alpha full.
    #[must_use]
    pub fn pixels(&self) -> Vec<u8> {
        let shown = |light: f32| byte(encoded(light) * 255.0);
        let pixel =
            |[red, green, blue]: &[f32; 3]| [shown(*red), shown(*green), shown(*blue), u8::MAX];
        self.light.iter().flat_map(pixel).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Raw;

    #[test]
    fn a_raw_frame_comes_back_from_its_bytes_bit_for_bit() {
        let light = vec![[-0.0, 0.25, 1.0], [5.96e-8, 0.1, 0.5]];
        let raw = Raw::new((2, 1), light).unwrap();
        let bytes = raw.bytes();
        let own: Vec<_> = [0.25_f32, 0.1, 1.0, 0.5, -0.0, 5.96e-8]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        assert_eq!(bytes, own, "green, blue, red");
        assert_eq!(bytes.len(), Raw::long((2, 1)));
        assert_eq!(Raw::from_bytes((2, 1), &bytes).unwrap().bytes(), bytes);
        assert_eq!(Raw::from_bytes((1, 2), &bytes).unwrap().size(), (1, 2));
        let long = [&bytes[..], &[0; 4]].concat();
        for (size, bytes) in [
            ((2, 1), &bytes[..23]),
            ((3, 1), &bytes),
            ((2, 1), &[]),
            ((2, 1), &long[..25]),
            ((2, 1), &long),
        ] {
            assert!(Raw::from_bytes(size, bytes).is_none());
        }
        assert!(Raw::new((2, 2), vec![[0.0; 3]; 3]).is_none());
        assert!(Raw::from_bytes((u32::MAX, u32::MAX), &bytes).is_none());
        for empty in [(0, 8), (8, 0), (0, 0)] {
            assert!(Raw::new(empty, vec![]).is_none(), "{empty:?}");
            assert!(Raw::from_bytes(empty, &[]).is_none(), "{empty:?}");
        }
    }

    #[test]
    fn a_raw_frame_is_shown_in_srgb() {
        let light = vec![[0.0, 0.215_861, 1.0], [-1.0, f32::NAN, 9.0]];
        let raw = Raw::new((2, 1), light).unwrap();
        assert_eq!(raw.pixels(), [0, 128, 255, 255, 0, 0, 255, 255]);
    }
}
