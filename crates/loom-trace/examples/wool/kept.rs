use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use loom_film::{Film, Fingerprint, Limit, Maker, Needs, Raw, Record, RecordError, Repeat};
use loom_trace::Frame;

use crate::folder::{LIGHT, MASTER, RECORD, drawn, name, taken};
use crate::machine::{COMMITS, Failed, commits, fed, kept, moved, plain};

const PART: &str = ".txt";
pub(crate) const FINISHED: Needs<'_> = Needs {
    steps: &["drawn", "finished"],
    commits: &COMMITS,
    seeds: &[],
    samples: true,
    sound: false,
};

pub(crate) type Lights = BTreeMap<u32, Fingerprint>;

pub(crate) fn written(path: &Path) -> Result<Record, Failed> {
    let text = fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(Record::read(&text).map_err(|why| format!("{}: {why}", path.display()))?)
}

pub(crate) fn at_commit(record: &Record) -> Result<(), Failed> {
    let moved = moved(record)?;
    if moved.is_empty() {
        return Ok(());
    }
    Err(moved.join("; ").into())
}

pub(crate) fn recorded(folder: &Path, record: &Record) -> Result<(), Failed> {
    let text = record.text()?;
    let file = fs::File::create_new(folder.join(RECORD));
    let mut file = file.map_err(|why| match why.kind() {
        ErrorKind::AlreadyExists => taken(folder, "record"),
        _ => why.into(),
    })?;
    Ok(file.write_all(text.as_bytes())?)
}

pub(crate) fn begun(folder: &Path, record: Record) -> Result<(), Failed> {
    let commits = commits()?;
    recorded(folder, &Record { commits, ..record })
}

pub(crate) fn part(
    folder: &Path,
    (samples, grain): (Option<u32>, Option<f32>),
    maker: Maker,
) -> Result<Record, Failed> {
    let mut record = written(&folder.join(RECORD))?;
    at_commit(&record)?;
    record.samples = samples.or(record.samples);
    record.grain = grain.or(record.grain);
    record.makers.insert("drawn".into(), maker);
    record.made_in(&["drawn"])?;
    Ok(record)
}

pub(crate) fn limited(record: &Record, frame: Frame) -> Frame {
    Frame {
        samples: record.samples.unwrap_or(frame.samples),
        grain: record.grain.unwrap_or(frame.grain),
        ..frame
    }
}

pub(crate) fn note(out: &Path, part: &Record, number: u32, light: &[u8]) -> Result<(), Failed> {
    let mut own = part.clone();
    own.prints.insert(number, Fingerprint::of(light));
    fs::write(out.join(name(number, LIGHT)), light)?;
    Ok(fs::write(out.join(name(number, PART)), own.text()?)?)
}

pub(crate) fn joined(folder: &Path, numbers: &[u32]) -> Result<(Record, Lights), Failed> {
    let mut all: Option<Record> = None;
    let mut lights = Lights::new();
    for number in numbers {
        let file = folder.join(name(*number, PART));
        let own = written(&file)?;
        let wrong = |why| format!("{}: {why}", file.display());
        own.made_in(&["drawn"]).map_err(wrong)?;
        let print = own.prints.get(number).copied();
        let print = print.ok_or_else(|| wrong(RecordError::NoFrame(*number)))?;
        drawn(folder, *number, print)?;
        lights.insert(*number, print);
        all = Some(match all {
            Some(all) => all.join(own).map_err(plain)?,
            None => own,
        });
    }
    let mut all = all.ok_or("no frames are drawn")?;
    at_commit(&all)?;
    all.prints.clear();
    Ok((all, lights))
}

pub(crate) fn claimed(out: &Path) -> Result<(), Failed> {
    fs::create_dir_all(out)?;
    if fs::symlink_metadata(out.join(RECORD)).is_ok() {
        return Err(taken(out, "record"));
    }
    fs::create_dir(out.join(MASTER)).map_err(|why| match why.kind() {
        ErrorKind::AlreadyExists => taken(out, "master"),
        _ => why.into(),
    })
}

pub(crate) fn master<W>(
    film: &Film<W>,
    out: &Path,
    (number, raw): (u32, &Raw),
) -> Result<(), Failed> {
    fed(film.master(number, &out.join(MASTER)), |into| {
        Ok(into.write_all(&raw.bytes())?)
    })
}

