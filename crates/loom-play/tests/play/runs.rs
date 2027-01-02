use crate::grid::{self, Command, Room, Way};
use crate::toy::{In, Toy, Wrong};
use crate::{at, log, ticks, walk};
use loom_core::{InputLog, Stamped, StateHash, Tick};
use loom_play::{Fault, Game, How, Wander, play, replay, text, wander};

const TO_THE_DOOR: [Command; 5] = [
    Command::Go(Way::South),
    Command::Go(Way::South),
    Command::Go(Way::East),
    Command::Go(Way::East),
    Command::Go(Way::North),
];

fn steps() -> impl Iterator<Item = (u64, Command)> {
    (0..).zip(TO_THE_DOOR)
}

#[test]
fn a_played_list_tells_where_things_stand_at_each_tick_asked_for_and_at_the_end() {
    let log = log::<Room>(grid::Setup::default(), steps());
    let played = play::<Room>(&log, &at(&[0, 3])).unwrap();
    assert!(played.held());
    assert_eq!((played.from, played.to), (0, 5));
    assert_eq!((played.taken, played.left), (5, 0));
    let stands = played
        .stands
        .iter()
        .map(|it| (it.tick, it.told[0].as_str()));
    let place = |at| format!("You stand at {at}: cells from the west, then from the north.");
    let places = [place("1, 1"), place("2, 3"), place("3, 2")];
    assert!(stands.eq([0, 3, 5].into_iter().zip(places.iter().map(String::as_str))));
    assert_eq!(played.stands[1].told[2], "You hold the key.");
    let ways = [Way::North, Way::East, Way::South, Way::West].map(Command::Go);
    assert_eq!(played.stands[2].offered, ways);
}

#[test]
fn a_run_lasts_for_as_many_ticks_as_it_is_told() {
    let log = log::<Toy>(
        Wrong::Nothing,
        [(0, 1.0), (4, 10.0), (4, 100.0), (9, 1000.0)],
    );
    for (many, sum, taken) in [
        (0, 0, 0),
        (4, 1, 1),
        (5, 111, 3),
        (9, 111, 3),
        (20, 1111, 4),
    ] {
        let played = play::<Toy>(&log, &ticks(many)).unwrap();
        assert_eq!(
            (played.to, played.taken, played.left),
            (many, taken, 4 - taken)
        );
        assert_eq!(played.stands.len(), 1);
        assert_eq!(played.stands[0].told, [format!("The sum is {sum}.")]);
    }
    let own = play::<Toy>(&log, &How::default()).unwrap();
    assert_eq!(own.to, 10);
    let later = play::<Toy>(&log, &at(&[15])).unwrap();
    assert_eq!((later.to, later.stands.len()), (15, 1));
}

#[test]
fn a_fault_is_told_once_with_its_first_tick_and_the_run_goes_on() {
    let log = log::<Toy>(Wrong::Sum(2.0), [(0, 1.0), (3, 1.0), (5, -1.0), (6, 1.0)]);
    let played = play::<Toy>(&log, &ticks(8)).unwrap();
    assert!(!played.held());
    let says = "The sum is too high.".to_owned();
    assert_eq!(played.faults, [Fault { tick: 4, says }]);
    assert_eq!(played.to, 8);
    assert!(played.hash.is_some());
}

#[test]
fn a_replay_of_the_same_log_holds_and_one_that_differs_fails() {
    let good = log::<Room>(grid::Setup::default(), steps());
    let end = play::<Room>(&good, &ticks(5)).unwrap().hash;
    assert!(end.is_some());
    let same = replay::<Room>(&good, &ticks(5), end).unwrap();
    assert!(same.held() && same.same);
    let mut other = good.clone();
    other.entries[4].cmd = Command::Go(Way::East);
    let other = replay::<Room>(&other, &ticks(5), end).unwrap();
    assert!(!other.same && !other.held());
    assert!(other.played.held(), "nothing is wrong but the hash");
    assert_eq!(other.wanted, end);
    assert!(!replay::<Room>(&good, &ticks(6), end).unwrap().held());
    assert!(!replay::<Room>(&good, &ticks(5), None).unwrap().held());
}

#[test]
fn a_replay_that_shows_a_fault_does_not_hold_though_its_hash_is_the_same() {
    let log = log::<Toy>(Wrong::Sum(1.0), [(0, 1.0)]);
    let end = play::<Toy>(&log, &ticks(1)).unwrap().hash;
    let again = replay::<Toy>(&log, &ticks(1), end).unwrap();
    assert!(again.same && !again.held());
}

#[test]
fn a_game_goes_on_from_a_save_as_the_one_that_was_not_saved() {
    let whole = log::<Room>(grid::Setup::default(), steps());
    let straight = play::<Room>(&whole, &ticks(5)).unwrap();
    let mut room = Room::start(&whole.header.setup, None).unwrap();
    for (_, command) in steps().take(3) {
        room.take(&command);
        room.tick();
    }
    let save = room.save().unwrap();
    let rest = log::<Room>(grid::Setup::default(), steps().skip(3));
    let how = How {
        save: Some(&save),
        ticks: Some(2),
        at: &[3],
    };
    let resumed = play::<Room>(&rest, &how).unwrap();
    assert_eq!((resumed.from, resumed.to), (3, 5));
    assert_eq!(resumed.hash, straight.hash);
    assert_eq!(resumed.stands.len(), 2);
    let early = play::<Room>(&whole, &how).unwrap_err().to_string();
    assert_eq!(early, "a command is for tick 0, and the run starts at 3");
    let broken = How {
        save: Some(b"{}"),
        ..how
    };
    assert!(play::<Room>(&rest, &broken).is_err());
}

