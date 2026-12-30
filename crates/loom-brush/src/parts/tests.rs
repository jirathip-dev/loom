use super::*;
use Turn::{X, Y, Z};
use std::f32::consts::FRAC_PI_2;

mod props;

const SIZE: [f32; 3] = [0.1; 3];

fn laid(rows: &[Part]) -> Vec<[Vec3; 2]> {
    let mut b = Brushes::dry();
    b.at(tr(10., 0., 0.)).lay(rows);
    let ways = b
        .placed()
        .into_iter()
        .map(|at| [Vec3::ZERO, Vec3::new(1., 2., 3.)].map(|point| at.transform_point3(point)));
    let mut ways: Vec<_> = ways.collect();
    let key = |[a, _]: &[Vec3; 2]| [a.x, a.y, a.z].map(|n| (n * 1000.).round());
    ways.sort_by(|a, b| {
        key(a)
            .partial_cmp(&key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ways
}

fn same(rows: &[Part], expected: &[[[f32; 3]; 2]]) {
    let laid = laid(rows);
    assert_eq!(laid.len(), expected.len(), "{laid:?}");
    for (one, other) in laid.iter().flatten().zip(expected.iter().flatten()) {
        let off = one.distance(Vec3::from_array(*other));
        assert!(off < 1e-4, "{one}, not {other:?}, in {laid:?}");
    }
}

fn one(at: [f32; 3]) -> Part<'static> {
    block(Surface::Wood, at, [1.; 3], 0)
}

#[test]
fn a_row_lies_where_it_says_and_turns_about_its_own_middle() {
    same(&[one([1., 2., 3.])], &[[[11., 2., 3.], [12., 4., 6.]]]);
    let quarter = FRAC_PI_2;
    same(
        &[one([0.; 3]).turn(X(quarter))],
        &[[[10., 0., 0.], [11., -3., 2.]]],
    );
    same(
        &[one([0.; 3]).turn(Y(quarter))],
        &[[[10., 0., 0.], [13., 2., -1.]]],
    );
    same(
        &[one([0.; 3]).turn(Z(quarter))],
        &[[[10., 0., 0.], [8., 1., 3.]]],
    );
    let twice = one([0.; 3]).turns(Y(quarter), X(quarter));
    same(&[twice], &[[[10., 0., 0.], [12., -3., -1.]]]);
    same(
        &[one([1., 0., 0.]).sized(2.)],
        &[[[11., 0., 0.], [13., 4., 6.]]],
    );
}

#[test]
fn a_mirrored_row_turns_the_other_way_on_the_other_side() {
    let quarter = FRAC_PI_2;
    same(
        &[one([1., 0., 2.]).turn(Z(quarter)).both()],
        &[
            [[9., 0., 2.], [11., -1., 5.]],
            [[11., 0., 2.], [9., 1., 5.]],
        ],
    );
    same(
        &[one([1., 0., 2.]).turn(X(quarter)).ends()],
        &[
            [[11., 0., -2.], [12., 3., -4.]],
            [[11., 0., 2.], [12., -3., 4.]],
        ],
    );
    let corners = laid(&[one([1., 0., 2.]).turn(Y(quarter)).four()]);
    let turned: Vec<_> = corners.iter().map(|[at, point]| *point - *at).collect();
    let [left, right] = [Vec3::new(3., 2., -1.), Vec3::new(-3., 2., 1.)];
    for (turn, expected) in turned.iter().zip([left, right, right, left]) {
        assert!(turn.distance(expected) < 1e-4, "{turned:?}");
    }
    assert_eq!(turned.len(), 4);
}

#[test]
fn a_ring_goes_round_the_middle_from_where_it_is_told() {
    let ring = |from| {
        let all = laid(&[one([1., 0., 0.]).ring(4, from)]);
        all.iter().map(|[at, _]| *at).collect::<Vec<_>>()
    };
    let far = |all: &[Vec3], at: [f32; 3]| {
        let gaps = all.iter().map(|one| one.distance(Vec3::from_array(at)));
        gaps.fold(f32::MAX, f32::min)
    };
    let whole = ring(0.);
    assert_eq!(whole.len(), 4);
    for at in [[11., 0., 0.], [9., 0., 0.], [10., 0., 1.], [10., 0., -1.]] {
        assert!(far(&whole, at) < 1e-4, "{whole:?}");
    }
    let eighth = std::f32::consts::FRAC_PI_8;
    let first = [10. + eighth.cos(), 0., -eighth.sin()];
    assert!(far(&ring(0.25), first) < 1e-4, "{:?}", ring(0.25));
}

#[test]
fn rows_after_a_place_are_laid_there_until_the_next() {
    let rows = [one([0.; 3]), on([0., 5., 0.]).both(), one([1., 0., 0.])];
    let heights: Vec<_> = laid(&rows).iter().map(|[at, _]| [at.x, at.y]).collect();
    assert_eq!(heights, [[9., 5.], [10., 0.], [11., 5.]]);
    let rows = [on([0., 5., 0.]), on([0., 0., 1.]), one([0.; 3])];
    same(&rows, &[[[10., 0., 1.], [11., 2., 4.]]]);
}

#[test]
fn rows_laid_as_one_move_and_repeat_together() {
    let pair = [one([1., 0., 0.]), one([2., 0., 0.])];
    let all: Vec<_> = laid(&[all(&pair).both()])
        .iter()
        .map(|[at, _]| at.x)
        .collect();
    assert_eq!(all, [8., 9., 11., 12.]);
}

#[test]
fn each_row_is_the_brush_it_names() {
    let at = [0.; 3];
    let rows = [
        (
            block(Surface::Wood, at, SIZE, 7),
            Surface::Wood,
            Shape::Block,
        ),
        (ball(Surface::Fur, at, SIZE, 7), Surface::Fur, Shape::Ball),
        (
            post(Surface::Metal, at, SIZE, 7),
            Surface::Metal,
            Shape::Post,
        ),
        (
            cone(Surface::Stone, at, SIZE, 7),
            Surface::Stone,
            Shape::Cone,
        ),
    ];
    for (row, of, shape) in rows {
        let [mut rowed, mut plain] = [(); 2].map(|()| Brushes::dry());
        rowed.at(Mat4::IDENTITY).lay(&[row]);
        plain.put(of, shape, Mat4::IDENTITY, SIZE, 7);
        assert_eq!(format!("{rowed:?}"), format!("{plain:?}"));
    }
    let [mut rowed, mut plain] = [(); 2].map(|()| Brushes::dry());
    rowed
        .at(Mat4::IDENTITY)
        .lay(&[grow(Shape::Fern, at, SIZE, 7, 0.4)]);
    plain.grow(Shape::Fern, Mat4::IDENTITY, SIZE, 7, 0.4);
    assert_eq!(format!("{rowed:?}"), format!("{plain:?}"));
}

#[test]
fn a_mirrored_row_under_a_mirrored_place_is_turned_back_again() {
    let rows = [on([30., 0., 50.]).four(), one([1., 0., 2.]).four()];
    let all: std::collections::BTreeSet<_> = laid(&rows)
        .iter()
        .map(|[at, _]| [at.x, at.z].map(|n| n.round().to_string()))
        .collect();
    assert_eq!(all.len(), 16, "{all:?}");
    let turned = one([1., 0., 2.]).turn(Y(FRAC_PI_2)).both();
    let middle = [on([0.; 3]).both(), turned];
    let ways = laid(&middle);
    let plain = laid(&[turned, turned]);
    assert_eq!(ways.len(), 4);
    for (one, other) in ways.iter().flatten().zip(plain.iter().flatten()) {
        assert!(one.distance(*other) < 1e-4, "{one}, not {other}");
    }
}
