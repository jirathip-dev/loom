mod placed;
mod sun;

use std::ops::Range;

use glam::{DMat4, DVec3, DVec4, Mat4, Quat, Vec3};

use super::{Ball, Bound, Face, Sight};
use crate::Instance;
use crate::cases::Cases;
use crate::device::LAMP_AXES;
use crate::effects::tests::some;

const BLINK: f64 = 0.25;

fn unit(cases: &mut Cases) -> f32 {
    f32::from(cases.below(2_001)) / 1_000.0 - 1.0
}

fn stretch(place: DMat4) -> f64 {
    let columns = [place.x_axis, place.y_axis, place.z_axis].map(DVec4::truncate);
    let row = |own: DVec3| {
        let products = columns.map(|other| own.dot(other).abs());
        products.iter().sum::<f64>()
    };
    columns.map(row).into_iter().fold(0.0, f64::max).sqrt()
}

fn swaying(place: Mat4, sway: f32) -> Instance {
    Instance {
        sway,
        blink: 1.0,
        ..Instance::new(place, [1.0; 4])
    }
}

fn swayed(reach: f64, sway: f64) -> f64 {
    let blinked = reach + BLINK;
    reach + BLINK + sway.abs() * blinked.powi(2)
}

fn met(face: Face, centre: DVec3, reach: f64) -> Option<bool> {
    let away = centre - face.at.as_dvec3();
    let along = face.along.as_dvec3();
    let ahead = away.dot(along);
    let across = away - along * ahead;
    let aside = across.x.abs().max(across.y.abs()).max(across.z.abs());
    let [lit, seen] = [
        f64::from(face.radius) + reach - away.length(),
        ahead - aside + reach * 2.0_f64.sqrt(),
    ];
    let clear = lit.abs() > 1e-4 && seen.abs() > 1e-4;
    clear.then_some(lit > 0.0 && seen > 0.0)
}

fn covered(met: &[u32], all: Range<u32>) -> Vec<u32> {
    all.filter(|n| {
        let before = met.iter().rfind(|one| *one <= n);
        let after = met.iter().find(|one| *one >= n);
        before.zip(after).is_some_and(|(a, b)| b - a <= 9)
    })
    .collect()
}

fn runs(face: Face, placed: &[Instance], all: Range<u32>, still: f32) -> Vec<Range<u32>> {
    let mut balls = vec![Ball::default(); placed.len()];
    let mut unmoved = vec![false; placed.len()];
    Bound::about_origin(still).place(placed, (&mut balls, &mut unmoved), (&[], &[]));
    let mut runs = Vec::new();
    Sight::Face(face).sees(&balls).runs(all, &mut runs);
    runs
}

#[test]
fn a_face_draws_each_instance_it_may_see_and_joins_near_runs() {
    let mut cases = Cases::new(200);
    let (mut drawn, mut split) = (0, 0);
    for case in 0..1_500 {
        let (along, _) = cases.pick(&LAMP_AXES);
        let face = Face {
            at: some(&mut cases, 4.0),
            radius: f32::from(cases.below(60)) / 10.0,
            along,
        };
        let still = f32::from(cases.below(20)) / 10.0;
        let placed: Vec<_> = (0..cases.below(60))
            .map(|_| {
                let scale = Vec3::splat(0.25 + f32::from(cases.below(8)) / 8.0);
                let turn = Quat::from_rotation_y(unit(&mut cases));
                let at = some(&mut cases, 12.0);
                let place = Mat4::from_scale_rotation_translation(scale, turn, at);
                let sway = cases.pick(&[0.0, 0.1, -0.2]);
                swaying(place, sway)
            })
            .collect();
        let count = u32::try_from(placed.len()).unwrap();
        let first = u32::from(cases.below(5)).min(count);
        let mut seen = Vec::new();
        let mut sure = true;
        for index in first..count {
            let one = placed[usize::try_from(index).unwrap()];
            let place = one.place.as_dmat4();
            let reach = stretch(place) * swayed(still.into(), one.sway.into());
            match met(face, place.w_axis.truncate(), reach) {
                Some(true) => seen.push(index),
                Some(false) => {}
                None => sure = false,
            }
        }
        if sure {
            let got = runs(face, &placed, first..count, still);
            let flat: Vec<u32> = got.iter().cloned().flatten().collect();
            assert_eq!(flat, covered(&seen, first..count), "case {case}: {seen:?}");
            let apart = got.windows(2).all(|two| two[0].end < two[1].start);
            assert!(apart, "case {case}: {got:?}");
            drawn += got.len();
            split += usize::from(got.len() > 1);
        }
    }
    assert!(drawn > 200 && split > 20, "{drawn} runs, {split} split");
}

#[test]
fn nothing_is_seen_of_instances_that_are_not_there() {
    let face = Face {
        at: Vec3::ZERO,
        radius: 9.0,
        along: Vec3::X,
    };
    let placed = [swaying(Mat4::IDENTITY, 0.0); 3];
    assert_eq!(runs(face, &placed, 1..3, 1.0), vec![1..3; 1]);
    assert_eq!(runs(face, &placed, 1..4, 1.0).len(), 0);
    for edge in [Vec3::X * 9.0, Vec3::new(1.0, 1.0, 0.0)] {
        let point = Ball {
            centre: edge,
            ..Ball::default()
        };
        let mut runs = Vec::new();
        Sight::Face(face).sees(&[point]).runs(0..1, &mut runs);
        assert_eq!(runs, vec![0..1; 1], "{edge} is on the very edge");
    }
}
