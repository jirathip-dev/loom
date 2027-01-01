use crate::meet::STEPS;
use crate::soft::met::{Met, SPOTS};
use crate::soft::strip::{NAMES, on_strip};
use crate::soft::view::{NEAR, View};
use crate::soft::{Ahead, Slice, Soft};
use glam::{Quat, Vec3};

const DT: f32 = 1.0 / 64.0;
const THICK: f32 = 0.004;

fn strap(far: f32, by: f32) -> Soft {
    let turn = Quat::from_rotation_z(if far > 0.0 { 1.4 } else { 0.0 });
    let ends = [-0.2, 0.2].map(|up| Slice {
        at: turn * (Vec3::Y * up) + Vec3::Z * far,
        wide: 0.05,
        thick: THICK,
    });
    let mut soft = Soft::bendy(ends, turn * Vec3::X, 300.0, 4);
    soft.speeds.fill(Vec3::Z * (by / DT));
    soft
}

fn seen(both: &[Soft; 2]) -> Vec<Met> {
    let ahead = Ahead {
        dt: DT,
        parts: 1,
        ..Ahead::default()
    };
    let [one, other] = both.each_ref().map(|soft| View::of(soft, &ahead));
    on_strip([&one, &other], &|_, _| None)
}

fn met(gap: f32, by: [f32; 2]) -> Vec<Met> {
    seen(&[strap(0.0, by[0]), strap(gap + THICK, by[1])])
}

#[test]
fn two_straps_are_looked_at_from_as_far_off_as_they_could_come_in_two_steps() {
    for by in [[0.0, 0.0], [-0.01, 0.0], [0.0, 0.006], [-0.01, 0.006]] {
        let far = NEAR + (by[1] - by[0]) * STEPS;
        assert!(met(far + 0.001, by).is_empty(), "{by:?}");
        assert!(!met(far - 0.001, by).is_empty(), "{by:?}");
    }
}

#[test]
fn it_is_told_where_they_meet_how_far_apart_and_how_fast_they_come() {
    let mut found = met(0.01, [0.003, -0.002]);
    found.retain(|own| own.spot.normal.z > 0.999);
    assert!(found.len() >= 4);
    for own in found {
        assert!((own.spot.gap - 0.01).abs() < 1e-5, "{}", own.spot.gap);
        assert!((own.spot.at.z - f32::midpoint(0.01, THICK)).abs() < 1e-5);
        assert!(own.spot.at.truncate().length() < 0.05, "{}", own.spot.at);
        assert!(own.by.distance(Vec3::Z * -0.005) < 1e-5, "{}", own.by);
        assert!(own.over / SPOTS == own.beside && own.over % SPOTS == 0);
        assert!(own.beside >= NAMES && own.bead >= NAMES);
    }
}

#[test]
fn one_that_spins_is_looked_at_from_as_far_off_as_its_tips_could_come() {
    let mut both = [strap(0.0, 0.0), strap(0.05 + THICK, 0.0)];
    assert!(seen(&both).is_empty());
    for (speed, at) in both[1].speeds.iter_mut().zip(&both[1].at) {
        *speed = Vec3::Z.cross(*at) * (0.1 / DT);
    }
    assert!(!seen(&both).is_empty());
}
