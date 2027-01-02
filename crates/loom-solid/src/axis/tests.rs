use super::Axis;

#[test]
fn of_two_directions_as_long_the_first_is_taken() {
    for (vector, want) in [
        ([1.0, -1.0, 0.0], Axis::X),
        ([0.0, -2.0, 2.0], Axis::Y),
        ([-3.0, 1.0, 3.0], Axis::X),
        ([1.0, 2.0, -3.0], Axis::Z),
        ([0.0; 3], Axis::X),
    ] {
        assert_eq!(Axis::longest(&vector), want, "{vector:?}");
    }
}
