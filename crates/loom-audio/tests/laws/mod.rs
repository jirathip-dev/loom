use loom_audio::{BusId, Listener, Mixer, Place, Play, SoundId, VoiceId};
use loom_streams::Seed;

use crate::cases::Cases;

const RATE: u32 = 16_000;
const SMOOTH: u32 = 160;
const MOST: usize = 3;
const SLACK: f64 = 2e-3;
const CLIPS: [(&[f32], u32); 5] = [
    (&[0.5], 16_000),
    (&[0.0, 0.8, -0.6, 0.3, 1.0, -1.0], 11_025),
    (&[0.2, -0.4, 0.9], 700),
    (&[f32::NAN, 4.0, -9.0, f32::INFINITY], 24_000),
    (&[], 16_000),
];

#[derive(Clone, Copy)]
struct Line {
    from: f64,
    to: f64,
    total: u32,
    gone: u32,
}

impl Line {
    fn still(at: f64) -> Self {
        Self {
            from: at,
            to: at,
            total: 0,
            gone: 0,
        }
    }

    fn now(&self) -> f64 {
        if self.gone >= self.total {
            return self.to;
        }
        self.from + (self.to - self.from) * f64::from(self.gone) / f64::from(self.total)
    }

    fn aim(&mut self, to: f64, total: u32) {
        *self = Self {
            from: self.now(),
            to,
            total,
            gone: 0,
        };
    }

    fn step(&mut self) -> f64 {
        let now = self.now();
        self.gone = (self.gone + 1).min(self.total);
        now
    }
}

#[derive(Clone)]
struct PlainVoice {
    id: VoiceId,
    samples: Vec<f64>,
    at: f64,
    step: f64,
    play: Play,
    volume: f64,
    falloff: f64,
    stopping: bool,
    level: Line,
    sides: [Line; 2],
    last: Option<[f64; 2]>,
}

fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn heard(ears: &Listener, place: Option<Place>) -> (f64, [f64; 2]) {
    let Some(place) = place else {
        return (1.0, [0.5_f64.sqrt(); 2]);
    };
    let away: Vec<f64> = (0..3)
        .map(|i| f64::from(place.at[i]) - f64::from(ears.at[i]))
        .collect();
    let right = ears.right.map(f64::from);
    let metres = length([away[0], away[1], away[2]]);
    let near = f64::from(place.near).max(0.0);
    let far = f64::from(place.far).max(near);
    let kept = match metres {
        m if m <= near => 1.0,
        m if m >= far => 0.0,
        m => 1.0 - (m - near) / (far - near),
    };
    let along: f64 = away.iter().zip(right).map(|(a, r)| a * r).sum();
    let reach = length(right) * metres.max(near);
    let pan = if along == 0.0 { 0.0 } else { along / reach };
    let falloff = kept * kept;
    (
        falloff,
        [(1.0 - pan) / 2.0, f64::midpoint(1.0, pan)].map(|s| falloff * s.max(0.0).sqrt()),
    )
}

impl PlainVoice {
    fn over(&self) -> bool {
        let settled = self.level.gone >= self.level.total;
        self.stopping && settled || self.at >= f64::from(u16::try_from(self.samples.len()).unwrap())
    }

    fn rank(&self) -> (u8, f64) {
        let loud = if self.stopping {
            0.0
        } else {
            self.volume * self.falloff
        };
        (self.play.priority, loud)
    }

    fn stop(&mut self, frames: u32) {
        if !self.stopping || frames < self.level.total - self.level.gone {
            self.stopping = true;
            self.level.aim(0.0, frames);
        }
    }

    fn hear(&mut self, ears: &Listener) {
        let (falloff, sides) = heard(ears, self.play.place);
        self.falloff = falloff;
        for (line, to) in self.sides.iter_mut().zip(sides) {
            line.aim(to, SMOOTH);
        }
    }

    fn next(&mut self) -> [f64; 2] {
        if self.over() {
            return [0.0; 2];
        }
        let before =
            (0..self.samples.len()).rfind(|i| f64::from(u16::try_from(*i).unwrap()) <= self.at);
        let i = before.unwrap();
        let part = self.at - f64::from(u16::try_from(i).unwrap());
        let wrapped = if self.play.looped {
            self.samples[0]
        } else {
            0.0
        };
        let next = self.samples.get(i + 1).copied().unwrap_or(wrapped);
        let sample = self.samples[i] * (1.0 - part) + next * part;
        self.at += self.step;
        let long = f64::from(u16::try_from(self.samples.len()).unwrap());
        while self.play.looped && self.at >= long {
            self.at -= long;
        }
        let level = self.level.step();
        self.sides
            .each_mut()
            .map(|side| sample * level * side.step())
    }
}

struct Plain {
    ears: Listener,
    buses: Vec<Line>,
    voices: Vec<PlainVoice>,
    evicted: Vec<PlainVoice>,
    residue: [Line; 2],
    next: u64,
}

fn loud(level: f32) -> f64 {
    if level.is_finite() {
        f64::from(level).clamp(0.0, 8.0)
    } else {
        0.0
    }
}

