#![forbid(unsafe_code)]

mod film;
#[path = "../../../loom-trace/examples/wool/machine.rs"]
mod machine;
#[path = "../../../loom-trace/examples/wool/range.rs"]
mod range;

use film::Props;
use loom_audio::Mixer;
use loom_film::{Export, Film, Fingerprint, Limit, Maker, Needs, Raw, Record, RecordError, Repeat};
use loom_render::Gpu;
use machine::{COMMITS, Failed, commits, fed, image, kept, maker, moved, plain, tool};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

const SIZE: (u32, u32) = (1080, 1920);
const RATE: u32 = 30;
const HOW: &str = "\
shapes [film | draft] [folder]          draws the master, its record and the MP4
shapes [video | draft-video] [folder]   makes the MP4 again, from the master
shapes [check | draft-check] [folder] [first] [last]
                                        draws frames again and holds them to the master:
                                        without a number the whole film
shapes storyboard [folder]              a still a shot and a page that shows them";

type Done = Result<(), Failed>;

const FINISHED: Needs<'_> = Needs {
    steps: &["drawn"],
    commits: &COMMITS,
    seeds: &["mixer"],
    samples: false,
    sound: true,
};

struct Files {
    name: &'static str,
    master: PathBuf,
    record: PathBuf,
    sound: PathBuf,
    video: PathBuf,
}

impl Files {
    fn new(folder: &Path, name: &'static str) -> Self {
        let file = |end: &str| folder.join(format!("{name}{end}"));
        Self {
            name,
            master: file("-master"),
            record: file(".record.txt"),
            sound: file(".wav"),
            video: file(".mp4"),
        }
    }

    fn record(&self, film: &Film<Props>) -> Result<Record, Failed> {
        let path = self.record.display();
        let text = std::fs::read_to_string(&self.record).map_err(|why| format!("{path}: {why}"))?;
        let held = |record: Record| {
            record.fits(self.name, film)?;
            record.finished(&FINISHED)?;
            Ok(record)
        };
        let record = Record::read(&text).and_then(held);
        Ok(record.map_err(|why| format!("{path}: {why}"))?)
    }
}

fn main() -> Done {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let mut words = words.iter().map(String::as_str);
    let what = words.next().unwrap_or("film");
    let folder = Path::new(words.next().unwrap_or("target/film"));
    let numbers: Vec<u32> = words.map(str::parse).collect::<Result<_, _>>()?;
    let mut mixer = film::mixer();
    let film = film::film(SIZE, RATE, &mut mixer)?;
    let (what, film, name) = match what.strip_prefix("draft") {
        Some("") => ("film", film.draft(), "shapes-draft"),
        Some(what) => (what.trim_start_matches('-'), film.draft(), "shapes-draft"),
        None => (what, film, "shapes"),
    };
    std::fs::create_dir_all(folder)?;
    let files = Files::new(folder, name);
    match (what, numbers.as_slice()) {
        ("film", []) => {
            master(&film, &mixer, &files)?;
            video(&film, &files)
        }
        ("video", []) => video(&film, &files),
        ("check", []) => check(&film, &files, None),
        ("check", [one]) => check(&film, &files, Some([*one, *one])),
        ("check", [first, last]) => check(&film, &files, Some([*first, *last])),
        ("storyboard", []) => storyboard(&film, &folder.join("shapes-storyboard")),
        _ => Err(HOW.into()),
    }
}

fn say(what: impl std::fmt::Display) -> Done {
    Ok(writeln!(io::stdout(), "{what}")?)
}

fn open(film: &Film<Props>) -> Result<(Gpu, Props), Failed> {
    let mut gpu = Gpu::offscreen_linear(film.size())?;
    let props = Props::new(&mut gpu);
    Ok((gpu, props))
}

fn drawn(file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    let digits = name.and_then(|name| name.strip_prefix("frame-")?.strip_suffix(".exr"));
    let number = digits.and_then(|digits| digits.parse().ok());
    number.map(image).as_deref() == name && name.is_some()
}

fn emptied(master: &Path) -> Done {
    std::fs::create_dir_all(master)?;
    for file in std::fs::read_dir(master)? {
        let file = file?.path();
        if drawn(&file) {
            std::fs::remove_file(&file)?;
        }
    }
    Ok(())
}

