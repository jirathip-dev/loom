use crate::grid::{self, Room};
use crate::toy::{In, STARTS, Toy, Wrong};
use crate::walk::{self, Yard};
use crate::{at, log, ticks};
use loom_core::InputLog;
use loom_play::{Found, Game, How, Wander, Wandered, play, replay, wander};
use std::collections::BTreeSet;

const PAUSED: Wander = Wander {
    seeds: 0..100,
    ticks: 1_000,
    pause: 30,
};

fn wandered<G: Game>(setup: G::Setup, how: &Wander) -> Wandered {
    wander::<G>(&log::<G>(setup, []), None, how).unwrap()
}

fn shown_again<G: Game>(found: &Found) {
    assert!(found.repeats && found.least, "{found:?}");
    let log = InputLog::parse(&found.log, G::SIM).unwrap();
    assert_eq!(log.entries.len(), found.commands);
    let again = replay::<G>(&log, &ticks(found.to - found.from), found.hash).unwrap();
    assert!(again.same && !again.held());
    let fault = again.played.faults.iter().find(|it| it.says == found.says);
    assert_eq!(fault.unwrap().tick, found.to);
}

#[test]
fn the_planted_fault_of_the_grid_is_found_and_shown_again_by_the_least_log_there_is() {
    let all = wandered::<Room>(grid::Setup { worn: true }, &Wander::default());
    assert!(!all.held());
    assert_eq!((all.seeds, all.faults.len()), (100, 1));
    let found = &all.faults[0];
    assert!(found.says.starts_with("The way out cannot be reached"));
    assert_eq!((found.commands, found.to), (8, 8));
    assert!(found.seeds > 10);
    shown_again::<Room>(found);
}

#[test]
fn the_planted_fault_of_the_walk_is_found_and_shown_again_by_two_commands() {
    let all = wandered::<Yard>(walk::Setup { gap: true }, &PAUSED);
    assert_eq!(all.faults.len(), 1);
    let found = &all.faults[0];
    assert_eq!(found.says, "The walker is out of the yard.");
    assert!(found.commands <= 2 && found.to < 200, "{found:?}");
    shown_again::<Yard>(found);
}

#[test]
fn nothing_is_found_in_either_game_without_its_planted_fault() {
    assert!(wandered::<Room>(grid::Setup::default(), &Wander::default()).held());
    assert!(wandered::<Yard>(walk::Setup::default(), &PAUSED).held());
}

#[test]
fn a_game_that_panics_gives_the_seed_and_the_shortest_log_too() {
    for place in [In::Take, In::Tick, In::Offer, In::Judge] {
        let all = wandered::<Toy>(Wrong::Panics(place), &Wander::default());
        assert_eq!(all.faults.len(), 1, "{place:?}");
        let found = &all.faults[0];
        assert!(
            found.says.starts_with("the game stopped at "),
            "{}",
            found.says
        );
        assert!(found.says.contains("toy.rs:"), "{}", found.says);
        assert!(found.says.ends_with(&format!(": {place:?} at three")));
        assert_eq!((found.commands, found.to, found.hash), (3, 3, None));
        shown_again::<Toy>(found);
    }
}

#[test]
fn a_game_that_panics_where_it_tells_has_a_fault_at_that_tick() {
    let log = log::<Toy>(Wrong::Panics(In::Tell), [(0, 3.0)]);
    let played = play::<Toy>(&log, &at(&[0, 1, 2])).unwrap();
    assert_eq!((played.to, played.hash), (1, None));
    assert_eq!((played.stands.len(), played.faults.len()), (1, 1));
    assert_eq!(played.faults[0].tick, 1);
}

#[test]
fn a_game_that_cannot_start_or_tell_its_state_is_no_run() {
    for place in [In::Start, In::State] {
        let log = log::<Toy>(Wrong::Panics(place), [(0, 3.0)]);
        let why = play::<Toy>(&log, &ticks(1)).unwrap_err().to_string();
        assert!(why.ends_with(&format!("{place:?} at three")), "{why}");
    }
    let log = log::<Toy>(Wrong::Stands, []);
    let why = wander::<Toy>(&log, None, &Wander::default()).unwrap_err();
    assert!(
        why.to_string()
            .starts_with("seed 0: the game says it is at tick 0")
    );
}

