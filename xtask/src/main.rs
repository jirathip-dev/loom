#![forbid(unsafe_code)]

mod declared;
mod gates;
mod laws;
mod modules;
mod room;
mod token;

use std::io::Write;
use std::path::Path;
use std::process::{Command, ExitCode};

fn main() -> Result<ExitCode, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent folder")?;
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("check") => check(root, args),
        Some("laws") => told(&laws::faults(root, laws::OWED)?),
        Some("mutant-gates") => told(&gates::faults(root, gates::JUDGED_BY_NONE_YET)?),
        Some("mutant-room") => mutant_room(root),
        other => Err(format!(
            "unknown verb {other:?}; verbs: check, laws, mutant-gates, mutant-room"
        )),
    }
}

fn told(faults: &[String]) -> Result<ExitCode, String> {
    for fault in faults {
        writeln!(std::io::stderr(), "{fault}").map_err(|why| why.to_string())?;
    }
    Ok(ExitCode::from(u8::from(!faults.is_empty())))
}

fn mutant_room(root: &Path) -> Result<ExitCode, String> {
    let (lines, faults) = room::room(root)?;
    let (limit, left) = (room::LIMIT, room::LIMIT.saturating_sub(lines));
    let used = format!("the mutants folders hold {lines} of {limit} lines: {left} left");
    writeln!(std::io::stdout(), "{used}").map_err(|why| why.to_string())?;
    told(&faults)
}

fn check(root: &Path, args: impl Iterator<Item = String>) -> Result<ExitCode, String> {
    let status = Command::new(root.join(".gatekeeper/run"))
        .arg("check")
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("cannot start .gatekeeper/run: {e}"))?;
    Ok(status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from))
}
