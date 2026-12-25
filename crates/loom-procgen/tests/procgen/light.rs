use glam::{DVec3, Vec3};
use loom_procgen::{Day, Sky, SkyKey};

use crate::cases::Cases;

fn blue_share(colour: [f32; 3]) -> f32 {
    colour[2] / colour.iter().sum::<f32>()
}

#[test]
fn the_night_key_is_dimmer_and_bluer_than_the_noon_key() {
    let sky = Sky::default();
    let (night, noon) = (sky.at(0.0), sky.at(12.0));
    let sum = |c: [f32; 3]| c.iter().sum::<f32>();
    assert!(sum(night.light) < sum(noon.light) / 4.0);
    assert!(blue_share(night.light) > blue_share(noon.light));
}

fn any_key(cases: &mut Cases) -> SkyKey {
    let mut unit = || f32::from(cases.below(101)) / 100.0;
    let mut colour = || [unit(), unit(), unit()];
    let (light, sky, ambient) = (colour(), colour(), colour());
    SkyKey {
        at: f32::from(cases.below(160)) / 4.0 - 8.0,
        light,
        sky,
        ambient,
    }
}

fn nearest(keys: &[SkyKey], hours: impl Fn(&SkyKey) -> f64) -> (f64, SkyKey) {
    let least = keys.iter().map(&hours).fold(f64::MAX, f64::min);
    let key = keys.iter().find(|key| hours(key) <= least).unwrap();
    (least, *key)
}

#[test]
fn a_time_of_day_is_the_key_before_and_the_key_after_in_proportion() {
    let mut cases = Cases::new(198);
    for case in 0..2_000 {
        let keys: Vec<_> = (0..=cases.below(5)).map(|_| any_key(&mut cases)).collect();
        let time = f32::from(cases.below(400)) / 8.0 - 12.0;
        let round = |hours: f32| f64::from(hours).rem_euclid(24.0);
        let (back, from) = nearest(&keys, |key| round(time - key.at));
        let (ahead, to) = nearest(&keys, |key| round(key.at - time));
        let t = if back == 0.0 {
            0.0
        } else {
            back / (back + ahead)
        };
        let now = Sky { keys }.at(time);
        for (got, from, to) in [
            (now.light, from.light, to.light),
            (now.sky, from.sky, to.sky),
            (now.ambient, from.ambient, to.ambient),
        ] {
            let [got, from, to] = [got, from, to].map(|c| DVec3::from(c.map(f64::from)));
            assert!(
                got.distance(from + (to - from) * t) < 1e-6,
                "case {case} at {time}: {got}"
            );
        }
        let turn = f64::from(time) / 12.0 * std::f64::consts::PI;
        let height = 0.15 + 1.05 * (0.5 - turn.cos() / 2.0);
        let want = DVec3::new(
            turn.sin() * height.cos(),
            height.sin(),
            turn.cos() * height.cos(),
        );
        let got = now.towards.as_dvec3();
        assert!(got.distance(want) < 2e-6, "{time}: {got}, not {want}");
    }
    let none = Sky { keys: Vec::new() }.at(9.0);
    assert_eq!([none.light, none.sky, none.ambient], [[0.0; 3]; 3]);
}

#[test]
fn the_sun_and_the_moon_rise_in_the_east_and_neither_light_nor_air_jumps() {
    let day = Day::storybook();
    let lights = |hour: f32| {
        let now = day.at(hour);
        assert!(
            now.towards.is_normalized() && now.towards.y > 0.14,
            "{hour}"
        );
        let air = Vec3::new(now.fog * 100.0, now.glow, now.night) * 0.5;
        let [red, green, blue] = now.light.map(|part| now.towards * part);
        [red, green, blue, air]
    };
    for step in 0..5_760_u16 {
        let hours = [step, step + 1].map(|step| f32::from(step) / 240.0);
        let [before, after] = hours.map(lights);
        let gaps = before.iter().zip(after).map(|(a, b)| a.distance(b));
        assert!(gaps.fold(0.0, f32::max) < 0.06, "{hours:?}");
    }
    for (rises, top) in [(5.5, 12.5), (19.5, 24.5)] {
        let [first, high, last] =
            [rises + 0.01, top, 2.0 * top - rises - 0.01].map(|hour| day.at(hour).towards);
        assert!(first.x > 0.98 && last.x < -0.98, "{first} to {last}");
        assert!(high.y > 0.8 && high.x.abs() < 1e-3, "{high}");
        let moon = [rises - 0.01, rises, top].map(|hour| day.at(hour).moon);
        assert_eq!(moon, [rises < 12.0, rises > 12.0, rises > 12.0], "{rises}");
    }
}

#[test]
fn a_storybook_night_is_blue_and_its_evening_warm_with_long_shadows() {
    let day = Day::storybook();
    let [night, noon, evening] = [0.0, 12.0, 18.25].map(|hour| day.at(hour));
    assert_eq!([night.night, noon.night, evening.night], [1.0, 0.0, 0.0]);
    assert!(night.light[2] > 0.5 && blue_share(night.light) > 0.45);
    assert!(blue_share(evening.horizon) < 0.2 && blue_share(noon.horizon) > 0.35);
    assert!(
        evening.towards.y < noon.towards.y / 1.5,
        "{}",
        evening.towards
    );
    assert!(
        noon.fog < evening.fog && noon.fog < night.fog,
        "mist by night"
    );
    assert!(night.glow == 0.0 && noon.glow < evening.glow);
    let between = day.at(24.0 * 3.0 + 10.0);
    assert_eq!((between.light[0], between.night), (3.3, 0.0));
    assert!((between.fog - 0.0026).abs() < 1e-6 && (between.glow - 0.85).abs() < 1e-6);
}
