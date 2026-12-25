use loom_streams::{Seed, Stream, StreamName, Streams};
use proptest::collection::vec;
use proptest::prelude::*;

const NAME: StreamName = StreamName("laws");
const DRAWS: u16 = 4096;
const EVEN: std::ops::Range<u16> = DRAWS - DRAWS / 10..DRAWS + DRAWS / 10;
const NAMES: [&str; 3] = ["", "a", "ab"];

fn stream(seed: u64) -> Stream {
    Streams::new(Seed(seed)).of(NAME).clone()
}

#[test]
fn below_is_the_remainder_of_the_bits_it_draws_and_reaches_every_value_evenly() {
    for n in [1_u32, 2, 3, 6, 10, 64, 1000, 1 << 31, u32::MAX] {
        let mut drawn = stream(u64::from(n));
        let mut raw = drawn.clone();
        for _ in 0..256 {
            assert_eq!(u64::from(drawn.below(n)), raw.bits() % u64::from(n));
        }
        assert_eq!(drawn, raw, "one draw a number");
    }
    let mut dice = stream(5);
    let mut faces = [0_u16; 6];
    for _ in 0..6 * DRAWS {
        faces[usize::try_from(dice.below(6)).unwrap()] += 1;
    }
    assert!(faces.iter().all(|n| EVEN.contains(n)), "{faces:?}");
}

#[test]
fn unit_spreads_evenly_over_its_range_from_its_top_23_bits() {
    let mut drawn = stream(9);
    let mut raw = drawn.clone();
    let mut tenths = [0_u16; 10];
    for _ in 0..10 * DRAWS {
        let unit = drawn.unit();
        let top = u32::try_from(raw.bits() >> 41).unwrap();
        assert_eq!(f64::from(unit), f64::from(top) / f64::from(1 << 23));
        let tenth = (0..10_u8).rfind(|&t| unit * 10.0 >= f32::from(t)).unwrap();
        tenths[usize::from(tenth)] += 1;
    }
    assert!(tenths.iter().all(|n| EVEN.contains(n)), "{tenths:?}");
}

#[test]
fn chance_is_true_exactly_when_the_unit_it_draws_is_below_p() {
    let mut rng = stream(11);
    for _ in 0..DRAWS {
        let unit = rng.clone().unit();
        assert!(!rng.clone().chance(unit), "its own bound is outside");
        assert!(rng.clone().chance(unit.next_up()));
        assert!(!rng.clone().chance(f32::NAN));
        rng.bits();
    }
    let hits = (0..DRAWS).filter(|_| rng.chance(0.25)).count();
    assert!((900..1150).contains(&hits), "{hits}");
}

#[test]
fn bits_differ_from_draw_to_draw_name_to_name_and_seed_to_seed() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..8 {
        let mut streams = Streams::new(Seed(seed));
        for name in ["", "a", "b", "ab"] {
            for _ in 0..64 {
                seen.insert(streams.of(StreamName(name)).bits());
            }
        }
    }
    assert_eq!(seen.len(), 8 * 4 * 64);
}

proptest! {
    #[test]
    fn prop_a_stream_saved_after_any_draws_resumes_with_the_same_numbers_in_range(
        seed: u64,
        bounds in vec(prop_oneof![0_u32..8, any::<u32>()], 1..32),
        cut: prop::sample::Index,
    ) {
        let mut straight = Streams::new(Seed(seed));
        let mut resumed = straight.clone();
        let cut = cut.index(bounds.len());
        for (i, &n) in bounds.iter().enumerate() {
            if i == cut {
                let saved = serde_json::to_string(&resumed).unwrap();
                resumed = serde_json::from_str(&saved).unwrap();
            }
            let drawn = straight.of(NAME).below(n);
            prop_assert!(drawn < n || (n, drawn) == (0, 0), "{} of {}", drawn, n);
            prop_assert_eq!(resumed.of(NAME).below(n), drawn);
        }
        prop_assert_eq!(resumed, straight);
    }

    #[test]
    fn prop_a_stream_draws_the_same_however_the_others_are_used(
        seed: u64,
        draws in vec((0..NAMES.len(), any::<bool>()), 0..64),
    ) {
        let mut together = Streams::new(Seed(seed));
        let mut alone = NAMES.map(|name| Streams::new(Seed(seed)).of(StreamName(name)).clone());
        for (who, saved) in draws {
            if saved {
                let text = serde_json::to_string(&together).unwrap();
                together = serde_json::from_str(&text).unwrap();
            }
            let drawn = together.of(StreamName(NAMES[who])).bits();
            prop_assert_eq!(drawn, alone[who].bits());
        }
    }
}
