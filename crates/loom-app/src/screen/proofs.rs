use super::around;

#[kani::proof]
fn the_edges_leave_the_open_part_of_the_window_and_no_more() {
    let (whole, from, open): ((u32, u32), (i32, i32), (u32, u32)) = kani::any();
    let edges = around(whole, from, open);
    for (whole, from, open, before, after) in [
        (whole.0, from.0, open.0, edges.left, edges.right),
        (whole.1, from.1, open.1, edges.top, edges.bottom),
    ] {
        assert!(i64::from(before) == i64::from(from).max(0));
        let end = u64::from(before) + u64::from(open);
        assert!(u64::from(after) == u64::from(whole).saturating_sub(end));
    }
}
