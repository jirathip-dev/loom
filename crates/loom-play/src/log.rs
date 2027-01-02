use loom_core::{FORMAT, LogHeader, Stamped};
use serde::Serialize;

use crate::{Failed, Game};

/// The text of a log that `InputLog::parse` reads back: the setup on the first line, then a command a line.
pub fn text<G: Game>(setup: &G::Setup, entries: &[Stamped<G::Command>]) -> Result<String, Failed> {
    let header = LogHeader {
        format: FORMAT,
        sim: G::SIM,
        setup,
    };
    let mut out = line(&header)?;
    for entry in entries {
        out.push_str(&line(entry)?);
    }
    Ok(out)
}

fn line(value: &impl Serialize) -> Result<String, Failed> {
    Ok(serde_json::to_string(value)? + "\n")
}
