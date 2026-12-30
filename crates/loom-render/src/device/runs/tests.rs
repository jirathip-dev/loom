use std::ops::Range;

use super::{Ball, Bits, Runs, swept, whole};
use crate::cases::Cases;
use glam::Vec3;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::Index;

fn told(answers: &[bool]) -> Bits {
    let ball = |yes: &bool| Ball {
        centre: Vec3::X * if *yes { 1.0 } else { -1.0 },
        radius: 0.0,
        top: 0.0,
    };
    let balls: Vec<_> = answers.iter().map(ball).collect();
    let [bits] = swept(&balls, |_, four| [four.x.cmpgt(glam::Vec4::ZERO).bitmask()]);
    bits
}

fn runs(bits: &Bits, of: Range<u32>) -> Vec<Range<u32>> {
    let mut found = Vec::new();
    bits.runs(of, &mut found);
    found
}

fn one_by_one(answers: &[bool], of: Range<u32>) -> Vec<Range<u32>> {
    let mut found: Vec<Range<u32>> = Vec::new();
    for at in of.filter(|at| answers[usize::try_from(*at).unwrap()]) {
        match found.last_mut() {
            Some(run) if at - run.end <= 8 => run.end = at + 1,
            _ => found.push(at..at + 1),
        }
    }
    found
}

#[test]
fn the_runs_of_a_draw_are_those_found_one_by_one_wherever_it_starts_and_ends() {
    let mut cases = Cases::new(342);
    let (mut split, mut long) = (0, 0);
    for case in 0..3_000 {
        let count = cases.below(260);
        let (seen, gone) = (1 + cases.below(80), cases.below(24));
        let mut answers = Vec::new();
        while answers.len() < count.into() {
            answers.extend((0..cases.below(seen + 1)).map(|_| true));
            answers.extend((0..=cases.below(gone + 1)).map(|_| false));
        }
        answers.truncate(count.into());
        let bits = told(&answers);
        let start = cases.below(count + 1);
        let of = u32::from(start)..u32::from(start + cases.below(count - start + 1));
        let found = runs(&bits, of.clone());
        assert_eq!(found, one_by_one(&answers, of), "case {case}");
        split += usize::from(found.len() > 1);
        long += usize::from(found.iter().any(|run| run.len() > 64));
    }
    assert!(split > 500 && long > 100, "{split} split, {long} long");
}

#[test]
fn a_gap_of_eight_is_drawn_and_one_of_nine_splits_the_run() {
    for (gap, want) in [(8, vec![0..10; 1]), (9, vec![0..1, 10..11])] {
        let mut answers = vec![false; gap + 2];
        (answers[0], answers[gap + 1]) = (true, true);
        assert_eq!(
            runs(&told(&answers), 0..u32::try_from(gap).unwrap() + 2),
            want
        );
    }
}

#[test]
fn a_draw_past_the_last_instance_has_no_runs_and_draws_do_not_join() {
    let bits = told(&[true; 70]);
    assert_eq!(runs(&bits, 60..70), vec![60..70; 1]);
    assert_eq!(runs(&bits, 60..71), []);
    let draws = [0..3, 3..3, 3..69];
    let runs = Runs::of(&bits, draws.into_iter());
    let each: Vec<_> = runs.iter().map(<[_]>::to_vec).collect();
    assert_eq!(each, [vec![0..3; 1], vec![], vec![3..69; 1]]);
    assert_eq!(Runs::default().iter().count(), 0);
}

#[test]
fn each_question_has_its_own_answers_and_each_four_its_own_number() {
    let balls = [Ball::default(); 150];
    let own = |nth: usize| u32::try_from(nth % 16).unwrap();
    let [number, other] = swept(&balls, |nth, _| [own(nth), 15 - own(nth)]);
    for nth in 0..38 {
        assert_eq!(
            (number.four(nth), other.four(nth)),
            (own(nth), 15 - own(nth))
        );
    }
    assert_eq!(number.four(48), 0, "past the last ball");
}

proptest! {
    #[test]
    fn prop_a_draw_puts_all_that_is_seen_of_it_and_no_gap_past_eight(
        stretches in vec((any::<bool>(), prop_oneof![1..12_usize, 1..150_usize]), 0..12),
        cuts in vec(any::<Index>(), 0..6),
    ) {
        let answers: Vec<bool> = stretches.iter().flat_map(|(yes, long)| vec![*yes; *long]).collect();
        let count = u32::try_from(answers.len()).unwrap();
        let mut ends: Vec<_> = cuts.iter().map(|cut| u32::try_from(cut.index(answers.len() + 1)).unwrap()).collect();
        ends.extend([0, count]);
        ends.sort_unstable();
        let draws: Vec<_> = ends.windows(2).map(|two| two[0]..two[1]).collect();
        let all = Runs::of(&told(&answers), draws.iter().cloned());
        prop_assert_eq!(all.iter().count(), draws.len());
        for (draw, runs) in draws.iter().zip(all.iter()) {
            for at in draw.clone().filter(|at| answers[whole(&(*at..*at + 1)).start]) {
                prop_assert!(runs.iter().any(|run| run.contains(&at)), "{at} is seen and not drawn");
            }
            for run in runs {
                prop_assert!(draw.start <= run.start && run.end <= draw.end, "{run:?} leaves {draw:?}");
                let own = &answers[whole(run)];
                prop_assert!(own.first() == Some(&true) && own.last() == Some(&true));
                prop_assert!(own.windows(9).all(|nine| nine.contains(&true)), "a long gap in {run:?}");
            }
            for two in runs.windows(2) {
                prop_assert!(two[0].end + 8 < two[1].start, "{two:?} are one run");
            }
        }
    }
}
