/// Left and right samples at `rate` frames a second as the bytes of a wave file; half a frame at the end, and what is past 4 GiB, is left out, and a `rate` is held to 1 to 536,870,911, all the format can state.
#[must_use]
pub fn wav(heard: &[f32], rate: u32) -> Vec<u8> {
    let most = usize::try_from(MOST).unwrap_or(usize::MAX);
    let rate = rate.clamp(1, FASTEST);
    let frames = heard.as_chunks::<2>().0;
    let heard = frames.get(..most).unwrap_or(frames).as_flattened();
    let long = u32::try_from(size_of_val(heard)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(size_of_val(heard) + 58);
    bytes.extend(b"RIFF");
    bytes.extend((long + HEAD).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(18_u32.to_le_bytes());
    bytes.extend([3_u16, 2].map(u16::to_le_bytes).concat());
    bytes.extend([rate, rate * FRAME].map(u32::to_le_bytes).concat());
    bytes.extend([8_u16, 32, 0].map(u16::to_le_bytes).concat());
    bytes.extend(b"fact");
    bytes.extend([4, long / FRAME].map(u32::to_le_bytes).concat());
    bytes.extend(b"data");
    bytes.extend(long.to_le_bytes());
    bytes.extend(heard.iter().flat_map(|sample| sample.to_le_bytes()));
    bytes
}

const HEAD: u32 = 50;
const FRAME: u32 = 8;
const MOST: u32 = (u32::MAX - HEAD) / FRAME;
const FASTEST: u32 = u32::MAX / FRAME;

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], at: usize) -> Option<u32> {
        let word = bytes.get(at..at + 4)?.first_chunk::<4>()?;
        Some(u32::from_le_bytes(*word))
    }

    #[test]
    fn the_longest_file_still_says_how_long_it_is() {
        let long = |frames: u32| u64::from(frames) * u64::from(FRAME) + u64::from(HEAD);
        assert!(u32::try_from(long(MOST)).is_ok());
        assert!(u32::try_from(long(MOST + 1)).is_err());
    }

    #[test]
    fn half_a_frame_at_the_end_is_left_out() {
        let heard = [0.0, 0.5, -0.25, 1.0, 0.75];
        for (odd, whole) in [(1, 0), (3, 2), (5, 4)] {
            let [odd, whole] =
                [odd, whole].map(|long| wav(heard.get(..long).unwrap_or(&[]), 8_000));
            assert_eq!(odd, whole);
            assert!((whole.len() - 58).is_multiple_of(8));
        }
    }

    #[test]
    fn a_rate_the_format_cannot_state_becomes_the_nearest_it_can() {
        let top = 536_870_911;
        for (asked, kept) in [
            (0, 1),
            (1, 1),
            (2, 2),
            (top - 1, top - 1),
            (top, top),
            (top + 1, top),
            (u32::MAX, top),
        ] {
            let bytes = wav(&[0.5, -0.5], asked);
            let stated = [24, 28].map(|at| word(&bytes, at).map(u64::from));
            let kept = u64::from(kept);
            assert_eq!(stated, [Some(kept), Some(kept * 8)], "asked for {asked}");
        }
    }

    fn chunks(mut bytes: &[u8]) -> Vec<(&[u8], &[u8])> {
        let mut found = Vec::new();
        while let Some((name, rest)) = bytes.split_at_checked(4) {
            let long = word(rest, 0).and_then(|long| usize::try_from(long).ok());
            let held = long.and_then(|long| rest.get(4..)?.split_at_checked(long));
            let Some((held, after)) = held else { break };
            assert!(
                held.len().is_multiple_of(2),
                "a chunk starts on an even byte"
            );
            found.push((name, held));
            bytes = after;
        }
        assert!(bytes.is_empty(), "{} bytes are in no chunk", bytes.len());
        found
    }

    #[test]
    fn floats_come_with_the_format_extension_and_the_count_of_frames_they_need() {
        for frames in [0_u16, 1, 2, 300] {
            let heard = vec![0.5; usize::from(frames) * 2];
            let bytes = wav(&heard, 48_000);
            let [(b"RIFF", riff)] = chunks(&bytes)[..] else {
                unreachable!("one RIFF chunk is the whole file")
            };
            let (form, inside) = riff.split_at(4);
            assert_eq!(form, b"WAVE");
            let [(b"fmt ", format), (b"fact", fact), (b"data", data)] = chunks(inside)[..] else {
                unreachable!("fmt, fact and data, in that order")
            };
            assert_eq!(format.len(), 18);
            assert_eq!(format.get(16..), Some(&[0, 0][..]), "no extra format bytes");
            assert_eq!(fact, u32::from(frames).to_le_bytes());
            assert_eq!(data.len(), usize::from(frames) * 8);
        }
    }

    #[test]
    fn a_wave_file_says_how_long_and_how_fast_it_is_and_holds_every_sample() {
        let heard = [0.0, 0.5, -0.25, 1.0];
        let bytes = wav(&heard, 48_000);
        let word = |at| word(&bytes, at);
        assert_eq!(bytes.len(), 74);
        assert_eq!([word(4), word(54)], [Some(66), Some(16)]);
        assert_eq!([word(24), word(28)], [Some(48_000), Some(384_000)]);
        assert_eq!(word(20), Some(0x0002_0003), "two channels of floats");
        assert_eq!(word(32), Some(0x0020_0008), "eight bytes a frame");
        let held = bytes.get(58..).unwrap_or_default().as_chunks::<4>().0;
        assert!(held.iter().map(|one| f32::from_le_bytes(*one)).eq(heard));
    }
}
