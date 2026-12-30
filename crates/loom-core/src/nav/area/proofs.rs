use super::AreaShape;

fn broken() -> f32 {
    let size: f32 = kani::any();
    kani::assume(!size.is_finite() || size < 0.0);
    size
}

#[kani::proof]
fn a_circle_or_ring_with_a_broken_size_is_empty() {
    let (centre, radius) = (kani::any(), broken());
    assert!(AreaShape::Circle { centre, radius }.prepare().is_none());
    let ring = |inner, outer| AreaShape::Ring {
        centre,
        inner,
        outer,
    };
    assert!(ring(broken(), 1.0).prepare().is_none());
    assert!(ring(1.0, broken()).prepare().is_none());
}

#[kani::proof]
fn a_line_with_a_broken_width_is_empty() {
    let line = AreaShape::Line {
        from: kani::any(),
        to: kani::any(),
        width: broken(),
    };
    assert!(line.prepare().is_none());
}