pub(crate) fn held<W>(
    (film, out): (&Film<W>, &Path),
    (record, makers): (&Record, &BTreeMap<String, Maker>),
    (number, again): (u32, &Raw),
) -> Result<bool, Failed> {
    let mut own = None;
    let which = number..number.saturating_add(1);
    kept((film, &out.join(MASTER)), which, |_, raw| {
        own = Some(raw);
        Ok(())
    })?;
    let kept = own.ok_or("the master has no such frame")?;
    let held = record.compare(number, (&kept, again), makers, Limit::default());
    let (what, apart) = match held.map_err(plain)? {
        Repeat::Same => {
            writeln!(io::stdout(), "frame {number}: every byte is the same")?;
            return Ok(true);
        }
        Repeat::Near(apart) => ("looks alike", apart),
        Repeat::Other(apart) => ("IS ANOTHER", apart),
    };
    let picture = out.join(name(number, "-differs.png"));
    fed(film.image(&picture), |into| {
        Ok(into.write_all(&apart.picture)?)
    })?;
    writeln!(
        io::stdout(),
        "frame {number} {what}: {} pixels differ, by {:.2} of 255 on average and {:.2} at {:?}: {}",
        apart.pixels,
        apart.mean,
        apart.worst,
        apart.at,
        picture.display()
    )?;
    Ok(what == "looks alike")
}

#[cfg(test)]
mod tests {
    use super::{at_commit, begun, claimed, held, joined, limited, master, note};
    use crate::folder::{LIGHT, MASTER, RECORD, light, name};
    use crate::machine::{commits, tool};
    use crate::shelf::film;
    use loom_film::{Fingerprint, Maker, Raw, Record, SOURCE, exr_size};
    use loom_trace::{Frame, Painted};
    use std::fs;
    use std::path::PathBuf;

