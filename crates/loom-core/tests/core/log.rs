use loom_core::{FORMAT, MAGIC, Refused, SaveHeader, StateHash, Tick};
use serde::Deserialize;

#[derive(Debug, PartialEq, Eq, Deserialize)]
struct Setup {
    seed: u64,
}

const SIM: u32 = 0;

#[test]
fn a_save_header_checks_magic_then_format_then_sim() {
    let header = |magic: &str, format, sim| SaveHeader {
        magic: magic.to_owned(),
        format,
        sim,
        setup: Setup { seed: 1 },
        tick: Tick(0),
        hash: StateHash(0),
    };
    assert_eq!(header(MAGIC, FORMAT, SIM).check(SIM), Ok(()));
    assert_eq!(
        header("png", 9, 9).check(SIM),
        Err(Refused::Magic {
            found: "png".to_owned()
        })
    );
    assert_eq!(
        header(MAGIC, 9, 9).check(SIM),
        Err(Refused::Format {
            found: 9,
            expected: FORMAT
        })
    );
    assert_eq!(
        header(MAGIC, FORMAT, 9).check(SIM),
        Err(Refused::Sim {
            found: 9,
            expected: SIM
        })
    );
}
