use super::{HOW, What, folder, read};
use crate::Wander;
use loom_core::StateHash;
use proptest::prelude::*;
use std::path::Path;

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

fn what(line: &str) -> What {
    read(&words(line)).unwrap().what
}

proptest! {
    #[test]
    fn prop_every_number_is_read_as_it_was_written(
        (ticks, seeds, first) in (any::<u64>(), 0..u64::MAX / 2, 0..u64::MAX / 2),
        pause in any::<u32>(),
        at in prop::collection::vec(any::<u64>(), 1..5),
        hash in any::<u128>(),
        size in (1_u32..=8192, 1_u32..=8192),
    ) {
        let list = at.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        let wander = what(&format!(
            "wander a --ticks {ticks} --seeds {seeds} --first {first} --pause {pause}"
        ));
        let seeds = first..first + seeds;
        prop_assert_eq!(wander, What::Wander(Wander { seeds, ticks, pause }));
        let replay = what(&format!("replay a --hash {hash:032x} --ticks {ticks}"));
        let hash = Some(StateHash(hash));
        prop_assert_eq!(replay, What::Replay { ticks, hash });
        let look = what(&format!("look --at {list} a --size {}x{}", size.0, size.1));
        prop_assert_eq!(look, What::Look { ticks: None, at, size });
    }

    #[test]
    fn prop_words_that_make_no_sense_are_refused_and_never_a_panic(
        line in "(play|replay|wander|look|go)( (--at|--size|--ticks|--hash|--pause|--out|a|0|-1|1x1|é)){0,5}",
    ) {
        if let Err(why) = read(&words(&line)) {
            prop_assert!(!why.is_empty());
        }
    }
}

#[test]
fn what_is_left_out_has_its_usual_value() {
    let none = What::Play {
        ticks: None,
        at: Vec::new(),
    };
    assert_eq!(what("play a"), none);
    assert_eq!(what("wander a"), What::Wander(Wander::default()));
    let (ticks, at, size) = (Some(9), vec![0, 7], (960, 540));
    assert_eq!(
        what("look a --at 0,7 --ticks 9"),
        What::Look { ticks, at, size }
    );
    let stopped = What::Replay {
        ticks: 3,
        hash: None,
    };
    assert_eq!(what("replay a --ticks 3 --hash stopped"), stopped);
}

#[test]
fn the_files_are_those_that_were_named() {
    let named = read(&words("play --save s a --out o")).unwrap();
    assert_eq!(named.log, Path::new("a"));
    assert_eq!(named.save.as_deref(), Some(Path::new("s")));
    assert_eq!(read(&words("play a")).unwrap().save, None);
    assert_eq!(folder(&words("nonsense --out o")), Path::new("o"));
    assert_eq!(folder(&words("play a --out")), Path::new("target/play"));
    assert_eq!(folder(&words("play a")), Path::new("target/play"));
}

#[test]
fn a_word_that_makes_no_sense_is_named() {
    let digits = "0".repeat(31);
    for (line, why) in [
        ("fly a", "`fly` is not play, replay, wander or look"),
        ("play", "play needs a log"),
        ("play a b", "play takes one log, not `a` and `b`"),
        ("play a --seeds 3", "play has no --seeds"),
        ("replay a --at 3", "replay has no --at"),
        ("wander a --size 1x1", "wander has no --size"),
        ("look a --hash stopped", "look has no --hash"),
        ("play a --ticks", "--ticks needs a value"),
        ("play a --ticks 1 --ticks 2", "--ticks is there twice"),
        (
            "play a --ticks -1",
            "--ticks takes a whole number, not `-1`",
        ),
        (
            "look a --at 1,x",
            "--at takes ticks such as 0,60, not `1,x`",
        ),
        ("look a", "look needs --at"),
        ("replay a --hash stopped", "replay needs --ticks"),
        ("replay a --ticks 1", "replay needs --hash"),
        (
            &format!("replay a --ticks 1 --hash {digits}"),
            &format!("--hash takes 32 digits of a hash or `stopped`, not `{digits}`"),
        ),
        (
            &format!("replay a --ticks 1 --hash +{digits}"),
            &format!("--hash takes 32 digits of a hash or `stopped`, not `+{digits}`"),
        ),
    ] {
        assert_eq!(read(&words(line)).unwrap_err(), why);
    }
    for size in ["0x1", "1x0", "8193x1", "1x8193", "1", "1x1x1", "x"] {
        let why = read(&words(&format!("look a --at 1 --size {size}"))).unwrap_err();
        let form = "--size takes a size such as 960x540, of at most 8192";
        assert_eq!(why, format!("{form}, not `{size}`"));
    }
}

#[test]
fn how_it_is_used_names_every_command_and_option() {
    let options = ["play", "replay", "wander", "look"].map(|it| super::options(it).unwrap());
    for name in options.into_iter().flatten().chain(&["--save", "--out"]) {
        assert!(HOW.contains(name), "{name}");
    }
}
