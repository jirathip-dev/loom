use crate::{FORMAT, MAGIC, NextId, Refused, SaveHeader, SimId, StateHash, Tick};

#[kani::proof]
fn tick_and_next_id_are_strictly_monotonic() {
    let raw_tick: u64 = kani::any();
    kani::assume(raw_tick < u64::MAX);
    let next_tick = Tick(raw_tick).next();
    assert_eq!(next_tick.0, raw_tick + 1);
    assert!(next_tick > Tick(raw_tick));

    let raw_id: u64 = kani::any();
    kani::assume(raw_id < u64::MAX);
    let mut counter = NextId(SimId(raw_id));
    let issued = counter.issue();
    assert_eq!(issued, SimId(raw_id));
    assert_eq!(counter.0, SimId(raw_id + 1));
    assert!(counter.0 > issued);
}

#[kani::proof]
fn save_header_refuses_mismatched_versions() {
    let format: u32 = kani::any();
    let sim: u32 = kani::any();
    let expected_sim: u32 = kani::any();
    let header = SaveHeader {
        magic: MAGIC.to_owned(),
        format,
        sim,
        setup: (),
        tick: Tick(0),
        hash: StateHash(0),
    };
    match header.check(expected_sim) {
        Ok(()) => {
            assert_eq!(format, FORMAT);
            assert_eq!(sim, expected_sim);
        }
        Err(Refused::Format { found, expected }) => {
            assert_ne!(format, FORMAT);
            assert_eq!(found, format);
            assert_eq!(expected, FORMAT);
        }
        Err(Refused::Sim { found, expected }) => {
            assert_eq!(format, FORMAT);
            assert_ne!(sim, expected_sim);
            assert_eq!(found, sim);
            assert_eq!(expected, expected_sim);
        }
        Err(_) => unreachable!(),
    }
}
