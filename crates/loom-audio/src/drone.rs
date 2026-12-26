use crate::level::volume;
use crate::{BusId, Mixer, Place, Play, SoundId, VoiceId};

/// A sound that goes on for as long as there is a reason to, and fades in and out as that comes and goes.
#[derive(Clone, Copy, Debug)]
pub struct Drone {
    fade: f32,
    now: Option<Now>,
}

#[derive(Clone, Copy, Debug)]
struct Now {
    voice: VoiceId,
    source: (SoundId, BusId),
    volume: f32,
    place: Option<Place>,
}

impl Drone {
    /// A silent drone that takes `fade` seconds to come and go, and half as long to change its volume.
    #[must_use]
    pub const fn new(fade: f32) -> Self {
        Self { fade, now: None }
    }

    /// Lets it sound as `play` says from now on, looped, or fade away for `None`; another sound or bus fades in as the one before fades out.
    pub fn sound(&mut self, mixer: &mut Mixer, play: Option<Play>) {
        let Some(play) = play else {
            self.leave(mixer);
            return;
        };
        let source = (play.sound, play.bus);
        let (volume, place) = (volume(play.volume), play.place);
        let same = |now: &&mut Now| now.source == source && mixer.playing(now.voice);
        if let Some(now) = self.now.as_mut().filter(same) {
            if (now.volume - volume).abs() > 0.0 {
                mixer.set_volume(now.voice, volume, self.fade * 0.5);
                now.volume = volume;
            }
            if now.place != place {
                let moved = match place {
                    Some(place) => mixer.set_place(now.voice, place),
                    None => mixer.clear_place(now.voice),
                };
                if moved {
                    now.place = place;
                }
            }
            return;
        }
        self.leave(mixer);
        let voice = mixer.play(Play {
            fade_in: self.fade,
            looped: true,
            ..play
        });
        self.now = voice.map(|voice| Now {
            voice,
            source,
            volume,
            place,
        });
    }

