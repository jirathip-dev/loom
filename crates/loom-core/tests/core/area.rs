use std::f32::consts::{FRAC_PI_2, PI};

use glam::Vec2;
use loom_core::{AreaShape, CellPos, NavGrid, TileCost};

fn cell(x: i32, z: i32) -> CellPos {
    CellPos::new(x, z)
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
