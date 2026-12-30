use glam::{Mat4, Quat, Vec3};

use super::super::{Ball, Bound};
use super::{stretch, swayed, unit};
use crate::cases::Cases;
use crate::effects::tests::some;
use crate::{Instance, Vertex};

fn any(cases: &mut Cases) -> Instance {
    let scale = Vec3::splat(0.3) + some(cases, 2.0).abs();
    let turn = Quat::from_rotation_z(unit(cases) * 3.0) * Quat::from_rotation_y(unit(cases));
    let place = Mat4::from_scale_rotation_translation(scale, turn, some(cases, 40.0));
    Instance {
        sway: cases.pick(&[0.0, 0.0, 0.1, -0.2]),
        blink: cases.pick(&[0.0, 0.0, 1.0]),
        ..Instance::new(place, [1.0; 4])
    }
}

fn bound(cases: &mut Cases) -> (Bound, Vec<Vec3>) {
    let corners: Vec<_> = (0..6).map(|_| some(cases, 2.0)).collect();
    let vertex = |at: &Vec3| Vertex {
        at: at.to_array(),
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        colour: [255; 4],
    };
    let all: Vec<_> = corners.iter().map(vertex).collect();
    (Bound::of(&all), corners)
}

fn placed(bound: Bound, rows: &[Instance], last: (&[Instance], &[Ball])) -> (Vec<Ball>, Vec<bool>) {
    let mut balls = vec![Ball::default(); rows.len()];
    let mut still = vec![false; rows.len()];
    bound.place(rows, (&mut balls, &mut still), last);
    (balls, still)
}

fn bits(balls: &[Ball]) -> Vec<[u32; 5]> {
    let own = |ball: &Ball| {
        let [x, y, z] = ball.centre.to_array();
        [x, y, z, ball.radius, ball.top].map(f32::to_bits)
    };
    balls.iter().map(own).collect()
}

#[test]
fn a_ball_is_as_large_as_its_mesh_stretched_and_swayed_wherever_it_is_in_its_draw() {
    let mut cases = Cases::new(5);
    for case in 0..400 {
        let (bound, corners) = bound(&mut cases);
        let rows: Vec<_> = (0..cases.below(23)).map(|_| any(&mut cases)).collect();
        let (balls, still) = placed(bound, &rows, (&[], &[]));
        assert!(!still.contains(&true));
        let low = corners.iter().copied().reduce(Vec3::min).unwrap();
        let high = corners.iter().copied().reduce(Vec3::max).unwrap();
        let (middle, half) = (low.midpoint(high).as_dvec3(), (high - low).as_dvec3() * 0.5);
        let far = |from: Vec3| {
            corners
                .iter()
                .map(move |at| at.distance(from))
                .fold(0.0, f32::max)
        };
        for (one, ball) in rows.iter().zip(&balls) {
            let place = one.place.as_dmat4();
            let own = stretch(place);
            let (radius, reach) = (
                f64::from(far(low.midpoint(high))),
                f64::from(far(Vec3::ZERO)),
            );
            let roam = if one.blink == 0.0 {
                f64::from(one.sway).abs() * reach * reach
            } else {
                swayed(reach, one.sway.into()) - reach
            };
            let centre = place.transform_point3(middle);
            let up = place.row(1).truncate().abs().dot(half);
            let want = centre.extend(own * (radius + roam));
            let got = ball.centre.as_dvec3().extend(ball.radius.into());
            let near = 1e-4 * (1.0 + want.length());
            assert!(got.distance(want) < near, "case {case}: {got}, not {want}");
            let top = centre.y + up + own * roam;
            assert!(
                (f64::from(ball.top) - top).abs() < near,
                "case {case}: {top}"
            );
        }
    }
}

#[test]
fn a_ball_kept_from_the_last_frame_is_the_one_made_anew() {
    let mut cases = Cases::new(16);
    let changes: [fn(&mut Instance); 5] = [
        |one| one.place.w_axis.x += 1.0,
        |one| one.place.y_axis *= 2.0,
        |one| one.sway += 0.5,
        |one| one.blink = 0.5,
        |one| one.wobble += 1.0,
    ];
    let mut kept = 0;
    for case in 0..400 {
        let (bound, _) = bound(&mut cases);
        let was: Vec<_> = (0..=cases.below(70)).map(|_| any(&mut cases)).collect();
        let (balls, _) = placed(bound, &was, (&[], &[]));
        let mut now = was.clone();
        let one = usize::from(cases.below(u16::try_from(now.len()).unwrap()));
        changes[case % changes.len()](&mut now[one]);
        match case % 4 {
            0 => now.extend((0..cases.below(20)).map(|_| any(&mut cases))),
            1 => now.truncate(one + 1),
            _ => {}
        }
        let (got, still) = placed(bound, &now, (&was, &balls));
        assert_eq!(
            bits(&got),
            bits(&placed(bound, &now, (&[], &[])).0),
            "case {case}"
        );
        assert!(!still[one], "case {case}: {one} changed");
        for (at, _) in still.iter().enumerate().filter(|(_, still)| **still) {
            let same = bytemuck::bytes_of(&now[at]) == bytemuck::bytes_of(&was[at]);
            assert!(same, "case {case}: {at} is not as it was");
            kept += 1;
        }
    }
    assert!(kept > 1_000, "{kept} kept");
}
