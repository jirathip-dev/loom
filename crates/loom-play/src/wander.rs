use std::ops::Range;

use loom_core::{InputLog, Seed, Stamped, StateHash, StreamName, Streams, Tick};
use serde::Serialize;

use crate::live::{Live, due};
use crate::play::{digits, run};
use crate::shorten::{Short, shortest};
use crate::{Failed, Fault, Game, How, Log, play, text};

/// After so many faults no new seed is begun.
pub const MOST_FAULTS: usize = 8;

/// How the seeded player goes: its seeds, the ticks each plays for, and the most ticks it lets pass after a command, each time drawn anew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wander {
    pub seeds: Range<u64>,
    pub ticks: u64,
    pub pause: u32,
}

/// A fault, the first seed that met it and how many did, and the shortest log that shows it, at tick `to`. `least` says that nothing more could be left out of it, and `repeats` that a run of that log showed the fault again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub says: String,
    pub seed: u64,
    pub seeds: u64,
    pub from: u64,
    pub to: u64,
    pub commands: usize,
    pub least: bool,
    pub repeats: bool,
    #[serde(serialize_with = "digits")]
    pub hash: Option<StateHash>,
    #[serde(skip)]
    pub log: String,
}

/// What came of all the seeds that were played. After the eighth fault no new seed is begun.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Wandered {
    pub seeds: u64,
    pub faults: Vec<Found>,
}

struct Walk<C> {
    entries: Vec<Stamped<C>>,
    from: u64,
    end: u64,
    faults: Vec<String>,
}

impl Default for Wander {
    fn default() -> Self {
        Self {
            seeds: 0..100,
            ticks: 1_000,
            pause: 0,
        }
    }
}

impl Wandered {
    /// Whether no seed met a fault.
    #[must_use]
    pub const fn held(&self) -> bool {
        self.faults.is_empty()
    }
}

/// Plays the game once a seed: first the commands of `log`, then ones picked from what is offered. A seed ends at its first fault.
pub fn wander<G: Game>(
    log: &Log<G>,
    save: Option<&[u8]>,
    how: &Wander,
) -> Result<Wandered, Failed> {
    log.check(G::SIM)?;
    let mut all = Wandered {
        seeds: 0,
        faults: Vec::new(),
    };
    for seed in how.seeds.clone() {
        if all.faults.len() >= MOST_FAULTS {
            break;
        }
        all.seeds += 1;
        let seeded = |why: Failed| format!("seed {seed}: {why}");
        let walk = walk::<G>(log, save, how, seed).map_err(seeded)?;
        for says in &walk.faults {
            if let Some(known) = all.faults.iter_mut().find(|it| it.says == *says) {
                known.seeds += 1;
            } else {
                let found = found::<G>(log, save, &walk, (seed, says)).map_err(seeded)?;
                all.faults.push(found);
            }
        }
    }
    Ok(all)
}

fn walk<G: Game>(
    log: &Log<G>,
    save: Option<&[u8]>,
    how: &Wander,
    seed: u64,
) -> Result<Walk<G::Command>, Failed> {
    let run = How {
        save,
        ticks: Some(how.ticks),
        at: &[],
    };
    let mut live = Live::<G>::start(log, &run)?;
    let mut streams = Streams::new(Seed(seed));
    let luck = streams.of(StreamName("wander"));
    let mut entries = log.entries.clone();
    let mut idle_until = entries.last().map_or(live.from, |it| it.tick.0 + 1);
    let mut now = live.seen();
    while now.faults.is_empty() && live.tick < live.end {
        let tick = live.tick;
        let some = u32::try_from(now.offered.len())?;
        if tick >= idle_until && some > 0 {
            let pick = usize::try_from(luck.below(some))?;
            entries.push(Stamped {
                tick: Tick(tick),
                seq: 0,
                cmd: now.offered.swap_remove(pick),
            });
            idle_until = tick + 1 + u64::from(luck.below(how.pause.saturating_add(1)));
        }
        now = live.next(due(&entries, tick));
    }
    if now.faults.is_empty() {
        live.hash()?;
    }
    Ok(Walk {
        entries,
        from: live.from,
        end: live.tick,
        faults: now.faults,
    })
}

fn shows<G: Game>(
    log: &Log<G>,
    save: Option<&[u8]>,
    ticks: u64,
    says: &str,
) -> Result<Option<u64>, Failed> {
    let how = How {
        save,
        ticks: Some(ticks),
        at: &[],
    };
    let mut at = None;
    run::<G>(log, &how, |live, seen| {
        let is_it = seen.faults.iter().any(|it| it == says);
        at = is_it.then_some(live.tick);
        Ok(!is_it)
    })?;
    Ok(at)
}

fn found<G: Game>(
    log: &Log<G>,
    save: Option<&[u8]>,
    walk: &Walk<G::Command>,
    (seed, says): (u64, &String),
) -> Result<Found, Failed> {
    let (setup, from) = (&log.header.setup, walk.from);
    let whole = text::<G>(setup, &walk.entries)?;
    let mut trial: Log<G> = InputLog::parse(&whole, G::SIM)?;
    let first = trial.entries.clone();
    let mut again = |entries: &[Stamped<G::Command>], end: u64| {
        trial.entries = entries.to_vec();
        shows::<G>(&trial, save, end - from, says).unwrap_or_default()
    };
    let mut found = Found {
        says: says.clone(),
        seed,
        seeds: 1,
        from,
        to: walk.end,
        commands: walk.entries.len(),
        least: false,
        repeats: false,
        hash: None,
        log: whole,
    };
    if again(&first, walk.end) != Some(walk.end) {
        return Ok(found);
    }
    let Short {
        entries,
        end,
        least,
    } = shortest(first, (from, walk.end), &mut again);
    let short = text::<G>(setup, &entries)?;
    let how = How {
        save,
        ticks: Some(end - from),
        at: &[],
    };
    let played = play::<G>(&InputLog::parse(&short, G::SIM)?, &how)?;
    let fault = Fault {
        tick: end,
        says: says.clone(),
    };
    if played.faults.contains(&fault) {
        found.repeats = true;
        found.least = least;
        found.commands = entries.len();
        (found.to, found.hash, found.log) = (end, played.hash, short);
    }
    Ok(found)
}