    fn leave(&mut self, mixer: &mut Mixer) {
        if let Some(now) = self.now.take() {
            mixer.stop(now.voice, self.fade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layer, Place, Recipe, Source, Wave};
    use loom_streams::Seed;

    const SECOND: usize = 8_000 * 2;
    const NEAR: Place = Place {
        at: [0.0; 3],
        near: 1.0,
        far: 10.0,
    };

    fn part(mixer: &mut Mixer, heard: &mut Vec<f32>) {
        let mut more = vec![0.0; SECOND * 2 / 5];
        mixer.fill(&mut more);
        heard.append(&mut more);
    }

    fn loudest(mixer: &mut Mixer, seconds: usize) -> f32 {
        let mut heard = vec![0.0; SECOND * seconds];
        mixer.fill(&mut heard);
        let last = heard.get(SECOND * (seconds - 1)..).unwrap_or_default();
        last.iter().fold(0.0, |most, one| one.abs().max(most))
    }

    #[test]
    fn a_drone_fades_as_long_as_it_says_and_half_as_long_to_a_new_volume() {
        let layers = vec![Layer::new(Source::tone(Wave::Sine, 200.0))];
        let recipe = Recipe { layers };
        let [mut droned, mut played] = [(); 2].map(|()| Mixer::new(8_000, 8, Seed(7)));
        let sounds = [&mut droned, &mut played].map(|mixer| mixer.add_recipe(&recipe));
        let [Some(sound), Some(_)] = sounds else {
            unreachable!("there is room for one in each");
        };
        let mut drone = Drone::new(0.5);
        let loud = Play::new(sound);
        let volume = 0.2;
        drone.sound(&mut droned, Some(loud));
        let voice = played.play(Play {
            fade_in: 0.5,
            looped: true,
            ..loud
        });
        let mut heard = [&mut droned, &mut played].map(|mixer| (mixer, Vec::new()));
        for (mixer, heard) in &mut heard {
            part(mixer, heard);
        }
        let [(droned, _), (played, _)] = &mut heard;
        drone.sound(droned, Some(Play { volume, ..loud }));
        assert!(voice.is_some_and(|voice| played.set_volume(voice, volume, 0.25)));
        for (mixer, heard) in &mut heard {
            part(mixer, heard);
        }
        let [(_, droned), (_, played)] = heard;
        assert!(droned.iter().any(|sample| sample.abs() > 0.1));
        assert_eq!(droned, played);
    }

    #[test]
    fn a_drone_is_one_voice_that_comes_and_changes_and_goes() {
        let mut mixer = Mixer::new(8_000, 8, Seed(7));
        let layers = vec![Layer::new(Source::tone(Wave::Sine, 200.0))];
        let Some(sound) = mixer.add_recipe(&Recipe { layers }) else {
            unreachable!("there is room for one");
        };
        let mut drone = Drone::new(0.5);
        drone.sound(&mut mixer, None);
        assert_eq!(mixer.voices(), 0);
        let near = Play {
            volume: 0.5,
            place: Some(NEAR),
            ..Play::new(sound)
        };
        drone.sound(&mut mixer, Some(near));
        let loud = loudest(&mut mixer, 2);
        assert!(loud > 0.1, "{loud}");
        let place = near.place.map(|place| Place {
            at: [8.0, 0.0, 0.0],
            ..place
        });
        drone.sound(&mut mixer, Some(Play { place, ..near }));
        let far = loudest(&mut mixer, 2);
        assert!(far < loud * 0.5, "{far} from far off, {loud} close by");
        let volume = 0.1;
        drone.sound(&mut mixer, Some(Play { volume, ..near }));
        assert!(loudest(&mut mixer, 2) < loud * 0.5);
        assert_eq!(mixer.voices(), 1, "it is still the same voice");
        drone.sound(&mut mixer, None);
        loudest(&mut mixer, 1);
        assert_eq!(mixer.voices(), 0);
        drone.sound(&mut mixer, Some(near));
        assert_eq!(mixer.voices(), 1, "it comes back");
    }

    #[test]
    fn asking_for_the_same_every_frame_leaves_a_fade_alone() {
        let layers = vec![Layer::new(Source::tone(Wave::Sine, 200.0))];
        let heard = |every_frame: bool| {
            let mut mixer = Mixer::new(8_000, 8, Seed(7));
            let sound = mixer.add_recipe(&Recipe {
                layers: layers.clone(),
            });
            let mut drone = Drone::new(0.5);
            let mut heard = Vec::new();
            for volume in [1.0, 0.2, f32::NAN] {
                let play = sound.map(|sound| Play {
                    volume,
                    place: Some(NEAR),
                    ..Play::new(sound)
                });
                for frame in 0..60 {
                    if every_frame || frame == 0 {
                        drone.sound(&mut mixer, play);
                    }
                    let mut more = [0.0; SECOND / 100];
                    mixer.fill(&mut more);
                    heard.extend(more);
                }
            }
            heard
        };
        let once = heard(false);
        assert!(once.iter().any(|sample| sample.abs() > 0.5));
        assert_eq!(heard(true), once);
    }

    #[test]
    fn a_zero_of_either_sign_is_the_same_silence() {
        let mut mixer = Mixer::new(8_000, 8, Seed(7));
        let play = Play::new(mixer.add_clip(&[1.0], 8_000).unwrap());
        let mut drone = Drone::new(0.5);
        drone.sound(&mut mixer, Some(play));
        assert!(loudest(&mut mixer, 1) > 0.5);
        for volume in [0.0, -0.0].into_iter().cycle().take(25) {
            drone.sound(&mut mixer, Some(Play { volume, ..play }));
            mixer.fill(&mut [0.0; SECOND / 100]);
        }
        let mut heard = [1.0; 2];
        mixer.fill(&mut heard);
        assert!(heard.iter().all(|sample| sample.abs() <= 0.0), "{heard:?}");
    }

    #[test]
    fn another_sound_or_bus_fades_in_as_the_one_before_fades_out() {
        let [mut droned, mut played] = [(); 2].map(|()| Mixer::new(8_000, 8, Seed(7)));
        let mut requests = Vec::new();
        for mixer in [&mut droned, &mut played] {
            let bus = mixer.add_bus(0.5).unwrap();
            let [low, high] = [200.0, 300.0].map(|hz| {
                let layers = vec![Layer::new(Source::tone(Wave::Sine, hz))];
                mixer.add_recipe(&Recipe { layers }).unwrap()
            });
            let high = Play::new(high);
            requests = vec![Play::new(low), high, Play { bus, ..high }];
        }
        let mut drone = Drone::new(0.5);
        let mut before = None;
        for play in requests {
            if let Some(voice) = before {
                assert!(played.stop(voice, 0.5));
            }
            before = played.play(Play {
                fade_in: 0.5,
                looped: true,
                ..play
            });
            for frame in 0..60 {
                drone.sound(&mut droned, Some(play));
                let [mut heard, mut wanted] = [[0.0; SECOND / 100]; 2];
                droned.fill(&mut heard);
                played.fill(&mut wanted);
                assert_eq!(heard, wanted, "{play:?} at frame {frame}");
            }
            assert_eq!(droned.voices(), 1, "the one before is gone");
        }
    }

    #[test]
    fn another_sound_takes_the_place_of_the_one_before_in_a_full_mixer() {
        let mut mixer = Mixer::new(8_000, 1, Seed(7));
        let [low, high] = [0.2, 0.6].map(|level| mixer.add_clip(&[level], 8_000).unwrap());
        let mut drone = Drone::new(0.1);
        for (sound, wanted) in [(low, 0.2), (high, 0.6), (low, 0.2)] {
            drone.sound(&mut mixer, Some(Play::new(sound)));
            let loud = loudest(&mut mixer, 2);
            let centred = wanted * std::f32::consts::FRAC_1_SQRT_2;
            assert!((loud - centred).abs() < 1e-3, "{loud}, not {centred}");
        }
    }

    #[test]
    fn a_drone_without_a_place_any_more_is_heard_everywhere() {
        let mut mixer = Mixer::new(8_000, 8, Seed(7));
        let layers = vec![Layer::new(Source::tone(Wave::Sine, 200.0))];
        let Some(sound) = mixer.add_recipe(&Recipe { layers }) else {
            unreachable!("there is room for one");
        };
        let at = |x| {
            Some(Place {
                at: [x, 0.0, 0.0],
                ..NEAR
            })
        };
        let mut drone = Drone::new(0.1);
        let mut ask = |place| {
            let play = Play::new(sound);
            drone.sound(&mut mixer, Some(Play { place, ..play }));
            loudest(&mut mixer, 2)
        };
        let everywhere = ask(None);
        assert!(everywhere > 0.5, "{everywhere}");
        assert!(ask(at(20.0)) <= 0.0, "it is out of hearing");
        assert!((ask(None) - everywhere).abs() < 1e-3, "it is back");
        assert!(ask(at(20.0)) <= 0.0);
        assert!(ask(at(f32::NAN)) <= 0.0, "a broken place moves nothing");
        assert!(ask(at(0.0)) > 0.5);
        assert_eq!(mixer.voices(), 1, "it is still the same voice");
    }
}
