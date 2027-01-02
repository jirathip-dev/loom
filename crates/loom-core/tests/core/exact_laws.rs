use loom_core::{FORMAT, MAGIC, Registry, SaveHeader, SimId, State};
use proptest::num::{f32 as single, f64 as double};
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use crate::log_laws::read_back;
use crate::shared::core_world;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Pair {
    wide: f64,
    slim: f32,
}

impl Pair {
    fn bits(self) -> (u64, u32) {
        (self.wide.to_bits(), self.slim.to_bits())
    }
}

fn registry() -> Registry {
    Registry::default()
        .component::<Pair>("Part")
        .resource::<Pair>("Shared")
}

fn assert_a_save_and_a_log_give_back(pair: Pair) {
    let mut world = core_world(4, 2, 9);
    world.insert_resource(pair);
    assert!(world.spawn(SimId(1), (pair,)));
    let state = registry().capture(&world).unwrap();
    let hash = state.hash().unwrap();
    let header = SaveHeader {
        magic: MAGIC.to_owned(),
        format: FORMAT,
        sim: 3,
        setup: pair,
        tick: state.tick,
        hash: hash.total,
    };
    let save = serde_json::to_string(&(header, state)).unwrap();

    let (header, state): (SaveHeader<Pair>, State) = serde_json::from_str(&save).unwrap();
    assert_eq!(header.hash, hash.total);
    assert_eq!(state.hash().unwrap(), hash, "{pair:?} as read, in no world");
    let world = registry().restore(&state).unwrap();
    let again = registry().capture(&world).unwrap();
    assert_eq!(again.hash().unwrap(), hash, "{pair:?} in a world again");

    let [log_setup, command] = read_back(pair);
    let part = *world.get::<Pair>(SimId(1)).unwrap();
    let shared = *world.resource::<Pair>();
    let all = [header.setup, part, shared, log_setup, command];
    assert_eq!(all.map(Pair::bits), [pair.bits(); 5], "{pair:?}");
}

#[test]
fn the_least_the_largest_and_both_zeros_are_read_to_their_last_bit() {
    let wides = [
        0.0,
        f64::from_bits(1),
        f64::MIN_POSITIVE.next_down(),
        f64::MIN_POSITIVE,
        f64::EPSILON,
        1.0_f64.next_down(),
        1e23,
        f64::MAX.next_down(),
        f64::MAX,
    ];
    let slims = [
        0.0,
        f32::from_bits(1),
        f32::MIN_POSITIVE.next_down(),
        f32::MIN_POSITIVE,
        f32::EPSILON,
        1.0_f32.next_down(),
        16_777_216.0,
        f32::MAX.next_down(),
        f32::MAX,
    ];
    for (wide, slim) in wides.into_iter().zip(slims) {
        assert_a_save_and_a_log_give_back(Pair { wide, slim });
        let (wide, slim) = (-wide, -slim);
        assert_a_save_and_a_log_give_back(Pair { wide, slim });
    }
}

#[test]
fn times_in_sixtieths_of_a_second_are_read_to_their_last_bit() {
    for tick in 0..2000_u16 {
        assert_a_save_and_a_log_give_back(Pair {
            wide: f64::from(tick) / 60.0,
            slim: f32::from(tick) / 60.0,
        });
    }
}

#[test]
fn a_number_is_written_as_it_was_before_it_was_read_exactly() {
    let pair = Pair {
        wide: 7.0 / 60.0,
        slim: 0.1,
    };
    let mut world = core_world(4, 2, 9);
    world.insert_resource(pair);
    let state = registry().capture(&world).unwrap();
    let parts = serde_json::to_string(&state.resources).unwrap();
    assert_eq!(
        parts,
        r#"{"Shared":{"slim":0.10000000149011612,"wide":0.11666666666666667}}"#
    );
    assert_eq!(
        serde_json::to_string(&pair).unwrap(),
        r#"{"wide":0.11666666666666667,"slim":0.1}"#
    );
    assert_eq!(FORMAT, 1);
}

proptest! {
    #[test]
    fn prop_a_float_in_a_save_or_a_log_is_read_to_its_last_bit(
        wide in prop_oneof![
            double::NORMAL | double::SUBNORMAL | double::ZERO,
            (-6000..6000_i16).prop_map(|n| f64::from(n) / 60.0),
        ],
        slim in prop_oneof![
            single::NORMAL | single::SUBNORMAL | single::ZERO,
            (-6000..6000_i16).prop_map(|n| f32::from(n) / 60.0),
        ],
    ) {
        assert_a_save_and_a_log_give_back(Pair { wide, slim });
    }
}
