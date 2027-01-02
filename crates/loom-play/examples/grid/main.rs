#![forbid(unsafe_code)]

mod cubes;
mod disk;
mod game;

use loom_play::Disk;
use std::process::ExitCode;

fn main() -> ExitCode {
    loom_play::main::<game::Room>(&Disk {
        read: |path| std::fs::read(path),
        real: |path| std::fs::canonicalize(path),
        folder: |path| std::fs::create_dir_all(path),
        write: disk::write,
    })
}
