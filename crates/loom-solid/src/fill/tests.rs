use std::collections::BTreeMap;

use proptest::collection::vec;
use proptest::prelude::*;

use super::{Flat, Grid, apart, area, bend, blocked, bridge, parts, region, simple, within};
use crate::list::List;

const WIDE: usize = 8;

fn number(n: usize) -> i32 {
    i32::try_from(n).unwrap()
}
fn sum(edges: impl IntoIterator<Item = [usize; 2]>) -> BTreeMap<[usize; 2], i32> {
    let mut all = BTreeMap::new();
    for [a, b] in edges {
        *all.entry([a.min(b), a.max(b)]).or_insert(0) += if a < b { 1 } else { -1 };
    }
    all.retain(|_, count| *count != 0);
    all
}

fn around(ring: &[usize]) -> impl Iterator<Item = [usize; 2]> {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&a, &b)| [a, b])
}
fn straightened(places: &List<[i32; 2]>, mut edges: Vec<[usize; 2]>) -> Vec<[usize; 2]> {
    for place in 0..places.len() {
        let ends = |edges: &[[usize; 2]], at: usize| {
            edges
                .iter()
                .filter(|edge| edge[at] == place)
                .copied()
                .collect::<Vec<_>>()
        };
        if let ([[from, _]], [[_, to]]) = (&ends(&edges, 1)[..], &ends(&edges, 0)[..])
            && bend([places[*from], places[place], places[*to]]) == 0
        {
            let edge = [*from, *to];
            edges.retain(|edge| !edge.contains(&place));
            edges.push(edge);
        }
    }
    edges
}
fn cross([a, b]: [[i32; 2]; 2], [c, d]: [[i32; 2]; 2]) -> bool {
    let way = |from: [i32; 2], to: [i32; 2]| [0, 1].map(|axis| to[axis] - from[axis]);
    let area = |one: [i32; 2], other: [i32; 2]| one[0] * other[1] - one[1] * other[0];
    let (first, second, apart) = (way(a, b), way(c, d), way(a, c));
    let whole = area(first, second);
    if whole != 0 {
        let within = |part: i32| (0..=whole.abs()).contains(&(part * whole.signum()));
        return within(area(apart, second)) && within(area(apart, first));
    }
    let along = |place: [i32; 2]| (place[0] - a[0]) * first[0] + (place[1] - a[1]) * first[1];
    area(apart, first) == 0 && along(c).max(along(d)) >= 0 && along(c).min(along(d)) <= along(b)
}

struct Far<'a>(Grid<'a>);

impl Flat for Far<'_> {
    fn turn(&self, places: [usize; 3]) -> i32 {
        self.0.turn(places)
    }

    fn at(&self, place: usize) -> [f64; 2] {
        self.0.at(place).map(|part| 67_000_000.0 + part / 7.0)
    }
}

fn patch() -> impl Strategy<Value = [std::ops::Range<i32>; 4]> {
    let wide = number(WIDE);
    let some =
        |low: i32, high: i32| (low..high, 1..=wide).prop_map(|(from, size)| from..from + size);
    let falling = prop_oneof![2 => Just(-wide..wide), 1 => some(-wide, wide)];
    let rising = prop_oneof![2 => Just(0..2 * wide), 1 => some(0, 2 * wide)];
    (some(0, wide), some(0, wide), falling, rising).prop_map(Into::into)
}

