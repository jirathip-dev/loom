use proptest::prelude::*;

use super::{Place, Triangle, normal, over, way};

fn parted_by_a_plane(one: &[Place], other: &[Place]) -> bool {
    let ways = |shape: &[Place]| -> Vec<Place> {
        let next = shape.iter().cycle().skip(1);
        shape.iter().zip(next).map(|(&a, &b)| way(a, b)).collect()
    };
    let (mut ways, more) = (ways(one), ways(other));
    ways.extend(more);
    let across =
        |a: Place, b: Place| normal([[0; 3], a, b]).map(|part| i64::try_from(part).unwrap());
    let pairs = |one: &[Place], other: &[Place]| -> Vec<Place> {
        one.iter()
            .flat_map(|&a| other.iter().map(move |&b| across(a, b)))
            .collect()
    };
    let normals = pairs(&ways, &ways);
    let mut all = pairs(&normals, &ways);
    all.extend(normals);
    all.iter().any(|&axis| {
        let along = |shape: &[Place]| -> Vec<i128> {
            shape
                .iter()
                .map(|place| (0..3).map(|k| i128::from(axis[k] * place[k])).sum())
                .collect()
        };
        let (one, other) = (along(one), along(other));
        one.iter().max() < other.iter().min() || other.iter().max() < one.iter().min()
    })
}

fn turned(corners: [Place; 3], by: usize, back: bool) -> Triangle {
    let mut corners = corners;
    corners.rotate_left(by);
    if back {
        corners.reverse();
    }
    Triangle::new(corners)
}

fn place() -> impl Strategy<Value = Place> {
    [0..5_i64, 0..5_i64, 0..3_i64]
}

fn triangle() -> impl Strategy<Value = [Place; 3]> {
    [place(), place(), place()].prop_filter("no area", |corners| normal(*corners) != [0; 3])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]
    #[test]
    fn prop_two_triangles_cut_each_other_unless_a_plane_parts_them(
        one in triangle(), other in triangle(), turns in [0..3_usize, 0..3_usize], back in any::<[bool; 2]>(), to in 0..3_usize,
    ) {
        let shared = one.iter().filter(|corner| other.contains(corner)).count();
        prop_assume!(shared < 2);
        let free = |one: [Place; 3], other: [Place; 3]| one.into_iter().filter(|corner| !other.contains(corner)).collect::<Vec<_>>();
        let apart = if shared == 0 {
            parted_by_a_plane(&one, &other)
        } else {
            parted_by_a_plane(&free(one, other), &other) && parted_by_a_plane(&free(other, one), &one)
        };
        let lay = |corners: [Place; 3], k: usize| turned(corners.map(|mut corner| { corner.rotate_left(to); corner }), turns[k], back[k]);
        let (one, other) = (lay(one, 0), lay(other, 1));
        prop_assert_eq!([one.cuts(&other), other.cuts(&one)], [!apart; 2]);
        prop_assert!(!one.covers(&other));
    }

    #[test]
    fn prop_two_triangles_on_one_edge_cover_each_other_if_their_thirds_are_on_one_side_of_it_in_one_plane(
        one in triangle(), third in place(), parts in [-3..4_i64, -3..4_i64], flat in any::<bool>(),
        turns in [0..3_usize, 0..3_usize], back in any::<[bool; 2]>(),
    ) {
        let [a, b, c] = one;
        let (along, across) = (way(a, b), way(a, c));
        let third = if flat { [0, 1, 2].map(|k| a[k] + parts[0] * along[k] + parts[1] * across[k]) } else { third };
        let other = [a, b, third];
        prop_assume!(normal(other) != [0; 3]);
        let on = over(normal(one), way(a, third)) == 0;
        let side: i128 = normal(one).iter().zip(normal(other)).map(|(x, y)| x * y).sum();
        let (one, other) = (turned(one, turns[0], back[0]), turned(other, turns[1], back[1]));
        prop_assert_eq!([one.covers(&other), other.covers(&one)], [on && side > 0; 2]);
        prop_assert!(!one.cuts(&other) && !other.cuts(&one));
    }
}

#[test]
fn a_single_step_parts_two_triangles_as_large_as_a_mesh_can_hold() {
    let third = 1_i64 << 32;
    let most = 3 * third;
    let one = Triangle::new([
        [-most, -most, most],
        [most, -most, -most],
        [-most, most, -most],
    ]);
    let tip = |off: i64| Triangle::new([[-third, -third, off - third], [most; 3], [most, most, 0]]);
    assert_eq!(
        [-1, 0, 1].map(|off| one.cuts(&tip(off))),
        [true, true, false]
    );
}

#[test]
fn two_triangles_in_one_plane_touch_where_their_edges_or_a_corner_and_an_edge_meet() {
    let one = Triangle::new([[0, 0, 0], [6, 0, 0], [0, 6, 0]]);
    for (other, touch) in [
        ([[2, 0, 0], [4, 0, 0], [3, -3, 0]], true),
        ([[-2, 0, 0], [4, 0, 0], [3, -3, 0]], true),
        ([[-2, 0, 0], [8, 0, 0], [3, -3, 0]], true),
        ([[3, 0, 0], [5, -3, 0], [1, -3, 0]], true),
        ([[0, 0, 0], [4, 0, 0], [3, -3, 0]], true),
        ([[0, 0, 0], [-4, 0, 0], [3, -3, 0]], false),
        ([[7, 0, 0], [9, 0, 0], [8, -3, 0]], false),
        ([[2, -1, 0], [4, -1, 0], [3, -3, 0]], false),
        ([[1, 1, 0], [2, 1, 0], [1, 2, 0]], true),
    ] {
        let other = Triangle::new(other);
        assert_eq!([one.cuts(&other), other.cuts(&one)], [touch; 2]);
    }
}
