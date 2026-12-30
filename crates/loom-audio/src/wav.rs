#[cfg(kani)]
mod proofs;

/// Left and right samples at `rate` frames a second as the bytes of a wave file, or of an RF64 file where they pass the 4 GiB a wave file can state; half a frame at the end is left out, and a `rate` is held to 1 to 536,870,911, all the format can state.
#[must_use]
pub fn wav(heard: &[f32], rate: u32) -> Vec<u8> {
    let frames = heard.as_chunks::<2>().0;
    let mut bytes = head(u64::try_from(frames.len()).unwrap_or(u64::MAX), rate);
    bytes.reserve_exact(size_of_val(frames));
    bytes.extend(
        frames
            .as_flattened()
            .iter()
            .flat_map(|sample| sample.to_le_bytes()),
    );
    bytes
}

fn head(frames: u64, rate: u32) -> Vec<u8> {
    let rate = rate.clamp(1, FASTEST);
    let long = frames * u64::from(FRAME);
    let small = u32::try_from(long + HEAD).ok();
    let mut bytes = Vec::with_capacity(94);
    bytes.extend(if small.is_some() { b"RIFF" } else { b"RF64" });
    bytes.extend(small.unwrap_or(ELSEWHERE).to_le_bytes());
    bytes.extend(b"WAVE");
    if small.is_none() {
        bytes.extend(b"ds64");
        bytes.extend(DS64.to_le_bytes());
        bytes.extend(
            [long + HEAD + 8 + u64::from(DS64), long, frames]
                .map(u64::to_le_bytes)
                .concat(),
        );
        bytes.extend(0_u32.to_le_bytes());
    }
    let stated = |count: u64| small.and(u32::try_from(count).ok()).unwrap_or(ELSEWHERE);
    bytes.extend(b"fmt ");
    bytes.extend(18_u32.to_le_bytes());
    bytes.extend([3_u16, 2].map(u16::to_le_bytes).concat());
    bytes.extend([rate, rate * FRAME].map(u32::to_le_bytes).concat());
    bytes.extend([8_u16, 32, 0].map(u16::to_le_bytes).concat());
    bytes.extend(b"fact");
    bytes.extend([4, stated(frames)].map(u32::to_le_bytes).concat());
    bytes.extend(b"data");
    bytes.extend(stated(long).to_le_bytes());
    bytes
}

const HEAD: u64 = 50;
const FRAME: u32 = 8;
const FASTEST: u32 = u32::MAX / FRAME;
const DS64: u32 = 28;
const ELSEWHERE: u32 = u32::MAX;

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], at: usize) -> Option<u32> {
        let word = bytes.get(at..at + 4)?.first_chunk::<4>()?;
        Some(u32::from_le_bytes(*word))
    }

    fn wide(bytes: &[u8], at: usize) -> Option<u64> {
        let wide = bytes.get(at..at + 8)?.first_chunk::<8>()?;
        Some(u64::from_le_bytes(*wide))
    }

    #[test]
    fn the_longest_wave_file_still_says_how_long_it_is() {
        let bytes = head(536_870_905, 192_000);
        assert_eq!(bytes.len(), 58);
        assert_eq!(bytes.get(..4), Some(&b"RIFF"[..]));
        let stated = [4, 46, 54].map(|at| word(&bytes, at));
        assert_eq!(
            stated,
            [Some(4_294_967_290), Some(536_870_905), Some(4_294_967_240)]
        );
    }

    #[test]
    fn what_a_wave_file_cannot_state_becomes_an_rf64_file_that_can() {
        let an_hour = 3_600 * 192_000;
        for frames in [536_870_906, an_hour, 1 << 40] {
            let bytes = head(frames, 192_000);
            assert_eq!(bytes.len(), 94);
            let small = head(1, 192_000);
            let part = |bytes: &[u8], at: usize, long| bytes.get(at..at + long).map(<[u8]>::to_vec);
            assert_eq!(part(&bytes, 0, 4), Some(b"RF64".to_vec()));
            assert_eq!(part(&bytes, 8, 8), Some(b"WAVEds64".to_vec()));
            assert_eq!(word(&bytes, 16), Some(28));
            let stated = [20, 28, 36].map(|at| wide(&bytes, at));
            assert_eq!(
                stated,
                [frames * 8 + 86, frames * 8, frames].map(Some),
                "the file past its first eight bytes, its samples, its frames"
            );
            assert_eq!(word(&bytes, 44), Some(0), "no other chunk is that long");
            assert_eq!(
                part(&bytes, 48, 34),
                part(&small, 12, 34),
                "the same format"
            );
            assert_eq!(part(&bytes, 86, 4), Some(b"data".to_vec()));
            let elsewhere = [4, 82, 90].map(|at| word(&bytes, at));
            assert_eq!(elsewhere, [Some(u32::MAX); 3]);
        }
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
