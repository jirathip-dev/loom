use super::*;
use loom_streams::{Seed, StreamName, Streams};

const SOUND: SoundId = SoundId(7);
const REACH: f32 = 3.0;

fn voice(x: f64, power: f32) -> Vec<(SoundId, Part)> {
    let part = Part {
        at: [x, 0.0, 0.0],
        spread: 0.0,
        power,
        most: power,
        pitch: 1.0,
        length: 1.0,
        seed: Seed(0),
    };
    vec![(SOUND, part)]
}

fn told(crowds: &mut Crowds, secs: f32, xs: &[f64]) -> [Vec<f64>; 2] {
    crowds.pass(secs, REACH);
    for &x in xs {
        crowds.join(Contact::Brushed, [x, 0.0, 0.0], voice(x, 1.0));
    }
    let Told { few, many } = crowds.tell();
    [few, many].map(|all| all.iter().map(|(_, part)| part.at[0]).collect())
}

#[test]
fn a_crowd_is_all_within_reach_of_its_middle_and_no_more() {
    let count = |xs: &[f64]| {
        let mut crowds = Crowds::default();
        told(&mut crowds, 0.0, xs);
        crowds.all.len()
    };
    assert_eq!(count(&[0.0, 3.0, -3.0]), 1, "at its edge is in it");
    assert_eq!(count(&[0.0, 3.01]), 2);
    assert_eq!(count(&[0.0, 2.0, 4.0, 6.0]), 2, "it is no chain");
}

#[test]
fn the_middle_is_the_mean_of_what_came_the_older_the_less() {
    let mut crowds = Crowds::default();
    told(&mut crowds, 0.0, &[1.0, 2.0, 3.0]);
    assert!((crowds.all[0].at[0] - 2.0).abs() < 1e-5);
    let half = AT_ONCE_SECS * std::f32::consts::LN_2;
    told(&mut crowds, half, &[4.0, 4.5, 4.0]);
    let want = (2.0 * 1.5 + 12.5) / 4.5;
    assert!((crowds.all[0].at[0] - want).abs() < 1e-4, "{crowds:?}");
    assert!((crowds.all[0].busy - 4.5).abs() < 1e-4, "{crowds:?}");
}

#[test]
fn a_crowd_goes_along_with_what_moves() {
    let mut crowds = Crowds::default();
    let mut few = 0;
    for tick in 0..120_u8 {
        let x = f64::from(tick) * 10.0 / 60.0;
        few += told(&mut crowds, 1.0 / 60.0, &[x])[0].len();
    }
    assert_eq!((few, crowds.all.len()), (4, 1), "{crowds:?}");
}

#[test]
fn a_crowd_is_forgotten_as_long_after_its_last_touch_however_many_came() {
    for count in [1, 4, 8_000] {
        for cuts in [1_u8, 7, 200] {
            let left = |secs: f32| {
                let mut crowds = Crowds::default();
                told(&mut crowds, 0.0, &vec![0.0; count]);
                told(&mut crowds, 0.5, &[0.0]);
                for _ in 0..cuts {
                    crowds.pass(secs / f32::from(cuts), REACH);
                }
                crowds.all.len()
            };
            let ends = [left(FORGOTTEN_SECS - 0.001), left(FORGOTTEN_SECS)];
            assert_eq!(ends, [1, 0], "{count} in {cuts}");
        }
    }
}

#[test]
fn a_crowd_lasts_through_a_small_change_of_reach_and_not_a_large_one() {
    let after = |reaches: &[f32]| {
        let mut crowds = Crowds::default();
        told(&mut crowds, 0.0, &[1.0; 4]);
        told(&mut crowds, 0.0, &[2.0; 4]);
        for reach in reaches {
            crowds.pass(0.0, *reach);
        }
        let late = crowds.tell().many;
        (crowds.all.len(), late.len())
    };
    for reaches in [&[REACH * 1.09][..], &[REACH / 1.09], &[2.8, 3.2, 2.8]] {
        assert_eq!(after(reaches), (1, 0), "{reaches:?}");
    }
    for reaches in [&[REACH * 1.11][..], &[REACH / 1.11], &[2.8, 2.6], &[0.0]] {
        assert_eq!(after(reaches), (0, 1), "{reaches:?} tells what it had");
    }
}

