use std::iter::successors;
use wgpu::util::{DeviceExt, TextureDataOrder};
use wgpu::{Device, Queue, TextureDimension, TextureFormat, TextureUsages, TextureView};

type Picture = (Vec<[u8; 4]>, (u32, u32));

/// The view of a new RGBA8 texture holding `texels` and its smaller copies, each half the one before, down to a single texel. Texels that are missing are 0.
#[must_use]
pub fn upload_levels(
    device: &Device,
    queue: &Queue,
    label: &str,
    (texels, size): (&[u8], (u32, u32)),
) -> TextureView {
    let whole = super::extent(size);
    let levels = whole.max_mips(TextureDimension::D2);
    let (given, _) = texels.as_chunks::<4>();
    let first = (given.to_vec(), (whole.width, whole.height));
    let all = successors(Some(first), |last| Some(halved(last)));
    let count = usize::try_from(levels).unwrap_or(0);
    let data: Vec<[u8; 4]> = all.take(count).flat_map(filled_up).collect();
    let about = wgpu::TextureDescriptor {
        label: Some(label),
        size: whole,
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING.union(TextureUsages::COPY_SRC),
        view_formats: &[],
    };
    let order = TextureDataOrder::MipMajor;
    let bytes = bytemuck::cast_slice(&data);
    let texture = device.create_texture_with_data(queue, &about, order, bytes);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn filled_up((mut texels, (width, height)): Picture) -> Vec<[u8; 4]> {
    let many = u64::from(width).saturating_mul(u64::from(height));
    texels.resize(usize::try_from(many).unwrap_or(0), [0; 4]);
    texels
}

fn under(at: u64, from: u64, to: u64) -> impl Iterator<Item = (u64, u64)> + Clone {
    let (start, end) = (at * from, (at + 1) * from);
    (start / to..end.div_ceil(to)).map(move |texel| {
        let (left, right) = (start.max(texel * to), end.min((texel + 1) * to));
        (texel, right - left)
    })
}

fn halved((texels, (width, height)): &Picture) -> Picture {
    let (across, down) = ((width / 2).max(1), (height / 2).max(1));
    let [from_x, from_y, to_x, to_y] = [*width, *height, across, down].map(u64::from);
    let area = from_x * from_y;
    let places = (0..to_y).flat_map(|y| (0..to_x).map(move |x| (x, y)));
    let means = places.map(|(x, y)| {
        let mut sums = [area / 2; 4];
        for (row, tall) in under(y, from_y, to_y) {
            for (column, wide) in under(x, from_x, to_x) {
                let place = usize::try_from(row * from_x + column).ok();
                let texel = place.and_then(|place| texels.get(place));
                for (sum, channel) in sums.iter_mut().zip(texel.copied().unwrap_or_default()) {
                    *sum += u64::from(channel) * wide * tall;
                }
            }
        }
        sums.map(|sum| u8::try_from(sum / area).unwrap_or(u8::MAX))
    });
    (means.collect(), (across, down))
}

#[cfg(test)]
mod tests {
    use super::{Picture, halved};
    use proptest::collection::vec;
    use proptest::prelude::*;
    use std::iter::successors;

    fn greys(texels: &[u8]) -> Vec<[u8; 4]> {
        texels.iter().map(|grey| [*grey, 0, 255, *grey]).collect()
    }

    fn mean((texels, _): &Picture, channel: usize) -> f64 {
        let sum: f64 = texels.iter().map(|texel| f64::from(texel[channel])).sum();
        sum / f64::from(u32::try_from(texels.len()).unwrap())
    }

    fn last(first: Picture) -> [u8; 4] {
        let smaller = |one: &Picture| (one.1 != (1, 1)).then(|| halved(one));
        successors(Some(first), smaller).last().unwrap().0[0]
    }

    fn pictures() -> impl Strategy<Value = Picture> {
        (1..20_u32, 1..20_u32).prop_flat_map(|(width, height)| {
            let many = usize::try_from(width * height).unwrap();
            vec(any::<[u8; 4]>(), many).prop_map(move |texels| (texels, (width, height)))
        })
    }

    proptest! {
        #[test]
        fn prop_a_smaller_copy_is_half_as_large_and_as_bright(first in pictures()) {
            let next = halved(&first);
            let (width, height) = first.1;
            prop_assert_eq!(next.1, ((width / 2).max(1), (height / 2).max(1)));
            prop_assert_eq!(next.0.len(), usize::try_from(next.1.0 * next.1.1).unwrap());
            for channel in 0..4 {
                let (before, after) = (mean(&first, channel), mean(&next, channel));
                prop_assert!((before - after).abs() < 0.501, "{} then {}", before, after);
            }
        }
    }

    #[test]
    fn each_smaller_texel_is_the_mean_of_its_four() {
        let (texels, size) = halved(&(greys(&[0, 10, 200, 255, 20, 30, 255, 255]), (4, 2)));
        assert_eq!((texels, size), (greys(&[15, 241]), (2, 1)));
    }

    #[test]
    fn an_odd_side_shares_its_middle_texel_between_both_halves() {
        let texels = greys(&[10, 20, 30, 40, 50]);
        for (size, half) in [((5, 1), (2, 1)), ((1, 5), (1, 2))] {
            assert_eq!(halved(&(texels.clone(), size)), (greys(&[18, 42]), half));
        }
        let ninth = [0, 0, 0, 0, 0, 0, 0, 0, 90];
        assert_eq!(halved(&(greys(&ninth), (3, 3))), (greys(&[10]), (1, 1)));
    }

    #[test]
    fn texels_that_are_missing_count_as_nothing() {
        let (texels, _) = halved(&(vec![[90; 4]; 2], (3, 1)));
        assert_eq!(texels, [[60; 4]]);
    }

    #[test]
    fn the_last_copy_is_the_same_wherever_a_repeating_stripe_starts() {
        for size in [
            (12, 12),
            (12, 5),
            (7, 24),
            (48, 12),
            (100, 60),
            (12, 1),
            (1, 12),
        ] {
            for (along, is_across) in [(size.0, true), (size.1, false)] {
                let stripe = u32::div_ceil(along, 3);
                let shifted = (0..along).map(|by| {
                    let places = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
                    let bright = places.map(|(x, y)| {
                        let at = if is_across { x } else { y };
                        if (at + by) % along < stripe { 240 } else { 30 }
                    });
                    let first = (greys(&bright.collect::<Vec<u8>>()), size);
                    (mean(&first, 0), f64::from(last(first)[0]))
                });
                for (whole, seen) in shifted {
                    assert!((whole - seen).abs() <= 2.0, "{size:?}: {seen}, not {whole}");
                }
            }
        }
    }
}
