#[cfg(kani)]
mod proofs;

use crate::number::{float, nearest, whole};
use crate::{Cue, Title};
use loom_render::{Gpu, Scene, TIME_WRAP_SECS};

const LONGEST_SHOT_SECS: f32 = 3_600.0;
const MOST_FRAMES: u64 = 1 << 24;
const RATES: std::ops::RangeInclusive<u32> = 1..=120;
const SIDES: std::ops::RangeInclusive<u32> = 2..=8_192;
const JITTERS: u16 = 16;

type Draws<W> = Box<dyn Fn(&mut Gpu, &mut W, Moment) -> Scene>;

/// When a frame is: `at` counts from the start of its shot, which is `secs` long, and `film` from the start of the film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub shot: usize,
    pub frame: u32,
    pub at: f32,
    pub secs: f32,
    pub film: f64,
    /// The picture's width over its height, for `Camera::eye`.
    pub aspect: f32,
}

impl Moment {
    /// `film` for `Scene::with_time`, begun again as often as that does, so no two frames in a row share one.
    #[must_use]
    pub fn clock(&self) -> f32 {
        nearest(self.film.rem_euclid(f64::from(TIME_WRAP_SECS)))
    }
}

/// One take of a film: the scene at each moment of it, what is heard, and what the storyboard says about both.
pub struct Shot<W> {
    /// Letters, digits, `-` and `_`: the name of its still.
    pub id: String,
    pub secs: f32,
    /// The second of the shot its still is taken at.
    pub still: f32,
    pub picture: String,
    pub sound: String,
    /// Placed in seconds from the start of the shot; one before it starts under the last shot.
    pub cues: Vec<Cue>,
    pub(crate) scene: Draws<W>,
}

impl<W> Shot<W> {
    /// A silent shot whose still is its middle. `scene` gives the same scene for the same moment; `W` is the caller's own: its meshes, its materials, its world.
    pub fn new(
        id: impl Into<String>,
        secs: f32,
        scene: impl Fn(&mut Gpu, &mut W, Moment) -> Scene + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            secs,
            still: secs / 2.0,
            picture: String::new(),
            sound: String::new(),
            cues: Vec::new(),
            scene: Box::new(scene),
        }
    }
}

/// Why a list of shots is not a film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilmError {
    NoShots,
    Size((u32, u32)),
    Rate(u32),
    Id(String),
    Twice(String),
    Length(String),
    TooLong,
}

impl std::fmt::Display for FilmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoShots => write!(f, "a film needs a shot"),
            Self::Size((width, height)) => write!(
                f,
                "{width}x{height}: each side is an even number from 2 to 8192"
            ),
            Self::Rate(rate) => write!(f, "{rate} frames a second: it is 1 to 120"),
            Self::Id(id) => write!(f, "shot {id:?}: an id is letters, digits, - and _"),
            Self::Twice(id) => write!(f, "two shots have the id {id:?}"),
            Self::Length(id) => write!(f, "shot {id:?} is not from a frame to an hour long"),
            Self::TooLong => write!(f, "the film has more than {MOST_FRAMES} frames"),
        }
    }
}

impl std::error::Error for FilmError {}

/// Shots in the order they are seen, with what lies over all of them.
pub struct Film<W> {
    size: (u32, u32),
    rate: u32,
    shots: Vec<Shot<W>>,
    /// Placed in seconds from the start of the film.
    pub cues: Vec<Cue>,
    pub titles: Vec<Title>,
    /// The seconds over which the sound fades out at the end.
    pub ending: f32,
    /// How often the first frame of a shot is drawn before it is kept, for smoothed edges to settle.
    pub settle: u16,
}

pub fn sized(size: (u32, u32)) -> Result<(), FilmError> {
    let fits = |side: u32| SIDES.contains(&side) && side.is_multiple_of(2);
    if fits(size.0) && fits(size.1) {
        return Ok(());
    }
    Err(FilmError::Size(size))
}

