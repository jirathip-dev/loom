use glam::Vec2;
use loom_core::{CellPos, NavGrid, TileCost};

use crate::cases::Cases;

const PLAIN: TileCost = TileCost(10);

fn cell(x: i32, z: i32) -> CellPos {
    CellPos::new(x, z)
}

#[test]
fn a_world_path_over_open_ground_is_one_straight_leg() {
    let grid = NavGrid::new(cell(-5, -5), 12, 12, 2.0, PLAIN);
    let route = grid
        .find_world_path(Vec2::new(-4.0, -2.0), Vec2::new(6.0, 4.0))
        .unwrap_or_default();
    assert_eq!(route, vec![Vec2::new(-4.0, -2.0), Vec2::new(6.0, 4.0)]);
}

#[test]
fn a_blocked_end_snaps_to_the_nearest_walkable_cell() {
    let mut grid = NavGrid::new(cell(0, 0), 8, 8, 1.0, PLAIN);
    grid.set_cost(cell(5, 5), TileCost::IMPASSABLE);
    assert_eq!(grid.nearest_walkable(cell(5, 5)), Some(cell(4, 5)));
    let route = grid
        .find_world_path(Vec2::new(0.5, 0.5), Vec2::new(5.5, 5.5))
        .unwrap_or_default();
    assert_eq!(route.last().copied(), Some(grid.cell_to_world(cell(4, 5))));
}

#[test]
fn far_off_points_and_a_grid_at_the_edge_of_the_coordinates_do_not_overflow() {
    let grid = NavGrid::new(cell(0, 0), 4, 4, 1.0, PLAIN);
    for off in [Vec2::new(1e30, 0.0), Vec2::splat(-1e30)] {
        assert_eq!(grid.find_world_path(off, Vec2::splat(1.5)), None);
    }
    let edge = NavGrid::new(cell(i32::MAX - 3, i32::MAX - 3), 4, 4, 1.0, PLAIN);
    let far = cell(i32::MAX, i32::MAX);
    let path = edge.find_path(cell(i32::MAX - 3, i32::MAX - 3), far);
    assert_eq!(path.map(|p| p.len()), Some(4));
    assert_eq!(edge.nearest_walkable(far), Some(far));
    let mut walled = edge.clone();
    let m = i32::MAX;
    walled.fill_rect(cell(m - 2, m - 3), cell(m - 2, m - 1), TileCost::IMPASSABLE);
    let around = walled.find_path(cell(m - 3, m - 3), cell(m, m - 3));
    assert_eq!(around.map(|p| p.len()), Some(9));
}

#[test]
fn a_world_path_turns_only_at_the_gap_in_a_wall_and_ends_without_one() {
    let mut grid = NavGrid::new(cell(0, 0), 8, 4, 1.0, PLAIN);
    grid.fill_rect(cell(3, 0), cell(3, 1), TileCost::IMPASSABLE);
    let from = Vec2::new(0.1, 0.9);
    let to = Vec2::new(7.9, 0.1);
    let route = grid.find_world_path(from, to).unwrap_or_default();
    assert_eq!(route, [from, grid.cell_to_world(cell(3, 2)), to]);
    assert_world_route_clear(&grid, &route);
    grid.fill_rect(cell(3, 2), cell(3, 3), TileCost::IMPASSABLE);
    assert_eq!(grid.find_world_path(from, to), None);
}

#[test]
fn a_world_path_between_centres_never_grazes_a_wall_whatever_the_cell_size() {
    for size in [1.0, 0.1, 0.3, 0.37, 0.7, 1.1, 3.3] {
        for x in 0..40 {
            let z = 2 * x + 1;
            for wall in [cell(x + 1, z), cell(x, z + 1)] {
                let mut grid = NavGrid::new(cell(x, z), 3, 3, size, PLAIN);
                grid.set_cost(wall, TileCost::IMPASSABLE);
                let [a, b] = [cell(x, z), cell(x + 2, z + 2)].map(|c| grid.cell_to_world(c));
                for (from, to) in [(a, b), (b, a)] {
                    let route = grid.find_world_path(from, to).unwrap_or_default();
                    assert!(route.len() > 2, "size {size}, wall {wall:?}: {route:?}");
                }
            }
        }
    }
}

