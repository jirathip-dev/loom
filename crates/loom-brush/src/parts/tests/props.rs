use crate::parts::{Part, Turn, all, ball, on};
use crate::{Brushes, Surface, tr};
use glam::{Mat4, Vec3};
use proptest::collection::vec;
use proptest::prelude::*;

#[derive(Clone, Debug)]
struct Row {
    at: [f32; 3],
    turns: [f32; 2],
    scale: f32,
    times: u8,
    is_place: bool,
}

fn row() -> impl Strategy<Value = Row> {
    let at = [-3.0..3.0_f32, -3.0..3.0_f32, -3.0..3.0_f32];
    let turns = [-3.0..3.0_f32, -3.0..3.0_f32];
    let of_it = (0.5..2.0_f32, 0..6_u8, prop::bool::weighted(0.2));
    (at, turns, of_it).prop_map(|(at, turns, (scale, times, is_place))| Row {
        at,
        turns,
        scale,
        times,
        is_place,
    })
}

fn repeated(part: Part<'_>, times: u8) -> (Part<'_>, usize) {
    match times {
        0 => (part, 1),
        1 => (part.both(), 2),
        2 => (part.ends(), 2),
        3 => (part.four(), 4),
        times => (part.ring(times.into(), 0.3), times.into()),
    }
}

fn laid(rows: &[Part]) -> Vec<Mat4> {
    let mut b = Brushes::dry();
    b.at(Mat4::IDENTITY).lay(rows);
    b.placed()
}

fn holds(all: &[Mat4], wanted: Mat4) -> bool {
    all.iter().any(|one| one.abs_diff_eq(wanted, 2e-3))
}

proptest! {
    #[test]
    fn prop_a_look_is_the_same_from_every_side_it_is_repeated_on(
        rows in vec(row(), 1..5),
        (at, turn, scale) in ([-3.0..3.0_f32, -3.0..3.0_f32, -3.0..3.0_f32], -3.0..3.0_f32, 0.5..2.0_f32),
        times in 1..8_u8,
    ) {
        let (mut parts, mut count, mut under) = (Vec::new(), 0, 1);
        for own in &rows {
            let part = if own.is_place { on(own.at) } else { ball(Surface::Wood, own.at, [1.; 3], 0) };
            let [first, then] = own.turns;
            let part = part.turns(Turn::Y(first), Turn::X(then)).sized(own.scale);
            let (part, times) = repeated(part, own.times);
            parts.push(part);
            if own.is_place {
                under = times;
            } else {
                count += under * times;
            }
        }
        let whole = all(&parts).turn(Turn::Z(turn)).sized(scale);
        let whole = Part { at, ..whole };
        let (whole, many) = repeated(whole, times);
        let placed = laid(&[whole]);
        prop_assert_eq!(placed.len(), count * many);
        let mirror = |x, z| Mat4::from_scale(Vec3::new(x, 1., z));
        for &one in &placed {
            let seen = match times {
                1 => vec![mirror(-1., 1.)],
                2 => vec![mirror(1., -1.)],
                3 => vec![mirror(-1., 1.), mirror(1., -1.)],
                times => {
                    let step = std::f32::consts::TAU / f32::from(times);
                    prop_assert!(holds(&placed, Mat4::from_rotation_y(step) * one));
                    continue;
                }
            };
            for side in seen {
                prop_assert!(holds(&placed, side * one * side), "{} has no twin", one);
            }
        }
    }
}

#[test]
fn a_look_without_a_twin_is_told() {
    let one = tr(1., 0., 0.);
    assert!(holds(&[one], one) && !holds(&[one], tr(-1., 0., 0.)));
}