fn master(film: &Film<Props>, mixer: &Mixer, files: &Files) -> Done {
    let tool = tool()?;
    let (mut gpu, mut props) = open(film)?;
    let sound = loom_audio::wav(&film.sound(mixer), mixer.rate());
    let mut record = Record {
        tool: Some(tool),
        sound: Some(Fingerprint::of(&sound)),
        seeds: [("mixer".to_owned(), film::SEED)].into(),
        commits: commits()?,
        makers: [("drawn".to_owned(), maker(&gpu.wgpu().adapter_info())?)].into(),
        ..Record::of(files.name, film)
    };
    record.finished(&FINISHED)?;
    std::fs::write(&files.sound, sound)?;
    emptied(&files.master)?;
    fed(film.master(0, &files.master), |into| {
        for frame in film.raw(&mut gpu, &mut props, 0..film.frames()) {
            let (number, raw) = frame?;
            record.keep(number, &raw);
            into.write_all(&raw.bytes())?;
        }
        Ok(())
    })?;
    std::fs::write(&files.record, record.text()?)?;
    say(files.record.display())
}

struct Begun(PathBuf);

impl Begun {
    fn new(files: &Files) -> Result<Self, Failed> {
        let own = std::process::id();
        for more in 0..u32::MAX {
            let end = format!("begun-{own}-{more}");
            let folder = files.video.with_extension(end);
            match std::fs::create_dir(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(why) if why.kind() == io::ErrorKind::AlreadyExists => {}
                Err(why) => return Err(format!("{}: {why}", folder.display()).into()),
            }
        }
        Err("no name is left for the folder of a begun video".into())
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn video(film: &Film<Props>, files: &Files) -> Done {
    let record = files.record(film)?;
    let which = wanted(&record, whole(film))?;
    let sound = std::fs::read(&files.sound)?;
    if record.sound != Some(Fingerprint::of(&sound)) {
        let sound = files.sound.display();
        return Err(format!("{sound} is not the sound of the record").into());
    }
    tool()?;
    let begun = Begun::new(files)?;
    let [heard, seen] = ["sound.wav", "film.mp4"].map(|name| begun.0.join(name));
    std::fs::write(&heard, sound)?;
    let args = film.export(&Export::default(), &heard, &seen);
    fed(args, |into| {
        kept((film, &files.master), which, |number, raw| {
            if !record.has(number, &raw).map_err(plain)? {
                return Err(plain(RecordError::OtherFrame(number)));
            }
            Ok(into.write_all(&raw.pixels())?)
        })
    })?;
    std::fs::rename(&seen, &files.video)?;
    say(files.video.display())
}

struct Again<'a> {
    film: &'a Film<Props>,
    files: &'a Files,
    record: Record,
    makers: BTreeMap<String, Maker>,
    gpu: Gpu,
    props: Props,
}

impl Again<'_> {
    fn held(&mut self, which: Range<u32>) -> Result<Vec<u32>, Failed> {
        let (film, files, record) = (self.film, self.files, &self.record);
        let mut again = film.raw(&mut self.gpu, &mut self.props, which.clone());
        let mut others = Vec::new();
        kept((film, &files.master), which, |number, raw: Raw| {
            let (_, new) = again.next().ok_or("the film has no such frame")??;
            let limit = Limit::default();
            let held = record.compare(number, (&raw, &new), &self.makers, limit);
            let (what, apart) = match held.map_err(plain)? {
                Repeat::Same => return say(format_args!("frame {number}: every byte is the same")),
                Repeat::Near(apart) => ("looks alike", apart),
                Repeat::Other(apart) => {
                    others.push(number);
                    ("IS ANOTHER", apart)
                }
            };
            let end = format!("differs-{number:06}.png");
            let out = files.record.with_extension("").with_extension(end);
            fed(film.image(&out), |into| Ok(into.write_all(&apart.picture)?))?;
            say(format_args!(
                "frame {number} {what}: {} pixels differ, by {:.2} of 255 on average and {:.2} at {:?}: {}",
                apart.pixels,
                apart.mean,
                apart.worst,
                apart.at,
                out.display()
            ))
        })?;
        Ok(others)
    }
}

fn whole(film: &Film<Props>) -> [u32; 2] {
    [0, film.frames().saturating_sub(1)]
}

fn wanted(record: &Record, [first, last]: [u32; 2]) -> Result<Range<u32>, Failed> {
    let there: Vec<u32> = record.prints.keys().copied().collect();
    range::wanted(&there, Some(first), Some(last))?;
    Ok(first..last.saturating_add(1))
}

