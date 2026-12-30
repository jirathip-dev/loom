use crate::pull;
use loom_audio::{Drone, Mixer, Output, Place, Play, Recipe, Wave, rows};
use loom_streams::Seed;
use proptest::collection::vec;
use proptest::prelude::*;

const RATE: u32 = 8_000;
const FADE: f32 = 0.02;
const FADED: usize = 200;

type Asked = Option<(usize, f32, Option<f32>)>;

fn asked() -> impl Strategy<Value = Asked> {
    let place = proptest::option::of(-12.0..12.0_f32);
    proptest::option::weighted(0.8, (0..2_usize, 0.0..1.0_f32, place))
}

fn hums(rate: u32) -> (Mixer, [Play; 2]) {
    let mut mixer = Mixer::new(rate, 8, Seed(278));
    let plays = [180.0, 330.0].map(|hz| {
        let rows = [rows::slide(Wave::Sine, [hz, hz], 0.5, [0.0, 0.0, 0.1, 0.1])];
        let layers = rows::layers(&rows);
        Play::new(mixer.add_recipe(&Recipe { layers }).unwrap())
    });
    (mixer, plays)
}

fn play(plays: [Play; 2], asked: Asked) -> Option<Play> {
    asked.map(|(sound, volume, side)| Play {
        volume,
        place: side.map(|x| Place {
            at: [x, 0.0, 0.0],
            near: 1.0,
            far: 10.0,
        }),
        ..plays[sound]
    })
}

proptest! {
    #[test]
    fn prop_a_drone_asked_for_each_frame_is_one_voice_and_sounds_as_one_asked_for_once(
        parts in vec((asked(), 1..6_usize), 1..12),
    ) {
        let [(mut often, plays), (mut once, _)] = [(); 2].map(|()| hums(RATE));
        let mut drones = [Drone::new(FADE); 2];
        for (asked, frames) in &parts {
            let wish = play(plays, *asked);
            drones[1].sound(&mut once, wish);
            for _ in 0..*frames {
                drones[0].sound(&mut often, wish);
                let heard = pull(&mut often, 40);
                prop_assert_eq!(&heard, &pull(&mut once, 40));
                prop_assert!(heard.iter().all(|sample| sample.abs() <= 1.0));
            }
        }
        let last = parts.last().and_then(|(asked, _)| *asked);
        pull(&mut often, FADED);
        prop_assert_eq!(often.voices(), usize::from(last.is_some()));
        drones[0].sound(&mut often, None);
        pull(&mut often, FADED);
        prop_assert_eq!(often.voices(), 0);
        prop_assert!(pull(&mut often, FADED).iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn prop_with_no_device_a_sound_goes_on_and_ends_as_if_it_were_heard(
        steps in vec(prop_oneof![8 => 0.0..0.3_f32, 1 => proptest::num::f32::ANY], 1..12),
        parts in 1..5_u16,
    ) {
        let mut output = Output::silent();
        let [(mut pumped, plays), (mut heard, _)] = [(); 2].map(|()| hums(output.rate()));
        let length = f32::from(parts);
        for mixer in [&mut pumped, &mut heard] {
            mixer.play(Play { length, ..plays[0] }).unwrap();
        }
        for dt in steps {
            output.pump(&mut pumped, dt);
            let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
            let frames = (0..12_001_u16).rev().find(|own| f32::from(*own) - 0.5 <= dt * 48_000.0);
            pull(&mut heard, usize::from(frames.unwrap()));
            prop_assert_eq!(pumped.voices(), heard.voices());
        }
        prop_assert_eq!(pull(&mut pumped, 64), pull(&mut heard, 64));
        prop_assert_eq!(output.missed(), 0);
    }
}
