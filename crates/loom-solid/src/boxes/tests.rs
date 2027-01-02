use proptest::collection::vec;
use proptest::prelude::*;

use super::{Bounds, Tree};
use crate::axis::each;

fn boxes() -> impl Strategy<Value = Bounds> {
    (
        proptest::array::uniform3(0..9_u8),
        proptest::array::uniform3(0..4_u8),
    )
        .prop_map(|(low, size)| Bounds {
            low: low.map(f64::from),
            high: each(|axis| f64::from(axis.of(&low) + axis.of(&size))),
        })
}

proptest! {
    #[test]
    fn prop_a_tree_parts_places_in_a_line_into_halves_that_stay_apart(
        which in 0..3_usize, order in Just((-40..40_i32).collect::<Vec<_>>()).prop_shuffle(),
    ) {
        let place = |at: i32| [0, 1, 2].map(|axis| if axis == which { f64::from(at) } else { 0.0 });
        let tree = Tree::new(order.iter().map(|&at| Bounds::around([&place(at)])));
        for (at, node) in tree.0.iter().enumerate().filter(|(_, node)| !node.leaf) {
            prop_assert!(!tree.0[at + 1].around.meets(&tree.0[node.next].around));
        }
    }

    #[test]
    fn prop_a_tree_finds_each_box_that_meets_one_and_no_other(all in vec(boxes(), 0..40), near in boxes()) {
        let mut found = Vec::new();
        Tree::new(all.iter().copied()).find(&near, |number| found.push(number));
        found.sort_unstable();
        let apart = |one: &Bounds, other: &Bounds| one.low.iter().zip(other.high).any(|(low, high)| *low > high);
        let want: Vec<usize> = (0..all.len()).filter(|&at| !apart(&all[at], &near) && !apart(&near, &all[at])).collect();
        prop_assert_eq!(found, want);
    }

    #[test]
    fn prop_a_box_round_some_places_holds_each_of_them(places in vec(proptest::array::uniform3(-9.0..9.0_f64), 1..9)) {
        let (tight, around) = (Bounds::tight(&places), Bounds::around(&places));
        let holds = |bounds: &Bounds, place: &[f64; 3]| bounds.meets(&Bounds { low: *place, high: *place });
        prop_assert!(places.iter().all(|place| holds(&tight, place) && holds(&around, place)));
        prop_assert!(around.low.iter().zip(tight.low).all(|(out, edge)| *out < edge));
        prop_assert!(around.high.iter().zip(tight.high).all(|(out, edge)| *out > edge));
        let size = tight.size();
        prop_assert!((0..3).all(|k| places.iter().any(|one| places.iter().any(|other| (one[k] - other[k] - size[k]).abs() < 1e-12))));
    }
}
