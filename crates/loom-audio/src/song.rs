use crate::mixer::PITCHES;
use crate::{BusId, Layer, Mixer, Place, Play, Recipe, SoundId};

/// One instrument and all it plays, a word for each step: `.` rests, and `F3+A3` strikes both.
#[derive(Clone, Debug)]
pub struct Part<'a> {
    /// The sound of its A4, 440 Hz.
    pub layers: Vec<Layer>,
    pub volume: f32,
    pub notes: &'a str,
}

#[derive(Clone, Debug)]
struct Line {
    sound: SoundId,
    volume: f32,
    steps: Vec<Vec<f32>>,
}

/// A tune whose instruments are ready. A part that is over begins again until the longest is.
#[derive(Clone, Debug)]
pub struct Song {
    step: u32,
    lines: Vec<Line>,
    long: usize,
}

fn pitch(note: &str) -> Option<f32> {
    let mut letters = note.chars();
    let tone = match letters.next()? {
        'C' => 0.0,
        'D' => 2.0,
        'E' => 4.0,
        'F' => 5.0,
        'G' => 7.0,
        'A' => 9.0,
        'B' => 11.0,
        _ => return None,
    };
    let rest = letters.as_str();
    let (off, octave) = match rest.strip_prefix('b') {
        Some(octave) => (-1.0, octave),
        None => rest
            .strip_prefix('#')
            .map_or((0.0, rest), |rest| (1.0, rest)),
    };
    let octave = f32::from(octave.parse::<u8>().ok()?);
    let share = ((tone + off - 9.0) / 12.0 + octave - 4.0).exp2();
    PITCHES.contains(&share).then_some(share)
}

/// The pitches a word strikes, as shares of A4: none for a rest, `None` for a word that names no note from A0 to A8.
#[must_use]
pub fn chord(word: &str) -> Option<Vec<f32>> {
    if word == "." {
        return Some(Vec::new());
    }
    word.split('+').map(pitch).collect()
}

fn touch(tick: u32, note: u32) -> f32 {
    let mut bits = tick.wrapping_mul(0x931e_8875) ^ note.wrapping_mul(0x9e37_79b9);
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x85eb_ca6b);
    bits = (bits ^ (bits >> 13)).wrapping_mul(0xc2b2_ae35);
    bits ^= bits >> 16;
    f32::from(u16::try_from(bits & 0xffff).unwrap_or(0)) / 65535.0
}

