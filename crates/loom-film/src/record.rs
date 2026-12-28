use crate::maker::{one_line, plain, told};
use crate::{Film, Fingerprint, Maker, Raw};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display};

mod text;

/// The one version of `ffmpeg` that films are made with.
pub const FFMPEG: &str = "9.1";

/// What is needed to make the same film again, and to tell that it is the same. It is kept beside the film, as `text`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub film: String,
    pub size: (u32, u32),
    pub rate: u32,
    /// How many frames the whole film has.
    pub frames: u32,
    /// The most ways of light a pixel; none where frames are not traced.
    pub samples: Option<u32>,
    /// The grain a pixel may keep, under which it takes no more of them: 0 or more, and at 0 each takes them all.
    pub grain: Option<f32>,
    /// Each seed by the name of what it is for.
    pub seeds: BTreeMap<String, u64>,
    /// The commit of the scene and of each engine, by name.
    pub commits: BTreeMap<String, String>,
    /// What `video_tool` gave.
    pub tool: Option<String>,
    /// The fingerprint of the film's wave file.
    pub sound: Option<Fingerprint>,
    /// Who did each step that a frame went through, as `drawn` and `finished`.
    pub makers: BTreeMap<String, Maker>,
    /// The fingerprint of each raw frame by its number: of `Raw::bytes`.
    pub prints: BTreeMap<u32, Fingerprint>,
}

/// What the record of a finished film has to say, beside the `FFMPEG` that every one names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs<'a> {
    /// Each step its frames went through, and no other.
    pub steps: &'a [&'a str],
    /// The scene and each engine, by the names of their commits.
    pub commits: &'a [&'a str],
    pub seeds: &'a [&'a str],
    /// Whether its frames are traced, up to a limit of samples or a level of grain.
    pub samples: bool,
    pub sound: bool,
}

/// Why a record is none, or not one that a film can be made by: a `Line` of its text, from 1, and what is wrong there, something it `Lacks`, a name or value that is `Unwritable` in a line, what two parts have `Mixed` and how each has it, a frame that is not the one it tells of or that it does not have, or an `ffmpeg` that calls itself something else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    Line(usize, String),
    Lacks(String),
    Unwritable(String),
    Mixed(String, [String; 2]),
    OtherFrame(u32),
    NoFrame(u32),
    Tool(String),
}

impl Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(line, why) => write!(f, "line {line} of the record: {why}"),
            Self::Lacks(what) => write!(f, "the record has no {what}"),
            Self::Unwritable(what) => write!(f, "no line of a record can hold {what:?}"),
            Self::Mixed(what, [one, other]) => write!(
                f,
                "a film's frames are all made alike, and here the {what} is {one:?} and {other:?}"
            ),
            Self::OtherFrame(frame) => write!(f, "frame {frame} is not the one of the record"),
            Self::NoFrame(frame) => write!(f, "the record has no frame {frame}"),
            Self::Tool(said) => write!(f, "films are made with ffmpeg {FFMPEG}, not {said:?}"),
        }
    }
}

impl std::error::Error for RecordError {}

/// The first line of what `ffmpeg -version` says, for the record, or an error if it is another version than `FFMPEG`.
pub fn video_tool(said: &str) -> Result<String, RecordError> {
    let first = one_line(said.lines().next().unwrap_or_default());
    let version = first.strip_prefix("ffmpeg version ");
    let version = version.and_then(|rest| rest.split(' ').next());
    if version == Some(FFMPEG) {
        Ok(first)
    } else {
        Err(RecordError::Tool(first))
    }
}

fn level(grain: f32) -> bool {
    grain.is_finite() && grain >= 0.0
}

fn lacks<T>(what: impl Into<String>) -> Result<T, RecordError> {
    Err(RecordError::Lacks(what.into()))
}

pub(crate) fn named(makers: &BTreeMap<String, Maker>) -> Result<(), RecordError> {
    if makers.is_empty() {
        return lacks("maker");
    }
    for (step, maker) in makers {
        for (part, value) in maker.parts() {
            if !told(value) {
                return lacks(format!("{part} for the step {step}"));
            }
            if !plain(value) {
                return Err(RecordError::Unwritable(value.into()));
            }
        }
    }
    Ok(())
}

fn agree<T: PartialEq + fmt::Debug>(what: &str, one: &T, other: &T) -> Result<(), RecordError> {
    if one == other {
        return Ok(());
    }
    let both = [one, other].map(|own| format!("{own:?}"));
    Err(RecordError::Mixed(what.into(), both))
}

impl Record {
    /// A record of `film` with what the film knows itself, and no frames yet.
    #[must_use]
    pub fn of<W>(name: &str, film: &Film<W>) -> Self {
        Self {
            film: name.into(),
            size: film.size(),
            rate: film.rate(),
            frames: film.frames(),
            ..Self::default()
        }
    }

