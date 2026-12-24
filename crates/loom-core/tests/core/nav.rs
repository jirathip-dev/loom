use glam::Vec2;
use loom_core::{CellPos, NavGrid, TileCost};

const PLAIN: TileCost = TileCost(10);
const CHEAP: TileCost = TileCost(6);
const DEAR: TileCost = TileCost(16);

fn cell(x: i32, z: i32) -> CellPos {
    CellPos::new(x, z)
}

#[test]
fn routes_around_a_wall_without_cutting_corners() {
    let mut grid = NavGrid::new(cell(0, 0), 8, 8, 1.0, PLAIN);
    grid.fill_rect(cell(3, 0), cell(3, 5), TileCost::IMPASSABLE);
    let path = grid.find_path(cell(1, 2), cell(6, 2)).unwrap_or_default();
    assert!(path.len() > 6);
    assert_eq!(path.first().copied(), Some(cell(1, 2)));
    assert_eq!(path.last().copied(), Some(cell(6, 2)));
    assert!(path.iter().all(|&c| grid.cost(c).walkable()));
    for pair in path.windows(2) {
        if let [a, b] = pair {
            assert!(a.x.abs_diff(b.x) <= 1 && a.z.abs_diff(b.z) <= 1);
            if a.x != b.x && a.z != b.z {
                assert!(
                    grid.cost(cell(b.x, a.z)).walkable() && grid.cost(cell(a.x, b.z)).walkable()
                );
            }
        }
    }
}

#[test]
fn prefers_a_cheap_corridor_over_dear_ground() {
    let mut grid = NavGrid::new(cell(0, 0), 10, 6, 1.0, DEAR);
    grid.fill_rect(cell(0, 4), cell(9, 4), CHEAP);
    grid.fill_rect(cell(0, 1), cell(0, 4), CHEAP);
    grid.fill_rect(cell(9, 1), cell(9, 4), CHEAP);
    let path = grid.find_path(cell(0, 1), cell(9, 1)).unwrap_or_default();
    assert!(path.iter().any(|c| c.z == 4));
}

#[test]
fn the_same_grid_gives_the_same_route_among_equal_cost_ties() {
    let build = || NavGrid::new(cell(-4, -4), 9, 9, 1.0, PLAIN);
    let first = build().find_path(cell(-4, -4), cell(4, 1));
    assert!(first.is_some());
    for _ in 0..8 {
        assert_eq!(build().find_path(cell(-4, -4), cell(4, 1)), first);
    }
    let reverse = build().find_path(cell(4, 1), cell(-4, -4));
    assert_eq!(reverse.as_ref().map(Vec::len), first.as_ref().map(Vec::len));
}

fn price(grid: &NavGrid, path: &[CellPos]) -> u32 {
    path.windows(2)
        .map(|pair| match pair {
            [a, b] => {
                let scale = if a.x != b.x && a.z != b.z { 14 } else { 10 };
                (u32::from(grid.cost(*b).0) * scale / 10).max(1)
            }
            _ => 0,
        })
        .sum()
}

#[test]
fn finds_the_cheapest_route_when_cells_cost_less_than_the_estimate_assumed() {
    let mut grid = NavGrid::new(cell(0, 0), 4, 2, 1.0, TileCost(9));
    for c in [cell(2, 0), cell(3, 0), cell(0, 1)] {
        grid.set_cost(c, TileCost(1));
    }
    let path = grid.find_path(cell(0, 0), cell(3, 1)).unwrap_or_default();
    assert_eq!(price(&grid, &path), 20, "{path:?}");
}

#[test]
fn an_unreachable_goal_has_no_path() {
    let mut grid = NavGrid::new(cell(0, 0), 8, 8, 1.0, PLAIN);
    grid.fill_rect(cell(4, 0), cell(4, 7), TileCost::IMPASSABLE);
    assert_eq!(grid.find_path(cell(1, 1), cell(6, 6)), None);
    assert_eq!(
        grid.find_path(cell(1, 1), cell(4, 3)),
        None,
        "goal on a wall"
    );
    assert_eq!(
        grid.find_path(cell(1, 1), cell(20, 1)),
        None,
        "goal off the grid"
    );
    assert_eq!(
        grid.find_world_path(Vec2::new(1.5, 1.5), Vec2::new(6.5, 6.5)),
        None
    );
}