fn called(mut kept: walk::Yard, command: walk::Command) -> walk::Yard {
    assert!(kept.offer().contains(&command));
    kept.take(&command);
    for _ in 0..10 {
        kept.tick();
    }
    assert!(!kept.tell().is_empty() && kept.judge().is_empty());
    kept
}

#[test]
fn a_game_is_kept_running_between_two_calls() {
    let commands = [walk::Command::Walk { x: 1.0, z: 1.0 }, walk::Command::Jump];
    let mut kept = walk::Yard::start(&walk::Setup::default(), None).unwrap();
    for command in commands {
        kept = called(kept, command);
    }
    let log = log::<walk::Yard>(walk::Setup::default(), [0, 10].into_iter().zip(commands));
    let played = play::<walk::Yard>(&log, &ticks(20)).unwrap();
    assert_eq!(played.hash, Some(kept.state().unwrap().total));
}

#[test]
fn a_tick_that_is_not_in_the_run_is_refused() {
    let log = log::<Toy>(Wrong::Nothing, []);
    let how = How {
        at: &[0, 6],
        ..ticks(5)
    };
    let why = play::<Toy>(&log, &how).unwrap_err().to_string();
    assert_eq!(why, "tick 6 is not in the run, which is from 0 to 5");
    let how = How {
        save: Some(b"[3, 0]"),
        ticks: Some(5),
        at: &[2],
    };
    let why = play::<Toy>(&log, &how).unwrap_err().to_string();
    assert_eq!(why, "tick 2 is not in the run, which is from 3 to 8");
}

#[test]
fn a_game_whose_tick_does_not_go_on_is_told_so() {
    let log = log::<Toy>(Wrong::Stands, [(0, 1.0)]);
    let why = play::<Toy>(&log, &ticks(2)).unwrap_err().to_string();
    assert_eq!(
        why,
        "the game says it is at tick 0 after the tick that leads to 2"
    );
}

#[test]
fn a_log_is_written_as_it_is_read() {
    let log = log::<Toy>(Wrong::Sum(5.0), [(0, 1.0), (0, -2.0), (7, 3.0)]);
    let written = text::<Toy>(&log.header.setup, &log.entries).unwrap();
    let lines = [
        r#"{"format":1,"sim":7,"setup":{"Sum":5.0}}"#,
        r#"{"tick":0,"seq":0,"cmd":1.0}"#,
        r#"{"tick":0,"seq":1,"cmd":-2.0}"#,
        r#"{"tick":7,"seq":0,"cmd":3.0}"#,
    ];
    assert_eq!(written, lines.join("\n") + "\n");
    assert_eq!(InputLog::parse(&written, Toy::SIM), Ok(log));
}

#[test]
fn commands_come_in_their_order_within_a_tick_and_at_no_other_tick() {
    let mut toy = Toy::start(&Wrong::Nothing, None).unwrap();
    let log = log::<Toy>(Wrong::Nothing, [(1, 5.0), (1, 6.0), (2, 7.0)]);
    let of = |tick| {
        let it = log.entries.iter().filter(move |it| it.tick == Tick(tick));
        it.map(|it: &Stamped<f64>| it.cmd)
    };
    for tick in 0..4 {
        of(tick).for_each(|it| toy.take(&it));
        toy.tick();
    }
    assert_eq!(toy.seen, [(1, 5.0), (1, 6.0), (2, 7.0)]);
    let played = play::<Toy>(&log, &ticks(4)).unwrap();
    assert_eq!(played.hash, Some(toy.state().unwrap().total));
    assert_ne!(played.hash, Some(StateHash(0)));
}

#[test]
fn a_game_that_panics_counts_only_the_commands_it_was_handed() {
    let steps = |sums: [u8; 5]| [0, 0, 2, 2, 2].into_iter().zip(sums.map(f64::from));
    for (place, sums, taken) in [
        (In::Take, [3, 1, 1, 1, 1], 1),
        (In::Take, [1, 2, 1, 1, 1], 2),
        (In::Take, [1, 0, 1, 1, 1], 4),
        (In::Take, [0, 0, 1, 1, 1], 5),
        (In::Tick, [3, 0, 1, 1, 1], 2),
        (In::Judge, [1, 2, 1, 1, 1], 2),
    ] {
        let log = log::<Toy>(Wrong::Panics(place), steps(sums));
        let played = play::<Toy>(&log, &ticks(9)).unwrap();
        let counted = (played.taken, played.left, played.hash);
        assert_eq!(counted, (taken, 5 - taken, None), "{place:?} {sums:?}");
    }
}

#[test]
fn a_log_made_in_code_is_refused_as_the_tool_refuses_it() {
    let mut log = log::<Toy>(Wrong::Nothing, [(0, 1.0), (2, 1.0)]);
    log.entries.reverse();
    for why in [
        "line 3: not after the line before in (tick, seq)",
        "sim 2, expected 7",
    ] {
        let played = play::<Toy>(&log, &ticks(1)).unwrap_err();
        assert_eq!(played.to_string(), why);
        for seeds in [0..0, 0..100] {
            let how = Wander {
                seeds,
                ..Wander::default()
            };
            let wandered = wander::<Toy>(&log, None, &how).unwrap_err();
            assert_eq!(wandered.to_string(), why);
        }
        log.header.sim = 2;
    }
}