proptest! {
    #[test]
    fn prop_a_flat_part_with_any_holes_is_filled_exactly(
        full in any::<bool>(), patches in vec(patch(), 1..9),
        lean in [[1..3_i32, -2..3_i32], [-2..3_i32, 1..3_i32]].prop_filter("flat", |[a, b]| a[0] * b[1] > a[1] * b[0]),
    ) {
        let [right, up] = lean;
        let row = 2 * WIDE + 1;
        let places: List<[i32; 2]> = (0..row * row)
            .map(|place| [number(place % row), number(place / row)])
            .map(|[x, y]| [x * right[0] + y * up[0], x * right[1] + y * up[1]])
            .collect();
        let filled = (0..4 * WIDE * WIDE).filter(|part| {
            let (x, y, which) = (number(part / 4 % WIDE), number(part / 4 / WIDE), part % 4);
            let place = [x, y, x - y - i32::from(which > 1), x + y + i32::from(which == 1 || which == 2)];
            let over = patches.iter().filter(|patch| patch.iter().zip(&place).all(|(range, at)| range.contains(at)));
            (over.count() % 2 == 0) == full
        });
        let rims = filled.flat_map(|part| {
            let low = 2 * (part / 4 / WIDE * row + part / 4 % WIDE);
            let square = [low, low + 2, low + 2 + 2 * row, low + 2 * row];
            around(&[square[part % 4], square[(part + 1) % 4], low + 1 + row]).collect::<Vec<_>>()
        });
        let edges: Vec<[usize; 2]> = sum(rims).into_iter().map(|([a, b], count)| if count > 0 { [a, b] } else { [b, a] }).collect();
        let edges = straightened(&places, edges);
        let rim = sum(edges.iter().copied());
        let (mut near, mut far) = (Vec::new(), Vec::new());
        prop_assert_eq!(region(&Grid(&places), &edges, &mut near) + region(&Far(Grid(&places)), &edges, &mut far), 0);
        for triangles in [near, far] {
            prop_assert!(triangles.iter().all(|corners| Grid(&places).turn(*corners) > 0));
            prop_assert_eq!(&sum(triangles.iter().flat_map(|corners| around(corners))), &rim);
        }
    }

    #[test]
    fn prop_a_way_is_blocked_by_an_edge_it_meets_unless_they_share_an_end(numbers in vec(0..25_usize, 5)) {
        let places: Vec<[i32; 2]> = (0..25).map(|place| [number(place % 5), number(place / 5)]).collect();
        let (way, ring) = numbers.split_at(2);
        prop_assume!(way[0] != way[1] && around(ring).all(|[a, b]| a != b));
        let met = around(ring).any(|edge| {
            !edge.iter().any(|end| way.contains(end)) && cross([places[way[0]], places[way[1]]], edge.map(|end| places[end]))
        });
        prop_assert_eq!(blocked(&Grid(&places.into()), way[0], way[1], &ring.to_vec().into()), met);
    }

    #[test]
    fn prop_a_place_is_within_a_corner_if_it_lies_between_its_two_edges(places in vec([-4..5_i32, -4..5_i32], 3)) {
        prop_assume!(!places.contains(&[0; 2]));
        let angle = |place: [i32; 2]| f64::from(place[1]).atan2(f64::from(place[0]));
        let from_next = |place: [i32; 2]| (angle(place) - angle(places[1]) + 1e-9).rem_euclid(std::f64::consts::TAU) - 1e-9;
        let (wide, to) = (from_next(places[0]), from_next(places[2]));
        prop_assume!(wide > 1e-6);
        let all: List<[i32; 2]> = [places[0], [0; 2], places[1], places[2]].into_iter().collect();
        prop_assert_eq!(within(&Grid(&all), &vec![0, 1, 2].into(), 1, 3), to > 1e-6 && to < wide - 1e-6);
    }

    #[test]
    fn prop_an_outline_is_simple_where_no_two_edges_meet(ring in vec([0..6_i32, 0..6_i32], 3..8)) {
        let count = ring.len();
        prop_assume!((0..count).all(|at| ring[at] != ring[(at + 1) % count]));
        let edges: Vec<[[i32; 2]; 2]> = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(&a, &b)| [a, b]).collect();
        let beside = |a: usize, b: usize| a.abs_diff(b) == 1 || a.abs_diff(b) == count - 1;
        let back = |at: usize| {
            let [last, here, next] = [0, 1, 2].map(|more| ring[(at + more) % count]);
            let along: i32 = (0..2).map(|axis| (last[axis] - here[axis]) * (next[axis] - here[axis])).sum();
            bend([last, here, next]) == 0 && along > 0
        };
        let meet = (0..count).any(|a| back(a) || (0..a).any(|b| !beside(a, b) && cross(edges[a], edges[b])));
        prop_assert_eq!(simple(&ring.into()), !meet);
    }

    #[test]
    fn prop_an_outline_is_made_of_parts_without_a_dent(far in vec(1..9_i32, 8)) {
        let ways = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
        let ring: List<[i32; 2]> = ways.iter().zip(&far).map(|([x, y], far)| [x * far, y * far]).collect();
        let parts = parts(&ring);
        let area = |ring: &[[i32; 2]]| (0..ring.len()).map(|at| bend([[0; 2], ring[at], ring[(at + 1) % ring.len()]])).sum::<i128>();
        prop_assert_eq!(parts.iter().map(|part| area(part)).sum::<i128>(), area(&ring.all));
        for part in &parts {
            let count = part.len();
            prop_assert!((0..count).all(|at| bend([part[at], part[(at + 1) % count], part[(at + 2) % count]]) > 0));
        }
        let dents = (0..8).filter(|at| bend([ring[(at + 7) % 8], ring[*at], ring[(at + 1) % 8]]) <= 0).count();
        prop_assert!(parts.len() <= 2 * dents + 1, "{} parts for {dents} dents", parts.len());
    }
}

