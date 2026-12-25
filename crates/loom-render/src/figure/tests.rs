use glam::{Mat4, Vec3};

use super::{Clean, Hull, Skin};
use crate::Vertex;

fn vertex(at: [f32; 3]) -> Vertex {
    Vertex {
        at,
        normal: [0.0, 0.0, 2.0],
        uv: [0.25, 0.5],
        colour: [1, 2, 3, 4],
    }
}

#[test]
fn only_whole_triangles_of_corners_it_has_are_kept() {
    let vertices = [vertex([0.0; 3]); 2];
    let clean = Clean::new(&vertices, &[], &[0, 1, 0, 0, 1, 2, 1, 0, 1, 1, 1]);
    assert_eq!(clean.indices, [0, 1, 0, 1, 0, 1]);
}

#[test]
fn a_box_past_what_a_float_holds_is_none() {
    let vertices = [Vec3::ZERO, Vec3::splat(3e38)].map(|at| vertex(at.to_array()));
    let hull = Hull::skinned(&Clean::new(&vertices, &[Skin::rigid(0); 2], &[]));
    assert!(hull.posed(&[Mat4::IDENTITY]).is_some());
    for scale in [2.0, -2.0] {
        assert_eq!(hull.posed(&[Mat4::from_scale(Vec3::splat(scale))]), None);
    }
}
