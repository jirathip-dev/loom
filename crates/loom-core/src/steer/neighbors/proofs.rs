use super::axis;

#[kani::proof]
fn an_indexed_agent_always_has_a_cell_on_either_side() {
    let value: f32 = kani::any();
    let width: f64 = kani::any();
    kani::assume(value.is_finite() && width.is_finite() && width > 0.0);
    if let Some(cell) = axis(value, width) {
        assert!(cell.checked_sub(1).is_some());
        assert!(cell.checked_add(1).is_some());
    }
}