fn assert_world_route_clear(grid: &NavGrid, route: &[Vec2]) {
    for leg in route.windows(2) {
        for i in 1..64_u8 {
            let at = leg[0].lerp(leg[1], f32::from(i) / 64.0);
            assert!(
                grid.cost(grid.world_to_cell(at)).walkable(),
                "{leg:?} clips {at}"
            );
        }
    }
}

#[test]
fn an_off_centre_endpoint_does_not_cut_through_a_wall() {
    let mut grid = NavGrid::new(cell(0, 0), 6, 6, 1.0, TileCost(1));
    grid.set_cost(cell(0, 2), TileCost::IMPASSABLE);
    let (a, b) = (Vec2::new(0.05, 1.75), Vec2::new(5.5, 5.5));
    let mut pinch = NavGrid::new(cell(0, 0), 4, 2, 1.0, TileCost(1));
    pinch.set_cost(cell(0, 1), TileCost::IMPASSABLE);
    pinch.set_cost(cell(3, 0), TileCost::IMPASSABLE);
    let (c, d) = (Vec2::new(0.05, 0.95), Vec2::new(3.95, 1.01));
    for (grid, from, to) in [(&grid, a, b), (&grid, b, a), (&pinch, c, d)] {
        let route = grid.find_world_path(from, to).unwrap_or_default();
        let ends = (route.first().copied(), route.last().copied());
        assert_eq!(ends, (Some(from), Some(to)));
        assert_world_route_clear(grid, &route);
    }
}

#[test]
fn world_paths_across_random_walled_grids_never_clip_a_wall() {
    let mut cases = Cases::new(0x5EED);
    let mut checked = 0;
    for (low, size) in [(0_i16, 1.0), (-6, 2.0)].repeat(150) {
        let mut grid = NavGrid::new(cell(low.into(), low.into()), 12, 12, size, TileCost(1));
        for _ in 0..30 {
            let [x, z] = [0, 0].map(|_| i32::from(low) + i32::from(cases.below(12)));
            grid.set_cost(cell(x, z), TileCost::IMPASSABLE);
        }
        let mut along = || (f32::from(low) + f32::from(cases.below(1200)) / 100.0) * size;
        let [from, to] = [0, 0].map(|_| Vec2::new(along(), along()));
        if let Some(route) = grid.find_world_path(from, to) {
            assert_world_route_clear(&grid, &route);
            checked += 1;
        }
    }
    assert!(checked > 100, "expected plenty of reachable random routes");
}

#[test]
fn reach_and_sight_work_at_extreme_grid_coordinates() {
    let a = cell(i32::MAX - 1, i32::MIN);
    let b = cell(i32::MAX, i32::MIN + 1);
    let grid = NavGrid::new(a, 2, 2, 1.0, TileCost(u16::MAX));
    assert_eq!(grid.reachable(a, u32::MAX).cost(b), Some(91_749));
    assert!(grid.visible(a, b) && grid.visible(b, a));
}

#[test]
fn bug_164_a_path_whose_cost_reaches_u32_max_is_still_found() {
    let dearest = TileCost(u16::MAX);
    let grid = NavGrid::new(cell(0, 0), 65_539, 1, 1.0, dearest);
    for goal_x in [65_537, 65_538] {
        let path = grid.find_path(cell(0, 0), cell(goal_x, 0));
        assert_eq!(
            path.as_ref().map(Vec::len),
            Some(usize::try_from(goal_x + 1).unwrap_or(0))
        );
        assert_eq!(path.and_then(|p| p.last().copied()), Some(cell(goal_x, 0)));
    }
}