impl Song {
    /// Gives the mixer the sound of each part. A step takes `step` ticks; a word `chord` cannot read is left out.
    pub fn new<'a>(
        mixer: &mut Mixer,
        step: u16,
        parts: impl IntoIterator<Item = Part<'a>>,
    ) -> Self {
        let line = |part: Part| {
            let layers = part.layers;
            Some(Line {
                sound: mixer.add_recipe(&Recipe { layers })?,
                volume: part.volume,
                steps: part.notes.split_whitespace().filter_map(chord).collect(),
            })
        };
        let lines: Vec<_> = parts.into_iter().filter_map(line).collect();
        let long = lines.iter().map(|line| line.steps.len()).max().unwrap_or(0);
        Self {
            step: u32::from(step.max(1)),
            lines,
            long,
        }
    }

    /// Strikes what is due at `tick`, each note a little softer or louder than the next. Gives whether there is more to come.
    pub fn strike(
        &self,
        tick: u32,
        mixer: &mut Mixer,
        (bus, place, priority): (BusId, Option<Place>, u8),
    ) -> bool {
        let step = usize::try_from(tick / self.step).unwrap_or(usize::MAX);
        if step >= self.long {
            return false;
        }
        if !tick.is_multiple_of(self.step) {
            return true;
        }
        for line in &self.lines {
            let at = step.checked_rem(line.steps.len());
            let due = at.and_then(|at| line.steps.get(at));
            for (n, pitch) in (0..).zip(due.into_iter().flatten()) {
                mixer.play(Play {
                    bus,
                    volume: line.volume * (0.85 + 0.15 * touch(tick, n)),
                    pitch: *pitch,
                    priority,
                    place,
                    ..Play::new(line.sound)
                });
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;
    use crate::Wave;
    use loom_streams::Seed;

    #[test]
    fn notes_have_their_pitch() {
        let near = |note, hz: f32| pitch(note).is_some_and(|p| (p * 440.0 - hz).abs() < 0.05);
        assert!(near("A4", 440.0) && near("C4", 261.63) && near("Bb3", 233.08));
        assert!(near("F#5", 739.99));
        let scale = [32.703, 36.708, 41.203, 43.654, 48.999, 55.0, 61.735];
        let notes = ["C1", "D1", "E1", "F1", "G1", "A1", "B1"];
        assert!(
            notes
                .into_iter()
                .zip(scale)
                .all(|(note, hz)| near(note, hz))
        );
        assert_eq!(pitch("H4"), None);
        assert_eq!(pitch("C"), None);
        assert_eq!(pitch("C9"), None);
        assert_eq!(chord("."), Some(vec![]));
        assert_eq!(chord("A4+A5"), Some(vec![1.0, 2.0]));
        assert_eq!(chord("A4+x"), None);
    }

    #[test]
    fn a_note_the_mixer_cannot_play_at_its_pitch_is_none() {
        assert_eq!(["A0", "A8"].map(pitch), [Some(0.0625), Some(16.0)]);
        for word in [
            "C0", "E0", "Ab0", "G#0", "A#8", "Bb8", "B8", "C255", "A4+E0",
        ] {
            assert_eq!(chord(word), None, "{word}");
        }
        let layers = vec![Layer::new(Source::tone(Wave::Sine, 440.0))];
        let heard = |word: &str| {
            let mut mixer = Mixer::new(48_000, 1, Seed(7));
            let sound = mixer.add_recipe(&Recipe {
                layers: layers.clone(),
            });
            let pitch = pitch(word).unwrap_or(0.0);
            let voice = sound.and_then(|sound| {
                mixer.play(Play {
                    pitch,
                    ..Play::new(sound)
                })
            });
            assert!(voice.is_some(), "{word}");
            let mut heard = vec![0.0; 4096];
            mixer.fill(&mut heard);
            heard
        };
        assert_ne!(heard("A0"), heard("A#0"), "the lowest two are two notes");
        assert_ne!(heard("A8"), heard("Ab8"), "and so are the highest");
    }

    #[test]
    fn a_short_part_begins_again_until_the_longest_is_over() {
        let mut mixer = Mixer::new(48_000, 32, Seed(7));
        let part = |notes| Part {
            layers: vec![Layer::new(Source::tone(Wave::Sine, 440.0))],
            volume: 0.2,
            notes,
        };
        let song = Song::new(
            &mut mixer,
            3,
            [part("A4 . A4+C5 ."), part(""), part("E4 .")],
        );
        let place = (BusId::MASTER, None, 1);
        let mut struck = Vec::new();
        for tick in 0.. {
            let before = mixer.voices();
            if !song.strike(tick, &mut mixer, place) {
                assert_eq!(tick, 12);
                break;
            }
            struck.push(mixer.voices() - before);
        }
        assert_eq!(struck, [2, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_song_without_a_note_is_over_at_once() {
        let mut mixer = Mixer::new(48_000, 4, Seed(7));
        let song = Song::new(&mut mixer, 0, []);
        assert!(!song.strike(0, &mut mixer, (BusId::MASTER, None, 0)));
    }

    #[test]
    fn a_struck_note_is_the_same_as_one_played_by_hand() {
        let place = Some(Place {
            at: [3.0, 0.0, 1.0],
            near: 1.0,
            far: 10.0,
        });
        let layers = vec![Layer::new(Source::tone(Wave::Sine, 440.0))];
        let ready = || {
            let mut mixer = Mixer::new(48_000, 1, Seed(7));
            let bus = mixer.add_bus(0.5);
            (mixer, bus.unwrap_or(BusId::MASTER))
        };
        let (mut struck, bus) = ready();
        let part = Part {
            layers: layers.clone(),
            volume: 0.6,
            notes: ". C5",
        };
        let song = Song::new(&mut struck, 2, [part]);
        assert!(song.strike(2, &mut struck, (bus, place, 3)));
        let (mut played, bus) = ready();
        let Some(sound) = played.add_recipe(&Recipe { layers }) else {
            unreachable!("there is room for one");
        };
        let by_hand = Play {
            bus,
            volume: 0.6 * (0.85 + 0.15 * touch(2, 0)),
            pitch: pitch("C5").unwrap_or(0.0),
            place,
            priority: 3,
            ..Play::new(sound)
        };
        assert!(played.play(by_hand).is_some());
        let [one, other] = [&mut struck, &mut played].map(|mixer| {
            let mut heard = vec![0.0; 4096];
            mixer.fill(&mut heard);
            heard
        });
        assert!(one.iter().any(|sample| sample.abs() > 0.05));
        assert_eq!(one, other);
        let weaker = Play {
            priority: 2,
            ..by_hand
        };
        assert_eq!(struck.play(weaker), None, "the note matters more");
    }

    #[test]
    fn each_note_has_a_touch_of_its_own() {
        let known = [(0, 0), (0, 1), (1, 0), (6, 2), (960, 1), (4_000_000_000, 7)];
        let shares = [0_u16, 12_046, 47_488, 57_655, 58_970, 35_730];
        assert_eq!(
            known.map(|(tick, note)| touch(tick, note)),
            shares.map(|share| f32::from(share) / 65535.0)
        );
        let all: Vec<_> = (0..200).map(|tick| touch(tick, tick % 3)).collect();
        assert!(all.iter().all(|one| (0.0..=1.0).contains(one)));
        assert!(all.iter().any(|one| *one < 0.1) && all.iter().any(|one| *one > 0.9));
    }
}
