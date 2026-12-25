use crate::shape::{BAKE, shape};
use glam::Vec3;
use loom_procgen::{BakeError, Samples};

#[test]
fn the_same_shape_sampled_on_the_lattice_bakes_close_to_the_field() {
    let lattice = BAKE.lattice().unwrap();
    let [nx, ny, nz] = lattice.size;
    let mut d = Vec::with_capacity(lattice.count());
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = Vec3::new(f32::from(i), f32::from(j), f32::from(k));
                d.push(shape(lattice.origin + p * lattice.cell));
            }
        }
    }
    let on_lattice = Samples::new(lattice, d).unwrap();
    let field = BAKE.mesh(&shape).unwrap();
    let sampled = BAKE.mesh(&on_lattice).unwrap();
    assert_eq!(field.index.len(), sampled.index.len());
    let worst = sampled
        .at
        .iter()
        .map(|at| shape(*at).abs())
        .fold(0.0, f32::max);
    assert!(
        worst <= 0.25 * BAKE.cell,
        "{worst} m off the field's surface"
    );
    let expected = lattice.count();
    let few = Samples::new(lattice, vec![0.0; 3]).unwrap_err();
    assert_eq!(few, BakeError::Samples { expected, got: 3 });
}