fn check(film: &Film<Props>, files: &Files, ends: Option<[u32; 2]>) -> Done {
    let record = files.record(film)?;
    let which = wanted(&record, ends.unwrap_or_else(|| whole(film)))?;
    tool()?;
    let (gpu, props) = open(film)?;
    let makers = [("drawn".to_owned(), maker(&gpu.wgpu().adapter_info())?)].into();
    if !record.repeats_on(&makers) {
        say("another GPU, driver or OS than the record's: the frames only have to look alike")?;
    }
    for why in moved(&record)? {
        say(why)?;
    }
    let mut again = Again {
        film,
        files,
        record,
        makers,
        gpu,
        props,
    };
    let mut others = 0;
    for number in again.held(which)? {
        say(format_args!(
            "frame {number} once more, as a busy GPU may round a pixel another way"
        ))?;
        others += again.held(number..number + 1)?.len();
    }
    if others > 0 {
        return Err(format!("{others} frames are not those of the record").into());
    }
    Ok(())
}

fn storyboard(film: &Film<Props>, folder: &Path) -> Done {
    tool()?;
    std::fs::create_dir_all(folder)?;
    let mut gpu = Gpu::offscreen(film.size())?;
    let mut props = Props::new(&mut gpu);
    for still in film.stills(&mut gpu, &mut props) {
        let still = still?;
        let out = folder.join(&still.id).with_extension("png");
        fed(film.image(&out), |into| Ok(into.write_all(&still.pixels)?))?;
    }
    let page = folder.join("index.html");
    std::fs::write(&page, film.page("Shapes"))?;
    say(page.display())
}

#[cfg(test)]
mod tests {
    use super::{Begun, Files, Props, RATE, SIZE, check, emptied, film, video};
    use loom_film::{FFMPEG, Film, Fingerprint, Maker, Record};
    use std::fs;
    use std::path::{Path, PathBuf};

    type Change = fn(&mut Record);