#[test]
fn an_edge_without_a_length_lies_on_no_other() {
    let places: List<[i32; 2]> = vec![[3, 3], [3, 3], [9, 5]].into();
    assert!(apart(&Grid(&places), &[[0, 1], [1, 2]]));
}

#[test]
fn a_rim_that_crosses_itself_is_told_by_what_had_to_be_forced() {
    let places: List<[i32; 2]> = vec![[0, 0], [4, 4], [4, 0], [0, 4]].into();
    let mut out = Vec::new();
    assert!(region(&Grid(&places), &[[0, 1], [1, 2], [2, 3], [3, 0]], &mut out) > 0);
    assert!(
        region(&Grid(&places), &[[0, 3], [3, 2], [2, 0]], &mut out) > 0,
        "a hole in nothing"
    );
}

#[test]
fn a_hole_is_joined_to_the_nearest_place_it_sees() {
    for (centre, want) in [
        ([8, 4], 1),
        ([8, 6], 2),
        ([3, 2], 0),
        ([3, 9], 4),
        ([7, 8], 4),
    ] {
        let tips = [[-1, 0], [0, 1], [1, 0], [0, -1]].map(|[x, y]| [centre[0] + x, centre[1] + y]);
        let places: List<[i32; 2]> = [[0, 0], [10, 0], [10, 10], [0, 4], [0, 10]]
            .into_iter()
            .chain(tips)
            .collect();
        let ring = vec![0, 1, 2, 4, 3].into();
        let found = bridge(&Grid(&places), &[ring], &vec![6, 7, 8, 5].into());
        assert_eq!(
            found.map(|[_, at, start]| ([0, 1, 2, 4, 3][at], start)),
            Some((want, 3)),
            "{centre:?}"
        );
    }
}

#[test]
fn a_hole_is_not_joined_to_a_place_behind_another_hole() {
    let places: List<[i32; 2]> = [
        [0, 0],
        [10, 0],
        [10, 10],
        [0, 10],
        [5, 2],
        [4, 5],
        [5, 9],
        [6, 5],
        [7, 6],
        [7, 4],
    ]
    .into_iter()
    .collect();
    let rings = [vec![0, 1, 2, 3].into(), vec![4, 5, 6].into()];
    let found = bridge(&Grid(&places), &rings, &vec![7, 8, 9].into());
    assert_eq!(found, Some([1, 0, 0]));
}

#[test]
fn a_hole_that_touches_its_ring_is_joined_to_another_place_of_it() {
    let places: List<[i32; 2]> = [[0, 0], [10, 0], [10, 10], [0, 10], [0, 4], [2, 5], [2, 3]]
        .into_iter()
        .collect();
    let found = bridge(
        &Grid(&places),
        &[vec![0, 1, 2, 3, 4].into()],
        &vec![4, 5, 6].into(),
    );
    assert_eq!(found, Some([0, 2, 0]));
}

#[test]
fn a_part_of_two_pieces_has_each_filled_with_its_own_holes() {
    let places: List<[i32; 2]> = [
        [20, 0],
        [24, 0],
        [20, 4],
        [0, 0],
        [9, 0],
        [0, 9],
        [2, 2],
        [2, 4],
        [4, 2],
    ]
    .into_iter()
    .collect();
    let edges: Vec<[usize; 2]> = [[0, 1, 2], [3, 4, 5], [6, 7, 8]]
        .iter()
        .flat_map(|ring| around(ring))
        .collect();
    let mut out = Vec::new();
    assert_eq!(
        (region(&Grid(&places), &edges, &mut out), out.len()),
        (0, 7)
    );
}

#[test]
fn a_ring_holds_twice_its_area_and_a_hole_less_than_nothing() {
    let places: List<[i32; 2]> = [[1, 2], [5, 3], [2, 7]].into_iter().collect();
    let twice = [vec![0, 1, 2], vec![2, 1, 0]].map(|ring| area(&Grid(&places), &ring.into()));
    assert!(
        (twice[0] - 19.0).abs() < 1e-12 && (twice[1] + 19.0).abs() < 1e-12,
        "{twice:?}"
    );
}
