use crate::drops::trail::{Deed, Trail};

#[test]
fn a_step_is_told_in_the_time_of_the_tick_in_order_and_only_once() {
    let mut trail = Trail::default();
    let mut first = Trail::default();
    first.tell(9, 0.0, Deed::Leaves);
    trail.follow(first, f32::INFINITY, [0.25, 1.0]);
    let mut step = Trail::default();
    for (name, left) in [(1, 0.5), (2, 0.25), (3, 0.125), (4, 0.25), (5, 0.0)] {
        step.tell(name, left, Deed::Joins(name));
    }
    trail.follow(step, 0.5, [0.375, 1.0]);
    let each: Vec<(u32, f32)> = trail
        .each()
        .iter()
        .map(|own| (own.name, own.when))
        .collect();
    let right = [(9, 0.25), (2, 0.125), (4, 0.125), (3, 0.25), (5, 0.375)];
    assert_eq!(each, right);
    assert_eq!(trail.each()[1].deed, Deed::Joins(2));

    let mut late = Trail::default();
    late.tell(6, 0.5, Deed::Leaves);
    late.tell(7, -9.0, Deed::Leaves);
    trail.clear();
    trail.follow(late, f32::INFINITY, [0.25, 1.0]);
    let each: Vec<f32> = trail.each().iter().map(|own| own.when).collect();
    assert_eq!(each, [0.0, 1.0]);
}