    fn made(rate: u32) -> Film<Props> {
        film::film(SIZE, rate, &mut film::mixer()).unwrap().draft()
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("loom-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn whole(film: &Film<Props>) -> Record {
        let maker = Maker {
            machine: "one".into(),
            os: "Linux".into(),
            gpu: "RTX 4090".into(),
            driver: "620".into(),
        };
        let print = Fingerprint::of(b"");
        Record {
            tool: Some(format!("ffmpeg version {FFMPEG} Copyright")),
            sound: Some(print),
            seeds: [("mixer".to_owned(), film::SEED)].into(),
            commits: ["loom", "scene"]
                .map(|name| (name.to_owned(), "1".to_owned()))
                .into(),
            makers: [("drawn".to_owned(), maker)].into(),
            prints: (0..film.frames()).map(|number| (number, print)).collect(),
            ..Record::of("shapes-draft", film)
        }
    }

    fn files(folder: &Path, record: &Record) -> Files {
        let files = Files::new(folder, "shapes-draft");
        fs::write(&files.record, record.text().unwrap()).unwrap();
        files
    }

    #[test]
    fn a_record_of_another_film_or_of_half_of_one_makes_no_video() {
        let folder = folder("misfit");
        let film = made(RATE);
        let refused = |change: &dyn Fn(&mut Record)| {
            let mut record = whole(&film);
            change(&mut record);
            let files = files(&folder, &record);
            let why = video(&film, &files).unwrap_err().to_string();
            assert!(!files.video.exists());
            why
        };
        let last = film.frames() - 1;
        let shorter = |own: &mut Record| {
            own.frames = last;
            own.prints.remove(&last);
        };
        assert!(refused(&shorter).contains("the number of frames is"));
        assert!(refused(&|own| own.size = SIZE).contains("the size is"));
        assert!(refused(&|own| own.rate = 6).contains("the rate is"));
        assert!(refused(&|own| own.film = "shapes".into()).contains("the film is"));
        assert!(refused(&|own| own.makers.clear()).contains("no maker for the step drawn"));
        let gap = refused(&|own| {
            own.prints.remove(&7);
        });
        assert!(gap.contains("these frames are not there: 7"), "{gap}");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_check_without_numbers_wants_the_whole_film() {
        let folder = folder("survivors");
        let film = made(RATE);
        for (left, gaps) in [(4..5, "0 to 3, 5 to 269"), (0..269, "269"), (1..270, "0")] {
            let mut record = whole(&film);
            record.prints.retain(|number, _| left.contains(number));
            let files = files(&folder, &record);
            let why = check(&film, &files, None).unwrap_err().to_string();
            assert_eq!(why, format!("these frames are not there: {gaps}"));
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_record_that_does_not_say_how_it_was_made_is_refused() {
        let folder = folder("origins");
        let film = made(RATE);
        let changes: [(&str, Change); 6] = [
            ("no tool", |own| own.tool = None),
            ("not \"ffmpeg version 8.0\"", |own| {
                own.tool = Some("ffmpeg version 8.0".into());
            }),
            ("no commit of loom", |own| {
                drop(own.commits.remove("loom"));
            }),
            ("no commit of scene", |own| {
                drop(own.commits.remove("scene"));
            }),
            ("no seed for mixer", |own| own.seeds.clear()),
            ("no sound", |own| own.sound = None),
        ];
        for (wanted, change) in changes {
            let mut record = whole(&film);
            change(&mut record);
            let files = files(&folder, &record);
            for held in [check(&film, &files, Some([4, 4])), video(&film, &files)] {
                let why = held.unwrap_err().to_string();
                assert!(why.contains(wanted), "{why}");
            }
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_range_that_holds_no_frame_to_the_master_is_refused() {
        let folder = folder("ranges");
        let film = made(RATE);
        let files = files(&folder, &whole(&film));
        let why = |ends| check(&film, &files, Some(ends)).unwrap_err().to_string();
        assert_eq!(why([5, 2]), "no frame is from 5 to 2");
        let end = film.frames();
        let past = format!("these frames are not there: {end}");
        assert_eq!(why([end, end]), past);
        assert_eq!(why([end - 1, end]), past);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_new_master_keeps_no_frame_of_the_one_before() {
        let folder = folder("emptied");
        let others = [
            "frame-+00001.exr",
            "frame-000001-backup.exr",
            "frame-000001.exr.bak",
            "frame-000001.png",
            "frame-0000010.exr",
            "frame-1.exr",
            "frame-reference.exr",
            "notes.txt",
        ];
        let drawn = ["frame-000000.exr", "frame-000300.exr", "frame-1000000.exr"];
        for file in others.iter().chain(&drawn) {
            fs::write(folder.join(file), "").unwrap();
        }
        emptied(&folder).unwrap();
        let left = fs::read_dir(&folder).unwrap();
        let mut left: Vec<_> = left.map(|file| file.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, others);
        fs::remove_dir_all(folder).unwrap();
    }

    fn listed(folder: &Path) -> Vec<String> {
        let files = fs::read_dir(folder).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_video_that_fails_takes_away_only_what_it_wrote() {
        let folder = folder("begun");
        let film = made(RATE);
        let mut record = whole(&film);
        record.sound = Some(Fingerprint::of(b"sound"));
        let files = files(&folder, &record);
        fs::write(&files.sound, b"sound").unwrap();
        let others = [
            files.sound.with_extension("begun.wav"),
            files.video.with_extension("begun.mp4"),
            files.video.clone(),
        ];
        for other in &others {
            fs::write(other, "another's").unwrap();
        }
        let before = listed(&folder);
        video(&film, &files).unwrap_err();
        assert_eq!(listed(&folder), before);
        for other in &others {
            assert_eq!(fs::read(other).unwrap(), b"another's");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn two_videos_at_once_have_a_folder_each() {
        let folder = folder("at-once");
        let files = Files::new(&folder, "shapes-draft");
        let own = std::process::id();
        let taken = files.video.with_extension(format!("begun-{own}-0"));
        fs::create_dir(&taken).unwrap();
        fs::write(taken.join("film.mp4"), "another's").unwrap();
        let [one, two] = [(); 2].map(|()| Begun::new(&files).unwrap());
        assert!(one.0 != two.0 && one.0 != taken && two.0 != taken);
        fs::write(one.0.join("film.mp4"), "one").unwrap();
        drop(two);
        assert_eq!(fs::read(one.0.join("film.mp4")).unwrap(), b"one");
        drop(one);
        assert_eq!(
            listed(&folder),
            [taken.file_name().unwrap().to_str().unwrap()]
        );
        assert_eq!(fs::read(taken.join("film.mp4")).unwrap(), b"another's");
        fs::remove_dir_all(folder).unwrap();
    }
}
