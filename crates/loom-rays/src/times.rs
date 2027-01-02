use std::time::Duration;

const STAGES: usize = 5;

/// How many marks a frame has between its stages.
pub const BETWEEN: usize = STAGES + 1;
/// How many it has where only a pass stamps.
pub const MARKS: usize = 10;

/// Where the first stage begins. Between passes, marks 1 to 5 are where each stage ends.
pub const BEGUN: usize = 0;
/// Where only passes stamp, the two ends of each stage's own: the scene is built where the search begins.
pub const SEARCHED: [usize; 2] = [1, 2];
pub const TRACED: [usize; 2] = [3, 4];
pub const CLEANED: [usize; 2] = [5, 6];
pub const SHAPED: [usize; 2] = [7, 8];
pub const BUILT: usize = 9;

/// Which of a frame's marks it has.
pub type Asked = [bool; MARKS];

/// How long the GPU was at each stage of a traced frame, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    /// The scene, built from the shapes and where each stands.
    pub scene: f32,
    /// The search for a shape that was lost.
    pub search: f32,
    /// The rays of every effect.
    pub rays: f32,
    /// The cleanup of every effect.
    pub cleanup: f32,
    /// The shapes that the next frames trace.
    pub shapes: f32,
}

impl Times {
    /// What the ray scene took: all that is not an effect's own.
    #[must_use]
    pub fn kept(&self) -> f32 {
        self.scene + self.search + self.shapes
    }

    #[must_use]
    pub fn all(&self) -> f32 {
        self.kept() + self.rays + self.cleanup
    }

    /// From the marks between the stages.
    #[must_use]
    pub fn between(stamps: &[u64], period: f32) -> Option<Self> {
        let marks = stamps.get(..BETWEEN)?;
        let mut done = *marks.first()?;
        let mut stages = [0.0; STAGES];
        for (stage, stamp) in stages.iter_mut().zip(marks.iter().skip(1)) {
            *stage = ms(done, *stamp, period);
            done = done.max(*stamp);
        }
        marks.iter().all(|own| written(*own)).then(|| stages.into())
    }

    /// From the marks that passes made, all those of `asked` and no other. Such a GPU may do two stages at once and starts a pass before what it waits for is done, so a pass counts from then. None if a mark was not written, and is still what it was in `before`.
    #[must_use]
    pub fn of_passes(stamps: &[u64], before: &[u64], asked: Asked, period: f32) -> Option<Self> {
        let mut marks = [None; MARKS];
        let all = stamps.iter().zip(before).zip(asked);
        for (mark, ((stamp, old), _)) in marks.iter_mut().zip(all).filter(|own| own.1.1) {
            *mark = Some(*stamp).filter(|own| written(*own) && own != old);
            (*mark)?;
        }
        let [
            start,
            scene,
            search,
            lit,
            rays,
            wiped,
            cleanup,
            baking,
            shapes,
            built,
        ] = marks;
        let took = |from: Option<u64>, to: Option<u64>, after: Option<u64>| {
            let after = after.filter(|after| Some(*after) < to);
            let whole = from.max(after).zip(to);
            whole.map_or(0.0, |(from, to)| ms(from, to, period))
        };
        Some(Self {
            scene: took(start, scene, None),
            search: took(scene, search, None),
            rays: took(lit, rays, scene),
            cleanup: took(wiped, cleanup, rays),
            shapes: took(baking, built.or(shapes), None),
        })
    }
}

impl From<[f32; STAGES]> for Times {
    fn from([scene, search, rays, cleanup, shapes]: [f32; STAGES]) -> Self {
        Self {
            scene,
            search,
            rays,
            cleanup,
            shapes,
        }
    }
}

fn written(stamp: u64) -> bool {
    stamp != 0 && stamp != u64::MAX
}

fn ms(from: u64, to: u64, period: f32) -> f32 {
    Duration::from_nanos(to.saturating_sub(from)).as_secs_f32() * 1000.0 * period
}

#[cfg(test)]
mod tests {
    use super::{BUILT, MARKS, SEARCHED, SHAPED, Times, ms};
    use proptest::prelude::*;

    const ALL: [bool; MARKS] = [true; MARKS];
    const NEVER: [u64; MARKS] = [0; MARKS];
    const MADE: [u64; MARKS] = [
        1_000_000, 3_000_000, 4_000_000, 1_500_000, 9_000_000, 2_000_000, 9_500_000, 4_500_000,
        5_000_000, 8_500_000,
    ];

