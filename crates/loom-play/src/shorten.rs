use loom_core::{Stamped, Tick};

const MOST_TRIES: u32 = 4_000;
const MOST_FOR_PAIRS: usize = 30;

type Entries<C> = Vec<Stamped<C>>;
type Shows<'a, C> = dyn FnMut(&[Stamped<C>], u64) -> Option<u64> + 'a;

/// A log that shows a fault at tick `end`, and whether no shorter one was left untried.
pub struct Short<C> {
    pub entries: Entries<C>,
    pub end: u64,
    pub least: bool,
}

struct Search<'a, C> {
    best: Entries<C>,
    from: u64,
    end: u64,
    tries: u32,
    shows: &'a mut Shows<'a, C>,
}

/// Shortens a log that shows a fault at `end`. `shows` runs another one and gives the tick of the same fault if it comes no later than the tick it is handed. In the end no command, no two of a log of at most 30, and no tick of waiting before a command can be left out, unless the tries ran out.
pub fn shortest<C: Clone>(
    entries: Entries<C>,
    (from, end): (u64, u64),
    shows: &mut Shows<'_, C>,
) -> Short<C> {
    let mut search = Search {
        best: entries,
        from,
        end,
        tries: MOST_TRIES,
        shows,
    };
    while search.leave_out() || search.leave_out_pairs() || search.wait_less() {}
    Short {
        least: search.tries > 0 && search.best.len() <= MOST_FOR_PAIRS,
        entries: search.best,
        end: search.end,
    }
}

fn earlier<C: Clone>(entries: &[Stamped<C>], at: usize, less: u64) -> Entries<C> {
    let mut last = None;
    let moved = entries.iter().enumerate().map(|(place, it)| {
        let less = if place < at { 0 } else { less };
        let tick = Tick(it.tick.0.saturating_sub(less));
        let seq = match last {
            Some((same, seq)) if same == tick => seq + 1,
            _ => 0,
        };
        last = Some((tick, seq));
        Stamped {
            tick,
            seq,
            cmd: it.cmd.clone(),
        }
    });
    moved.collect()
}

fn without<C: Clone>(
    entries: &[Stamped<C>],
    at: usize,
    size: usize,
    closed: bool,
) -> Option<Entries<C>> {
    let next = at.saturating_add(size);
    let (first, later) = (entries.get(at)?, entries.get(next));
    let less = later.map_or(0, |later| later.tick.0 - first.tick.0);
    if closed && less == 0 {
        return None;
    }
    let kept = entries.iter().enumerate();
    let kept = kept.filter(|(place, _)| !(at..next).contains(place));
    let kept: Entries<C> = kept.map(|(_, it)| it.clone()).collect();
    Some(earlier(&kept, at, if closed { less } else { 0 }))
}

impl<C: Clone> Search<'_, C> {
    fn takes(&mut self, other: impl FnOnce(&[Stamped<C>]) -> Option<Entries<C>>) -> bool {
        if self.tries == 0 {
            return false;
        }
        let Some(other) = other(&self.best) else {
            return false;
        };
        self.tries -= 1;
        let Some(end) = (self.shows)(&other, self.end) else {
            return false;
        };
        (self.best, self.end) = (other, end);
        true
    }

    fn leave_out(&mut self) -> bool {
        let (before, mut size) = (self.best.len(), self.best.len());
        while size > 0 {
            let mut at = 0;
            while let Some([_, ..]) = self.best.get(at..) {
                let mut less = |closed| self.takes(|best| without(best, at, size, closed));
                if !less(true) && !less(false) {
                    at += size;
                }
            }
            size /= 2;
        }
        self.best.len() < before
    }

    fn leave_out_pairs(&mut self) -> bool {
        let count = self.best.len();
        if count > MOST_FOR_PAIRS {
            return false;
        }
        let pairs = (0..count).flat_map(|other| (0..other).map(move |one| (one, other)));
        for (one, other) in pairs {
            for closed in [true, false] {
                let less = |from: &[Stamped<C>], at| {
                    without(from, at, 1, closed).or_else(|| without(from, at, 1, false))
                };
                if self.takes(|best| less(&less(best, other)?, one)) {
                    return true;
                }
            }
        }
        false
    }

    fn wait_less(&mut self) -> bool {
        let mut did = false;
        let mut at = 0;
        while let Some(tick) = self.best.get(at).map(|it| it.tick.0) {
            let before = at.checked_sub(1).and_then(|at| self.best.get(at));
            let soonest = before.map_or(self.from, |it| tick.min(it.tick.0 + 1));
            let most = tick - soonest;
            let halves = std::iter::successors(Some(most), |less| Some(less / 2));
            let mut tries = halves.take_while(|less| *less > 0);
            if tries.any(|less| self.takes(|best| Some(earlier(best, at, less)))) {
                did = true;
            } else {
                at += 1;
            }
        }
        did
    }
}

#[cfg(test)]
mod tests;
