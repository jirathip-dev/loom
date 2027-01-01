#![forbid(unsafe_code)]

use std::cell::Cell;
use std::error::Error;
use std::hint::black_box;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use loom_core::{
    CellPos, LayerCell, LayerId, LayeredNav, NavGrid, NavLink, TileCost, cheapest_route,
    reach_within,
};

const SAMPLES: usize = 11;
const SAMPLE: Duration = Duration::from_millis(4);
const FLOOR: TileCost = TileCost(10);
const WALL: TileCost = TileCost::IMPASSABLE;

type Block = [i32; 3];
type Outcome = Result<(), Box<dyn Error>>;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Open,
    Winding,
    ShutIn,
}

impl Way {
    const fn name(self) -> &'static str {
        match self {
            Self::Open => "straight",
            Self::Winding => "winding",
            Self::ShutIn => "shut in",
        }
    }

    fn walled(self, side: i32, x: i32, z: i32) -> bool {
        match self {
            Self::Open => false,
            Self::Winding => {
                let gap = if z % 8 == 3 { side - 1 } else { 0 };
                z % 4 == 3 && x != gap
            }
            Self::ShutIn => x.max(z) < side && x.min(z) == side - 2,
        }
    }

    fn check(self, found: bool) -> Outcome {
        if found == (self == Self::ShutIn) {
            return Err(format!("a route that is {} was found: {found}", self.name()).into());
        }
        Ok(())
    }
}

fn time<T: PartialEq>(name: &str, opened: usize, search: impl Fn() -> T) -> Outcome {
    let start = Instant::now();
    let expected = search();
    let once = start.elapsed().max(Duration::from_nanos(1));
    let runs = u32::try_from(SAMPLE.as_nanos() / once.as_nanos())?.max(1);
    let mut samples = Vec::new();
    for _ in 0..SAMPLES {
        let start = Instant::now();
        for _ in 0..runs {
            black_box(search());
        }
        samples.push(start.elapsed() / runs);
        if search() != expected {
            return Err("a search gave two answers".into());
        }
    }
    samples.sort_unstable();
    let median = samples.get(SAMPLES / 2).ok_or("no samples")?;
    let each = median.as_nanos() / u128::try_from(opened.max(1))?;
    writeln!(
        io::stdout().lock(),
        "{name:<32} {opened:>6} opened  {median:>12.2?}  {each:>5} ns each"
    )?;
    Ok(())
}

fn field(side: i32, way: Way) -> Result<NavGrid, Box<dyn Error>> {
    let wide = u32::try_from(side)?;
    let mut grid = NavGrid::new(CellPos::new(0, 0), wide, wide, 1.0, FLOOR);
    for (x, z) in (0..side).flat_map(|x| (0..side).map(move |z| (x, z))) {
        if way.walled(side, x, z) {
            grid.set_cost(CellPos::new(x, z), WALL);
        }
    }
    Ok(grid)
}

fn opened(
    nav: &LayeredNav,
    [start, goal]: [LayerCell; 2],
    way: Way,
) -> Result<usize, Box<dyn Error>> {
    let count = Cell::new(0);
    let apart = |at: LayerCell| {
        let (dx, dz) = (
            at.cell.x.abs_diff(goal.cell.x),
            at.cell.z.abs_diff(goal.cell.z),
        );
        dx.min(dz) * 14 + dx.abs_diff(dz) * 10
    };
    let steps = |at: LayerCell| {
        count.set(count.get() + 1);
        let free = move |x, z| nav.walkable(LayerCell::new(at.layer, CellPos::new(x, z)));
        let (x, z) = (at.cell.x, at.cell.z);
        let beside = (0..9).map(move |i| (x + i % 3 - 1, z + i / 3 - 1));
        let level = beside.filter(move |&(to_x, to_z)| {
            (to_x, to_z) != (x, z) && free(to_x, to_z) && free(to_x, z) && free(x, to_z)
        });
        let level = level.map(move |(to_x, to_z)| {
            let price = if to_x == x || to_z == z { 10 } else { 14 };
            (LayerCell::new(at.layer, CellPos::new(to_x, to_z)), price)
        });
        let stairs = nav.links().filter_map(move |(_, link)| {
            let ends = [(link.from, link.to), (link.to, link.from)];
            let (_, to) = ends.into_iter().find(|&(from, _)| from == at)?;
            Some((to, link.price))
        });
        level.chain(stairs)
    };
    let route = cheapest_route(start, goal, usize::MAX, apart, steps)?;
    way.check(route.is_some())?;
    if route.map(|(cells, _)| cells) != nav.find_path(start, goal) {
        return Err("the rules told from outside are not the grid's own".into());
    }
    Ok(count.get())
}

fn on_grids(side: i32, way: Way) -> Outcome {
    let grid = field(side, way)?;
    let mut nav = LayeredNav::default();
    let ground = nav.add_layer(grid.clone(), 0.0).ok_or("no layer")?;
    let (start, goal) = (CellPos::new(0, 0), CellPos::new(side - 1, side - 1));
    let at = |cell| LayerCell::new(ground, cell);
    let name = format!("flat, {}", way.name());
    time(&name, opened(&nav, [start, goal].map(at), way)?, || {
        grid.find_path(start, goal)
    })
}

