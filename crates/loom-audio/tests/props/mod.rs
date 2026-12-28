use loom_audio::{
    BusId, Envelope, Filter, Layer, Listener, Mixer, Pass, Place, Play, Recipe, SoundId, Source,
    Sway, VoiceId, Wave,
};
use loom_streams::Seed;
use proptest::collection::vec;
use proptest::prelude::*;

const MOST: usize = 3;

#[derive(Clone, Debug)]
enum Call {
    Play(Play),
    Stop(usize, f32),
    Volume(usize, f32, f32),
    Bus(u32, f32, f32),
    Place(usize, Option<Place>),
    Listen(Listener),
    Fill(usize),
}

fn seconds() -> impl Strategy<Value = f32> {
    prop_oneof![Just(0.0), 0.0..0.02_f32, any::<f32>()]
}

fn number() -> impl Strategy<Value = f32> {
    prop_oneof![3 => -4.0..12.0_f32, 1 => proptest::num::f32::ANY]
}

fn pitch() -> impl Strategy<Value = f32> {
    prop_oneof![3 => 20.0..4_000.0_f32, 1 => proptest::num::f32::ANY]
}

fn place() -> impl Strategy<Value = Place> {
    let at = [number(), number(), number()];
    (at, number(), number()).prop_map(|(at, near, far)| Place { at, near, far })
}

fn play() -> impl Strategy<Value = Play> {
    let how = (number(), number(), number(), seconds());
    let seed = proptest::option::of(any::<u64>().prop_map(Seed));
    let kind = (any::<bool>(), 0..3_u8, proptest::option::of(place()), seed);
    (0..4_u32, 0..3_u32, how, kind).prop_map(
        |(sound, bus, (volume, pitch, length, fade_in), (looped, priority, place, seed))| Play {
            sound: SoundId(sound),
            bus: BusId(bus),
            volume,
            pitch,
            length,
            fade_in,
            looped,
            priority,
            place,
            seed,
        },
    )
}

fn call() -> impl Strategy<Value = Call> {
    let ears = (
        [number(), number(), number()],
        [number(), number(), number()],
    );
    prop_oneof![
        4 => play().prop_map(Call::Play),
        2 => (0..12_usize, seconds()).prop_map(|(v, fade)| Call::Stop(v, fade)),
        1 => (0..12_usize, number(), seconds()).prop_map(|(v, to, fade)| Call::Volume(v, to, fade)),
        1 => (0..3_u32, number(), seconds()).prop_map(|(bus, to, fade)| Call::Bus(bus, to, fade)),
        1 => (0..12_usize, proptest::option::of(place())).prop_map(|(v, place)| Call::Place(v, place)),
        1 => ears.prop_map(|(at, right)| Call::Listen(Listener { at, right })),
        4 => (0..200_usize).prop_map(Call::Fill),
    ]
}

fn layer() -> impl Strategy<Value = Layer> {
    let wave = prop_oneof![Just(Wave::Sine), Just(Wave::Triangle), Just(Wave::Saw)];
    let tone = (wave, pitch(), pitch(), seconds());
    let source = prop_oneof![
        Just(Source::Noise),
        pitch().prop_map(|per_second| Source::Crackle { per_second }),
        tone.prop_map(|(wave, hz, to_hz, glide)| Source::Tone {
            wave,
            hz,
            to_hz,
            glide
        }),
    ];
    let pass = prop_oneof![
        Just(Pass::All),
        Just(Pass::Low),
        Just(Pass::Band),
        Just(Pass::High)
    ];
    let filter = (pass, pitch(), number()).prop_map(|(pass, hz, q)| Filter { pass, hz, q });
    let sway = [number(), number(), number()];
    let sway = sway.prop_map(|[hz, level, cutoff]| Sway { hz, level, cutoff });
    let envelope = [seconds(), seconds(), seconds(), seconds()];
    let envelope = envelope.prop_map(|[delay, attack, hold, decay]| Envelope {
        delay,
        attack,
        hold,
        decay,
    });
    (source, number(), envelope, filter, sway).prop_map(
        |(source, level, envelope, filter, sway)| Layer {
            source,
            level,
            envelope,
            filter,
            sway,
        },
    )
}