fn count(secs: f32) -> u32 {
    let frames = (f64::from(secs.max(0.0)) * f64::from(RATE)).round();
    (0..=RATE).find(|n| f64::from(*n) >= frames).unwrap()
}

fn bounded(sum: f64) -> f64 {
    let over = sum.abs() - 0.8;
    if over <= 0.0 {
        sum
    } else {
        (1.0 - 0.04 / (0.2 + over)).copysign(sum)
    }
}

fn whole(place: &Place) -> bool {
    place
        .at
        .iter()
        .chain([&place.near, &place.far])
        .all(|v| v.is_finite())
}

impl Plain {
    fn play(&mut self, play: Play) -> Option<VoiceId> {
        let (samples, rate) = CLIPS.get(usize::try_from(play.sound.0).unwrap())?;
        self.buses.get(usize::try_from(play.bus.0).unwrap())?;
        if samples.is_empty() || play.place.is_some_and(|place| !whole(&place)) {
            return None;
        }
        let pitch = if play.pitch.is_finite() {
            f64::from(play.pitch).clamp(0.0625, 16.0)
        } else {
            0.0625
        };
        let (falloff, sides) = heard(&self.ears, play.place);
        let mut level = Line::still(0.0);
        level.aim(loud(play.volume), count(play.fade_in));
        let clean = |s: &f32| {
            if s.is_finite() {
                f64::from(s.clamp(-1.0, 1.0))
            } else {
                0.0
            }
        };
        let voice = PlainVoice {
            id: VoiceId(self.next),
            samples: samples.iter().map(clean).collect(),
            at: 0.0,
            step: f64::from((*rate).max(1_000)) / f64::from(RATE) * pitch,
            play,
            volume: loud(play.volume),
            falloff,
            stopping: false,
            level,
            sides: sides.map(Line::still),
            last: None,
        };
        if self.voices.len() >= MOST {
            let mut weakest = 0;
            for i in 1..self.voices.len() {
                if self.voices[i].rank() < self.voices[weakest].rank() {
                    weakest = i;
                }
            }
            if voice.rank() < self.voices[weakest].rank() {
                return None;
            }
            let mut out = self.voices.remove(weakest);
            if out.last.is_some() {
                if self.evicted.len() == MOST {
                    let last = self.evicted.remove(0).last.unwrap();
                    for (line, sample) in self.residue.iter_mut().zip(last) {
                        *line = Line::still(line.now() + sample);
                        line.aim(0.0, SMOOTH);
                    }
                }
                out.stop(SMOOTH);
                self.evicted.push(out);
            }
        }
        self.next += 1;
        self.voices.push(voice);
        Some(VoiceId(self.next - 1))
    }

    fn held(&mut self, id: VoiceId) -> Option<&mut PlainVoice> {
        self.voices.iter_mut().find(|voice| voice.id == id)
    }

    fn frame(&mut self) -> [f64; 2] {
        let buses: Vec<f64> = self.buses.iter_mut().map(Line::step).collect();
        let mut sum = self.residue.each_mut().map(Line::step);
        for voice in self.voices.iter_mut().chain(&mut self.evicted) {
            let bus = usize::try_from(voice.play.bus.0).unwrap();
            let level = if bus == 0 { 1.0 } else { buses[bus] };
            let out = voice.next().map(|s| s * level);
            voice.last = Some(out);
            sum = [sum[0] + out[0], sum[1] + out[1]];
        }
        sum.map(|s| bounded(s * buses[0]))
    }

    fn fill(&mut self, frames: usize) -> Vec<f64> {
        let out = (0..frames).flat_map(|_| self.frame()).collect();
        self.voices.retain(|voice| !voice.over());
        self.evicted.retain(|voice| !voice.over());
        out
    }
}

const LEVELS: [f32; 8] = [0.0, 0.1, 0.5, 0.5, 1.0, 3.0, 99.0, f32::NAN];
const FADES: [f32; 6] = [0.0, 0.001, 0.02, 0.05, -1.0, 0.004];

fn any_place(cases: &mut Cases) -> Place {
    let metres = [-3.0, -1.0, 0.0, 0.0, 1.0, 2.0, 4.0];
    let at = [(); 3].map(|()| cases.pick(&metres));
    let mut place = Place {
        at,
        near: cases.pick(&[-1.0, 0.0, 0.0, 1.0, 2.0, 3.0]),
        far: cases.pick(&[-1.0, 0.0, 1.0, 3.0, 5.0, 9.0]),
    };
    if cases.below(12) == 0 {
        let bad = cases.pick(&[f32::NAN, f32::INFINITY]);
        match cases.below(3) {
            0 => place.at[usize::from(cases.below(3))] = bad,
            1 => place.near = bad,
            _ => place.far = bad,
        }
    }
    place
}

fn any_play(cases: &mut Cases) -> Play {
    Play {
        bus: BusId(cases.below(4).into()),
        volume: cases.pick(&LEVELS),
        pitch: cases.pick(&[1.0, 1.0, 0.5, 2.0, 0.01, 40.0, f32::NAN]),
        fade_in: cases.pick(&FADES),
        looped: cases.below(3) > 0,
        priority: u8::try_from(cases.below(3)).unwrap(),
        place: (cases.below(3) > 0).then(|| any_place(cases)),
        ..Play::new(SoundId(cases.below(6).into()))
    }
}

