use super::{Short, shortest, without};
use loom_core::{Stamped, Tick};
use proptest::prelude::*;
use std::cell::Cell;

const PRESS: u8 = 1;
const ARM: u8 = 2;

#[derive(Clone, Copy, Debug)]
struct Needs {
    presses: usize,
    wait: u64,
}

fn log(steps: &[(u64, u8)]) -> Vec<Stamped<u8>> {
    let mut tick = 0;
    let entries = steps.iter().map(|(gap, cmd)| {
        tick += gap;
        (tick, *cmd)
    });
    let entries: Vec<_> = entries.collect();
    let same = |at: usize| {
        let before = entries[..at].iter().rev();
        before.take_while(|it| it.0 == entries[at].0).count()
    };
    let stamped = entries.iter().enumerate();
    let stamped = stamped.map(|(at, (tick, cmd))| Stamped {
        tick: Tick(*tick),
        seq: u32::try_from(same(at)).unwrap(),
        cmd: *cmd,
    });
    stamped.collect()
}

fn shown(needs: Needs, entries: &[Stamped<u8>], most: u64) -> Option<u64> {
    let (mut presses, mut armed) = (0, None);
    for tick in 0..=most {
        if armed.is_some_and(|at| tick >= at + needs.wait) {
            return Some(tick);
        }
        for it in entries.iter().filter(|it| it.tick.0 == tick) {
            presses += usize::from(it.cmd == PRESS);
            armed = (it.cmd == ARM && presses >= needs.presses).then_some(tick + 1);
        }
    }
    None
}

fn short(needs: Needs, entries: &[Stamped<u8>], end: u64) -> Short<u8> {
    shortest(entries.to_vec(), (0, end), &mut |entries, most| {
        shown(needs, entries, most)
    })
}

proptest! {
    #[test]
    fn prop_a_shortened_log_shows_the_fault_and_nothing_can_be_left_out(
        steps in prop::collection::vec((0_u64..5, 0_u8..4), 0..60),
        presses in 0_usize..5,
        wait in 0_u64..6,
    ) {
        let (needs, entries) = (Needs { presses, wait }, log(&steps));
        let Some(end) = shown(needs, &entries, 400) else { return Ok(()) };
        let found = short(needs, &entries, end);
        prop_assert!(found.least);
        prop_assert!(found.end <= end);
        prop_assert_eq!(shown(needs, &found.entries, found.end), Some(found.end));
        let order = |it: &Stamped<u8>| (it.tick.0, it.seq);
        prop_assert!(found.entries.is_sorted_by(|a, b| order(a) < order(b)));
        prop_assert_eq!(found.entries.len(), presses + 1);
        prop_assert_eq!(found.entries.iter().filter(|it| it.cmd == PRESS).count(), presses);
        let soonest = u64::try_from(presses).unwrap();
        prop_assert!(found.end <= soonest + 1 + wait);
    }
}

#[test]
fn what_follows_a_gap_keeps_its_tick_or_moves_up_to_it() {
    let entries = log(&[(3, 0), (4, 1), (0, 2), (5, 3)]);
    let ticks = |closed| {
        let left = without(&entries, 0, 1, closed).unwrap();
        let left = left.iter().map(|it| (it.tick.0, it.seq, it.cmd));
        left.collect::<Vec<_>>()
    };
    assert_eq!(ticks(false), [(7, 0, 1), (7, 1, 2), (12, 0, 3)]);
    assert_eq!(ticks(true), [(3, 0, 1), (3, 1, 2), (8, 0, 3)]);
    assert!(without(&entries, 1, 1, true).is_none(), "no time to close");
    assert!(without(&entries, 2, 2, true).is_none(), "nothing follows");
    let last = without(&entries, 2, 9, false).unwrap();
    assert_eq!(last, entries[..2]);
}

