use crate::grid::{self, Command, Room, Way};
use crate::toy::{Toy, Wrong};
use crate::walk::{self, Yard};
use crate::{log, ticks};
use loom_core::{InputLog, StateHash};
use loom_play::{Game, Wander, play, replay, text, wander};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

fn any_command() -> impl Strategy<Value = Command> {
    prop_oneof![
        Just(Command::Go(Way::North)),
        Just(Command::Go(Way::East)),
        Just(Command::Go(Way::South)),
        Just(Command::Go(Way::West)),
        Just(Command::Shut),
    ]
}

fn any_order() -> impl Strategy<Value = walk::Command> {
    prop_oneof![
        (-1.0_f32..1.0, -1.0_f32..1.0).prop_map(|(x, z)| walk::Command::Walk { x, z }),
        Just(walk::Command::Stand),
        Just(walk::Command::Jump),
    ]
}

fn steps<C: std::fmt::Debug>(
    command: impl Strategy<Value = C>,
) -> impl Strategy<Value = Vec<(u64, C)>> {
    prop::collection::vec((0_u64..6, command), 0..30).prop_map(|gaps| {
        let mut tick = 0;
        let steps = gaps.into_iter().map(|(gap, command)| {
            tick += gap;
            (tick, command)
        });
        steps.collect()
    })
}

fn holds_again<G: Game>(setup: G::Setup, steps: Vec<(u64, G::Command)>) -> TestCaseResult
where
    G::Setup: Clone + PartialEq + std::fmt::Debug,
    G::Command: PartialEq + std::fmt::Debug,
{
    let log = log::<G>(setup, steps);
    let written = text::<G>(&log.header.setup, &log.entries).unwrap();
    let read = InputLog::parse(&written, G::SIM).unwrap();
    prop_assert_eq!(&read, &log);
    let (one, other) = (play::<G>(&log, &ticks(200)), play::<G>(&read, &ticks(200)));
    let (one, other) = (one.unwrap(), other.unwrap());
    prop_assert_eq!(&one, &other);
    let again = replay::<G>(&read, &ticks(200), one.hash).unwrap();
    prop_assert!(again.same);
    prop_assert_eq!(again.held(), one.held());
    Ok(())
}

fn found_alike<G: Game>(setup: G::Setup, how: &Wander) -> TestCaseResult {
    let start = log::<G>(setup, []);
    let all = wander::<G>(&start, None, how).unwrap();
    prop_assert_eq!(&all, &wander::<G>(&start, None, how).unwrap());
    for found in &all.faults {
        let log = InputLog::parse(&found.log, G::SIM).unwrap();
        let again = play::<G>(&log, &ticks(found.to)).unwrap();
        let fault = again.faults.iter().find(|it| it.says == found.says);
        prop_assert_eq!(fault.map(|it| it.tick), Some(found.to));
        prop_assert_eq!(again.hash, found.hash);
    }
    Ok(())
}

proptest! {
    #[test]
    fn prop_a_log_gives_the_same_report_each_time_also_once_it_was_written_down(
        (worn, gap) in any::<(bool, bool)>(),
        commands in steps(any_command()),
        orders in steps(any_order()),
        (most, more) in (-1e3..1e3, steps(-1e3..1e3)),
    ) {
        holds_again::<Toy>(Wrong::Sum(7.0 / 60.0), vec![(0, 7.0 / 60.0)])?;
        holds_again::<Toy>(Wrong::Sum(most), more)?;
        holds_again::<Room>(grid::Setup { worn }, commands)?;
        holds_again::<Yard>(walk::Setup { gap }, orders)?;
    }

    #[test]
    fn prop_a_replay_holds_to_its_own_hash_and_to_no_other(
        sums in steps(-9.0..9.0),
        bit in 0_u32..128,
    ) {
        let log = log::<Toy>(Wrong::Nothing, sums);
        let end = play::<Toy>(&log, &ticks(200)).unwrap().hash.unwrap();
        prop_assert!(replay::<Toy>(&log, &ticks(200), Some(end)).unwrap().held());
        let other = StateHash(end.0 ^ (1 << bit));
        prop_assert!(!replay::<Toy>(&log, &ticks(200), Some(other)).unwrap().held());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]
    #[test]
    fn prop_the_same_seeds_find_the_same_faults_and_each_shortened_log_shows_its_own(
        first in any::<u32>(),
        pause in 0_u32..40,
        (worn, gap) in any::<(bool, bool)>(),
    ) {
        let first = u64::from(first);
        let how = Wander { seeds: first..first + 4, ticks: 300, pause };
        found_alike::<Room>(grid::Setup { worn }, &how)?;
        found_alike::<Yard>(walk::Setup { gap }, &how)?;
        found_alike::<Toy>(Wrong::Sum(5.0), &how)?;
    }
}
