use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use loom_core::StateHash;

use crate::Wander;
use crate::wander::MOST_FAULTS;

/// How the tool of a game is used.
pub const HOW: &str = "\
play   <log> [--ticks N] [--at T,T]
       runs the commands of a log and tells where things stand
replay <log> --ticks N --hash HASH
       runs a log again and holds its end to a hash, or to `stopped`
wander <log> [--seeds N] [--first N] [--ticks N] [--pause N]
       goes on from a log with commands picked by chance, once a seed
look   <log> --at T,T [--ticks N] [--size WxH]
       draws a picture at each of these ticks
Each also takes --save FILE, to start from a save, and --out FOLDER, to write there and not to target/play.
A run held if the exit code is 0. It is 1 for a fault or another hash, and 2 if it could not be run.
";

const LARGEST_SIDE: u32 = 8_192;
const SIZE: (u32, u32) = (960, 540);

/// What one call of the tool is to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Play {
        ticks: Option<u64>,
        at: Vec<u64>,
    },
    Replay {
        ticks: u64,
        hash: Option<StateHash>,
    },
    Wander(Wander),
    Look {
        ticks: Option<u64>,
        at: Vec<u64>,
        size: (u32, u32),
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub what: What,
    pub log: PathBuf,
    pub save: Option<PathBuf>,
}

/// The names of the two files every run writes: what came of it, and how long it took.
pub const REPORT: &str = "report.json";
pub const TIMES: &str = "times.json";
/// The name of the copy of a save that is kept next to the logs that start from it.
pub const SAVE: &str = "start.save";

pub fn picture(tick: u64) -> String {
    format!("tick-{tick}.png")
}

pub fn fault(number: usize) -> String {
    format!("fault-{number}.jsonl")
}

impl Words {
    /// The names of the files this run may write besides the report and the times.
    pub fn writes(&self) -> Vec<String> {
        match &self.what {
            What::Play { .. } | What::Replay { .. } => Vec::new(),
            What::Look { at, .. } => at.iter().copied().map(picture).collect(),
            What::Wander(_) => {
                let save = self.save.iter().map(|_| SAVE.to_owned());
                (1..=MOST_FAULTS).map(fault).chain(save).collect()
            }
        }
    }
}

/// The folder that is written to, which is known even if the other words make no sense.
pub fn folder(words: &[String]) -> PathBuf {
    let mut after = words.iter().skip_while(|word| *word != "--out").skip(1);
    PathBuf::from(after.next().map_or("target/play", String::as_str))
}

fn options(verb: &str) -> Result<&'static [&'static str], String> {
    match verb {
        "play" => Ok(&["--ticks", "--at"]),
        "replay" => Ok(&["--ticks", "--hash"]),
        "wander" => Ok(&["--ticks", "--seeds", "--first", "--pause"]),
        "look" => Ok(&["--ticks", "--at", "--size"]),
        _ => Err(format!("`{verb}` is not play, replay, wander or look")),
    }
}

struct Given<'a>(BTreeMap<&'a str, &'a str>);

impl Given<'_> {
    fn of<T>(
        &self,
        name: &str,
        form: &str,
        read: impl Fn(&str) -> Option<T>,
    ) -> Result<Option<T>, String> {
        let told = self.0.get(name).map(|word| {
            let wrong = || format!("{name} takes {form}, not `{word}`");
            read(word).ok_or_else(wrong)
        });
        told.transpose()
    }

    fn number<T: FromStr>(&self, name: &str) -> Result<Option<T>, String> {
        self.of(name, "a whole number", |word| word.parse().ok())
    }

    fn at(&self) -> Result<Vec<u64>, String> {
        let list = |word: &str| word.split(',').map(|it| it.parse().ok()).collect();
        Ok(self
            .of("--at", "ticks such as 0,60", list)?
            .unwrap_or_default())
    }

    fn what(&self, verb: &str) -> Result<What, String> {
        let needs = |name: &str| format!("{verb} needs {name}");
        let (ticks, at) = (self.number("--ticks")?, self.at()?);
        Ok(match verb {
            "replay" => What::Replay {
                ticks: ticks.ok_or_else(|| needs("--ticks"))?,
                hash: self
                    .of("--hash", "32 digits of a hash or `stopped`", |word| {
                        let stopped = word == "stopped";
                        stopped.then_some(None).or_else(|| hash(word).map(Some))
                    })?
                    .ok_or_else(|| needs("--hash"))?,
            },
            "wander" => {
                let usual = Wander::default();
                let first: u64 = self.number("--first")?.unwrap_or_default();
                let seeds = self.number("--seeds")?.unwrap_or(usual.seeds.end);
                What::Wander(Wander {
                    seeds: first..first.saturating_add(seeds),
                    ticks: ticks.unwrap_or(usual.ticks),
                    pause: self.number("--pause")?.unwrap_or(usual.pause),
                })
            }
            "look" if at.is_empty() => return Err(needs("--at")),
            "look" => What::Look {
                ticks,
                at,
                size: self
                    .of("--size", "a size such as 960x540, of at most 8192", size)?
                    .unwrap_or(SIZE),
            },
            _ => What::Play { ticks, at },
        })
    }
}

fn hash(word: &str) -> Option<StateHash> {
    let digits = word.len() == 32 && word.bytes().all(|it| it.is_ascii_hexdigit());
    let hash = digits.then(|| u128::from_str_radix(word, 16).ok())?;
    hash.map(StateHash)
}

fn size(word: &str) -> Option<(u32, u32)> {
    let side = |word: &str| {
        let side = word.parse().ok()?;
        (1..=LARGEST_SIDE).contains(&side).then_some(side)
    };
    let (width, height) = word.split_once('x')?;
    Some((side(width)?, side(height)?))
}

/// Reads the words after the name of the tool, or says which of them makes no sense.
pub fn read(words: &[String]) -> Result<Words, String> {
    let mut words = words.iter().map(String::as_str);
    let verb = words.next().unwrap_or_default();
    let known = options(verb)?;
    let (mut log, mut given) = (None, BTreeMap::new());
    while let Some(word) = words.next() {
        if !word.starts_with("--") {
            if let Some(log) = log.replace(word) {
                return Err(format!("{verb} takes one log, not `{log}` and `{word}`"));
            }
            continue;
        }
        if !known.contains(&word) && !["--save", "--out"].contains(&word) {
            return Err(format!("{verb} has no {word}"));
        }
        let value = words
            .next()
            .ok_or_else(|| format!("{word} needs a value"))?;
        if given.insert(word, value).is_some() {
            return Err(format!("{word} is there twice"));
        }
    }
    let given = Given(given);
    Ok(Words {
        what: given.what(verb)?,
        log: log.ok_or_else(|| format!("{verb} needs a log"))?.into(),
        save: given.0.get("--save").map(PathBuf::from),
    })
}

#[cfg(test)]
mod tests;