    /// Holds the record to `film`, called `name`: another name, size, rate or number of frames is `RecordError::Mixed`.
    pub fn fits<W>(&self, name: &str, film: &Film<W>) -> Result<(), RecordError> {
        agree("film", &self.film.as_str(), &name)?;
        agree("size", &self.size, &film.size())?;
        agree("rate", &self.rate, &film.rate())?;
        agree("number of frames", &self.frames, &film.frames())
    }

    /// Holds the record to the steps its frames went through: `RecordError::Lacks` if it does not say who did one of `steps`, leaves a part of a maker blank or unknown, or names none, and `RecordError::Mixed` if it has another step.
    pub fn made_in(&self, steps: &[&str]) -> Result<(), RecordError> {
        let missing = steps.iter().find(|step| !self.makers.contains_key(**step));
        if let Some(step) = missing {
            return lacks(format!("maker for the step {step}"));
        }
        named(&self.makers)?;
        let own: BTreeSet<&str> = self.makers.keys().map(String::as_str).collect();
        agree("steps", &own, &steps.iter().copied().collect())
    }

    /// Holds the record to all that a finished film needs: `RecordError::Lacks` names what is not there or blank, `RecordError::Tool` another `ffmpeg` than `FFMPEG`, and its makers are held to `made_in`.
    pub fn finished(&self, needs: &Needs<'_>) -> Result<(), RecordError> {
        self.made_in(needs.steps)?;
        let Some(tool) = &self.tool else {
            return lacks("tool");
        };
        video_tool(tool)?;
        let blank = |name: &&&str| {
            self.commits
                .get(**name)
                .is_none_or(|at| at.trim().is_empty())
        };
        if let Some(name) = needs.commits.iter().find(blank) {
            return lacks(format!("commit of {name}"));
        }
        let unknown = |name: &&&str| !self.seeds.contains_key(**name);
        if let Some(name) = needs.seeds.iter().find(unknown) {
            return lacks(format!("seed for {name}"));
        }
        if needs.samples && self.samples.is_none_or(|most| most == 0) {
            return lacks("sample limit");
        }
        if needs.samples && !self.grain.is_some_and(level) {
            return lacks("grain level");
        }
        if needs.sound && self.sound.is_none() {
            return lacks("sound");
        }
        Ok(())
    }

    /// Joins the records of a film's parts, as when its frames were drawn on several machines. Parts that are not of one film, or whose frames were not all made by one GPU model with one driver and OS, are `RecordError::Mixed`; parts that name no maker, or leave a part of one blank or unknown, are `RecordError::Lacks`.
    pub fn join(mut self, part: Self) -> Result<Self, RecordError> {
        agree("film", &self.film, &part.film)?;
        agree("size", &self.size, &part.size)?;
        agree("rate", &self.rate, &part.rate)?;
        agree("number of frames", &self.frames, &part.frames)?;
        agree("sample limit", &self.samples, &part.samples)?;
        agree("grain level", &self.grain, &part.grain)?;
        agree("seeds", &self.seeds, &part.seeds)?;
        agree("commits", &self.commits, &part.commits)?;
        agree("video tool", &self.tool, &part.tool)?;
        agree("sound", &self.sound, &part.sound)?;
        let steps = |own: &Self| own.makers.keys().cloned().collect::<Vec<_>>();
        agree("steps", &steps(&self), &steps(&part))?;
        named(&self.makers)?;
        named(&part.makers)?;
        for (own, other) in self.makers.values_mut().zip(part.makers.into_values()) {
            if let Some([what, one, other]) = own.apart(&other) {
                let both = [one, other].map(str::to_owned);
                return Err(RecordError::Mixed(what.into(), both));
            }
            if !own.machine.split(", ").any(|one| one == other.machine) {
                own.machine = format!("{}, {}", own.machine, other.machine);
            }
        }
        for (frame, print) in part.prints {
            if *self.prints.entry(frame).or_insert(print) != print {
                return Err(RecordError::OtherFrame(frame));
            }
        }
        Ok(self)
    }

    /// Notes the frame `number`.
    pub fn keep(&mut self, number: u32, frame: &Raw) {
        self.prints.insert(number, Fingerprint::of(&frame.bytes()));
    }

    /// Whether `frame` is bit for bit the one noted as `number`.
    pub fn has(&self, number: u32, frame: &Raw) -> Result<bool, RecordError> {
        let own = self.prints.get(&number);
        let own = own.ok_or(RecordError::NoFrame(number))?;
        Ok(frame.size() == self.size && *own == Fingerprint::of(&frame.bytes()))
    }

    /// Whether frames made by `makers` have to be these to the last bit: each step on the same GPU, driver and OS.
    #[must_use]
    pub fn repeats_on(&self, makers: &BTreeMap<String, Maker>) -> bool {
        let same =
            |((step, own), (at, other)): ((_, &Maker), (_, _))| step == at && own.repeats(other);
        self.makers.len() == makers.len() && self.makers.iter().zip(makers).all(same)
    }
}