struct Pair {
    real: Mixer,
    plain: Plain,
}

impl Pair {
    fn new() -> Self {
        let mut real = Mixer::new(RATE, MOST, Seed(198));
        for (samples, rate) in CLIPS {
            real.add_clip(samples, rate).unwrap();
        }
        let buses = [1.0, 0.6, 1.0];
        for level in [0.6, 1.0] {
            real.add_bus(level).unwrap();
        }
        let plain = Plain {
            ears: Listener::default(),
            buses: buses.map(|level: f32| Line::still(level.into())).into(),
            voices: Vec::new(),
            evicted: Vec::new(),
            residue: [Line::still(0.0); 2],
            next: 0,
        };
        Self { real, plain }
    }

    fn call(&mut self, cases: &mut Cases, name: &str) {
        let newest = self.plain.next + 1;
        let id = VoiceId(newest.saturating_sub(cases.below(8).into()));
        let (real, plain) = match cases.below(9) {
            0..=2 => {
                let play = any_play(cases);
                let started = (self.real.play(play), self.plain.play(play));
                assert_eq!(started.0, started.1, "{name}: {play:?}");
                return;
            }
            3..=5 => self.level(cases, id),
            6 => {
                let place = (cases.below(4) > 0).then(|| any_place(cases));
                let (good, ears) = (place.as_ref().is_none_or(whole), self.plain.ears);
                let moved = self.plain.held(id).filter(|_| good).map(|voice| {
                    voice.play.place = place;
                    voice.hear(&ears);
                });
                let real = match place {
                    Some(place) => self.real.set_place(id, place),
                    None => self.real.clear_place(id),
                };
                (real, moved.is_some())
            }
            _ => self.turn(cases),
        };
        assert_eq!(real, plain, "{name}");
    }

    fn level(&mut self, cases: &mut Cases, id: VoiceId) -> (bool, bool) {
        let (level, fade) = (cases.pick(&LEVELS), cases.pick(&FADES));
        let frames = count(fade).max(SMOOTH);
        match cases.below(3) {
            0 => {
                let held = self.plain.held(id).map(|voice| voice.stop(frames));
                (self.real.stop(id, fade), held.is_some())
            }
            1 => {
                let held = self.plain.held(id).filter(|voice| !voice.stopping);
                let moved = held.map(|voice| {
                    voice.volume = loud(level);
                    voice.level.aim(loud(level), frames);
                });
                (self.real.set_volume(id, level, fade), moved.is_some())
            }
            _ => {
                let bus = cases.below(4);
                let line = self.plain.buses.get_mut(usize::from(bus));
                let moved = line.map(|line| line.aim(loud(level), frames));
                let real = self.real.set_bus(BusId(bus.into()), level, fade);
                (real, moved.is_some())
            }
        }
    }

    fn turn(&mut self, cases: &mut Cases) -> (bool, bool) {
        let mut ends = [(); 6].map(|()| cases.pick(&[-2.0, 0.0, 0.0, 1.0, 3.0]));
        if cases.below(6) == 0 {
            ends[usize::from(cases.below(6))] = f32::NAN;
        }
        let [x, y, z, rest @ ..] = ends;
        let ears = Listener {
            at: [x, y, z],
            right: rest,
        };
        let good = ends.iter().all(|v| v.is_finite());
        if good {
            self.plain.ears = ears;
            self.plain.voices.iter_mut().for_each(|v| v.hear(&ears));
        }
        (self.real.set_listener(ears), good)
    }

    fn hear(&mut self, frames: usize, odd: bool, name: &str) {
        let mut out = vec![9.0; frames * 2 + usize::from(odd)];
        self.real.fill(&mut out);
        for (i, want) in self.plain.fill(frames).into_iter().enumerate() {
            let got = f64::from(out[i]);
            assert!(
                (got - want).abs() < SLACK,
                "{name}, sample {i}: {got}, not {want}"
            );
        }
        assert!(
            !odd || out.last() == Some(&0.0),
            "{name}: an odd last sample"
        );
        assert_eq!(self.real.voices(), self.plain.voices.len(), "{name}");
        for id in (0..=self.plain.next).map(VoiceId) {
            let plays = self.plain.held(id).is_some_and(|voice| !voice.stopping);
            assert_eq!(self.real.playing(id), plays, "{name}: {id:?}");
        }
    }
}

#[test]
fn the_mixer_is_the_plain_sum_of_its_voices_after_every_call() {
    let mut cases = Cases::new(198);
    for round in 0..60 {
        let mut pair = Pair::new();
        for call in 0..60 {
            let name = format!("round {round}, call {call}");
            pair.call(&mut cases, &name);
            let frames = cases.pick(&[0, 1, 5, 40, 90, 200]);
            pair.hear(frames, cases.below(4) == 0, &name);
        }
    }
}
