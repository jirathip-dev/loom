use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

/// Writes a new file beside `path` and gives it that name, so that a file with a second name there keeps what is in it, and a run that is cut off leaves no half of a file under `path`. The new file takes a name that is free: what an earlier run left there may be the log or save this one reads, as the number of a process comes back.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut number = u64::from(std::process::id());
    let (new, mut file) = loop {
        let new = path.with_added_extension(format!("{number}.new"));
        match File::create_new(&new) {
            Ok(file) => break (new, file),
            Err(why) if why.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(why) => return Err(why),
        }
    };
    let filled = file.write_all(bytes);
    drop(file);
    let done = filled.and_then(|()| fs::rename(&new, path));
    if done.is_err() {
        drop(fs::remove_file(&new));
    }
    done
}
