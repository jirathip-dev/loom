use super::{CellPos, NavGrid, TileCost, axis_step, floor_cell_axis};

const SIDE: u32 = 3;
const CELLS: usize = 9;

fn any_grid() -> NavGrid {
    let costs: [bool; CELLS] = kani::any();
    NavGrid {
        origin: CellPos::new(0, 0),
        width: SIDE,
        height: SIDE,
        cell_size: 1.0,
        costs: costs.map(|open| TileCost(u16::from(open))).to_vec(),
    }
}

fn row(z: i32) -> [CellPos; 3] {
    [0, 1, 2].map(|x| CellPos::new(x, z))
}

fn sight_is_mutual_from(eye: CellPos) {
    let grid = any_grid();
    assert_eq!(grid.visible(eye, eye), grid.cost(eye).walkable());
    for z in 0..3 {
        for to in row(z) {
            let seen = grid.visible(eye, to);
            assert_eq!(seen, grid.visible(to, eye));
            assert!(!seen || grid.cost(eye).walkable() && grid.cost(to).walkable());
        }
    }
}

#[kani::proof]
#[kani::unwind(10)]
fn sight_from_a_corner_is_mutual_past_any_walls() {
    sight_is_mutual_from(CellPos::new(0, 0));
}

#[kani::proof]
#[kani::unwind(10)]
fn sight_from_an_edge_is_mutual_past_any_walls() {
    sight_is_mutual_from(CellPos::new(1, 0));
}

#[kani::proof]
#[kani::unwind(5)]
fn a_filled_rectangle_changes_only_the_cells_inside_it() {
    let mut grid = NavGrid::new(CellPos::new(0, 0), 2, 2, 1.0, TileCost(3));
    let coordinate = || i32::from(kani::any::<u8>() & 3) - 1;
    let (a, b) = (
        CellPos::new(coordinate(), coordinate()),
        CellPos::new(coordinate(), coordinate()),
    );
    let probe = CellPos::new(coordinate(), coordinate());
    let before = grid.cost(probe);
    grid.fill_rect(a, b, TileCost(7));
    let inside = (a.x.min(b.x)..=a.x.max(b.x)).contains(&probe.x)
        && (a.z.min(b.z)..=a.z.max(b.z)).contains(&probe.z)
        && grid.index(probe).is_some();
    let expected = if inside { TileCost(7) } else { before };
    assert_eq!(grid.cost(probe), expected);
}

#[kani::proof]
fn a_floored_coordinate_is_the_cell_that_holds_it() {
    let at: f64 = kani::any();
    let least = f64::from(i32::MIN);
    let past = f64::from(i32::MAX) + 1.0;
    match floor_cell_axis(at) {
        Some(cell) => assert!(f64::from(cell) <= at && at < f64::from(cell) + 1.0),
        None => assert!(at.is_nan() || at < least || at >= past),
    }
}

#[kani::proof]
fn a_ray_steps_one_cell_nearer_and_never_past_its_end() {
    let (cell, end): (i32, i32) = (kani::any(), kani::any());
    let (next, _) = axis_step(0.5, 0.5, cell, end);
    assert_eq!(next == cell, cell == end);
    let left = cell.abs_diff(end);
    assert_eq!(next.abs_diff(end), left.saturating_sub(1));
}