#[test]
fn two_commands_that_only_go_together_are_left_out_of_a_log_of_at_most_30() {
    for (needed, left, least) in [(1, 1, true), (28, 28, true), (29, 31, false)] {
        let level = |entries: &[Stamped<u8>], most: u64| {
            let many = |cmd| entries.iter().filter(|it| it.cmd == cmd).count();
            let end = entries.last().map_or(0, |it| it.tick.0 + 1);
            (many(1) == many(2) && many(3) == needed && end <= most).then_some(end)
        };
        let mut steps = vec![(1, 3); needed];
        steps.insert(needed / 2, (1, 1));
        steps.push((1, 2));
        let end = u64::try_from(needed).unwrap() + 3;
        let found = shortest(log(&steps), (0, end), &mut { level });
        assert_eq!((found.entries.len(), found.least), (left, least));
    }
}

#[test]
fn a_command_that_can_go_once_a_later_one_has_gone_is_left_out() {
    let (lamp, dark, seen) = (1, 2, 3);
    let shows = |entries: &[Stamped<u8>], most: u64| {
        let has = |cmd| entries.iter().any(|it| it.cmd == cmd);
        let end = entries.last().map_or(0, |it| it.tick.0 + 1);
        (has(seen) && (has(lamp) || !has(dark)) && end <= most).then_some(end)
    };
    let entries = log(&[(0, lamp), (1, dark), (1, seen)]);
    let found = shortest(entries, (0, 3), &mut { shows });
    assert_eq!(found.entries, log(&[(0, seen)]));
}

#[test]
fn a_log_whose_pairs_were_not_tried_is_not_called_the_least() {
    for (presses, least) in [(29, true), (30, false)] {
        let needs = Needs { presses, wait: 0 };
        let mut steps = vec![(1, PRESS); presses + 3];
        steps.push((1, ARM));
        let entries = log(&steps);
        let end = shown(needs, &entries, 400).unwrap();
        let found = short(needs, &entries, end);
        assert_eq!((found.entries.len(), found.least), (presses + 1, least));
    }
}

#[test]
fn a_log_too_long_to_try_it_all_is_shortened_in_part_and_says_so() {
    let needs = Needs {
        presses: 2_500,
        wait: 0,
    };
    let mut steps = vec![(1, 0); 400];
    steps.extend(vec![(0, PRESS); 2_500]);
    steps.push((1, ARM));
    let entries = log(&steps);
    let mut runs = 0;
    let found = shortest(entries.clone(), (0, 402), &mut |entries, most| {
        runs += 1;
        let presses = entries.iter().filter(|it| it.cmd == PRESS).count();
        let armed = entries
            .last()
            .filter(|it| it.cmd == ARM && presses >= needs.presses);
        armed.map(|it| it.tick.0 + 1).filter(|end| *end <= most)
    });
    assert!(!found.least);
    assert!(found.entries.len() < entries.len());
    assert_eq!(shown(needs, &found.entries, 402), Some(found.end));
    assert_eq!(runs, super::MOST_TRIES);
}

#[test]
fn a_short_log_is_not_called_the_least_either_if_the_tries_ran_out() {
    let entries = log(&[(1_000, 0); 10]);
    let (mut end, mut runs) = (10_001, 0);
    let found = shortest(entries, (0, end), &mut |entries, _| {
        runs += 1;
        let last = entries.last()?.tick.0;
        let one_less = entries.len() == 10 && last + 2 == end;
        end -= u64::from(one_less);
        one_less.then_some(end)
    });
    assert_eq!((found.entries.len(), found.least), (10, false));
    assert_eq!(runs, super::MOST_TRIES);
    assert_eq!(found.end, end);
}

#[test]
fn nothing_more_is_made_once_the_tries_have_run_out() {
    thread_local!(static COPIES: Cell<u32> = const { Cell::new(0) });
    struct Counted;
    impl Clone for Counted {
        fn clone(&self) -> Self {
            COPIES.set(COPIES.get() + 1);
            Self
        }
    }
    for many in [300_u32, 5_000] {
        let entries = (0..many).map(|seq| Stamped {
            tick: Tick(u64::from(seq) * 1_000_000),
            seq,
            cmd: Counted,
        });
        let mut copies = Vec::new();
        shortest(entries.collect(), (0, u64::MAX), &mut |_, _| {
            copies.push(COPIES.get());
            None
        });
        assert_eq!(copies.len(), 4_000);
        assert_eq!(copies.last(), Some(&COPIES.get()));
    }
}
