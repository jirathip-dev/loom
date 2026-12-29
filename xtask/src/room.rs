use crate::gates::{ships, strings, text, toml};
use crate::modules::{Loaded, normal, targets};
use std::path::Path;
use std::process::Command;

/// The tests that hold mutants, as `[tests] exclude` names them: the Rust in a `mutants` below a `tests` of its crate, as `room` counts no other language.
pub const ROOM: &str = "crates/*/**/tests/**/mutants/**/*.rs";

/// The most lines those folders hold together. The owner set it (loom#328), and any raise is the owner's decision.
pub const LIMIT: usize = 7_500;

const SLEEPS: [&str; 4] = [
    "thread::sleep(",
    "time::sleep(",
    "Instant::now(",
    "SystemTime::now(",
];

fn is_in_room(file: &str) -> bool {
    let mut folders = file.split('/').rev().skip(1).collect::<Vec<_>>();
    let is_in_a_crate = folders.pop() == Some("crates") && folders.pop().is_some();
    let mut inwards = folders.into_iter().rev();
    is_in_a_crate && inwards.any(|it| it == "tests") && inwards.any(|it| it == "mutants")
}

fn tracked(root: &Path) -> Result<Vec<String>, String> {
    let mut git = Command::new("git");
    let out = git.args(["ls-files", "-z"]).current_dir(root).output();
    let out = out.map_err(|why| format!("{git:?}: {why}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let files = String::from_utf8_lossy(&out.stdout);
    Ok(files.split('\0').map(str::to_owned).collect())
}

/// The lines in the room, none of them blank, and each fault in it; a sleep is what gatekeeper's `core/files/test-sleeps.toml` names for Rust.
pub fn room(root: &Path) -> Result<(usize, Vec<String>), String> {
    let config = toml(&root.join(".gatekeeper/config.toml"))?;
    let mut left_out = strings(&config, "/tests/exclude")?;
    let mut faults = Vec::new();
    if !left_out.remove(ROOM) {
        faults.push(format!("[tests] exclude does not name {ROOM:?}"));
    }
    let other = left_out.into_iter();
    faults.extend(
        other.map(|it| format!("[tests] exclude names {it:?}, and may name only {ROOM:?}")),
    );

    let mut lines = 0;
    let is_rust = |file: &String| file.rsplit_once('.').is_some_and(|(_, end)| end == "rs");
    let files = tracked(root)?.into_iter().filter(is_rust);
    for file in files.filter(|file| is_in_room(file)) {
        for (line, at) in text(root, &file).lines().zip(1..) {
            lines += usize::from(!line.trim().is_empty());
            let asleep = SLEEPS.iter().filter(|it| line.contains(**it));
            faults.extend(
                asleep.map(|it| format!("{file}:{at}: a test sleeps or reads the clock: {it}")),
            );
        }
    }
    if lines > LIMIT {
        faults.push(format!(
            "the mutants folders hold {lines} lines, over the limit of {LIMIT}, which only the owner raises"
        ));
    }

    let targets = targets(root)?;
    let loaded = Loaded::by(root, targets.values().flatten().filter(|it| ships(it)));
    let shipped = loaded.shipped.iter().filter_map(|file| normal(file));
    let shipped = shipped.filter(|file| is_in_room(file));
    faults
        .extend(shipped.map(|file| format!("{file}: it ships, and a mutants folder is for tests")));
    let lost = loaded.unfollowed.iter();
    faults.extend(
        lost.map(|what| format!("{what}: it ships, and may load a file of a mutants folder")),
    );
    Ok((lines, faults))
}