    fn empty(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("loom-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn part(machine: &str, driver: &str) -> Record {
        let maker = Maker {
            machine: machine.into(),
            os: "Linux".into(),
            gpu: "RTX 4090".into(),
            driver: driver.into(),
        };
        Record {
            film: "shelf".into(),
            size: (2, 2),
            rate: 24,
            frames: 9,
            samples: Some(4),
            grain: Some(0.2),
            commits: commits().unwrap(),
            makers: [("drawn".to_owned(), maker)].into(),
            ..Record::default()
        }
    }

    #[test]
    fn frames_of_two_drivers_are_no_film() {
        let drawn = empty("mixed");
        note(&drawn, &part("one", "620"), 1, b"1").unwrap();
        note(&drawn, &part("two", "620"), 2, b"2").unwrap();
        note(&drawn, &part("two", "621"), 3, b"3").unwrap();
        let (all, lights) = joined(&drawn, &[1, 2]).unwrap();
        assert_eq!(all.makers["drawn"].machine, "one, two");
        assert!(all.prints.is_empty(), "the light is not the finished frame");
        let prints = [(1, Fingerprint::of(b"1")), (2, Fingerprint::of(b"2"))];
        assert_eq!(lights, prints.into());
        let why = |numbers: &[u32]| joined(&drawn, numbers).unwrap_err().to_string();
        let mixed = why(&[1, 2, 3]);
        assert!(
            mixed.contains("the driver is \"620\" and \"621\""),
            "{mixed}"
        );
        fs::write(drawn.join(name(2, LIGHT)), b"3").unwrap();
        assert!(why(&[1, 2]).contains("is not the light that was drawn"));
        assert!(why(&[]).contains("no frames"));
        fs::remove_dir_all(drawn).unwrap();
    }

    #[test]
    fn the_limits_a_frame_was_drawn_by_are_those_it_is_drawn_by_again() {
        let film = empty("limits");
        let own = part("one", "620");
        begun(&film, own.clone()).unwrap();
        let frame = Frame {
            samples: 9,
            grain: 0.5,
            number: 3,
            ..Frame::default()
        };
        for (asked, wanted) in [
            ((None, None), (4, 0.2)),
            ((Some(64), None), (64, 0.2)),
            ((Some(64), Some(0.05)), (64, 0.05)),
            ((None, Some(0.0)), (4, 0.0)),
        ] {
            let maker = own.makers["drawn"].clone();
            let drawn = super::part(&film, asked, maker).unwrap();
            let kept = Record::read(&drawn.text().unwrap()).unwrap();
            let again = Frame {
                samples: wanted.0,
                grain: wanted.1,
                ..frame.clone()
            };
            assert_eq!(limited(&drawn, frame.clone()), again);
            assert_eq!(limited(&kept, frame.clone()), again);
        }
        fs::remove_dir_all(film).unwrap();
    }

    #[test]
    fn frames_that_do_not_say_who_drew_them_are_no_film() {
        let drawn = empty("unsigned");
        let unsigned = Record {
            makers: [].into(),
            ..part("one", "620")
        };
        note(&drawn, &unsigned, 1, b"1").unwrap();
        note(&drawn, &unsigned, 2, b"2").unwrap();
        for numbers in [&[1][..], &[1, 2]] {
            let why = joined(&drawn, numbers).unwrap_err().to_string();
            let wanted = "frame-000001.txt: the record has no maker for the step drawn";
            assert!(why.contains(wanted), "{why}");
        }
        fs::remove_dir_all(drawn).unwrap();
    }

    #[test]
    fn light_that_is_replaced_after_the_parts_are_joined_is_refused() {
        let drawn = empty("replaced");
        let painted = |rays| {
            let own = Painted {
                number: 1,
                rays,
                ..Painted::default()
            };
            own.into_bytes().unwrap()
        };
        note(&drawn, &part("one", "620"), 1, &painted(4)).unwrap();
        let (_, lights) = joined(&drawn, &[1]).unwrap();
        assert_eq!(light(&drawn, 1, lights[&1]).unwrap().number, 1);
        note(&drawn, &part("one", "621"), 1, &painted(5)).unwrap();
        let why = light(&drawn, 1, lights[&1]).unwrap_err().to_string();
        assert!(why.contains("is not the light that was drawn"), "{why}");
        fs::remove_dir_all(drawn).unwrap();
    }

    #[test]
    fn a_folder_takes_one_master() {
        let out = empty("masters");
        claimed(&out).unwrap();
        let taken = || {
            let why = claimed(&out).unwrap_err().to_string();
            assert!(why.contains("already holds a "), "{why}");
        };
        taken();
        fs::remove_dir(out.join(MASTER)).unwrap();
        fs::write(out.join(RECORD), "").unwrap();
        taken();
        assert!(!out.join(MASTER).exists());
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn a_record_is_never_written_over() {
        let out = empty("records");
        begun(&out, part("one", "620")).unwrap();
        let first = fs::read(out.join(RECORD)).unwrap();
        let why = begun(&out, part("two", "621")).unwrap_err().to_string();
        assert!(why.contains("already holds a record"), "{why}");
        assert_eq!(fs::read(out.join(RECORD)).unwrap(), first);
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn a_film_whose_scene_is_at_another_commit_or_at_none_is_told() {
        let mut own = part("one", "620");
        at_commit(&own).unwrap();
        assert_eq!([&own.commits["loom"], &own.commits["scene"]], [SOURCE; 2]);
        for (at, wanted) in [(Some("1"), "scene at 1,"), (None, "scene at no commit,")] {
            own.commits.remove("scene");
            let at = at.map(|at| ("scene".to_owned(), at.to_owned()));
            own.commits.extend(at);
            let why = at_commit(&own).unwrap_err().to_string();
            assert!(why.contains(wanted) && !why.contains("loom at"), "{why}");
        }
    }

    const TALL: &[u8] = b"\x76\x2f\x31\x01\x02\0\0\0\
        dataWindow\0box2i\0\x10\0\0\0\0\0\0\0\0\0\0\0\x03\0\0\0\x07\0\0\0\
        displayWindow\0box2i\0\x10\0\0\0\0\0\0\0\0\0\0\0\x03\0\0\0\x07\0\0\0\0";

    #[test]
    fn an_image_of_as_many_pixels_in_another_shape_is_not_the_masters() {
        let out = empty("shapes");
        claimed(&out).unwrap();
        let [wide, tall] = [(8, 4), (4, 8)].map(|size| film(size).unwrap());
        let shaped = |size| Raw::new(size, vec![[0.25, 0.5, 1.0]; 32]).unwrap();
        let raw = shaped((8, 4));
        assert_eq!(raw.bytes(), shaped((4, 8)).bytes());
        let mut record = part("one", "620");
        record.size = (8, 4);
        record.keep(3, &raw);
        let held = || held((&wide, &out), (&record, &record.makers), (3, &raw));
        let refused = || {
            let why = held().unwrap_err().to_string();
            assert!(why.contains("is 4x8, and the film is 8x4"), "{why}");
        };
        fs::write(out.join(MASTER).join(name(3, ".exr")), TALL).unwrap();
        refused();
        if tool().is_ok() {
            master(&wide, &out, (3, &raw)).unwrap();
            assert!(held().unwrap());
            master(&tall, &out, (3, &shaped((4, 8)))).unwrap();
            refused();
        }
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn a_damaged_image_is_not_replaced_by_the_next_one() {
        if tool().is_err() {
            return;
        }
        let out = empty("damaged");
        claimed(&out).unwrap();
        let film = film((8, 4)).unwrap();
        let raw = Raw::new((8, 4), vec![[0.25, 0.5, 1.0]; 32]).unwrap();
        let mut record = part("one", "620");
        record.size = (8, 4);
        for number in [3, 4] {
            record.keep(number, &raw);
            master(&film, &out, (number, &raw)).unwrap();
        }
        let held = || held((&film, &out), (&record, &record.makers), (3, &raw));
        assert!(held().unwrap());
        let image = out.join(MASTER).join(name(3, ".exr"));
        let whole = fs::read(&image).unwrap();
        let header = (1..whole.len()).find(|long| exr_size(&whole[..*long]).is_some());
        for long in [header.unwrap(), 361, whole.len() / 2, whole.len() - 1] {
            fs::write(&image, &whole[..long]).unwrap();
            assert!(held().is_err(), "{long} of {} bytes", whole.len());
        }
        fs::remove_dir_all(out).unwrap();
    }
}
