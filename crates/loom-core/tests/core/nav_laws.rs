use std::collections::BTreeMap;

use glam::Vec2;
use loom_core::{
    AreaShape, CellPos, Explored, LimitReached, NavGrid, Seen, TileCost, Viewer, cheapest_route,
    reach_within,
};

use crate::cases::Cases;

const PRICES: [u16; 9] = [0, 0, 1, 3, 7, 10, 10, 16, u16::MAX];

fn cell(x: i32, z: i32) -> CellPos {
    CellPos::new(x, z)
}

struct Plan {
    grid: NavGrid,
    size: f32,
    cells: BTreeMap<CellPos, u16>,
}

impl Plan {
    fn draw(cases: &mut Cases, prices: &[u16]) -> Self {
        let sides = (1 + cases.below(7), 1 + cases.below(7));
        Self::sized(cases, sides, prices)
    }

    fn sized(cases: &mut Cases, (width, height): (u16, u16), prices: &[u16]) -> Self {
        let origin = cell(-i32::from(cases.below(9)), i32::from(cases.below(9)) - 3);
        let size = cases.pick(&[1.0, 0.5, 2.0, 0.3]);
        let mut grid = NavGrid::new(origin, width.into(), height.into(), size, TileCost(10));
        let mut cells = BTreeMap::new();
        for x in 0..i32::from(width) {
            for z in 0..i32::from(height) {
                let (at, price) = (cell(origin.x + x, origin.z + z), cases.pick(prices));
                grid.set_cost(at, TileCost(price));
                cells.insert(at, price);
            }
        }
        Self { grid, size, cells }
    }

    fn price(&self, at: CellPos) -> u32 {
        self.cells.get(&at).copied().unwrap_or(0).into()
    }

    fn step(&self, a: CellPos, b: CellPos) -> Option<u32> {
        let (dx, dz) = (a.x.abs_diff(b.x), a.z.abs_diff(b.z));
        let corners = [b, cell(a.x, b.z), cell(b.x, a.z)];
        let open = corners.iter().all(|&c| self.price(c) > 0);
        let tenths = [10, 14][usize::from(dx + dz == 2)];
        (open && dx.max(dz) == 1).then(|| (self.price(b) * tenths / 10).max(1))
    }

    fn steps(&self, at: CellPos) -> impl Iterator<Item = (CellPos, u32)> {
        let step = move |&to| Some((to, self.step(at, to)?));
        self.cells.keys().rev().filter_map(step)
    }

    fn cheapest(&self, start: CellPos) -> BTreeMap<CellPos, u32> {
        let mut best = BTreeMap::new();
        if self.price(start) > 0 {
            best.insert(start, 0);
        }
        loop {
            let before = best.clone();
            for (&a, &here) in &before {
                for &b in self.cells.keys() {
                    if let Some(step) = self.step(a, b) {
                        let there = best.entry(b).or_insert(u32::MAX);
                        *there = (*there).min(here + step);
                    }
                }
            }
            if best == before {
                return best;
            }
        }
    }

    fn guess(&self, at: CellPos, goal: CellPos) -> u32 {
        let floor = self.cells.values().filter(|&&price| price > 0).min();
        let floor = u32::from(*floor.unwrap());
        let (dx, dz) = (at.x.abs_diff(goal.x), at.z.abs_diff(goal.z));
        dx.min(dz) * (floor * 14 / 10).max(1) + dx.abs_diff(dz) * floor
    }

    fn best_first(&self, start: CellPos, goal: CellPos) -> Vec<CellPos> {
        let mut routes = BTreeMap::from([(start, (0, vec![start]))]);
        let mut open = vec![(0, 0, start)];
        loop {
            let next = *open.iter().min().unwrap();
            open.retain(|&entry| entry != next);
            let (cost, route) = routes[&next.2].clone();
            if next.2 == goal {
                return route;
            }
            for &to in self.cells.keys() {
                let Some(step) = self.step(next.2, to) else {
                    continue;
                };
                if routes.get(&to).is_none_or(|&(seen, _)| cost + step < seen) {
                    let route = route.iter().copied().chain([to]).collect();
                    routes.insert(to, (cost + step, route));
                    let guess = self.guess(to, goal);
                    open.push((cost + step + guess, guess, to));
                }
            }
        }
    }

    fn walked(&self, path: &[CellPos]) -> u32 {
        let steps = path.windows(2).map(|pair| self.step(pair[0], pair[1]));
        steps.map(|step| step.expect("a legal step")).sum()
    }

