use super::one::One;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Lies = (u64, Reverse<u32>, usize);

/// How many more drops there may be, and which of those that lie as it is made give way to one that comes.
pub struct Room {
    free: usize,
    over: usize,
    lie: Vec<Lies>,
    old: Option<BinaryHeap<Lies>>,
}

impl Room {
    pub fn new(each: &[One], most: u32) -> Self {
        let limit = usize::try_from(most).unwrap_or(usize::MAX);
        let there = each.iter().enumerate().filter(|(_, one)| one.radius > 0.0);
        let count = there.clone().count();
        let lie = there.filter(|(_, one)| one.lies());
        let lie = lie.map(|(at, one)| (one.since.to_bits(), Reverse(one.name), at));
        Self {
            free: limit.saturating_sub(count),
            over: count.saturating_sub(limit),
            lie: lie.collect(),
            old: None,
        }
    }

    /// Makes room for as many of `wanted` as it can, and gives how many. Those that have lain longest go, and of them only one that `lies` until now. One that goes is left with no radius.
    pub fn make(&mut self, each: &mut [One], wanted: usize, lies: &dyn Fn(usize) -> bool) -> usize {
        while self.free < wanted + self.over {
            let lie = &mut self.lie;
            let old = self.old.get_or_insert_with(|| std::mem::take(lie).into());
            let Some((.., at)) = old.pop() else {
                break;
            };
            let one = each.get_mut(at).filter(|one| one.radius > 0.0);
            let Some(one) = one.filter(|_| lies(at)) else {
                continue;
            };
            one.radius = 0.0;
            self.give();
        }
        let got = wanted.min(self.free);
        self.free -= got;
        got
    }

    /// Has one more place, as a drop is gone.
    pub fn give(&mut self) {
        if self.over > 0 {
            self.over -= 1;
        } else {
            self.free += 1;
        }
    }

    /// Takes away what is over the limit: what lies first, and then what came last.
    pub fn trim(mut self, each: &mut Vec<One>) {
        self.make(each, 0, &|_| true);
        each.retain(|one| one.radius > 0.0);
        each.truncate(each.len().saturating_sub(self.over));
    }
}
