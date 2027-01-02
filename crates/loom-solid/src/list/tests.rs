use std::collections::BTreeSet;
use std::hash::{BuildHasher, BuildHasherDefault, Hash};

use super::{List, Quick, pairs};

fn hash(key: impl Hash) -> u64 {
    BuildHasherDefault::<Quick>::default().hash_one(key)
}

#[test]
fn numbers_that_lie_near_each_other_are_told_apart_by_their_hash() {
    let near = || (-20..20_i64).flat_map(|x| (-20..20_i64).map(move |y| [x, y]));
    let few = |hashes: Vec<u64>| {
        let low: BTreeSet<u64> = hashes.iter().map(|hash| hash % 4096).collect();
        (
            hashes.iter().collect::<BTreeSet<_>>().len(),
            low.len() > 1000,
        )
    };
    assert_eq!(few(near().map(hash).collect()), (1600, true));
    assert_eq!(
        few(near()
            .map(|[x, y]| hash(i128::from(x) << 64 | i128::from(y + 20)))
            .collect()),
        (1600, true)
    );
    assert_eq!(few((0..1600_u32).map(hash).collect()), (1600, true));
    assert_eq!(few((0..1600_usize).map(hash).collect()), (1600, true));
}

#[test]
fn a_ring_goes_on_from_its_last_thing_to_its_first() {
    let ring: List<u8> = vec![1, 2, 3].into();
    assert_eq!(
        ring.pairs().collect::<Vec<_>>(),
        [(&1, &2), (&2, &3), (&3, &1)]
    );
    assert_eq!(pairs::<u8>(&[]).count(), 0);
}

#[test]
fn numbers_that_differ_far_up_are_spread_by_their_hash() {
    let low: BTreeSet<u64> = (0..256_u64).map(|n| hash(n << 32) % 256).collect();
    assert!(low.len() > 128, "{}", low.len());
}
