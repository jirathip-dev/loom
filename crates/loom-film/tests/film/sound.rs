use crate::film;
use crate::{RATE, SIZE, made, shot};
use loom_audio::{
    Contact, Layer, Mixer, Part, Play, Song, SoundId, Source, Touch, Touches, Wave, materials,
};
use loom_film::{Cue, Film};
use loom_streams::Seed;

const HZ: u32 = 48_000;

fn clip(samples: &[f32]) -> (Mixer, SoundId) {
    let mut mixer = Mixer::new(HZ, 64, Seed(1));
    let sound = mixer.add_clip(samples, HZ).unwrap();
    (mixer, sound)
}

fn starts(heard: &[f32]) -> Option<usize> {
    let loud = heard.iter().position(|sample| *sample != 0.0);
    loud.map(|at| at / 2)
}

fn looped(sound: SoundId) -> Play {
    Play {
        looped: true,
        ..Play::new(sound)
    }
}

#[test]
fn the_shapes_sound_the_same_each_time_as_long_as_the_picture_and_never_clip() {
    let heard = || {
        let mut mixer = film::mixer();
        let film = film::film(SIZE, 30, &mut mixer).unwrap();
        let heard = film.sound(&mixer);
        assert_eq!(heard, film.sound(&mixer), "the mixer is left as it was");
        (heard, film.frames())
    };
    let (first, frames) = heard();
    assert_eq!(first, heard().0);
    assert_eq!(first.len(), usize::try_from(frames * HZ / 30 * 2).unwrap());
    let most = first.iter().fold(0.0_f32, |most, one| most.max(one.abs()));
    assert!((0.1..1.0).contains(&most), "{most}");
}

#[test]
fn a_hundred_loud_sounds_at_once_do_not_clip() {
    let (mixer, sound) = clip(&[1.0; 480]);
    let mut film = made(&[("one", 0.5)]);
    film.cues = vec![Cue::sound(0.0, looped(sound)); 100];
    let heard = film.sound(&mixer);
    let most = heard.iter().fold(0.0_f32, |most, one| most.max(one.abs()));
    assert!((0.9..1.0).contains(&most), "{most}");
}

#[test]
fn the_sound_is_as_long_as_the_picture_at_any_rate() {
    for (rate, hz, frames, long) in [
        (24, 48_000, 25, 50_000),
        (24, 44_100, 25, 45_938),
        (7, 48_000, 1, 6_857),
        (60, 48_000, 90, 72_000),
    ] {
        let secs =
            f32::from(u8::try_from(frames).unwrap()) / f32::from(u8::try_from(rate).unwrap());
        let film = Film::new(SIZE, rate, vec![shot("one", secs)]).unwrap();
        assert_eq!(film.frames(), frames);
        let heard = film.sound(&Mixer::new(hz, 1, Seed(1)));
        assert_eq!(heard.len(), long * 2, "{frames} at {rate}, {hz} Hz");
        assert!(heard.iter().all(|sample| *sample == 0.0));
    }
}

#[test]
fn a_cue_is_heard_at_its_second_of_its_shot_or_of_the_film() {
    let (mixer, sound) = clip(&[0.5; 100]);
    let cue = |at| vec![Cue::sound(at, Play::new(sound))];
    let first = |shots: [Vec<Cue>; 2], own: Vec<Cue>| {
        let [mut one, mut two] = [shot("one", 1.0), shot("two", 1.0)];
        [one.cues, two.cues] = shots;
        let mut film = Film::new(SIZE, RATE, vec![one, two]).unwrap();
        film.cues = own;
        starts(&film.sound(&mixer))
    };
    let none = Vec::new;
    assert_eq!(first([cue(0.25), none()], none()), Some(12_000));
    assert_eq!(first([none(), cue(0.25)], none()), Some(60_000));
    assert_eq!(first([none(), cue(-0.25)], none()), Some(36_000));
    assert_eq!(first([none(), none()], cue(1.5)), Some(72_000));
    assert_eq!(first([cue(-0.5), none()], none()), Some(0));
    assert_eq!(first([none(), cue(1.0)], none()), None, "past the end");
}

#[test]
fn a_cue_stops_when_told_and_fades() {
    let (mixer, sound) = clip(&[0.5; 100]);
    let mut film = made(&[("one", 2.0)]);
    film.cues = vec![Cue {
        secs: Some(0.5),
        fade: 0.25,
        ..Cue::sound(0.5, looped(sound))
    }];
    let heard = film.sound(&mixer);
    let at = |frame: usize| heard[frame * 2];
    let full = at(47_999);
    assert!(full > 0.3);
    assert!((at(54_000) - full / 2.0).abs() < 0.01, "half way down");
    assert_eq!(at(60_000), 0.0);
}

#[test]
fn the_end_fades_to_nothing_however_short_the_film() {
    let (mixer, sound) = clip(&[0.5; 100]);
    for (ending, half) in [
        (0.5, 36_000),
        (9.0, 24_000),
        (f32::NAN, 47_760),
        (-1.0, 47_760),
    ] {
        let mut film = made(&[("one", 1.0)]);
        film.cues = vec![Cue::sound(0.0, looped(sound))];
        film.ending = ending;
        let heard = film.sound(&mixer);
        let at = |frame: usize| heard[frame * 2] / heard[0];
        assert!((at(half) - 0.5).abs() < 0.01, "{ending}: {}", at(half));
        assert_eq!(at(47_999), 0.0, "{ending}");
    }
}

