use crate::drops::tree::{Room, Tree};
use glam::DVec3;

fn cube(at: DVec3, half: f64) -> Room {
    [at - half, at + half]
}

fn walk(tree: &Tree) -> (Vec<usize>, Vec<Room>) {
    let mut seen = Vec::new();
    let own = tree.seek(|room| {
        seen.push(room);
        true
    });
    let own = own.collect();
    (own, seen)
}

#[test]
fn boxes_are_halved_along_the_way_they_are_spread_most() {
    for (off, order) in [
        ([3.0, -2.0, -1.0], [0, 1]),
        ([-2.0, 3.0, -1.0], [0, 1]),
        ([-2.0, -1.0, 3.0], [0, 1]),
        ([2.0, -2.0, -1.0], [0, 1]),
        ([2.0, -1.0, -2.0], [0, 1]),
        ([-1.0, 2.0, -2.0], [0, 1]),
        ([-2.0, -2.0, 3.0], [0, 1]),
        ([-2.0, 3.0, 1.0], [0, 1]),
        ([-2.0, 1.0, 3.0], [0, 1]),
        ([-3.0, 2.0, 1.0], [1, 0]),
    ] {
        let rooms = [cube(DVec3::ZERO, 0.0), cube(DVec3::from_array(off), 0.0)];
        assert_eq!(walk(&Tree::new(&rooms)).0, order, "{off:?}");
    }
    let long = [
        [DVec3::ZERO, DVec3::X * 10.0],
        [DVec3::X * 4.0, DVec3::X * 5.0],
    ];
    assert_eq!(walk(&Tree::new(&long)).0, [1, 0], "by the middle of each");
}

#[test]
fn every_half_has_a_box_round_it_and_a_refit_moves_them_all() {
    let line = |by: f64| [2.0, 0.0, 3.0, 1.0].map(|x| cube(DVec3::new(x + by, by, 0.0), 0.25));
    let mut tree = Tree::new(&line(0.0));
    let (own, seen) = walk(&tree);
    assert_eq!(own, [1, 3, 0, 2]);
    let wide = |from: f64, to: f64| {
        let [low, high] = [from, to].map(|x| cube(DVec3::X * x, 0.25));
        [low[0], high[1]]
    };
    let right = [
        wide(0.0, 3.0),
        wide(0.0, 1.0),
        wide(0.0, 0.0),
        wide(1.0, 1.0),
        wide(2.0, 3.0),
        wide(2.0, 2.0),
        wide(3.0, 3.0),
    ];
    assert_eq!(seen, right);
    assert_eq!(tree.room(), wide(0.0, 3.0));
    tree.refit(&line(5.0));
    assert_eq!(tree, Tree::new(&line(5.0)));
    let none = Tree::new(&[]);
    assert_eq!(walk(&none).0, []);
    let [low, high] = none.room();
    assert!(low.cmpgt(high).all());
}

#[test]
fn a_box_that_is_of_no_use_leaves_out_all_in_it_and_no_more() {
    let rooms = [0.0, 1.0, 2.0, 3.0].map(|x| cube(DVec3::X * x, 0.25));
    let tree = Tree::new(&rooms);
    let mut asked = 0;
    let own = tree.seek(|[low, _]| {
        asked += 1;
        low.x < 0.5
    });
    assert_eq!(own.collect::<Vec<_>>(), [0]);
    assert_eq!(asked, 5);
    let within = |from: DVec3, to: DVec3| tree.within(from, to).collect::<Vec<_>>();
    let at = |x: f64| DVec3::new(x, 0.0, 0.0);
    assert_eq!(within(at(0.25), at(1.75)), [0, 1, 2]);
    assert_eq!(within(at(0.3), at(1.7)), [1]);
    for aside in [DVec3::Y, DVec3::NEG_Y, DVec3::Z, DVec3::NEG_Z] {
        assert_eq!(within(at(0.0) + aside, at(3.0) + aside), []);
    }
}

#[test]
fn the_first_guess_is_the_box_that_is_nearest_where_halves_do_not_mix() {
    let places = [0.0, 1.0, 2.0, 3.0, 4.0].map(|x| x * 2.0);
    for way in [DVec3::X, DVec3::Y, DVec3::Z] {
        let tree = Tree::new(&places.map(|x| cube(way * x, 0.25)));
        for (own, x) in places.into_iter().enumerate() {
            for off in [-0.6, 0.0, 0.6] {
                let at = way * (x + off) + (DVec3::ONE - way);
                assert_eq!(tree.guess(at), Some(own), "{way} {x} {off}");
            }
        }
    }
    let one = Tree::new(&[cube(DVec3::ZERO, 1.0)]);
    assert_eq!(one.guess(DVec3::X * 9.0), Some(0));
    let even = Tree::new(&[cube(DVec3::ZERO, 1.0), cube(DVec3::X * 4.0, 1.0)]);
    assert_eq!(even.guess(DVec3::X * 2.0), Some(0));
    assert_eq!(Tree::new(&[]).guess(DVec3::ZERO), None);
}
