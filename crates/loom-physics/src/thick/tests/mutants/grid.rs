use crate::thick::grid::{Grid, Shares};
use glam::{Mat3, Vec3};

const WIDE: f32 = 0.5;

fn spots() -> Vec<Vec3> {
    let each = (0_u8..40).map(f32::from);
    let each = each.map(|own| Vec3::new(own * 0.618, own * 0.414, own * 0.271));
    each.map(|at| (at - at.floor()) * 1.7 - 0.6).collect()
}

#[test]
fn a_place_shares_all_it_has_evenly_about_itself() {
    for at in spots() {
        let own = Shares::new(at, WIDE);
        let each = || own.counts.iter().zip(&own.off);
        let whole: Vec3 = own.counts.iter().sum();
        let first: Vec3 = each().map(|(count, off)| *count * *off).sum();
        let second: Vec3 = each().map(|(count, off)| *count * *off * *off).sum();
        assert!((whole - 1.0).length() < 1e-6, "{at}: {whole}");
        assert!(first.length() < 1e-6, "{at}: {first}");
        assert!(
            (second - WIDE * WIDE * 0.25).length() < 1e-6,
            "{at}: {second}"
        );
        assert!(own.counts.iter().all(|own| own.min_element() >= 0.0));
        let corner = (at + own.off[0]) / WIDE;
        assert!((corner - corner.round()).length() < 1e-5, "{at}: {corner}");
        let next = Shares::new(at + Vec3::Y * WIDE, WIDE);
        assert_ne!(own.key, next.key);
        let middle = at + own.off[1];
        assert_eq!(own.key, Shares::new(middle, WIDE).key);
    }
}

#[test]
fn what_goes_and_turns_alike_everywhere_does_so_after_a_step_on_the_grid() {
    let goes = Vec3::new(0.3, -1.2, 0.7);
    let turns = Mat3::from_cols(
        Vec3::new(0.5, 1.5, -0.4),
        Vec3::new(-2.0, 0.1, 0.9),
        Vec3::new(0.6, -0.8, -0.3),
    );
    let mut grid = Grid::default();
    let known: Vec<_> = spots()
        .into_iter()
        .map(|at| {
            let shares = Shares::new(at, WIDE);
            let cell = grid.cell(&shares);
            assert_eq!(grid.cell(&shares), cell);
            (at, shares, grid.corners(cell))
        })
        .collect();
    for _ in 0..2 {
        grid.clear();
        for (number, (at, shares, corners)) in (2_u16..).zip(&known) {
            let mass = f32::from(number) * 0.01;
            let push = (goes + turns * *at) * mass;
            grid.add(corners, shares, (push, mass, turns * mass));
        }
        let more = Vec3::new(0.0, -0.25, 0.0);
        grid.even(more);
        for (at, shares, corners) in &known {
            let (speed, by) = grid.at(corners, shares);
            let due = goes + turns * *at + more;
            assert!(speed.distance(due) < 1e-4, "{at}: {speed} for {due}");
            let by = by * (4.0 / (WIDE * WIDE));
            assert!(by.abs_diff_eq(turns, 1e-3), "{at}: {by}");
        }
    }
}

#[test]
fn a_corner_that_is_added_for_a_wall_lasts_a_step_and_is_no_other() {
    let mut grid = Grid::default();
    let shares = Shares::new(Vec3::ZERO, WIDE);
    let cell = grid.cell(&shares);
    let corners = grid.corners(cell);
    let mut all = corners.to_vec();
    let more = grid.more();
    all.push(more);
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 28);
    grid.one(more).unwrap().w = 3.0;
    assert!(grid.one(more + 1).is_none());
    grid.even(Vec3::X * 2.0);
    assert_eq!(grid.one(more).unwrap().x, 2.0);
    assert_eq!(grid.one(corners[0]).unwrap().x, 0.0);
    let far = Shares::new(Vec3::splat(9.0), WIDE);
    let other = grid.cell(&far);
    assert_ne!(other, cell);
    let others = grid.corners(other);
    assert!(others.contains(&more) && !others.contains(&corners[0]));
    assert_eq!(grid.one(more).unwrap().w, 0.0);
    assert_eq!(grid.more(), more + 27);
    grid.clear();
    assert!(grid.one(more + 27).is_none());
    assert_eq!(grid.one(more + 26).unwrap().w, 0.0);
    assert_eq!(grid.corners(7), [u32::MAX; 27]);
}
