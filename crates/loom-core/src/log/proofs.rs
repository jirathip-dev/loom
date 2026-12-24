use super::{Stamped, unsorted};
use crate::Tick;

#[kani::proof]
#[kani::unwind(4)]
fn a_log_is_taken_only_when_strictly_in_order() {
    let stamps: [(u64, u32); 3] = kani::any();
    let entries = stamps.map(|(tick, seq)| Stamped {
        tick: Tick(tick),
        seq,
        cmd: (),
    });
    let [a, b, c] = stamps;
    match unsorted(&entries) {
        None => assert!(a < b && b < c && a < c),
        Some(0) => assert!(a >= b),
        Some(at) => assert!(at == 1 && a < b && b >= c),
    }
}
