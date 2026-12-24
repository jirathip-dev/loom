use loom_core::{CellPos, Explored, NavGrid, Seen, TileCost, Viewer, canonical};

fn cell(x: i32, z: i32) -> CellPos {
    CellPos::new(x, z)
}

fn viewer(x: i32, z: i32, radius: f32) -> Viewer {
    Viewer {
        cell: cell(x, z),
        radius,
    }
}

fn bytes(explored: &Explored) -> Vec<u8> {
    let mut out = Vec::new();
    canonical(explored, &mut out).unwrap();
    out
}

#[test]
fn what_a_viewer_leaves_behind_is_seen_before_and_walls_hide_the_rest() {
    let mut sight = NavGrid::new(cell(-1, -1), 12, 9, 1.0, TileCost(1));
    sight.fill_rect(cell(4, -1), cell(4, 7), TileCost::IMPASSABLE);
    let mut explored = Explored::over(&sight);
    assert_eq!(explored.seen(cell(0, 0)), Seen::Never);
    explored.look(&sight, &[viewer(2, 2, 4.0)]);
    assert_eq!(explored.seen(cell(2, 2)), Seen::Now);
    assert_eq!(explored.seen(cell(4, 2)), Seen::Now, "the wall is seen");
    assert_eq!(explored.seen(cell(5, 2)), Seen::Never, "behind the wall");
    assert_eq!(explored.seen(cell(-1, -1)), Seen::Never, "out of radius");
    explored.look(&sight, &[viewer(8, 2, 2.0)]);
    assert_eq!(explored.seen(cell(2, 2)), Seen::Before);
    assert_eq!(explored.seen(cell(8, 2)), Seen::Now);
    explored.look(&sight, &[]);
    assert_eq!(explored.seen(cell(8, 2)), Seen::Before);
    assert_eq!(explored.seen(cell(99, 2)), Seen::Never);
}

#[test]
fn equal_knowledge_saves_and_hashes_equal_whatever_the_viewer_order() {
    let sight = NavGrid::new(cell(0, 0), 13, 13, 1.0, TileCost(1));
    let (a, b) = (viewer(1, 1, 3.0), viewer(11, 9, 5.5));
    let mut one = Explored::over(&sight);
    let mut two = one.clone();
    one.look(&sight, &[a, b]);
    two.look(&sight, &[b, a, b]);
    assert_eq!(bytes(&one), bytes(&two));
    let saved = serde_json::to_string(&one).unwrap();
    let mut back: Explored = serde_json::from_str(&saved).unwrap();
    assert_eq!(bytes(&back), bytes(&one));
    back.look(&sight, &[a]);
    assert_ne!(bytes(&back), bytes(&one));
    assert_eq!(back.seen(b.cell), Seen::Before);
}

#[test]
fn a_broken_or_blocked_viewer_sees_nothing_and_a_huge_radius_stays_on_the_grid() {
    let mut sight = NavGrid::new(cell(i32::MAX - 2, i32::MIN), 3, 3, 1.0, TileCost(1));
    let far = cell(i32::MAX, i32::MIN + 2);
    let near = cell(i32::MAX - 2, i32::MIN);
    let mut explored = Explored::over(&sight);
    let at = |cell, radius| Viewer { cell, radius };
    let blind = [f32::NAN, f32::INFINITY, -1.0].map(|radius| at(near, radius));
    explored.look(&sight, &blind);
    explored.look(&sight, &[viewer(0, 0, f32::MAX)]);
    assert_eq!(explored, Explored::over(&sight));
    explored.look(&sight, &[at(near, f32::MAX)]);
    assert_eq!(explored.seen(far), Seen::Now);
    sight.set_cost(near, TileCost::IMPASSABLE);
    explored.look(&sight, &[at(near, 9.0)]);
    assert_eq!(explored.seen(far), Seen::Before);
}