    fn sees(&self, a: CellPos, b: CellPos) -> bool {
        let open = |at| self.price(at) > 0;
        open(a) && open(b) && self.cells.keys().all(|&c| open(c) || !touches(a, b, c))
    }

    fn around(&self) -> Vec<CellPos> {
        let beside =
            |&CellPos { x, z }: &CellPos| (0..9).map(move |i| (x + i % 3 - 1, z + i / 3 - 1));
        let mut cells: Vec<_> = self.cells.keys().flat_map(beside).collect();
        cells.sort_unstable();
        cells.dedup();
        cells.into_iter().map(|(x, z)| cell(x, z)).collect()
    }
}

fn touches(a: CellPos, b: CellPos, c: CellPos) -> bool {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let between = |a: i32, b: i32, c: i32| (2 * a.min(b) - 1..=2 * a.max(b) + 1).contains(&(2 * c));
    let off = 2 * (dx * (c.z - a.z) - dz * (c.x - a.x));
    between(a.x, b.x, c.x) && between(a.z, b.z, c.z) && off.abs() <= dx.abs() + dz.abs()
}

#[test]
fn routes_and_reach_cost_what_relaxing_every_step_costs() {
    let mut cases = Cases::new(154);
    let mut routed = 0;
    for _ in 0..150 {
        let plan = Plan::draw(&mut cases, &PRICES);
        let around = plan.around();
        let start = cases.pick(&around);
        let best = plan.cheapest(start);
        let budget = u32::from(cases.below(60));
        let near = plan.grid.reachable(start, budget);
        let within = best.iter().map(|(&c, &cost)| (c, cost));
        assert!(near.cells().eq(within.filter(|&(_, cost)| cost <= budget)));
        if plan.price(start) > 0 {
            let described = |limit| reach_within(start, budget, limit, |at| plan.steps(at));
            let opened = near.cells().len();
            assert_eq!(described(opened), Ok(near.clone()));
            assert_eq!(described(opened - 1), Err(LimitReached));
        }
        for (at, cost) in near.cells() {
            let path = near.path_to(at).unwrap();
            assert_eq!((path[0], path[path.len() - 1]), (start, at));
            assert_eq!(plan.walked(&path), cost);
        }
        for goal in around {
            assert_eq!(
                plan.grid.cost(goal).0,
                plan.cells.get(&goal).copied().unwrap_or(0)
            );
            let path = plan.grid.find_path(start, goal);
            let cost = path.as_ref().map(|path| plan.walked(path));
            assert_eq!(cost, best.get(&goal).copied(), "{start:?} to {goal:?}");
            if let Some(path) = path {
                assert_eq!((path[0], path[path.len() - 1]), (start, goal));
                routed += 1;
            }
        }
    }
    assert!(routed > 500, "{routed}");
}

#[test]
fn equal_routes_are_settled_by_the_guess_and_then_by_cell_order() {
    let mut cases = Cases::new(164);
    let mut routed = 0;
    for round in 0..400 {
        let prices: &[u16] = [&[7][..], &[0, 5, 5, 5], &[10, 20], &[0, 3, 3, 4]][round % 4];
        let sides = (6 + cases.below(5), 6 + cases.below(5));
        let plan = Plan::sized(&mut cases, sides, prices);
        let cells: Vec<_> = plan.cells.keys().copied().collect();
        let (start, goal) = (cases.pick(&cells), cases.pick(&cells));
        if let Some(path) = plan.grid.find_path(start, goal) {
            assert_eq!(path, plan.best_first(start, goal), "{:?}", plan.cells);
            routed += u32::from(path.len() > 3);
            let guess = |at| plan.guess(at, goal);
            let described = cheapest_route(start, goal, usize::MAX, guess, |at| plan.steps(at));
            let cost = plan.walked(&path);
            assert_eq!(described, Ok(Some((path, cost))));
        }
    }
    assert!(routed > 60, "{routed}");
}

#[test]
fn sight_is_a_segment_that_touches_no_wall() {
    let mut cases = Cases::new(155);
    let (mut clear, mut hidden) = (0, 0);
    for _ in 0..80 {
        let plan = Plan::draw(&mut cases, &[0, 1, 1, 9, 9, u16::MAX, 5, 5]);
        let around = plan.around();
        for (a, b) in around
            .iter()
            .flat_map(|&a| around.iter().map(move |&b| (a, b)))
        {
            let expected = plan.sees(a, b);
            assert_eq!(plan.grid.visible(a, b), expected, "{a:?} to {b:?}");
            clear += u32::from(expected);
            hidden += u32::from(!expected);
        }
    }
    assert!(clear > 5_000 && hidden > 5_000, "{clear} and {hidden}");
}

