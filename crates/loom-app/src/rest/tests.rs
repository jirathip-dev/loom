use super::{REST, Rest};
use std::time::Duration;
use winit::event::WindowEvent::{self, Focused, Occluded, RedrawRequested, Resized};

const MS: Duration = Duration::from_millis(1);

fn tries(also: impl Fn(u32) -> Option<WindowEvent>, pictures: impl Fn(u32) -> bool) -> Vec<u32> {
    let (mut rest, mut missed) = (Rest::default(), 0);
    let asked = |at| also(at).into_iter().chain([RedrawRequested]);
    let asked = |at| asked(at).map(move |event| (at, event));
    let tried = (0..2_000).flat_map(asked).filter(|(at, event)| {
        let starts = rest.hear(event, MS * *at) && *event == RedrawRequested;
        if starts {
            missed = if pictures(*at) { 0 } else { missed + 1 };
            rest = Rest::after(missed, MS * *at);
        }
        starts
    });
    tried.map(|(at, _)| at).collect()
}

#[test]
fn the_loop_rests_from_the_second_frame_without_a_picture_to_the_first_with_one() {
    let picture_none_none_picture = [(0, None), (1, None), (2, Some(REST)), (0, None)];
    for (missed, left) in picture_none_none_picture {
        assert_eq!(Rest::after(missed, MS).left(MS), left, "{missed} missed");
    }
}

#[test]
fn a_locked_screen_is_tried_ten_times_a_second_however_often_a_redraw_is_asked_for() {
    let locked = tries(|_| Some(RedrawRequested), |_| false);
    let rested = (0..20).map(|nth| nth * 100);
    assert_eq!(locked, [0].into_iter().chain(rested).collect::<Vec<_>>());
    let mut unlocked = tries(|_| None, |at| at >= 1_000);
    unlocked.retain(|at| *at >= 1_000);
    assert!(unlocked.into_iter().eq(1_001..2_000), "no rest");
    let resized = tries(|_| None, |at| at % 2 == 0).len();
    assert_eq!(resized, 2_000, "one miss at a time never rests");
}

#[test]
fn what_may_bring_the_picture_back_ends_the_rest_and_only_a_redraw_waits_for_its_end() {
    let back = [Resized((3, 4).into()), Focused(true), Occluded(false)];
    let other = [WindowEvent::CloseRequested, Focused(false), Occluded(true)];
    for (events, third) in [(back, 50), (other, 101)] {
        for event in events {
            let also = |at| (at == 50).then(|| event.clone());
            assert_eq!(tries(also, |_| false)[..3], [0, 1, third], "{event:?}");
            assert!(Rest::after(2, MS).hear(&event, MS), "{event:?}");
        }
    }
}

#[cfg(not(target_family = "wasm"))]
mod props {
    use super::{Duration, REST, Rest};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn prop_a_rest_is_never_longer_than_a_tenth_of_a_second_and_only_without_a_picture(
            (missed, ended, later) in (0..4_u32, any::<u64>(), 0..200_000_000_u64),
        ) {
            let [ended, later] = [ended, later].map(Duration::from_nanos);
            let left = Rest::after(missed, ended).left(ended + later);
            let want = (missed > 1).then(|| REST.saturating_sub(later));
            prop_assert_eq!(left, want.filter(|left| !left.is_zero()));
        }
    }
}