#[test]
fn a_diagonal_squeeze_between_two_walls_is_closed() {
    let mut grid = NavGrid::new(cell(0, 0), 2, 2, 1.0, PLAIN);
    grid.set_cost(cell(1, 0), TileCost::IMPASSABLE);
    grid.set_cost(cell(0, 1), TileCost::IMPASSABLE);
    assert_eq!(grid.find_path(cell(0, 0), cell(1, 1)), None);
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
    assert_eq!(
        grid.find_world_path(Vec2::new(1e30, 0.0), Vec2::new(1.5, 1.5)),
        None
    );
    assert_eq!(
        grid.find_world_path(Vec2::new(-1e30, -1e30), Vec2::new(1.5, 1.5)),
        None
    );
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
fn a_world_path_turns_only_at_the_gap_in_a_wall() {
    let mut grid = NavGrid::new(cell(0, 0), 8, 4, 1.0, PLAIN);
    grid.fill_rect(cell(3, 0), cell(3, 1), TileCost::IMPASSABLE);
    let from = Vec2::new(0.1, 0.9);
    let to = Vec2::new(7.9, 0.1);
    let route = grid.find_world_path(from, to).unwrap_or_default();
    assert_eq!(route, [from, grid.cell_to_world(cell(3, 2)), to]);
    assert_world_route_clear(&grid, &route);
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
    for pair in route.windows(2) {
        if let [a, b] = pair {
            let steps = 64_u16;
            for i in 1..steps {
                let t = f32::from(i) / f32::from(steps);
                let sample = a.lerp(*b, t);
                let c = grid.world_to_cell(sample);
                assert!(
                    grid.cost(c).walkable(),
                    "leg {a} -> {b} clips impassable cell {c:?} at {sample}"
                );
            }
        }
    }
}

#[test]
fn an_off_centre_endpoint_does_not_cut_through_a_wall() {
    let mut grid = NavGrid::new(cell(0, 0), 6, 6, 1.0, TileCost(1));
    grid.set_cost(cell(0, 2), TileCost::IMPASSABLE);
    let from = Vec2::new(0.05, 1.75);
    let to = Vec2::new(5.5, 5.5);

    let forward = grid.find_world_path(from, to).unwrap_or_default();
    assert_eq!(forward.first().copied(), Some(from));
    assert_eq!(forward.last().copied(), Some(to));
    assert_world_route_clear(&grid, &forward);

    let backward = grid.find_world_path(to, from).unwrap_or_default();
    assert_eq!(backward.first().copied(), Some(to));
    assert_eq!(backward.last().copied(), Some(from));
    assert_world_route_clear(&grid, &backward);

    let mut pinch = NavGrid::new(cell(0, 0), 4, 2, 1.0, TileCost(1));
    pinch.set_cost(cell(0, 1), TileCost::IMPASSABLE);
    pinch.set_cost(cell(3, 0), TileCost::IMPASSABLE);
    let p0 = Vec2::new(0.05, 0.95);
    let p1 = Vec2::new(3.95, 1.01);
    let route = pinch.find_world_path(p0, p1).unwrap_or_default();
    assert_eq!(route.first().copied(), Some(p0));
    assert_eq!(route.last().copied(), Some(p1));
    assert_world_route_clear(&pinch, &route);
}

#[test]
fn world_paths_across_random_walled_grids_never_clip_a_wall() {
    let mut state = 0x5EED_CAFE_1234_5678_u64;
    let mut next_u32 = || -> u32 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from(state >> 32).unwrap_or(0)
    };
    let mut checked = 0_u32;
    for trial in 0..300_u32 {
        let (ox, oz, cs) = if trial % 2 == 0 {
            (0, 0, 1.0_f32)
        } else {
            (-6, -6, 2.0_f32)
        };
        let mut grid = NavGrid::new(cell(ox, oz), 12, 12, cs, TileCost(1));
        for _ in 0..30 {
            let wx = ox + i32::try_from(next_u32() % 12).unwrap_or(0);
            let wz = oz + i32::try_from(next_u32() % 12).unwrap_or(0);
            grid.set_cost(cell(wx, wz), TileCost::IMPASSABLE);
        }
        let mut coord = |base: i32| {
            let frac = f32::from(u16::try_from(next_u32() % 1200).unwrap_or(0)) / 100.0;
            (f32::from(i16::try_from(base).unwrap_or(0)) + frac) * cs
        };
        let from = Vec2::new(coord(ox), coord(oz));
        let to = Vec2::new(coord(ox), coord(oz));
        if let Some(route) = grid.find_world_path(from, to) {
            assert_world_route_clear(&grid, &route);
            checked += 1;
        }
    }
    assert!(checked > 100, "expected plenty of reachable random routes");
}

