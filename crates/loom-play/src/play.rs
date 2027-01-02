use loom_core::StateHash;
use serde::{Serialize, Serializer};

use crate::live::{Live, Seen, due};
use crate::{Failed, Game, Log};

/// How a log is run: from a save or not, for how many ticks, and the ticks to stop and look at. Without `ticks` it ends after the last command and the last of `at`.
#[derive(Clone, Copy, Debug, Default)]
pub struct How<'a> {
    pub save: Option<&'a [u8]>,
    pub ticks: Option<u64>,
    pub at: &'a [u64],
}

/// Something the game judged to be wrong, and the first tick it was so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fault {
    pub tick: u64,
    pub says: String,
}

/// Where things stood at a tick, and what could be done then.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stand<C> {
    pub tick: u64,
    pub told: Vec<String>,
    pub offered: Vec<C>,
}

/// What came of a run: its first and last tick, the commands it was handed, the one it stopped at too, and those it was not, and no hash if the game stopped.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Played<C> {
    pub from: u64,
    pub to: u64,
    pub taken: usize,
    pub left: usize,
    #[serde(serialize_with = "digits")]
    pub hash: Option<StateHash>,
    pub faults: Vec<Fault>,
    pub stands: Vec<Stand<C>>,
}

/// What came of a log that was run again, and the hash it was held to; none for a game that is to stop.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Replayed<C> {
    pub same: bool,
    #[serde(serialize_with = "digits")]
    pub wanted: Option<StateHash>,
    #[serde(flatten)]
    pub played: Played<C>,
}

/// A hash as the 32 digits in which a report gives it and `--hash` takes it.
pub fn written(hash: Option<StateHash>) -> Option<String> {
    hash.map(|hash| format!("{:032x}", hash.0))
}

#[expect(clippy::ref_option, reason = "serde hands a field by reference")]
pub fn digits<S: Serializer>(hash: &Option<StateHash>, to: S) -> Result<S::Ok, S::Error> {
    written(*hash).serialize(to)
}

impl<C> Played<C> {
    /// Whether nothing was judged wrong.
    #[must_use]
    pub const fn held(&self) -> bool {
        self.faults.is_empty()
    }
}

impl<C> Replayed<C> {
    /// Whether the hash is the wanted one and nothing was judged wrong.
    #[must_use]
    pub const fn held(&self) -> bool {
        self.same && self.played.held()
    }
}

/// Runs a log and gives `watch` the game as it starts and after each tick, until that wants no more, the game stops or the time is up. Tells whether it was the time.
pub fn run<G: Game>(
    log: &Log<G>,
    how: &How<'_>,
    mut watch: impl FnMut(&mut Live<G>, &Seen<G::Command>) -> Result<bool, Failed>,
) -> Result<(Live<G>, bool), Failed> {
    let mut live = Live::<G>::start(log, how)?;
    let mut seen = live.seen();
    while watch(&mut live, &seen)? && !seen.stopped {
        if live.tick >= live.end {
            return Ok((live, true));
        }
        seen = live.next(due(&log.entries, live.tick));
    }
    Ok((live, false))
}

/// Runs a log without a window, and tells how things stand at each of `at` and at the end.
pub fn play<G: Game>(log: &Log<G>, how: &How<'_>) -> Result<Played<G::Command>, Failed> {
    watched::<G>(log, how, |_| Ok(Ok(())))
}

/// `play` that hands the game to `also` at each of `at`. What `also` says in its inner error is a fault that stops the run.
pub fn watched<G: Game>(
    log: &Log<G>,
    how: &How<'_>,
    mut also: impl FnMut(&mut Live<G>) -> Result<Result<(), String>, Failed>,
) -> Result<Played<G::Command>, Failed> {
    let (mut faults, mut stands) = (Vec::new(), Vec::new());
    let (mut live, whole) = run::<G>(log, how, |live, seen| {
        let tick = live.tick;
        for says in &seen.faults {
            note(&mut faults, tick, says.clone());
        }
        let wanted = how.at.contains(&tick);
        if seen.stopped || !(wanted || tick == live.end) {
            return Ok(true);
        }
        let mut done = live.ask(|game| game.tell()).map(|told| {
            stands.push(Stand {
                tick,
                told,
                offered: seen.offered.clone(),
            });
        });
        if wanted && done.is_ok() {
            done = also(live)?;
        }
        let goes_on = done.is_ok();
        if let Err(why) = done {
            note(&mut faults, tick, why);
        }
        Ok(goes_on)
    })?;
    Ok(Played {
        from: live.from,
        to: live.tick,
        taken: live.taken,
        left: log.entries.len() - live.taken,
        hash: if whole { Some(live.hash()?) } else { None },
        faults,
        stands,
    })
}

fn note(faults: &mut Vec<Fault>, tick: u64, says: String) {
    if !faults.iter().any(|known| known.says == says) {
        faults.push(Fault { tick, says });
    }
}

/// Runs a log again and holds the state at its end to the `wanted` hash; none is for a game that stopped before.
pub fn replay<G: Game>(
    log: &Log<G>,
    how: &How<'_>,
    wanted: Option<StateHash>,
) -> Result<Replayed<G::Command>, Failed> {
    let played = play::<G>(log, how)?;
    Ok(Replayed {
        same: played.hash == wanted,
        wanted,
        played,
    })
}
