use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::Vec2;
use loom_core::{AreaShape, CellPos, NavGrid, TileCost};

fn cell(x: i32, z: i32) -> CellPos {
    CellPos::new(x, z)
}

fn open(side: u32) -> NavGrid {
    let half = i32::try_from(side / 2).unwrap();
    NavGrid::new(cell(-half, -half), side, side, 1.0, TileCost(10))
}

fn cone(toward: Vec2, angle: f32, range: f32) -> AreaShape {
    AreaShape::Cone {
        apex: cell(0, 0),
        toward,
        angle,
        range,
    }
}

#[test]
fn circles_and_rings_split_the_same_cells_and_mirror_each_other() {
    let grid = open(15);
    for tenths in 0..60_u16 {
        let radius = f32::from(tenths) / 10.0;
        let circle = |centre| AreaShape::Circle { centre, radius };
        let ring = AreaShape::Ring {
            centre: cell(0, 0),
            inner: radius,
            outer: 6.0,
        };
        let inside = grid.area(&circle(cell(0, 0)), None);
        assert!(inside.is_sorted());
        for c in grid.area(&circle(cell(0, 0)), None) {
            assert!(circle(c).contains(cell(0, 0)));
            assert!(inside.contains(&cell(-c.x, c.z)) && inside.contains(&cell(c.z, c.x)));
        }
        let full = AreaShape::Circle {
            centre: cell(0, 0),
            radius: 6.0,
        };
        for c in grid.area(&full, None) {
            assert!(inside.contains(&c) || ring.contains(c));
        }
    }
    let plus = AreaShape::Circle {
        centre: cell(7, 0),
        radius: 1.0,
    };
    assert_eq!(
        grid.area(&plus, None),
        [cell(6, 0), cell(7, -1), cell(7, 0), cell(7, 1)],
        "cells off the grid are left out"
    );
}

#[test]
fn a_cone_keeps_its_edges_and_opens_into_a_circle() {
    let grid = open(9);
    let quarter = grid.area(&cone(Vec2::X, FRAC_PI_2, 3.0), None);
    let expected: Vec<_> = grid
        .area(&cone(Vec2::X, TAU, 3.0), None)
        .into_iter()
        .filter(|c| c.x >= c.z.abs())
        .collect();
    assert_eq!(quarter, expected);
    assert!(quarter.contains(&cell(2, 2)) && quarter.contains(&cell(2, -2)));
    let half = grid.area(&cone(Vec2::NEG_Y * 9.0, PI, 3.0), None);
    assert!(half.iter().all(|c| c.z <= 0) && half.contains(&cell(3, 0)));
    let round = AreaShape::Circle {
        centre: cell(0, 0),
        radius: 3.0,
    };
    assert_eq!(
        grid.area(&cone(Vec2::ONE, 99.0, 3.0), None),
        grid.area(&round, None)
    );
}

#[test]
fn a_line_is_unbroken_the_same_both_ways_and_as_wide_as_asked() {
    let grid = open(17);
    for i in 0..289 {
        let to = cell(i % 17 - 8, i / 17 - 8);
        let line = |from, to, width| AreaShape::Line { from, to, width };
        let cells = grid.area(&line(cell(0, 0), to, 0.0), None);
        assert!(cells.contains(&cell(0, 0)) && cells.contains(&to));
        assert_eq!(cells, grid.area(&line(to, cell(0, 0), 0.0), None));
        let longest = to.x.abs().max(to.z.abs());
        for step in 0..=longest {
            let on = |c: &CellPos| c.x.abs().max(c.z.abs()) == step;
            assert!(cells.iter().any(on), "{to:?} breaks at {step}");
        }
    }
    let wide = AreaShape::Line {
        from: cell(-2, 0),
        to: cell(2, 0),
        width: 3.0,
    };
    assert_eq!(grid.area(&wide, None).len(), 15);
}

