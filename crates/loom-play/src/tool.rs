use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use loom_core::InputLog;
use loom_render::Gpu;
use serde::Serialize;

use crate::play::written;
use crate::words::{HOW, REPORT, SAVE, TIMES, What, Words, fault, folder, picture, read};
use crate::{
    Failed, Found, Game, How, Log, Picture, Played, Replayed, Wander, look, play, replay, wander,
};

/// The disk, which only a binary may touch (R10): the game's own one hands in how to read a file, tell the one full path of a file that is there however it was named, make a folder and write a file. `write` fills a new file and renames it to the path: one that is written in place would change a log or save that has a second name there, a hard link, which `real` cannot tell.
#[derive(Clone, Copy, Debug)]
pub struct Disk {
    pub read: fn(&Path) -> io::Result<Vec<u8>>,
    pub real: fn(&Path) -> io::Result<PathBuf>,
    pub folder: fn(&Path) -> io::Result<()>,
    pub write: fn(&Path, &[u8]) -> io::Result<()>,
}

#[derive(Serialize)]
struct Report<'a, T> {
    command: &'a str,
    held: bool,
    #[serde(flatten)]
    of: T,
}

#[derive(Serialize)]
struct Broken {
    error: String,
}

#[derive(Serialize)]
struct Times {
    secs: f64,
}

#[derive(Serialize)]
struct Looked<C> {
    #[serde(flatten)]
    played: Played<C>,
    pictures: Vec<String>,
}

#[derive(Serialize)]
struct Logged {
    #[serde(flatten)]
    found: Found,
    log: String,
    again: Option<String>,
}

#[derive(Serialize)]
struct Wandered {
    seeds: u64,
    faults: Vec<Logged>,
}

fn json(value: &impl Serialize) -> Result<String, Failed> {
    Ok(serde_json::to_string_pretty(value)? + "\n")
}

fn at(path: &Path) -> impl Fn(io::Error) -> Failed + '_ {
    move |why| format!("{}: {why}", path.display()).into()
}

struct Tool<'a> {
    disk: &'a Disk,
    out: PathBuf,
    named: Vec<PathBuf>,
}

impl Tool<'_> {
    fn read(&self, path: &Path) -> Result<Vec<u8>, Failed> {
        (self.disk.read)(path).map_err(at(path))
    }

    fn spares(&self, name: &str) -> Result<PathBuf, Failed> {
        let path = self.out.join(name);
        let real = (self.disk.real)(&path).ok();
        if real.is_some_and(|it| self.named.contains(&it)) {
            let why =
                "this run reads it and would write over it, so name another folder with --out";
            return Err(format!("{}: {why}", path.display()).into());
        }
        Ok(path)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), Failed> {
        (self.disk.folder)(&self.out).map_err(at(&self.out))?;
        let path = self.spares(name)?;
        (self.disk.write)(&path, bytes).map_err(at(&path))
    }

    fn done<G: Game>(&self, asked: Words) -> Result<(String, bool), Failed> {
        let Words { what, log, save } = asked;
        let text = String::from_utf8(self.read(&log)?);
        let refused = |why: &dyn std::fmt::Display| format!("{}: {why}", log.display());
        let text = text.map_err(|why| refused(&why))?;
        let log: Log<G> = InputLog::parse(&text, G::SIM).map_err(|why| refused(&why))?;
        let bytes = save.as_deref().map(|it| self.read(it)).transpose()?;
        let how = |ticks, at| How {
            save: bytes.as_deref(),
            ticks,
            at,
        };
        match what {
            What::Play { ticks, at } => {
                let of = play::<G>(&log, &how(ticks, &at))?;
                told("play", Played::held(&of), of)
            }
            What::Replay { ticks, hash } => {
                let of = replay::<G>(&log, &how(Some(ticks), &[]), hash)?;
                told("replay", Replayed::held(&of), of)
            }
            What::Wander(way) => self.wandered::<G>(&log, bytes.as_deref(), &way),
            What::Look { ticks, at, size } => self.looked::<G>(&log, &how(ticks, &at), size),
        }
    }

    fn looked<G: Game>(
        &self,
        log: &Log<G>,
        how: &How<'_>,
        size: (u32, u32),
    ) -> Result<(String, bool), Failed> {
        let none = |why| format!("no picture can be drawn here: {why}");
        let mut gpu = Gpu::offscreen(size).map_err(none)?;
        let mut pictures = Vec::new();
        let keep = |shown: Picture| {
            let name = picture(shown.tick);
            let file = shown.png().ok_or("the picture has another size")?;
            self.write(&name, &file)?;
            pictures.push(name);
            Ok(())
        };
        let played = look::<G>(log, how, (&mut gpu, &mut G::Props::default()), keep)?;
        told("look", played.held(), Looked { played, pictures })
    }

    fn wandered<G: Game>(
        &self,
        log: &Log<G>,
        save: Option<&[u8]>,
        how: &Wander,
    ) -> Result<(String, bool), Failed> {
        let all = wander::<G>(log, save, how)?;
        let held = all.held();
        for number in 1..=all.faults.len() {
            self.spares(&fault(number))?;
        }
        if let Some(save) = save.filter(|_| !held) {
            self.write(SAVE, save)?;
        }
        let mut faults = Vec::new();
        for (number, found) in (1..).zip(all.faults) {
            let log = fault(number);
            self.write(&log, found.log.as_bytes())?;
            let again = found.repeats.then(|| {
                let ticks = found.to - found.from;
                let hash = written(found.hash).unwrap_or_else(|| "stopped".to_owned());
                let save = save.map_or_default(|_| format!(" --save {SAVE}"));
                format!("replay {log} --ticks {ticks} --hash {hash}{save}")
            });
            faults.push(Logged { found, log, again });
        }
        let seeds = all.seeds;
        told("wander", held, Wandered { seeds, faults })
    }
}