    fn without(marks: impl IntoIterator<Item = usize>) -> [bool; MARKS] {
        let mut asked = ALL;
        marks.into_iter().for_each(|nth| asked[nth] = false);
        asked
    }

    fn stages(times: Times) -> [f32; 5] {
        let Times { scene, search, .. } = times;
        [scene, search, times.rays, times.cleanup, times.shapes]
    }

    #[test]
    fn a_stage_takes_from_the_mark_before_it_to_its_own() {
        let stamps = [
            1_000_000, 3_000_000, 3_500_000, 7_500_000, 8_500_000, 16_500_000,
        ];
        let times = Times::between(&stamps, 0.5).unwrap();
        assert_eq!(stages(times), [1.0, 0.25, 2.0, 0.5, 4.0]);
        assert_eq!((times.kept(), times.all()), (5.25, 7.75));
        assert_eq!(Times::between(&[], 1.0), None);
    }

    #[test]
    fn a_stage_of_passes_takes_from_the_end_of_what_it_waits_for() {
        let times = |asked| stages(Times::of_passes(&MADE, &NEVER, asked, 0.5).unwrap());
        assert_eq!(times(ALL), [1.0, 0.5, 3.0, 0.25, 2.0]);
        let solid = without([BUILT]);
        assert_eq!(times(solid), [1.0, 0.5, 3.0, 0.25, 0.25]);
        let still = without(SHAPED.into_iter().chain([BUILT]));
        assert_eq!(times(still), [1.0, 0.5, 3.0, 0.25, 0.0]);
        assert_eq!(times(without(SEARCHED)), [0.0, 0.0, 3.75, 0.25, 2.0]);
    }

    #[test]
    fn rays_that_a_busy_gpu_ends_before_the_search_begins_or_the_first_mark_keep_their_time() {
        for late in [10_000_000, 20_000_000] {
            let mut stamps = MADE;
            [stamps[0], stamps[1], stamps[2]] = [late, late + 1_000_000, late + 3_000_000];
            let times = Times::of_passes(&stamps, &NEVER, ALL, 1.0).unwrap();
            assert_eq!(stages(times), [1.0, 2.0, 7.5, 0.5, 4.0]);
        }
    }

    #[test]
    fn a_frame_whose_stamps_were_not_written_has_no_times() {
        let of = |stamps: &[u64], asked| Times::of_passes(stamps, &MADE, asked, 1.0);
        let fresh = MADE.map(|own| own + 50_000_000);
        assert!(of(&fresh, ALL).is_some() && of(&MADE, ALL).is_none());
        for nth in 0..MARKS {
            for bad in [0, u64::MAX, MADE[nth]] {
                let mut stamps = fresh;
                stamps[nth] = bad;
                assert_eq!(of(&stamps, ALL), None, "{nth}: {bad}");
                assert!(of(&stamps, without([nth])).is_some(), "{nth}: {bad}");
            }
        }
        for nth in 0..6 {
            let mut stamps = MADE;
            stamps[nth] = 0;
            assert_eq!(Times::between(&stamps, 1.0), None, "{nth}");
        }
    }

    proptest! {
        #[test]
        fn prop_no_stage_is_shorter_than_nothing_and_together_they_take_no_longer_than_the_frame(
            stamps in proptest::collection::vec(1_u64..50_000_000, 6),
        ) {
            let times = Times::between(&stamps, 1.0).unwrap();
            prop_assert!(stages(times).iter().all(|one| *one >= 0.0));
            let last = stamps.iter().max().unwrap();
            let whole = ms(stamps[0], *last, 1.0);
            prop_assert!((times.all() - whole).abs() <= 1e-3, "{} of {whole}", times.all());
        }

        #[test]
        fn prop_no_stage_of_passes_is_shorter_than_nothing_or_longer_than_the_frame(
            stamps in proptest::array::uniform10(1_u64..50_000_000),
            old in proptest::array::uniform10(any::<bool>()),
            asked in proptest::array::uniform10(any::<bool>()),
        ) {
            let before: [u64; MARKS] = std::array::from_fn(|nth| if old[nth] { stamps[nth] } else { 0 });
            let times = Times::of_passes(&stamps, &before, asked, 1.0);
            prop_assert_eq!(times.is_none(), old.iter().zip(asked).any(|(old, asked)| *old && asked));
            let whole = ms(*stamps.iter().min().unwrap(), *stamps.iter().max().unwrap(), 1.0);
            let all = times.map_or([0.0; 5], stages);
            prop_assert!(all.iter().all(|one| (0.0..=whole).contains(one)), "{all:?} of {whole}");
        }
    }
}
