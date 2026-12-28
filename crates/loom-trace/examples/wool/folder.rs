use std::error::Error;
use std::fs;
use std::path::Path;

use loom_film::Fingerprint;
use loom_trace::{Frame, Painted};

use crate::machine::Failed;

pub(crate) const WORLD: &str = "world.bin";
pub(crate) const RECORD: &str = "record.txt";
pub(crate) const MASTER: &str = "master";
pub(crate) const FRAME: &str = ".bin";
pub(crate) const LIGHT: &str = ".light";
const FIRST: &str = "frame-";

pub(crate) fn name(frame: u32, end: &str) -> String {
    format!("{FIRST}{frame:06}{end}")
}

pub(crate) fn found(folder: &Path, end: &str) -> Result<Vec<u32>, Box<dyn Error>> {
    let mut found = Vec::new();
    for file in fs::read_dir(folder)? {
        let file = file?.file_name().to_string_lossy().into_owned();
        let number = file.strip_prefix(FIRST);
        let number = number.and_then(|rest| rest.strip_suffix(end));
        let Some(number) = number.and_then(|number| number.parse::<u32>().ok()) else {
            continue;
        };
        let own = name(number, end);
        if own != file {
            let folder = folder.display();
            return Err(format!("{folder}: frame {number} is named {file}, not {own}").into());
        }
        found.push(number);
    }
    found.sort_unstable();
    Ok(found)
}

fn same(folder: &Path, file: &str, asked: u32, own: u32) -> Result<(), Box<dyn Error>> {
    if asked == own {
        return Ok(());
    }
    let folder = folder.display();
    Err(format!("{folder}: {file} holds frame {own}, not {asked}").into())
}

pub(crate) fn frame(folder: &Path, number: u32) -> Result<Frame, Box<dyn Error>> {
    let file = name(number, FRAME);
    let frame = Frame::from_bytes(&fs::read(folder.join(&file))?)?;
    same(folder, &file, number, frame.number)?;
    Ok(frame)
}

pub(crate) fn drawn(folder: &Path, number: u32, print: Fingerprint) -> Result<Vec<u8>, Failed> {
    let file = folder.join(name(number, LIGHT));
    let light = fs::read(&file)?;
    if Fingerprint::of(&light) == print {
        return Ok(light);
    }
    Err(format!("{} is not the light that was drawn", file.display()).into())
}

pub(crate) fn light(folder: &Path, number: u32, print: Fingerprint) -> Result<Painted, Failed> {
    let light = Painted::from_bytes(&drawn(folder, number, print)?)?;
    same(folder, &name(number, LIGHT), number, light.number)?;
    Ok(light)
}

pub(crate) fn taken(folder: &Path, what: &str) -> Failed {
    let folder = folder.display();
    format!("{folder} already holds a {what}: name another folder").into()
}

pub(crate) fn unfinished(folder: &Path) -> Result<(), Failed> {
    if fs::symlink_metadata(folder.join(MASTER)).is_ok() {
        return Err(taken(folder, "master"));
    }
    Ok(())
}

pub(crate) fn fresh(folder: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(folder)?;
    for (file, what) in [(WORLD, "film"), (MASTER, "master"), (RECORD, "record")] {
        if fs::symlink_metadata(folder.join(file)).is_ok() {
            return Err(taken(folder, what));
        }
    }
    if found(folder, FRAME)?.is_empty() {
        return Ok(());
    }
    Err(taken(folder, "film"))
}

#[cfg(test)]
mod tests {
    use super::{FRAME, LIGHT, MASTER, RECORD, WORLD, found, fresh, name};
    use std::fs;
    use std::path::PathBuf;

    fn empty(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("loom-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&folder));
        folder
    }

    #[test]
    fn a_frame_is_found_by_the_name_it_is_opened_by() {
        let folder = empty("names");
        fresh(&folder).unwrap();
        for frame in [11, 3, 1_000_000, u32::MAX] {
            fs::write(folder.join(name(frame, FRAME)), []).unwrap();
        }
        for other in [WORLD, "frame-x.bin", "frame-000004.light", "notes.txt"] {
            fs::write(folder.join(other), []).unwrap();
        }
        let there = [3, 11, 1_000_000, u32::MAX];
        assert_eq!(found(&folder, FRAME).unwrap(), there);
        assert_eq!(found(&folder, LIGHT).unwrap(), [4]);
        for odd in ["frame-1.bin", "frame-+00001.bin", "frame-0000001.bin"] {
            fs::write(folder.join(odd), []).unwrap();
            let why = found(&folder, FRAME).unwrap_err().to_string();
            assert!(
                why.contains(odd) && why.contains("frame-000001.bin"),
                "{why}"
            );
            fs::remove_file(folder.join(odd)).unwrap();
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_folder_takes_one_film() {
        let folder = empty("films");
        let film = name(7, FRAME);
        for (file, what) in [
            (WORLD, "film"),
            (&film, "film"),
            (RECORD, "record"),
            (MASTER, "master"),
        ] {
            fresh(&folder).unwrap();
            fresh(&folder).unwrap();
            fs::write(folder.join(file), []).unwrap();
            let why = fresh(&folder).unwrap_err().to_string();
            assert!(why.contains(&format!("already holds a {what}")), "{why}");
            fs::remove_dir_all(&folder).unwrap();
        }
    }
}