#[test]
fn a_film_of_one_frame_fades_all_the_way() {
    let (mixer, sound) = clip(&[0.5; 100]);
    for rate in [120, 60, 24] {
        let secs = 1.0 / f32::from(u8::try_from(rate).unwrap());
        let mut film = Film::new(SIZE, rate, vec![shot("one", secs)]).unwrap();
        film.cues = vec![Cue::sound(0.0, looped(sound))];
        for ending in [0.0, 0.5] {
            film.ending = ending;
            let heard = film.sound(&mixer);
            assert_eq!(film.frames(), 1);
            assert!(heard[0] > 0.3, "{rate}, {ending}");
            assert_eq!(heard[heard.len() - 2..], [0.0; 2], "{rate}, {ending}");
            let falls = heard.windows(3).all(|three| three[2] <= three[0]);
            assert!(falls, "{rate}, {ending}");
        }
    }
}

#[test]
fn a_cue_is_rounded_to_a_sample_once() {
    let hz = 44_100;
    let mut mixer = Mixer::new(hz, 64, Seed(1));
    let sound = mixer.add_clip(&[0.5; 100], hz).unwrap();
    let secs = 1.0 / 24.0;
    let mut second = shot("two", 1.0);
    let cue = Cue::sound(secs, looped(sound));
    second.cues = vec![Cue {
        secs: Some(secs),
        fade: 0.0,
        ..cue
    }];
    let film = Film::new(SIZE, 24, vec![shot("one", 1.0 / 24.0), second]).unwrap();
    let heard = film.sound(&mixer);
    assert_eq!(starts(&heard), Some(3_675), "two frames in");
    let full = heard[3_675 * 2];
    let fades = heard.chunks(2).skip(3_675).position(|two| two[0] < full);
    assert_eq!(
        fades,
        Some(5_513 + 1 - 3_675),
        "told to stop three frames in"
    );
}

#[test]
fn a_song_strikes_on_its_ticks_until_it_is_told_to_stop() {
    let mut mixer = Mixer::new(HZ, 64, Seed(1));
    let mut layer = Layer::new(Source::tone(Wave::Sine, 440.0));
    (layer.envelope.attack, layer.envelope.decay) = (0.0, 0.05);
    let part = Part {
        layers: vec![layer],
        volume: 0.5,
        notes: "A4 A4 A4 A4",
    };
    let song = Song::new(&mut mixer, 5, [part]);
    let struck = |secs| {
        let mut film = made(&[("one", 1.0)]);
        film.ending = 0.0;
        film.cues = vec![Cue {
            secs,
            ..Cue::song(0.1, song.clone(), 25)
        }];
        let heard = film.sound(&mixer);
        let loud = |tenth: &[f32]| tenth.iter().any(|sample| sample.abs() > 0.1);
        heard.chunks(9_600).map(loud).collect::<Vec<_>>()
    };
    let [on, off] = [true, false];
    assert_eq!(struck(None), [off, on, off, on, off, on, off, on, off, off]);
    let short = [off, on, off, on, off, off, off, off, off, off];
    assert_eq!(struck(Some(0.4)), short);
}

#[test]
fn a_song_strikes_no_note_at_the_second_it_is_told_to_stop() {
    let hz = 44_100;
    let mut mixer = Mixer::new(hz, 64, Seed(1));
    let part = Part {
        layers: vec![Layer::new(Source::tone(Wave::Sine, 440.0))],
        volume: 0.5,
        notes: ". A4",
    };
    let song = Song::new(&mut mixer, 41, [part]);
    let first = |secs| {
        let mut film = made(&[("one", 1.0)]);
        let cue = Cue::song(0.0, song.clone(), 328);
        film.cues = vec![Cue { secs, ..cue }];
        starts(&film.sound(&mixer))
    };
    assert_eq!(first(Some(0.125)), None);
    let after = first(Some(0.126)).unwrap();
    assert!((5_513..5_520).contains(&after), "{after}");
}

#[test]
fn touches_sound_the_same_in_a_film_as_live() {
    let ready = || {
        let mut mixer = Mixer::new(HZ, 64, Seed(297));
        let mut touches = Touches::new(Seed(297));
        let ids = [materials::WOOD, materials::WATER, materials::LEAF]
            .map(|one| touches.add(&mut mixer, &one).unwrap());
        (mixer, touches, ids)
    };
    let (mut mixer, mut touches, [wood, water, leaf]) = ready();
    let due = |tick: u8| {
        let place = [f32::from(tick) * 0.1 - 3.0, 0.0, 1.0];
        let mut now = vec![Touch::new(
            Contact::Brushed,
            [wood, leaf],
            place,
            [1.0, 5.0],
        )];
        if tick.is_multiple_of(20) {
            now.push(Touch::knock([wood, water], place, [2.0, 1.0]));
        }
        now.resize(
            usize::from(tick % 7),
            Touch::knock([wood; 2], place, [1.0, 0.01]),
        );
        now
    };
    let mut live = Vec::new();
    for tick in 0..60 {
        for play in touches.heard(1.0 / 60.0, &due(tick)) {
            mixer.play(play).unwrap();
        }
        let mut more = vec![0.0; 1_600];
        mixer.fill(&mut more);
        live.append(&mut more);
    }
    let (mixer, mut touches, _) = ready();
    let mut film = made(&[("one", 1.0)]);
    film.ending = 0.0;
    for tick in 0..60 {
        let plays = touches.heard(1.0 / 60.0, &due(tick));
        let at = f64::from(tick) / 60.0;
        film.cues
            .extend(plays.into_iter().map(|play| Cue::sound(at, play)));
    }
    let filmed = film.sound(&mixer);
    assert_eq!(filmed.len(), live.len());
    let ending = live.len() - 960;
    assert!(live.iter().any(|sample| sample.abs() > 0.1));
    let apart = filmed
        .iter()
        .zip(&live)
        .position(|(one, other)| one.to_bits() != other.to_bits());
    assert!(apart.is_none_or(|at| at >= ending), "{apart:?} of {ending}");
}