#[test]
fn a_snapped_cell_is_the_nearest_open_one_of_the_first_ring_that_has_one() {
    let mut cases = Cases::new(156);
    for _ in 0..200 {
        let plan = Plan::draw(&mut cases, &[0, 0, 0, 0, 0, 0, 4]);
        for at in plan.around() {
            let open = plan.cells.iter().filter(|&(_, &price)| price > 0);
            let ranked = open.map(|(&c, _)| {
                let (dx, dz) = (c.x.abs_diff(at.x), c.z.abs_diff(at.z));
                (dx.max(dz), dx * dx + dz * dz, c)
            });
            let expected = ranked.min().filter(|&(ring, _, _)| ring <= 3);
            assert_eq!(plan.grid.nearest_walkable(at), expected.map(|(_, _, c)| c));
        }
    }
}

#[test]
fn a_filled_rectangle_is_every_cell_between_its_corners_in_any_order() {
    let mut cases = Cases::new(157);
    for _ in 0..200 {
        let mut plan = Plan::draw(&mut cases, &PRICES);
        let around = plan.around();
        let (a, b) = (cases.pick(&around), cases.pick(&around));
        plan.grid.fill_rect(a, b, TileCost(77));
        for at in around {
            let inside = (a.x.min(b.x)..=a.x.max(b.x)).contains(&at.x)
                && (a.z.min(b.z)..=a.z.max(b.z)).contains(&at.z);
            let old = plan.cells.get(&at).copied();
            let expected = old.map_or(0, |old| if inside { 77 } else { old });
            assert_eq!(plan.grid.cost(at).0, expected);
        }
    }
}

#[test]
fn a_cell_centre_falls_in_its_cell_and_a_broken_point_in_the_first() {
    let mut cases = Cases::new(158);
    for _ in 0..200 {
        let plan = Plan::draw(&mut cases, &[1]);
        for at in plan.around() {
            let world = plan.grid.cell_to_world(at);
            assert_eq!(plan.grid.world_to_cell(world), at);
            let wanted = [at.x, at.z].map(|v| (f64::from(v) + 0.5) * f64::from(plan.size));
            assert!((f64::from(world.x) - wanted[0]).abs() < 1e-5);
            assert!((f64::from(world.y) - wanted[1]).abs() < 1e-5);
        }
        let first = *plan.cells.keys().next().unwrap();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(plan.grid.world_to_cell(Vec2::new(bad, 9.0)), first);
            assert_eq!(plan.grid.world_to_cell(Vec2::new(9.0, bad)), first);
        }
    }
    for size in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let grid = NavGrid::new(cell(0, 0), 3, 3, size, TileCost(1));
        assert_eq!(
            grid.cell_to_world(cell(1, 2)),
            Vec2::new(1.5, 2.5),
            "{size}"
        );
    }
}

fn shape(cases: &mut Cases, plan: &Plan) -> AreaShape {
    let around = plan.around();
    let (a, b) = (cases.pick(&around), cases.pick(&around));
    let mut size = |most| f32::from(cases.below(most)) / 4.0;
    let (first, second) = (size(30), size(30));
    let toward = Vec2::new(size(40) - 5.0, size(40) - 5.0);
    let angle = size(28);
    match cases.below(4) {
        0 => AreaShape::Circle {
            centre: a,
            radius: first,
        },
        1 => AreaShape::Ring {
            centre: a,
            inner: first.min(second),
            outer: first.max(second),
        },
        2 => AreaShape::Cone {
            apex: a,
            toward,
            angle,
            range: first,
        },
        _ => AreaShape::Line {
            from: a,
            to: b,
            width: second,
        },
    }
}