fn on_layers(side: i32, way: Way) -> Outcome {
    let mut nav = LayeredNav::default();
    for height in [0.0, 3.0, 6.0] {
        nav.add_layer(field(side, way)?, height).ok_or("no layer")?;
    }
    for (layer, x) in [(0, side / 2), (1, side / 3)] {
        let foot = CellPos::new(x, side / 8 * 4);
        nav.add_link(NavLink {
            from: LayerCell::new(LayerId(layer), foot),
            to: LayerCell::new(LayerId(layer + 1), foot),
            price: 30,
            two_way: true,
            open: true,
        })
        .ok_or("no link")?;
    }
    let start = LayerCell::new(LayerId(0), CellPos::new(0, 0));
    let goal = LayerCell::new(LayerId(2), CellPos::new(side - 1, side - 1));
    let name = format!("layers, {}", way.name());
    time(&name, opened(&nav, [start, goal], way)?, || {
        nav.find_path(start, goal)
    })
}

fn block_steps(side: i32, way: Way, at: Block) -> impl Iterator<Item = (Block, u32)> {
    let ways = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter();
    ways.flat_map(move |(dx, dz)| {
        (-3..=1).map(move |rise| {
            let [x, y, z] = at;
            ([x + dx, y + rise, z + dz], if rise > 0 { 24 } else { 10 })
        })
    })
    .filter(move |&([x, y, z], _)| {
        let inside = x.min(z) >= 0 && x.max(z) < side && (0..6).contains(&y);
        inside && !way.walled(side, x, z) && (y == 0 || (x * 7 + y * 5 + z * 3) % 4 != 0)
    })
}

fn on_blocks(side: i32, way: Way) -> Outcome {
    let (start, goal) = ([0, 0, 0], [side - 1, 0, side - 1]);
    let apart = |at: Block| (at[0].abs_diff(goal[0]) + at[2].abs_diff(goal[2])) * 10;
    let count = Cell::new(0);
    let counted = |at| {
        count.set(count.get() + 1);
        block_steps(side, way, at)
    };
    way.check(cheapest_route(start, goal, usize::MAX, apart, counted)?.is_some())?;
    let name = format!("caller's blocks, {}", way.name());
    time(&name, count.get(), || {
        cheapest_route(start, goal, usize::MAX, apart, |at| {
            block_steps(side, way, at)
        })
    })
}

fn reached(side: i32) -> Outcome {
    let grid = field(side, Way::Open)?;
    let start = CellPos::new(0, 0);
    let cells = grid.reachable(start, u32::MAX).cells().len();
    time("flat, reach", cells, || grid.reachable(start, u32::MAX))?;
    let half = side / 2;
    let steps = |at| block_steps(half, Way::Open, at);
    let blocks = reach_within([0, 0, 0], u32::MAX, usize::MAX, steps)?;
    time("caller's blocks, reach", blocks.cells().len(), || {
        reach_within([0, 0, 0], u32::MAX, usize::MAX, steps)
    })
}

fn floor_steps([wide, deep]: [i32; 2], at: [i32; 2]) -> impl Iterator<Item = ([i32; 2], u32)> {
    let beside = (0..9).filter(|&i| i != 4).map(|i| [i % 3 - 1, i / 3 - 1]);
    beside.filter_map(move |[dx, dz]| {
        let to = [at[0] + dx, at[1] + dz];
        let inside = (0..wide).contains(&to[0]) && (0..deep).contains(&to[1]);
        inside.then_some((to, if dx == 0 || dz == 0 { 10 } else { 14 }))
    })
}

fn in_a_room(size: [i32; 2], start: [i32; 2], budget: u32) -> Outcome {
    let [wide, deep] = [u32::try_from(size[0])?, u32::try_from(size[1])?];
    let grid = NavGrid::new(CellPos::new(0, 0), wide, deep, 1.0, FLOOR);
    let from = CellPos::new(start[0], start[1]);
    let cells = grid.reachable(from, budget).cells().len();
    time("flat room, reach", cells, || grid.reachable(from, budget))?;
    let steps = |at| floor_steps(size, at);
    let own = reach_within(start, budget, usize::MAX, steps)?;
    if own.cells().len() != cells {
        return Err("the caller's floor is not the grid's".into());
    }
    time("caller's floor, reach", cells, || {
        reach_within(start, budget, usize::MAX, steps)
    })
}

fn main() -> Outcome {
    for side in [10, 50, 200] {
        on_grids(side, Way::Open)?;
    }
    for side in [6, 25, 110] {
        on_layers(side, Way::Open)?;
    }
    for way in [Way::Winding, Way::ShutIn] {
        for side in [5, 9, 25, 73, 145] {
            on_grids(side, way)?;
        }
        for side in [5, 9, 17, 41, 81] {
            on_layers(side, way)?;
        }
    }
    for way in [Way::Open, Way::Winding, Way::ShutIn] {
        for side in [5, 9, 17, 33, 65] {
            on_blocks(side, way)?;
        }
    }
    for size in [[1, 1], [2, 1], [2, 2], [3, 2], [3, 3], [5, 2], [4, 3]] {
        in_a_room(size, [0, 0], u32::MAX)?;
    }
    for budget in [10, 14, 20, 28] {
        in_a_room([21, 21], [10, 10], budget)?;
    }
    for side in [4, 7, 24, 72, 140] {
        reached(side)?;
    }
    Ok(())
}
