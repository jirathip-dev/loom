use std::collections::BTreeSet;

use loom_core::{Stamped, StateHash};

use crate::guard::guarded;
use crate::{Failed, Game, How, Log};

/// A running game, the tick it is at, the one it started at, the one it is to end at, and how many commands it was handed.
pub struct Live<G> {
    game: G,
    pub from: u64,
    pub tick: u64,
    pub end: u64,
    pub taken: usize,
}

/// What is seen of a game after each tick, each fault once. One that stopped is asked nothing more.
pub struct Seen<C> {
    pub offered: Vec<C>,
    pub faults: Vec<String>,
    pub stopped: bool,
}

/// The commands of a sorted list that are for `tick`.
pub fn due<C>(entries: &[Stamped<C>], tick: u64) -> &[Stamped<C>] {
    let first = entries.partition_point(|it| it.tick.0 < tick);
    let end = entries.partition_point(|it| it.tick.0 <= tick);
    entries.get(first..end).unwrap_or_default()
}

impl<G: Game> Live<G> {
    pub fn start(log: &Log<G>, how: &How<'_>) -> Result<Self, Failed> {
        log.check(G::SIM)?;
        let begin = || {
            let game = G::start(&log.header.setup, how.save)?;
            let from = game.state()?.tick.0;
            Ok::<_, Failed>((game, from))
        };
        let (game, from) = guarded(begin)??;
        if let Some(early) = log.entries.first().filter(|it| it.tick.0 < from) {
            let at = early.tick.0;
            return Err(format!("a command is for tick {at}, and the run starts at {from}").into());
        }
        let last = log.entries.last().map(|it| it.tick.0.saturating_add(1));
        let asked = how.at.iter().copied().chain(last).max().unwrap_or(from);
        let ticks = how.ticks.map(|ticks| from.saturating_add(ticks));
        let end = ticks.unwrap_or(asked);
        if let Some(far) = how.at.iter().find(|at| !(from..=end).contains(at)) {
            let why = format!("tick {far} is not in the run, which is from {from} to {end}");
            return Err(why.into());
        }
        Ok(Self {
            game,
            from,
            tick: from,
            end,
            taken: 0,
        })
    }

    pub fn ask<T>(&mut self, what: impl FnOnce(&mut G) -> T) -> Result<T, String> {
        guarded(|| what(&mut self.game))
    }

    fn after(&mut self, work: impl FnOnce(&mut G)) -> Seen<G::Command> {
        let seen = self.ask(|game| {
            work(game);
            (game.offer(), game.judge())
        });
        let stopped = seen.is_err();
        let (offered, mut faults) = seen.unwrap_or_else(|why| (Vec::new(), vec![why]));
        let mut known = BTreeSet::new();
        faults.retain(|says| known.insert(says.clone()));
        Seen {
            offered,
            faults,
            stopped,
        }
    }

    pub fn seen(&mut self) -> Seen<G::Command> {
        self.after(|_| ())
    }

    pub fn next(&mut self, commands: &[Stamped<G::Command>]) -> Seen<G::Command> {
        self.tick += 1;
        let mut taken = 0;
        let seen = self.after(|game| {
            for it in commands {
                taken += 1;
                game.take(&it.cmd);
            }
            game.tick();
        });
        self.taken += taken;
        seen
    }

    pub fn hash(&mut self) -> Result<StateHash, Failed> {
        let state = self.ask(|game| game.state())??;
        let (told, tick) = (state.tick.0, self.tick);
        if told == tick {
            return Ok(state.total);
        }
        Err(
            format!("the game says it is at tick {told} after the tick that leads to {tick}")
                .into(),
        )
    }
}