#[test]
fn reach_is_inclusive_and_frozen_when_the_grid_changes() {
    let start = cell(-1, -1);
    let mut grid = NavGrid::new(start, 3, 3, 1.0, PLAIN);
    let goal = cell(0, 0);
    assert_eq!(
        grid.reachable(start, 0).cells().collect::<Vec<_>>(),
        [(start, 0)]
    );
    assert_eq!(grid.reachable(start, 13).path_to(goal), None);
    let saved = grid.reachable(start, 14);
    assert_eq!(saved.path_to(goal), Some(vec![start, goal]));
    grid.set_cost(cell(-1, 0), TileCost::IMPASSABLE);
    assert_eq!(saved.cost(goal), Some(14));
    assert_eq!(grid.reachable(start, 14).cost(goal), None);
    assert_eq!(grid.reachable(start, 20).cost(goal), Some(20));
    assert_eq!(grid.reachable(cell(-1, 0), 20).cells().len(), 0);
    assert_eq!(grid.reachable(cell(-1, -2), u32::MAX).cells().len(), 0);
}

#[test]
fn reach_matches_shortest_route_prices_on_every_three_by_three_wall_pattern() {
    let start = cell(1, 1);
    for mask in 0..512_u32 {
        let mut grid = NavGrid::new(cell(0, 0), 3, 3, 1.0, PLAIN);
        for i in 0..9 {
            let weight = if mask & (1 << i) != 0 {
                TileCost::IMPASSABLE
            } else if i % 2 == 0 {
                CHEAP
            } else {
                DEAR
            };
            grid.set_cost(cell(i % 3, i / 3), weight);
        }
        let budget = 28;
        let reach = grid.reachable(start, budget);
        assert_eq!(reach, grid.reachable(start, budget));
        for i in 0..9 {
            let goal = cell(i % 3, i / 3);
            let expected = grid
                .find_path(start, goal)
                .map(|p| price(&grid, &p))
                .filter(|&cost| cost <= budget);
            assert_eq!(reach.cost(goal), expected);
            assert_eq!(
                reach.path_to(goal).map(|p| {
                    assert_eq!(p.first(), Some(&start));
                    assert_eq!(p.last(), Some(&goal));
                    price(&grid, &p)
                }),
                expected
            );
        }
    }
}

#[test]
fn visibility_is_symmetric_and_ignores_cost_but_respects_grazing_corners() {
    let a = cell(-2, -2);
    let b = cell(2, 2);
    let mut grid = NavGrid::new(a, 5, 5, 0.25, PLAIN);
    grid.set_cost(cell(0, 0), TileCost(u16::MAX));
    assert!(grid.visible(a, b) && grid.visible(b, a));
    assert!(grid.visible(a, a));
    assert!(!grid.visible(a, cell(3, 3)));
    grid.set_cost(cell(-1, 0), TileCost::IMPASSABLE);
    assert!(!grid.visible(a, b));
    assert!(!grid.visible(b, a));
    assert!(!grid.visible(cell(-1, 0), cell(-1, 0)));
    for i in 0..25 {
        for j in 0..25 {
            let from = cell(i % 5 - 2, i / 5 - 2);
            let to = cell(j % 5 - 2, j / 5 - 2);
            assert_eq!(grid.visible(from, to), grid.visible(to, from));
        }
    }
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