pub fn rated(rate: u32) -> Result<(), FilmError> {
    if RATES.contains(&rate) {
        return Ok(());
    }
    Err(FilmError::Rate(rate))
}

pub fn counted(frames: u64) -> Result<(), FilmError> {
    match frames {
        0 => Err(FilmError::NoShots),
        1..=MOST_FRAMES => Ok(()),
        _ => Err(FilmError::TooLong),
    }
}

fn named(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.chars().all(plain)
}

impl<W> Film<W> {
    /// A film of `size` pixels at `rate` frames a second. A shot lasts the whole number of frames nearest its length.
    pub fn new(size: (u32, u32), rate: u32, shots: Vec<Shot<W>>) -> Result<Self, FilmError> {
        sized(size)?;
        rated(rate)?;
        if shots.is_empty() {
            return Err(FilmError::NoShots);
        }
        for (n, shot) in shots.iter().enumerate() {
            let id = || shot.id.clone();
            if !named(&shot.id) {
                return Err(FilmError::Id(id()));
            }
            let mut before = shots.iter().take(n);
            if before.any(|other| other.id.eq_ignore_ascii_case(&shot.id)) {
                return Err(FilmError::Twice(id()));
            }
            if shot.secs > LONGEST_SHOT_SECS || long(shot, rate) == 0 {
                return Err(FilmError::Length(id()));
            }
        }
        let frames = shots.iter().map(|shot| u64::from(long(shot, rate)));
        counted(frames.sum())?;
        Ok(Self {
            size,
            rate,
            shots,
            cues: Vec::new(),
            titles: Vec::new(),
            ending: 0.5,
            settle: JITTERS,
        })
    }

    /// The same film at half its size, each side rounded down to an even number.
    #[must_use]
    pub fn draft(self) -> Self {
        let half = |side: u32| (side / 4 * 2).max(2);
        Self {
            size: (half(self.size.0), half(self.size.1)),
            ..self
        }
    }

    /// The picture's width and height in pixels.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        self.size
    }

    /// How many frames are shown a second.
    #[must_use]
    pub const fn rate(&self) -> u32 {
        self.rate
    }

    #[must_use]
    pub fn shots(&self) -> &[Shot<W>] {
        &self.shots
    }

    /// How many frames the film has.
    #[must_use]
    pub fn frames(&self) -> u32 {
        self.shots.iter().map(|shot| long(shot, self.rate)).sum()
    }

    /// How long the film is.
    #[must_use]
    pub fn secs(&self) -> f64 {
        self.second(self.frames())
    }

    pub(crate) fn second(&self, frame: u32) -> f64 {
        f64::from(frame) / f64::from(self.rate)
    }

    /// Every frame of the film in order.
    pub fn moments(&self) -> impl Iterator<Item = Moment> + '_ {
        self.takes()
            .flat_map(move |take| (0..take.frames).map(move |step| self.moment(take, step)))
    }

    pub(crate) fn takes(&self) -> impl Iterator<Item = Take> + '_ {
        let mut starts = 0;
        self.shots.iter().enumerate().map(move |(shot, made)| {
            let frames = long(made, self.rate);
            starts += frames;
            Take {
                shot,
                starts: starts - frames,
                frames,
            }
        })
    }

    pub(crate) fn moment(&self, take: Take, step: u32) -> Moment {
        let secs = |frames: u32| float(frames) / float(self.rate);
        let frame = take.starts + step;
        Moment {
            shot: take.shot,
            frame,
            at: secs(step),
            secs: secs(take.frames),
            film: self.second(frame),
            aspect: float(self.size.0) / float(self.size.1),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Take {
    pub shot: usize,
    pub starts: u32,
    pub frames: u32,
}

fn long<W>(shot: &Shot<W>, rate: u32) -> u32 {
    whole(shot.secs * float(rate))
}