fn holds(shape: &AreaShape, at: CellPos) -> Option<bool> {
    let from = |c: CellPos| (f64::from(at.x - c.x), f64::from(at.z - c.z));
    let near = |v: f64| v.abs() < 1e-5;
    match *shape {
        AreaShape::Circle { centre, radius } => {
            let (x, z) = from(centre);
            Some(x * x + z * z <= f64::from(radius).powi(2))
        }
        AreaShape::Ring {
            centre,
            inner,
            outer,
        } => {
            let (x, z) = from(centre);
            let ring = f64::from(inner).powi(2)..=f64::from(outer).powi(2);
            Some(ring.contains(&(x * x + z * z)))
        }
        AreaShape::Cone {
            apex,
            toward,
            angle,
            range,
        } => {
            let (x, z) = from(apex);
            if toward == Vec2::ZERO || x * x + z * z > f64::from(range).powi(2) {
                return Some(false);
            }
            if (x, z) == (0.0, 0.0) {
                return Some(true);
            }
            let turn = z.atan2(x) - f64::from(toward.y).atan2(f64::from(toward.x));
            let spare = f64::from(angle) / 2.0 - turn.sin().atan2(turn.cos()).abs();
            (!near(spare)).then_some(spare > 0.0)
        }
        AreaShape::Line {
            from: a,
            to: b,
            width,
        } => {
            let (x, z) = from(a);
            let (dx, dz) = (f64::from(b.x - a.x), f64::from(b.z - a.z));
            let (half, length) = (f64::from(width).max(1.0) / 2.0, dx.hypot(dz));
            if length == 0.0 {
                return Some(x.hypot(z) <= half);
            }
            let (run, off) = ((x * dx + z * dz) / length, (z * dx - x * dz).abs() / length);
            let along = run > -1e-9 && run < length + 1e-9;
            if along && near(off - half) {
                return None;
            }
            Some(along && off <= half)
        }
    }
}

#[test]
fn an_area_is_the_cells_a_scan_of_the_whole_grid_finds_in_the_shape() {
    let mut cases = Cases::new(159);
    let mut found = [0_usize; 4];
    for _ in 0..4_000 {
        let plan = Plan::draw(&mut cases, &[0, 1, 1, 1, 1]);
        let shape = shape(&mut cases, &plan);
        let kind = match shape {
            AreaShape::Circle { .. } => 0,
            AreaShape::Ring { .. } => 1,
            AreaShape::Cone { .. } => 2,
            AreaShape::Line { .. } => 3,
        };
        for at in plan.around() {
            if let Some(expected) = holds(&shape, at) {
                assert_eq!(shape.contains(at), expected, "{at:?} in {shape:?}");
            }
        }
        let scan = plan.cells.keys().copied().filter(|&at| shape.contains(at));
        let scan: Vec<_> = scan.collect();
        assert_eq!(plan.grid.area(&shape, None), scan, "{shape:?}");
        found[kind] += scan.len();
        let eye = cases.pick(&plan.around());
        let seen: Vec<_> = scan.into_iter().filter(|&at| plan.sees(eye, at)).collect();
        assert_eq!(plan.grid.area(&shape, Some(eye)), seen, "{shape:?}");
    }
    assert!(found.iter().all(|&cells| cells > 2_000), "{found:?}");
}

#[test]
fn explored_cells_are_those_in_sight_and_the_walls_beside_them() {
    let mut cases = Cases::new(160);
    let (mut now_seen, mut remembered) = (0, 0);
    for round in 0..80 {
        let sides = [(5, 6), (13, 11), (11, 12), (16, 4)][round % 4];
        let plan = Plan::sized(&mut cases, sides, &[0, 1, 1, 1, 1, 1]);
        let around = plan.around();
        let mut explored = Explored::over(&plan.grid);
        let mut ever = Vec::new();
        for _ in 0..3 {
            let mut now = Vec::new();
            let viewers: Vec<Viewer> = (0..cases.below(3))
                .map(|_| Viewer {
                    cell: cases.pick(&around),
                    radius: f32::from(cases.below(24)) / 4.0,
                })
                .collect();
            for viewer in &viewers {
                let within = |c: CellPos| {
                    let (dx, dz) = (c.x.abs_diff(viewer.cell.x), c.z.abs_diff(viewer.cell.z));
                    f64::from(dx * dx + dz * dz) <= f64::from(viewer.radius).powi(2)
                };
                let lit = |&c: &CellPos| within(c) && plan.sees(viewer.cell, c);
                let lit: Vec<_> = plan.cells.keys().copied().filter(lit).collect();
                let beside = |c: CellPos| {
                    let next = |d: &CellPos| c.x.abs_diff(d.x).max(c.z.abs_diff(d.z)) == 1;
                    plan.price(c) == 0 && within(c) && lit.iter().any(next)
                };
                now.extend(around.iter().copied().filter(|&c| beside(c)));
                now.extend(&lit);
            }
            explored.look(&plan.grid, &viewers);
            ever.extend(now.iter().copied());
            for &at in &around {
                let expected = if !plan.cells.contains_key(&at) {
                    Seen::Never
                } else if now.contains(&at) {
                    now_seen += 1;
                    Seen::Now
                } else if ever.contains(&at) {
                    remembered += 1;
                    Seen::Before
                } else {
                    Seen::Never
                };
                assert_eq!(explored.seen(at), expected, "{at:?} by {viewers:?}");
            }
        }
    }
    assert!(
        now_seen > 500 && remembered > 500,
        "{now_seen} {remembered}"
    );
}
