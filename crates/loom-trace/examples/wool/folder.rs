use std::error::Error;
use std::fs;
use std::path::Path;

use loom_trace::{Frame, Painted};

pub(crate) const WORLD: &str = "world.bin";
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

pub(crate) fn light(folder: &Path, number: u32) -> Result<Painted, Box<dyn Error>> {
    let file = name(number, LIGHT);
    let light = Painted::from_bytes(&fs::read(folder.join(&file))?)?;
    same(folder, &file, number, light.number)?;
    Ok(light)
}

pub(crate) fn fresh(folder: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(folder)?;
    if folder.join(WORLD).try_exists()? || !found(folder, FRAME)?.is_empty() {
        let folder = folder.display();
        return Err(format!("{folder} already holds a film: name another folder").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{FRAME, LIGHT, WORLD, found, fresh, name};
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
        for file in [WORLD.to_owned(), name(7, FRAME)] {
            fresh(&folder).unwrap();
            fresh(&folder).unwrap();
            fs::write(folder.join(file), []).unwrap();
            let why = fresh(&folder).unwrap_err().to_string();
            assert!(why.contains("already holds a film"), "{why}");
            fs::remove_dir_all(&folder).unwrap();
        }
    }
}
