use glam::Vec3;

use super::{Skin, corners, grown, whole_triangles};
use crate::Bounds;

fn finite() -> Vec3 {
    let at = Vec3::new(kani::any(), kani::any(), kani::any());
    kani::assume(at.is_finite());
    at
}

fn holds(bounds: Bounds, at: Vec3) -> bool {
    bounds.min.cmple(at).all() && at.cmple(bounds.max).all()
}

#[kani::proof]
#[kani::unwind(5)]
fn a_vertex_is_never_pulled_by_a_broken_weight() {
    let skin = Skin {
        joints: kani::any(),
        weights: [kani::any(), if kani::any() { 1.0 } else { 0.0 }, 0.0, 0.0],
    };
    let clean = skin.sanitized();
    assert!(clean.weights.iter().all(|w| (0.0..=1.0).contains(w)));
    assert!(clean.weights.iter().any(|&w| w > 0.0));
}

#[kani::proof]
#[kani::unwind(5)]
fn a_triangle_past_the_vertices_never_reaches_the_gpu() {
    let indices: [u32; 4] = kani::any();
    let vertices = usize::from(kani::any::<u8>());
    let here = |&i: &u32| (i as usize) < vertices;
    let mut kept = 0;
    for index in whole_triangles(&indices, vertices) {
        assert!(here(&index) && index == indices[kept]);
        kept += 1;
    }
    let whole = indices[..3].iter().all(here);
    assert!(kept == if whole { 3 } else { 0 });
}

#[kani::proof]
fn a_growing_box_keeps_what_it_held() {
    let (first, second) = (finite(), finite());
    let mut slot = None;
    grown(&mut slot, first);
    let one = slot.unwrap();
    assert!(one.min == first && one.max == first);
    grown(&mut slot, second);
    let both = slot.unwrap();
    assert!(holds(both, first) && holds(both, second));
}

#[kani::proof]
#[kani::unwind(9)]
fn the_corners_of_a_box_lie_on_it_and_reach_both_ends() {
    let (min, max) = (finite(), finite());
    kani::assume(min.cmple(max).all());
    let bounds = Bounds { min, max };
    let corners = corners(bounds);
    assert!(corners.iter().all(|&corner| holds(bounds, corner)));
    assert!(corners[0] == min && corners[7] == max);
}
