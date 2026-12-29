#![forbid(unsafe_code)]

mod declared;
mod gates;
mod modules;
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
        Some("mutant-gates") => mutant_gates(root),
        other => Err(format!(
            "unknown verb {other:?}; verbs: check, mutant-gates"
        )),
    }
}

fn mutant_gates(root: &Path) -> Result<ExitCode, String> {
    let faults = gates::faults(root, gates::JUDGED_BY_NONE_YET)?;
    for fault in &faults {
        writeln!(std::io::stderr(), "{fault}").map_err(|why| why.to_string())?;
    }
    Ok(ExitCode::from(u8::from(!faults.is_empty())))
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