#[test]
fn a_fault_that_does_not_come_again_is_told_as_such_with_its_whole_log() {
    let all = wandered::<Toy>(Wrong::Once, &Wander::default());
    let found = &all.faults[0];
    assert!(!found.repeats && !found.least);
    assert_eq!((found.seed, found.seeds, found.hash), (0, 1, None));
    let log: InputLog<Wrong, f64> = InputLog::parse(&found.log, Toy::SIM).unwrap();
    assert_eq!(log.entries.len(), found.commands);
    assert_eq!(log.entries.last().unwrap().tick.0 + 1, found.to);
}

#[test]
fn a_seed_ends_at_its_first_fault_and_each_fault_at_that_tick_is_told() {
    let all = wandered::<Toy>(Wrong::Two, &Wander::default());
    let says: Vec<_> = all.faults.iter().map(|it| it.says.as_str()).collect();
    assert_eq!(says, ["One.", "Two."]);
    for found in &all.faults {
        assert_eq!((found.seed, found.seeds, found.commands), (0, 100, 2));
        shown_again::<Toy>(found);
    }
}

#[test]
fn no_seed_is_begun_after_the_eighth_fault() {
    let all = wandered::<Toy>(Wrong::Every, &Wander::default());
    assert_eq!((all.faults.len(), all.seeds), (8, 8));
}

#[test]
fn the_player_goes_on_from_the_log_it_is_given() {
    let start = log::<Toy>(Wrong::Sum(50.0), [(2, 20.0), (5, 29.0)]);
    let all = wander::<Toy>(&start, None, &Wander::default()).unwrap();
    let found = &all.faults[0];
    assert_eq!((found.commands, found.seeds), (3, 100));
    assert!(found.log.contains(r#""cmd":20"#) && found.log.contains(r#""cmd":29"#));
    let short = Wander {
        ticks: 6,
        ..Wander::default()
    };
    assert!(wander::<Toy>(&start, None, &short).unwrap().held());
}

#[test]
fn a_fault_found_after_a_save_is_shown_again_from_it() {
    let (start, save) = (log::<Toy>(Wrong::Sum(9.0), []), b"[40, 7]".as_slice());
    let all = wander::<Toy>(&start, Some(save), &Wander::default()).unwrap();
    let found = &all.faults[0];
    assert_eq!((found.from, found.to, found.commands), (40, 42, 2));
    let log = InputLog::parse(&found.log, Toy::SIM).unwrap();
    let how = How {
        save: Some(save),
        ..ticks(2)
    };
    let again = replay::<Toy>(&log, &how, found.hash).unwrap();
    assert!(again.same && !again.held());
}

#[test]
fn a_log_that_shows_its_fault_later_is_not_shorter() {
    let (start, save) = (log::<Toy>(Wrong::Long(60.0), []), b"[40, 0]".as_slice());
    let all = wander::<Toy>(&start, Some(save), &Wander::default()).unwrap();
    let found = &all.faults[0];
    assert!(found.to < 60 && found.repeats, "{found:?}");
    assert_eq!(found.to + u64::try_from(found.commands).unwrap(), 60);
}

#[test]
fn a_pause_lets_up_to_so_many_ticks_pass() {
    let gaps = |pause| {
        STARTS.set(0);
        let how = Wander {
            pause,
            ..Wander::default()
        };
        let all = wandered::<Toy>(Wrong::Once, &how);
        let log: InputLog<Wrong, f64> = InputLog::parse(&all.faults[0].log, Toy::SIM).unwrap();
        let ticks: Vec<_> = log.entries.iter().map(|it| it.tick.0).collect();
        let gaps = ticks.windows(2).map(|it| it[1] - it[0]);
        gaps.collect::<BTreeSet<_>>()
    };
    assert_eq!(gaps(0), [1].into());
    assert_eq!(gaps(3), [1, 2, 3, 4].into());
}

#[test]
fn a_seed_counts_once_for_a_fault_that_several_things_have() {
    let all = wandered::<Toy>(Wrong::Twice, &Wander::default());
    let told = all.faults.iter().map(|it| (it.says.as_str(), it.seeds));
    assert!(told.eq([("Stuck.", 100), ("Lost.", 100)]));
}
