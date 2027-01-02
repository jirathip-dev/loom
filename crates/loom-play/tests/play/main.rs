#[path = "../../examples/grid/cubes.rs"]
mod cubes;
#[path = "../../examples/grid/disk.rs"]
mod disk;
mod faults;
#[path = "../../examples/grid/game.rs"]
mod grid;
mod laws;
mod pictures;
mod runs;
mod tool;
mod toy;
#[path = "../../examples/walk/game.rs"]
mod walk;

use loom_core::{FORMAT, InputLog, LogHeader, Stamped, Tick};
use loom_play::{Game, How, Log};

fn log<G: Game>(setup: G::Setup, steps: impl IntoIterator<Item = (u64, G::Command)>) -> Log<G> {
    let mut entries: Vec<Stamped<G::Command>> = Vec::new();
    for (tick, cmd) in steps {
        let tick = Tick(tick);
        let last = entries.last().filter(|it| it.tick == tick);
        let seq = last.map_or(0, |it| it.seq + 1);
        entries.push(Stamped { tick, seq, cmd });
    }
    InputLog {
        header: LogHeader {
            format: FORMAT,
            sim: G::SIM,
            setup,
        },
        entries,
    }
}

fn ticks<'a>(ticks: u64) -> How<'a> {
    How {
        ticks: Some(ticks),
        ..How::default()
    }
}

fn at(at: &[u64]) -> How<'_> {
    How {
        at,
        ..How::default()
    }
}