#[test]
fn a_murmur_is_due_within_a_rounding_of_its_time() {
    let due = |wait| {
        let (sound, part) = voice(1.0, 1.0)[0];
        let mut murmur = Murmur {
            sound,
            wait,
            now: Some(part),
            next: None,
        };
        murmur.due().is_some()
    };
    assert!(due(0.0) && due(ROUNDING_SECS) && !due(ROUNDING_SECS * 1.01));
}

#[test]
fn of_two_as_strong_the_first_is_told() {
    let mut crowds = Crowds::default();
    assert_eq!(told(&mut crowds, 0.02, &[1.0; 8])[1], [1.0]);
    for x in [1.5, 2.0] {
        assert_eq!(told(&mut crowds, 0.02, &[x; 4])[1], [0.0; 0]);
    }
    assert_eq!(told(&mut crowds, 0.02, &[])[1], [1.5]);
}

#[test]
fn what_a_forgotten_crowd_still_had_to_tell_is_told_once() {
    let mut crowds = Crowds::default();
    assert_eq!(told(&mut crowds, 0.0, &[1.0; 4])[1], [1.0]);
    assert_eq!(told(&mut crowds, 0.02, &[2.0; 4])[1], [0.0; 0]);
    let [few, many] = told(&mut crowds, 2.0, &[2.5]);
    assert_eq!((few, many), (vec![2.5], vec![2.0]));
    assert_eq!(crowds.all.len(), 1, "the new one alone");
    assert_eq!(told(&mut crowds, 2.0, &[]), [[0.0; 0]; 2]);
}

#[test]
fn many_sounds_in_one_place_are_told_each_once_in_the_order_they_first_came() {
    let mut crowds = Crowds::default();
    crowds.pass(0.0, REACH);
    let powers = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
    for (sound, power) in [5, 900, 7, 900, 5, 0].into_iter().zip(powers) {
        let part = voice(0.0, power)[0].1;
        crowds.join(Contact::Brushed, [0.0; 3], vec![(SoundId(sound), part)]);
    }
    let told = crowds.tell().many.into_iter();
    let told: Vec<_> = told.map(|(sound, part)| (sound.0, part.power)).collect();
    assert_eq!(told, [(5, 17.0), (900, 10.0), (7, 4.0), (0, 32.0)]);
}

#[test]
fn the_crowd_found_is_the_first_of_all_those_near() {
    let mut chance = Streams::new(Seed(312)).of(StreamName("test")).clone();
    for reach in [0.0, 1e-30, 1e-6, 0.3, 3.0, 40.0] {
        let mut crowds = Crowds::default();
        let mut found = 0;
        for _ in 0..12 {
            crowds.pass(0.05, reach);
            for _ in 0..60 {
                let at = [(); 3].map(|()| f64::from((chance.unit() * 24.0 - 12.0).round() * 0.5));
                let contact = [Contact::Knocked, Contact::Brushed][usize::from(chance.chance(0.5))];
                let near = |one: &Crowd| {
                    one.contact == contact && apart(one.at, at) <= f64::from(reach).powi(2)
                };
                let want = crowds.all.iter().position(near);
                assert_eq!(crowds.first_near(contact, at), want, "{at:?} {reach}");
                found += usize::from(want.is_some());
                crowds.join(contact, at, voice(at[0], 1.0));
            }
            crowds.tell();
        }
        assert!(found > 5, "{reach}: {found}");
    }
}

#[test]
fn a_touch_looks_at_few_crowds_however_many_there_are() {
    let most = |side: u16, reach: f32, next: f32| {
        let mut crowds = Crowds::default();
        crowds.pass(0.0, reach);
        let apart = f64::from(reach) * 1.03;
        let places =
            (0..side * side).map(|n| [n % side, 0, n / side].map(|one| f64::from(one) * apart));
        for at in places.clone() {
            crowds.join(Contact::Knocked, at, voice(at[0], 1.0));
        }
        assert_eq!(crowds.all.len(), usize::from(side * side));
        crowds.pass(0.0, next);
        let looked = |at| crowds.around(Contact::Knocked, at).count();
        places.map(looked).max().unwrap()
    };
    for reach in [1e-30, 1e-6, 0.01, REACH] {
        assert!((16..=64).contains(&most(20, reach, reach)), "{reach}");
        assert_eq!(most(90, reach, reach), most(20, reach, reach), "{reach}");
        for times in [1.09, 1.11, 300.0] {
            let looked = most(90, reach, reach * times);
            assert!(looked <= 100, "{looked} from {reach} to {times} times it");
        }
    }
}