#[test]
fn sight_drops_what_a_wall_hides_and_the_wall() {
    let mut grid = open(7);
    grid.fill_rect(cell(1, -3), cell(1, 3), TileCost::IMPASSABLE);
    let shape = AreaShape::Circle {
        centre: cell(0, 0),
        radius: 3.0,
    };
    let all = grid.area(&shape, None);
    let seen = grid.area(&shape, Some(cell(0, 0)));
    assert!(all.contains(&cell(1, 0)) && all.contains(&cell(3, 0)));
    let near: Vec<_> = all.into_iter().filter(|c| c.x <= 0).collect();
    assert_eq!(seen, near);
}

#[test]
fn broken_and_enormous_shapes_are_empty_or_the_whole_grid() {
    let corner = cell(i32::MAX - 1, i32::MIN);
    let grid = NavGrid::new(corner, 2, 2, 1.0, TileCost(10));
    let circle = |radius| AreaShape::Circle {
        centre: corner,
        radius,
    };
    for bad in [f32::NAN, f32::INFINITY, -0.5] {
        assert_eq!(grid.area(&circle(bad), None), []);
        assert_eq!(grid.area(&cone(Vec2::X, bad, 1.0), None), []);
        assert_eq!(grid.area(&cone(Vec2::splat(bad) * 0.0, 1.0, 1.0), None), []);
        assert!(!cone(Vec2::X, 1.0, bad).contains(cell(0, 0)));
    }
    assert_eq!(grid.area(&circle(f32::MAX), None).len(), 4);
    let across = AreaShape::Line {
        from: cell(i32::MIN, i32::MAX),
        to: cell(i32::MAX, i32::MIN),
        width: 1.0,
    };
    assert!(grid.area(&across, None).contains(&cell(i32::MAX, i32::MIN)));
    let none = NavGrid::new(corner, 0, 5, 1.0, TileCost(10));
    assert_eq!(none.area(&circle(f32::MAX), None), []);
}

#[test]
fn a_cone_stays_narrow_a_long_way_out() {
    let ray = cone(Vec2::X, 0.0, 200_000.0);
    let diagonal = cone(Vec2::ONE, 0.0, 200_000.0);
    for far in [1, 707, 708, 5_000, 100_000] {
        assert!(ray.contains(cell(far, 0)) && diagonal.contains(cell(far, far)));
        assert!(!ray.contains(cell(far, 1)) && !ray.contains(cell(far, -1)));
        assert!(!diagonal.contains(cell(far, far + 1)));
        assert!(!ray.contains(cell(-far, 0)));
        let quarter = cone(Vec2::X, FRAC_PI_2, 200_000.0);
        assert!(quarter.contains(cell(far, far)) && quarter.contains(cell(far, -far)));
        assert!(!quarter.contains(cell(far, far + 1)));
        let half = cone(Vec2::X, PI, 200_000.0);
        assert!(half.contains(cell(0, far)) && !half.contains(cell(-1, far)));
    }
}

#[test]
fn an_area_is_every_cell_its_shape_holds_and_no_other() {
    let grid = open(21);
    let (centre, sizes) = (cell(1, -2), [0.0, 0.4, 1.0, 2.5, 6.4]);
    let whole = grid.area(
        &AreaShape::Circle {
            centre,
            radius: 99.0,
        },
        None,
    );
    let mut shapes = Vec::new();
    for a in sizes {
        shapes.push(AreaShape::Circle { centre, radius: a });
        for b in sizes {
            shapes.push(AreaShape::Ring {
                centre,
                inner: a,
                outer: b,
            });
            shapes.push(cone(Vec2::new(a, 1.0 - b), b, 6.4));
            for to in [centre, cell(-4, 3), cell(5, -2), cell(2, 6)] {
                shapes.push(AreaShape::Line {
                    from: centre,
                    to,
                    width: a,
                });
            }
        }
    }
    for shape in shapes {
        let scan: Vec<_> = whole
            .iter()
            .copied()
            .filter(|&c| shape.contains(c))
            .collect();
        assert_eq!(grid.area(&shape, None), scan, "{shape:?}");
    }
}
