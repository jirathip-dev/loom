use crate::stage::{ball, plush};
use loom_render::{Root, Vec3, Vertex};

fn place(vertices: &[Vertex], root: &Root) -> Vec3 {
    let [first, second, third] = root.corners.map(|i| {
        let i = usize::try_from(i).unwrap();
        Vec3::from_array(vertices[i].at)
    });
    let [u, v] = root.share;
    first * (1.0 - u - v) + second * u + third * v
}

#[test]
fn a_root_takes_its_length_and_colour_from_where_it_grows() {
    let (mut vertices, indices) = ball(1.0);
    for vertex in &mut vertices {
        let red = if vertex.at[1] > 0.0 { 200 } else { 0 };
        vertex.colour = [red, 90, 90, 255];
    }
    let mask = plush::bare_front(&vertices);
    let roots = plush::COAT.roots(&vertices, &indices, &mask);
    assert!(roots.len() > 1_000);
    for root in &roots {
        let at = place(&vertices, root);
        assert!(
            at.z < 0.82 && root.length > 0.0 && root.length <= 1.0,
            "{at}"
        );
        assert_eq!(root.colour[1], 90);
        if at.y.abs() > 0.1 {
            assert_eq!(root.colour[0], if at.y > 0.0 { 200 } else { 0 }, "{at}");
        }
    }
    let short = roots.iter().filter(|root| root.length < 0.9).count();
    assert!(short > 0 && short < roots.len() / 4, "{short}");
}