fn told(command: &str, held: bool, of: impl Serialize) -> Result<(String, bool), Failed> {
    Ok((json(&Report { command, held, of })?, held))
}

/// Does what the words after the name of the tool ask for. Gives what to print, the report or how the tool is used, and the exit code: 0 if the run held, 1 if it did not and 2 if it could not be run or what came of it could not be kept. A run that would write over a file it reads is refused before it writes any.
pub fn answer<G: Game>(words: &[String], disk: &Disk) -> (String, u8) {
    let began = Instant::now();
    match words.first().map(String::as_str) {
        None => return (HOW.to_owned(), 2),
        Some("help" | "--help") => return (HOW.to_owned(), 0),
        Some(_) => {}
    }
    let broken = |why: &Failed| {
        let of = Broken {
            error: why.to_string(),
        };
        let command = words.first().map_or("", String::as_str);
        told(command, false, of).map_or_else(|why| why.to_string(), |(report, _)| report)
    };
    let real = |word: &String| (disk.real)(Path::new(word)).ok();
    let tool = Tool {
        disk,
        out: folder(words),
        named: words.iter().filter_map(real).collect(),
    };
    let asked = read(words);
    let more = asked.as_ref().map_or_else(|_| Vec::new(), Words::writes);
    let all = [REPORT, TIMES]
        .into_iter()
        .chain(more.iter().map(String::as_str));
    if let Err(why) = all
        .map(|name| tool.spares(name))
        .collect::<Result<Vec<_>, _>>()
    {
        return (broken(&why), 2);
    }
    let done = asked
        .map_err(Failed::from)
        .and_then(|it| tool.done::<G>(it));
    let secs = began.elapsed().as_secs_f64();
    let times = json(&Times { secs }).and_then(|it| tool.write(TIMES, it.as_bytes()));
    let (mut report, mut code) = match done.and_then(|it| times.map(|()| it)) {
        Ok((report, held)) => (report, u8::from(!held)),
        Err(why) => (broken(&why), 2),
    };
    if let Err(why) = tool.write(REPORT, report.as_bytes()) {
        (report, code) = (broken(&why), 2);
    }
    (report, code)
}

/// All of a game's tool but the disk: reads the words it was started with, does what they ask for, prints the report and gives the exit code.
pub fn main<G: Game>(disk: &Disk) -> ExitCode {
    let words = std::env::args_os().skip(1);
    let words: Vec<String> = words.map(|it| it.to_string_lossy().into_owned()).collect();
    let (report, code) = answer::<G>(&words, disk);
    match io::stdout().write_all(report.as_bytes()) {
        Ok(()) => code.into(),
        Err(_) => 2.into(),
    }
}
