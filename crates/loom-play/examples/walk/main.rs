#![forbid(unsafe_code)]

#[path = "../grid/cubes.rs"]
mod cubes;
#[path = "../grid/disk.rs"]
mod disk;
mod game;

use loom_play::Disk;
use std::process::ExitCode;

fn main() -> ExitCode {
    loom_play::main::<game::Yard>(&Disk {
        read: |path| std::fs::read(path),
        real: |path| std::fs::canonicalize(path),
        folder: |path| std::fs::create_dir_all(path),
        write: disk::write,
    })
}
