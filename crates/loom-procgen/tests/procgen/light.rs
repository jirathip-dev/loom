use glam::DVec3;
use loom_procgen::{Sky, SkyKey};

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