#[derive(Clone, Debug)]
struct Sounds {
    rate: u32,
    clip: (Vec<f32>, u32),
    layers: Vec<Layer>,
    bus: f32,
}

fn sounds() -> impl Strategy<Value = Sounds> {
    let clip = (vec(number(), 1..60), prop_oneof![Just(8_000), any::<u32>()]);
    let rate = prop_oneof![Just(8_000), any::<u32>()];
    (rate, clip, vec(layer(), 1..4), number()).prop_map(|(rate, clip, layers, bus)| Sounds {
        rate,
        clip,
        layers,
        bus,
    })
}

struct Desk {
    mixer: Mixer,
    started: Vec<VoiceId>,
    ended: Vec<VoiceId>,
}

impl Desk {
    fn new(sounds: &Sounds) -> Self {
        let mut mixer = Mixer::new(sounds.rate, MOST, Seed(195));
        let (clip, rate) = &sounds.clip;
        mixer.add_clip(clip, *rate).unwrap();
        for layers in [sounds.layers.clone(), vec![Layer::new(Source::Noise)]] {
            mixer.add_recipe(&Recipe { layers }).unwrap();
        }
        mixer.add_bus(sounds.bus).unwrap();
        Self {
            mixer,
            started: Vec::new(),
            ended: Vec::new(),
        }
    }

    fn voice(&self, pick: usize) -> VoiceId {
        let voice = self.started.get(pick).copied();
        voice.unwrap_or(VoiceId(u64::MAX))
    }

    fn call(&mut self, call: &Call, block: usize) -> Vec<f32> {
        match *call {
            Call::Play(play) => {
                let voice = self.mixer.play(play);
                assert!(voice.is_none_or(|new| self.started.iter().all(|&old| old < new)));
                self.started.extend(voice);
            }
            Call::Stop(pick, fade) => {
                let voice = self.voice(pick);
                let _: bool = self.mixer.stop(voice, fade);
                assert!(!self.mixer.playing(voice));
            }
            Call::Volume(pick, to, fade) => {
                let voice = self.voice(pick);
                let playing = self.mixer.playing(voice);
                assert_eq!(self.mixer.set_volume(voice, to, fade), playing);
            }
            Call::Bus(bus, to, fade) => {
                assert_eq!(self.mixer.set_bus(BusId(bus), to, fade), bus < 2);
            }
            Call::Place(pick, place) => {
                let voice = self.voice(pick);
                let _: bool = match place {
                    Some(place) => self.mixer.set_place(voice, place),
                    None => self.mixer.clear_place(voice),
                };
            }
            Call::Listen(listener) => {
                let _: bool = self.mixer.set_listener(listener);
            }
            Call::Fill(frames) => {
                let mut out = vec![9.0; frames * 2];
                for block in out.chunks_mut(block * 2) {
                    self.mixer.fill(block);
                }
                return out;
            }
        }
        Vec::new()
    }

    fn check(&mut self) {
        assert!(self.mixer.voices() <= MOST);
        assert!(self.ended.iter().all(|&voice| !self.mixer.playing(voice)));
        let over = |voice: &VoiceId| !self.mixer.playing(*voice);
        self.ended = self.started.iter().copied().filter(over).collect();
    }
}

proptest! {
    #[test]
    fn prop_any_calls_keep_the_mixer_in_range_and_no_ended_voice_returns(
        sounds in sounds(),
        calls in vec(call(), 0..40),
    ) {
        let mut desk = Desk::new(&sounds);
        for call in &calls {
            let out = desk.call(call, 200);
            prop_assert!(out.iter().all(|s| (-1.0..=1.0).contains(s)), "{:?}", call);
            desk.check();
        }
    }

    #[test]
    fn prop_the_same_calls_give_the_same_samples_however_they_are_pulled(
        sounds in sounds(),
        calls in vec(call(), 0..40),
        block in 1..90_usize,
    ) {
        let (mut whole, mut split) = (Desk::new(&sounds), Desk::new(&sounds));
        for call in &calls {
            let bits = |out: Vec<f32>| out.into_iter().map(f32::to_bits).collect::<Vec<_>>();
            prop_assert_eq!(bits(whole.call(call, 200)), bits(split.call(call, block)));
            prop_assert_eq!(&whole.started, &split.started);
        }
    }
}
