#[path = "../../loom-procgen/tests/shape/mod.rs"]
mod shape;
mod stage;

use loom_procgen::Samples;
use loom_render::{SdfError, SdfModule};
use shape::{BAKE, WGSL, shape};

const TOLERANCE: f32 = 0.25;

#[test]
fn the_wgsl_test_shape_bakes_to_the_cpu_bakes_mesh() {
    let module = SdfModule::new(WGSL).unwrap();
    let Some(device) = stage::device((8, 8)) else {
        return;
    };
    let lattice = BAKE.lattice().unwrap();
    let size = lattice.size.map(u32::from);
    let d = module
        .sample(&device, lattice.origin, lattice.cell, size)
        .unwrap();
    let gpu = BAKE.mesh(&Samples::new(lattice, d).unwrap()).unwrap();
    let cpu = BAKE.mesh(&shape).unwrap();
    let (g, c) = (gpu.index.len() / 3, cpu.index.len() / 3);
    assert!(
        g.abs_diff(c) * 100 <= c,
        "{g} triangles from the GPU, {c} from the CPU"
    );
    for at in &gpu.at {
        let off = shape(*at).abs();
        assert!(
            off <= TOLERANCE * BAKE.cell,
            "{at} is {off} m off the CPU's surface"
        );
    }
}

#[test]
fn a_module_without_the_signature_is_refused() {
    let refused = |source: &str| SdfModule::new(source).unwrap_err();
    let signature = |e: SdfError| matches!(e, SdfError::Signature(_));
    assert!(signature(refused(
        "fn distance(p: vec3<f32>) -> f32 { return length(p) - 1.0; }"
    )));
    assert!(signature(refused(
        "fn sdf(p: vec2<f32>) -> f32 { return length(p) - 1.0; }"
    )));
    assert!(signature(refused(
        "fn sdf(p: vec3<f32>, r: f32) -> f32 { return length(p) - r; }"
    )));
    assert!(signature(refused(
        "fn sdf(p: vec3<f32>) -> vec3<f32> { return p; }"
    )));
    let e = refused("fn sdf(p: vec3<f32>) -> i32 { return 1; }");
    assert!(
        e.to_string()
            .contains("must export `fn sdf(p: vec3<f32>) -> f32`: it returns one f32"),
        "{e}"
    );
    assert!(matches!(
        refused("fn sdf(p: vec3<f32>) -> f32 { return q; }"),
        SdfError::Parse(_)
    ));
}
