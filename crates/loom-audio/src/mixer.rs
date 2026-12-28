use std::ops::RangeInclusive;
use std::sync::Arc;

use loom_streams::{Seed, Stream, StreamName, Streams};

use crate::level::{Ramp, clean, frames, limit, volume};
use crate::place::{Listener, Place};
use crate::recipe::{Layer, Recipe};
use crate::synth::LayerVoice;
use crate::voice::{Playback, Voice};

const MOST_VOICES: usize = 256;
const MOST_BUSES: usize = 64;
const SMOOTH_SECS: f32 = 0.01;
pub(crate) const PITCHES: RangeInclusive<f32> = 0.062_5..=16.0;

/// A sound the mixer holds, in the order added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SoundId(pub u32);

/// A group of voices with one volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BusId(pub u32);

/// One playing sound, never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoiceId(pub u64);

impl BusId {
    /// The bus every other bus feeds.
    pub const MASTER: Self = Self(0);
}

/// How to start a sound; a full mixer gives up its lowest `priority` first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    pub sound: SoundId,
    pub bus: BusId,
    pub volume: f32,
    pub pitch: f32,
    /// How many times as long a recipe takes, 0.1 to 10; a clip keeps its own time.
    pub length: f32,
    pub fade_in: f32,
    pub looped: bool,
    pub priority: u8,
    pub place: Option<Place>,
    /// Its own seed for a recipe's random numbers, so no other play changes them; without one it takes the mixer's next.
    pub seed: Option<Seed>,
}

impl Play {
    /// One pass of `sound` at full volume on the master bus, heard everywhere.
    #[must_use]
    pub const fn new(sound: SoundId) -> Self {
        Self {
            sound,
            bus: BusId::MASTER,
            volume: 1.0,
            pitch: 1.0,
            length: 1.0,
            fade_in: 0.0,
            looped: false,
            priority: 0,
            place: None,
            seed: None,
        }
    }
}

#[derive(Clone, Debug)]
enum Sound {
    Clip { samples: Arc<[f32]>, rate: u32 },
    Recipe(Vec<Layer>),
}

/// Mixes voices into stereo on request; the same calls at the same frames give the same samples.
#[derive(Clone, Debug)]
pub struct Mixer {
    rate: u32,
    most: usize,
    seed: Seed,
    seeds: Stream,
    listener: Listener,
    sounds: Vec<Sound>,
    buses: Vec<Ramp>,
    voices: Vec<Voice>,
    evicted: Vec<Voice>,
    residue: [Ramp; 2],
    next_voice: u64,
}

impl Mixer {
    /// A silent mixer at `rate` frames a second (8,000 to 192,000) with 1 to 256 voices.
    #[must_use]
    pub fn new(rate: u32, voices: usize, seed: Seed) -> Self {
        Self {
            rate: rate.clamp(8_000, 192_000),
            most: voices.clamp(1, MOST_VOICES),
            seed,
            seeds: stream(seed, "audio"),
            listener: Listener::default(),
            sounds: Vec::new(),
            buses: vec![Ramp::fixed(1.0)],
            voices: Vec::new(),
            evicted: Vec::new(),
            residue: [Ramp::fixed(0.0); 2],
            next_voice: 0,
        }
    }

    /// The frames a second it mixes at.
    #[must_use]
    pub const fn rate(&self) -> u32 {
        self.rate
    }

