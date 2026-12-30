use super::{BTreeMap, Bare, Holds, Search};
use crate::touch::tests::things::{moved, plain, sides, still};
use crate::touch::{Level, Posed, Touchable};
use glam::Vec3;

fn kept<H>(search: &Search<'_, H>) -> usize {
    let Search {
        one: _,
        other: _,
        holds: _,
        slack: _,
        crossing: _,
        ahead,
        turn: _,
        deep: _,
        best: _,
    } = search;
    ahead.len()
}

fn searched(one: &Posed, other: &Posed) -> (usize, usize, f64) {
    let slack = Level::Exact.slack();
    let there = Bare::new(other.skin.body(), slack.nearest).unwrap();
    let mut search = Search {
        one: one.skin.body(),
        holds: there.holds().unwrap(),
        other: there,
        slack,
        crossing: true,
        ahead: BTreeMap::new(),
        turn: 0,
        deep: 0.0,
        best: None,
    };
    search.node(0, f64::INFINITY);
    let mut most = kept(&search);
    while search.step() {
        most = most.max(kept(&search));
    }
    (most, search.turn, search.deep)
}

#[test]
fn a_wide_shallow_contact_keeps_no_part_it_is_done_with() {
    let (points, triangles) = sides(Vec3::new(0.5, 0.05, 0.5));
    let slab = moved(&Touchable::hull(&points, &triangles, 0.0), Vec3::Y * 0.049);
    for cells in [16_u8, 32, 64] {
        let ground = still(&plain(1.05, 2.1 / f32::from(cells)));
        for (name, [one, other]) in [("slab", [&slab, &ground]), ("ground", [&ground, &slab])] {
            let (most, all, deep) = searched(one, other);
            let name = format!("{name}, {cells} cells: {most} of {all}");
            assert!((deep - 0.001).abs() < 1e-6, "{name}: {deep}");
            assert!(all > 50_000 && most * 5 < all, "{name}");
            assert!(most < 1 << 16, "{name}");
        }
    }
}
