use loom_core::{FORMAT, InputLog, LogHeader, Refused, Stamped, Tick};
use proptest::prelude::*;
use serde::Serialize;

use crate::cases::Cases;

type Log = InputLog<u8, u16>;

const HEADER: LogHeader<u8> = LogHeader {
    format: FORMAT,
    sim: 3,
    setup: 7,
};

pub fn written<S: Serialize, C: Serialize>(
    header: &LogHeader<S>,
    entries: &[Stamped<C>],
) -> String {
    let mut text = serde_json::to_string(header).unwrap();
    for entry in entries {
        text.push('\n');
        text.push_str(&serde_json::to_string(entry).unwrap());
    }
    text
}

#[test]
fn a_log_reads_back_when_it_ascends_and_names_the_first_line_that_does_not() {
    let (mut sorted, mut refused) = (0, 0);
    for seed in 0..512 {
        let mut cases = Cases::new(seed);
        let mut entries: Vec<Stamped<u16>> = (0..cases.below(7))
            .map(|cmd| Stamped {
                tick: Tick(cases.below(4).into()),
                seq: cases.below(4).into(),
                cmd,
            })
            .collect();
        if cases.below(2) == 0 {
            entries.sort_by_key(|e| (e.tick, e.seq));
        }
        let key = |i: usize| (entries[i].tick, entries[i].seq);
        let first_bad = (1..entries.len()).find(|&i| key(i) <= key(i - 1));
        let header = HEADER;
        let log = InputLog { header, entries };
        let read = Log::parse(&written(&log.header, &log.entries), 3);
        assert_eq!(log.check(3), read.clone().map(|_| ()), "seed {seed}");
        let (found, expected) = (3, 4);
        assert_eq!(log.check(4), Err(Refused::Sim { found, expected }));
        if let Some(i) = first_bad {
            assert_eq!(read, Err(Refused::Unsorted { line: i + 2 }), "seed {seed}");
            refused += 1;
        } else {
            assert_eq!(read, Ok(log), "seed {seed}");
            sorted += 1;
        }
    }
    assert!(sorted > 50 && refused > 50, "{sorted} and {refused}");
}

#[test]
fn a_line_that_does_not_parse_is_named_by_its_number() {
    let good: Vec<Stamped<u16>> = (0..5)
        .map(|n| Stamped {
            tick: Tick(n),
            seq: 0,
            cmd: 0,
        })
        .collect();
    let text = written(&HEADER, &good);
    for broken in 0..6 {
        let mut lines: Vec<&str> = text.lines().collect();
        lines[broken] = r#"{"tick":0,"extra":1}"#;
        let refused = Log::parse(&lines.join("\n"), 3);
        assert!(
            matches!(refused, Err(Refused::Parse { line, .. }) if line == broken + 1),
            "line {}: {refused:?}",
            broken + 1
        );
    }
    assert_eq!(Log::parse("", 3), Err(Refused::Empty));
}

#[test]
fn a_refusal_says_what_was_found_and_where() {
    let said = [
        Refused::Empty,
        Refused::Parse {
            line: 4,
            message: "bad".to_owned(),
        },
        Refused::Magic {
            found: "png".to_owned(),
        },
        Refused::Format {
            found: 2,
            expected: 1,
        },
        Refused::Sim {
            found: 8,
            expected: 9,
        },
        Refused::Unsorted { line: 5 },
    ]
    .map(|refused| refused.to_string());
    assert_eq!(
        said,
        [
            "the log has no header line",
            "line 4: bad",
            "magic \"png\", expected \"loom-save\"",
            "format 2, expected 1",
            "sim 8, expected 9",
            "line 5: not after the line before in (tick, seq)",
        ]
    );
}

fn read_back<T: Copy + Serialize + serde::de::DeserializeOwned>(number: T) -> [T; 2] {
    let header = LogHeader {
        format: FORMAT,
        sim: 3,
        setup: number,
    };
    let entry = Stamped {
        tick: Tick(0),
        seq: 0,
        cmd: number,
    };
    let read = InputLog::<T, T>::parse(&written(&header, &[entry]), 3).unwrap();
    [read.header.setup, read.entries[0].cmd]
}

proptest! {
    #[test]
    fn prop_a_float_in_a_log_is_read_to_its_last_bit(
        wide in prop::num::f64::NORMAL | prop::num::f64::SUBNORMAL | prop::num::f64::ZERO,
        slim in prop::num::f32::NORMAL | prop::num::f32::SUBNORMAL | prop::num::f32::ZERO,
    ) {
        for number in [wide, 7.0 / 60.0] {
            prop_assert_eq!(read_back(number).map(f64::to_bits), [number.to_bits(); 2]);
        }
        prop_assert_eq!(read_back(slim).map(f32::to_bits), [slim.to_bits(); 2]);
    }
}
