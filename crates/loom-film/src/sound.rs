#[cfg(kani)]
mod proofs;

use crate::film::Film;
use crate::number::{float, index, sample};
use loom_audio::{BusId, Mixer, Place, Play, Song, VoiceId};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const SHORTEST_FADE_SECS: f32 = 0.01;

/// What a cue plays: one of the mixer's sounds, or a song at so many ticks a second on a bus, from a place, with a priority.
#[derive(Clone, Debug)]
pub enum Plays {
    Sound(Play),
    Song {
        song: Song,
        ticks: u16,
        voice: (BusId, Option<Place>, u8),
    },
}

/// Something heard from the second `at`, in seconds from where its list starts.
#[derive(Clone, Debug)]
pub struct Cue {
    pub at: f64,
    pub plays: Plays,
    /// How long until it is told to stop, `None` for when it ends by itself. A song strikes no more notes, and lets the last ring.
    pub secs: Option<f64>,
    /// The seconds a sound takes to fade once it is told to stop.
    pub fade: f32,
}

impl Cue {
    /// A sound that plays to its end.
    #[must_use]
    pub const fn sound(at: f64, play: Play) -> Self {
        Self::new(at, Plays::Sound(play))
    }

    /// A song at `ticks` a second that is heard everywhere and plays to its end.
    #[must_use]
    pub const fn song(at: f64, song: Song, ticks: u16) -> Self {
        let voice = (BusId::MASTER, None, 0);
        Self::new(at, Plays::Song { song, ticks, voice })
    }

    const fn new(at: f64, plays: Plays) -> Self {
        Self {
            at,
            plays,
            secs: None,
            fade: 0.2,
        }
    }
}

struct Line<'a> {
    cue: &'a Cue,
    start: f64,
    voice: Option<VoiceId>,
}

struct Score<'a> {
    rate: u32,
    lines: Vec<Line<'a>>,
    due: BinaryHeap<Reverse<(u64, usize, u32)>>,
}

impl<W> Film<W> {
    /// The film's sound: left and right samples at the mixer's rate, from -1 to 1, as long as its picture to the nearest sample. The cues name the sounds of `mixer`, which is left as it was.
    #[must_use]
    pub fn sound(&self, mixer: &Mixer) -> Vec<f32> {
        let mut mixer = mixer.clone();
        let rate = mixer.rate();
        let long = self.samples(rate);
        let mut score = Score::new(self.placed(rate), rate);
        let mut heard = vec![0.0; index(long * 2)];
        let mut rest = heard.as_mut_slice();
        let mut now = 0;
        while let Some(due) = score.due().filter(|due| (..long).contains(due)) {
            let (before, after) = rest.split_at_mut(index((due - now) * 2));
            mixer.fill(before);
            (rest, now) = (after, due);
            score.step(&mut mixer);
        }
        mixer.fill(rest);
        let fade = f64::from(self.ending.max(SHORTEST_FADE_SECS));
        end(&mut heard, sample(later(0.0, fade, rate)).min(long));
        heard
    }

    pub(crate) fn samples(&self, rate: u32) -> u64 {
        sample(self.starts(self.frames(), rate))
    }

    fn placed(&self, rate: u32) -> impl Iterator<Item = (&Cue, f64)> {
        let own = self.cues.iter().map(|cue| (cue, 0.0));
        let takes = self.takes().zip(self.shots());
        let shots = takes.flat_map(move |(take, shot)| {
            let starts = self.starts(take.starts, rate);
            shot.cues.iter().map(move |cue| (cue, starts))
        });
        own.chain(shots)
            .map(move |(cue, starts)| (cue, later(starts, cue.at, rate).max(0.0)))
    }

    fn starts(&self, frame: u32, rate: u32) -> f64 {
        f64::from(frame) * f64::from(rate) / f64::from(self.rate())
    }
}

fn later(start: f64, secs: f64, rate: u32) -> f64 {
    secs.mul_add(f64::from(rate), start)
}

impl<'a> Score<'a> {
    fn new(placed: impl Iterator<Item = (&'a Cue, f64)>, rate: u32) -> Self {
        let voice = None;
        let line = |(cue, start)| Line { cue, start, voice };
        let lines: Vec<_> = placed.map(line).collect();
        let first = |(n, line): (usize, &Line)| Some(Reverse((line.due(0, rate)?, n, 0)));
        let due = lines.iter().enumerate().filter_map(first).collect();
        Self { rate, lines, due }
    }

    fn due(&self) -> Option<u64> {
        self.due.peek().map(|Reverse((due, ..))| *due)
    }

    fn step(&mut self, mixer: &mut Mixer) {
        let Some(Reverse((_, n, step))) = self.due.pop() else {
            return;
        };
        let next = self.lines.get_mut(n).and_then(|line| {
            let next = step.checked_add(1).filter(|_| line.happens(step, mixer))?;
            Some(Reverse((line.due(next, self.rate)?, n, next)))
        });
        self.due.extend(next);
    }
}

impl Line<'_> {
    fn due(&self, step: u32, rate: u32) -> Option<u64> {
        let long = self.cue.secs.map(|secs| secs.max(0.0));
        let until = long.map(|secs| sample(later(self.start, secs, rate)));
        match self.cue.plays {
            Plays::Sound(_) if step == 0 => Some(sample(self.start)),
            Plays::Sound(_) => until,
            Plays::Song { ticks, .. } => {
                let gone = f64::from(step) * f64::from(rate) / f64::from(ticks.max(1));
                let due = sample(self.start + gone);
                until.is_none_or(|until| due < until).then_some(due)
            }
        }
    }

    fn happens(&mut self, step: u32, mixer: &mut Mixer) -> bool {
        match &self.cue.plays {
            Plays::Song { song, voice, .. } => song.strike(step, mixer, *voice),
            Plays::Sound(play) if step == 0 => {
                self.voice = mixer.play(*play);
                self.voice.is_some()
            }
            Plays::Sound(_) => {
                if let Some(voice) = self.voice {
                    mixer.stop(voice, self.cue.fade);
                }
                false
            }
        }
    }
}

fn end(heard: &mut [f32], fade: u64) {
    let (frames, _) = heard.as_chunks_mut::<2>();
    let over = u32::try_from(fade).unwrap_or(u32::MAX);
    for (left, frame) in (0..over).zip(frames.iter_mut().rev()) {
        let level = float(left) / float(over);
        for sample in frame {
            *sample *= level;
        }
    }
}

#[cfg(test)]
mod tests;