    /// Holds a mono recording made at `rate`; non-finite samples become silence.
    pub fn add_clip(&mut self, samples: &[f32], rate: u32) -> Option<SoundId> {
        let samples = samples
            .iter()
            .map(|&s| {
                if s.is_finite() {
                    s.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect();
        let rate = rate.clamp(1_000, 384_000);
        self.add(Sound::Clip { samples, rate })
    }

    /// Holds a procedural sound.
    pub fn add_recipe(&mut self, recipe: &Recipe) -> Option<SoundId> {
        self.add(Sound::Recipe(recipe.kept().to_vec()))
    }

    fn add(&mut self, sound: Sound) -> Option<SoundId> {
        let id = SoundId(u32::try_from(self.sounds.len()).ok()?);
        self.sounds.push(sound);
        Some(id)
    }

    /// Adds a bus under the master; `None` past 64.
    pub fn add_bus(&mut self, level: f32) -> Option<BusId> {
        if self.buses.len() >= MOST_BUSES {
            return None;
        }
        let id = BusId(u32::try_from(self.buses.len()).ok()?);
        self.buses.push(Ramp::fixed(volume(level)));
        Some(id)
    }

    /// Moves a bus to a volume of 0 to 8 over `fade` seconds; false if there is no such bus.
    pub fn set_bus(&mut self, bus: BusId, level: f32, fade: f32) -> bool {
        let frames = frames(fade, self.rate).max(self.smooth());
        slot(bus.0)
            .and_then(|i| self.buses.get_mut(i))
            .map(|ramp| ramp.aim(volume(level), frames))
            .is_some()
    }

    /// Moves the ears; false, and unmoved, for a non-finite listener.
    pub fn set_listener(&mut self, listener: Listener) -> bool {
        if !listener.valid() {
            return false;
        }
        self.listener = listener;
        let smooth = self.smooth();
        for voice in &mut self.voices {
            voice.hear(listener.hears(voice.place.as_ref()), smooth);
        }
        true
    }

    /// Starts a sound; `None` for an empty or unknown sound, a missing bus, a broken place, or no room.
    pub fn play(&mut self, play: Play) -> Option<VoiceId> {
        let sound = slot(play.sound.0).and_then(|i| self.sounds.get(i))?;
        slot(play.bus.0).and_then(|i| self.buses.get(i))?;
        if play.place.is_some_and(|place| !place.valid()) {
            return None;
        }
        let pitch = clean(play.pitch, *PITCHES.start(), *PITCHES.end());
        let mut own = play
            .seed
            .map(|seed| stream(Seed(self.seed.0 ^ seed.0), "play"));
        let seeds = own.as_mut().unwrap_or(&mut self.seeds);
        let playback = match sound {
            Sound::Clip { samples, rate } => {
                let speed = f64::from(*rate) / f64::from(self.rate) * f64::from(pitch);
                Playback::clip(Arc::clone(samples), speed, play.looped)
            }
            Sound::Recipe(layers) => Playback::Layers(
                layers
                    .iter()
                    .map(|layer| {
                        let stream = stream(Seed(seeds.bits()), "audio");
                        let layer = layer.lasting(play.length);
                        LayerVoice::new(&layer, self.rate, pitch, play.looped, stream)
                    })
                    .collect(),
            ),
        };
        if playback.done() {
            return None;
        }
        let heard = self.listener.hears(play.place.as_ref());
        let mut level = Ramp::fixed(0.0);
        level.aim(volume(play.volume), frames(play.fade_in, self.rate));
        let voice = Voice {
            id: VoiceId(self.next_voice),
            bus: play.bus,
            priority: play.priority,
            place: play.place,
            volume: volume(play.volume),
            heard: heard.falloff,
            stopping: false,
            level,
            left: Ramp::fixed(heard.left),
            right: Ramp::fixed(heard.right),
            last: None,
            playback,
        };
        self.make_room(&voice)?;
        self.next_voice = self.next_voice.checked_add(1)?;
        let id = voice.id;
        self.voices.push(voice);
        Some(id)
    }

    fn make_room(&mut self, new: &Voice) -> Option<()> {
        if self.voices.len() < self.most {
            return Some(());
        }
        let rank = |v: &Voice| (v.priority, v.loudness());
        let below = |a: (u8, f32), b: (u8, f32)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
        let (weakest, voice) = self
            .voices
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| below(rank(a), rank(b)).then(a.id.cmp(&b.id)))?;
        if below(rank(new), rank(voice)).is_lt() {
            return None;
        }
        let voice = self.voices.remove(weakest);
        if voice.last.is_some() {
            self.fade_beside(voice);
        }
        Some(())
    }

    fn fade_beside(&mut self, mut voice: Voice) {
        let smooth = self.smooth();
        if self.evicted.len() >= self.most {
            let last = self.evicted.remove(0).last.unwrap_or_default();
            for (residue, sample) in self.residue.iter_mut().zip(last) {
                residue.take_over(sample, smooth);
            }
        }
        voice.stop(smooth);
        self.evicted.push(voice);
    }

    /// Fades a voice out and ends it, a second time only sooner; false if it has ended or was given up.
    pub fn stop(&mut self, voice: VoiceId, fade: f32) -> bool {
        let frames = frames(fade, self.rate).max(self.smooth());
        self.held(voice).map(|v| v.stop(frames)).is_some()
    }

    /// Moves a voice to a volume of 0 to 8 over `fade` seconds; false once it is stopping or has ended.
    pub fn set_volume(&mut self, voice: VoiceId, level: f32, fade: f32) -> bool {
        let frames = frames(fade, self.rate).max(self.smooth());
        self.held(voice)
            .filter(|v| !v.stopping)
            .map(|v| {
                v.volume = volume(level);
                v.level.aim(v.volume, frames);
            })
            .is_some()
    }

    /// Moves a voice to a place, also while it fades out; false for a broken place or an ended voice.
    pub fn set_place(&mut self, voice: VoiceId, place: Place) -> bool {
        place.valid() && self.put(voice, Some(place))
    }

    /// Takes a voice's place away, so it is heard everywhere, also while it fades out; false for an ended voice.
    pub fn clear_place(&mut self, voice: VoiceId) -> bool {
        self.put(voice, None)
    }

    fn put(&mut self, voice: VoiceId, place: Option<Place>) -> bool {
        let (listener, smooth) = (self.listener, self.smooth());
        self.held(voice)
            .map(|v| {
                v.place = place;
                v.hear(listener.hears(place.as_ref()), smooth);
            })
            .is_some()
    }

    /// Whether a voice still plays and has not been told to stop.
    #[must_use]
    pub fn playing(&self, voice: VoiceId) -> bool {
        self.voices.iter().any(|v| v.id == voice && !v.stopping)
    }

    /// How many voices are in use, never above the mixer's limit.
    #[must_use]
    pub const fn voices(&self) -> usize {
        self.voices.len()
    }

    /// Overwrites `out` with the next left, right frames in [-1, 1]; an odd last sample is silent.
    pub fn fill(&mut self, out: &mut [f32]) {
        let mut levels = [0.0; MOST_BUSES];
        let (frames, odd) = out.as_chunks_mut::<2>();
        for frame in frames {
            for (level, bus) in levels.iter_mut().zip(&mut self.buses) {
                *level = bus.next();
            }
            let master = levels.first().copied().unwrap_or(0.0);
            let [mut left, mut right] = self.residue.each_mut().map(Ramp::next);
            for voice in self.voices.iter_mut().chain(&mut self.evicted) {
                let bus = if voice.bus == BusId::MASTER {
                    1.0
                } else {
                    slot(voice.bus.0)
                        .and_then(|i| levels.get(i).copied())
                        .unwrap_or(0.0)
                };
                let (l, r) = voice.next();
                let (l, r) = (l * bus, r * bus);
                voice.last = Some([l, r]);
                left += l;
                right += r;
            }
            for (sample, sum) in frame.iter_mut().zip([left, right]) {
                *sample = limit(sum * master);
            }
        }
        odd.fill(0.0);
        self.voices.retain(|v| !v.done());
        self.evicted.retain(|v| !v.done());
    }

    fn held(&mut self, id: VoiceId) -> Option<&mut Voice> {
        self.voices.iter_mut().find(|v| v.id == id)
    }

    fn smooth(&self) -> u32 {
        frames(SMOOTH_SECS, self.rate)
    }
}

pub(crate) fn slot(id: u32) -> Option<usize> {
    usize::try_from(id).ok()
}

pub(crate) fn stream(seed: Seed, name: &'static str) -> Stream {
    Streams::new(seed).of(StreamName(name)).clone()
}
