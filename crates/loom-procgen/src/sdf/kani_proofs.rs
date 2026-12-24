use glam::Vec3;

use crate::mesh::{MeshData, byte};
use crate::sdf::{
    Bake, BakeError, DARKEST, Lattice, MOST_SAMPLES, Samples, Sdf, crevice, sdf_box, sdf_capsule,
    sdf_intersect, sdf_smooth_min, sdf_sphere, sdf_subtract, sdf_union,
};

fn any_bounded(limit: f32) -> f32 {
    let v: f32 = kani::any();
    kani::assume(v.is_finite() && (-limit..=limit).contains(&v));
    v
}

pub(crate) fn any_quantized(step: f32) -> f32 {
    let q: i8 = kani::any();
    f32::from(q) * step
}

fn any_small(low: i8, high: i8, step: f32) -> f32 {
    let q: i8 = kani::any();
    kani::assume((low..=high).contains(&q));
    f32::from(q) * step
}

fn any_vec3(each: impl Fn() -> f32) -> Vec3 {
    Vec3::new(each(), each(), each())
}

fn samples(cell: f32, size: [u16; 3], d: Vec<f32>) -> Samples {
    let origin = Vec3::ZERO;
    let lattice = Lattice { origin, cell, size };
    Samples { lattice, d }
}

#[kani::proof]
fn sdf_csg_union_intersect_subtract_bounds() {
    let a = any_bounded(1000.0);
    let b = any_bounded(1000.0);
    let a2 = any_bounded(1000.0);
    let b2 = any_bounded(1000.0);

    let u = sdf_union(a, b);
    assert!(u.is_finite());
    assert!(u <= a && u <= b);
    assert_eq!(u, sdf_union(b, a));
    assert_eq!(sdf_union(a, a), a);

    let i = sdf_intersect(a, b);
    assert!(i.is_finite());
    assert!(i >= a && i >= b);
    assert_eq!(i, sdf_intersect(b, a));
    assert_eq!(sdf_intersect(a, a), a);

    let s = sdf_subtract(a, b);
    assert!(s.is_finite());
    assert!(s >= a && s >= -b);

    if a <= a2 && b <= b2 {
        assert!(sdf_union(a, b) <= sdf_union(a2, b2));
        assert!(sdf_intersect(a, b) <= sdf_intersect(a2, b2));
        assert!(sdf_subtract(a, b2) <= sdf_subtract(a2, b));
    }
}

#[kani::proof]
fn sdf_smooth_min_bounds_and_fallback() {
    let k = 0.25_f32;
    let a = any_quantized(0.0625);
    let b = any_quantized(0.0625);

    let s = sdf_smooth_min(a, b, k);
    let hard = a.min(b);
    assert!(s.is_finite());
    assert!(s <= hard);
    assert!(s >= hard - 0.25 * k - 1e-5);
    assert_eq!(s, sdf_smooth_min(b, a, k));

    if (a - b).abs() >= k {
        assert_eq!(s, hard);
    }

    let fa = any_bounded(1000.0);
    let fb = any_bounded(1000.0);
    let bad_k: f32 = kani::any();
    kani::assume(!bad_k.is_finite() || bad_k <= 0.0);
    assert_eq!(sdf_smooth_min(fa, fb, bad_k), fa.min(fb));
}

#[kani::proof]
fn sdf_smooth_min_is_monotone() {
    let k = 0.25_f32;
    let a1 = any_quantized(0.0625);
    let a2 = any_quantized(0.0625);
    let b = any_quantized(0.0625);
    kani::assume(a1 <= a2);

    let s1 = sdf_smooth_min(a1, b, k);
    let s2 = sdf_smooth_min(a2, b, k);
    assert!(s1.is_finite() && s2.is_finite());
    assert!(s1 <= s2 + 1e-5);
}

#[kani::proof]
fn sdf_primitives_bounds_and_nan_freedom() {
    let p = any_vec3(|| any_small(-8, 8, 0.25));
    let r = any_small(0, 16, 0.25);

    let ds = sdf_sphere(p, Vec3::ZERO, r);
    assert!(ds.is_finite());
    assert!(ds >= -r);
    assert_eq!(sdf_sphere(Vec3::ZERO, Vec3::ZERO, r), -r);

    let dc_deg = sdf_capsule(p, Vec3::ZERO, Vec3::ZERO, r);
    assert!(dc_deg.is_finite());
    assert!(dc_deg >= -r);

    let dc_seg = sdf_capsule(p, Vec3::ZERO, Vec3::X, r);
    assert!(dc_seg.is_finite());
    assert!(dc_seg >= -r);

    let h = any_vec3(|| any_small(0, 8, 0.25));
    let db = sdf_box(p, Vec3::ZERO, h);
    assert!(db.is_finite());
    assert_eq!(sdf_box(Vec3::ZERO, Vec3::ZERO, h), -h.min_element());
}

#[kani::proof]
#[kani::unwind(12)]
fn bake_lattice_containment_and_budget() {
    let cell = 0.5_f32;
    let low_x = any_small(-4, 4, 0.25);
    let span_x = any_small(1, 8, 0.25);
    let low = Vec3::new(low_x, 0.0, 0.0);
    let high = Vec3::new(low_x + span_x, 1.0, 1.0);
    let crevice_reach = any_small(0, 4, 0.25);

    let bake = Bake {
        low,
        high,
        cell,
        crevice: crevice_reach,
    };
    let lattice = bake.lattice().unwrap_or_else(|_| unreachable!());
    let total = lattice.count();
    assert!(total > 0);
    assert!(total <= MOST_SAMPLES);
    assert!(lattice.size.iter().all(|n| *n >= 5));
    assert!(lattice.origin.cmple(low).all());
    let top = lattice.at(lattice.size.map(|n| n - 1));
    assert!(top.cmpge(high - 1e-4).all());

    let valid = Bake {
        low: Vec3::ZERO,
        high: Vec3::ONE,
        cell: 0.5,
        crevice: 0.25,
    };
    let cell: f32 = kani::any();
    kani::assume(!cell.is_finite() || cell <= 0.0);
    assert_refused(Bake { cell, ..valid }, "cell");

    let crevice: f32 = kani::any();
    kani::assume(!crevice.is_finite() || crevice < 0.0);
    assert_refused(Bake { crevice, ..valid }, "crevice");

    let (low, high) = (Vec3::ONE, Vec3::ZERO);
    assert_refused(Bake { low, high, ..valid }, "low, high");
}

fn assert_refused(bake: Bake, field: &'static str) {
    assert!(matches!(bake.lattice(), Err(BakeError::Bad(bad)) if bad == field));
}

#[kani::proof]
fn byte_clamping_and_monotonicity() {
    let any_unit: f32 = kani::any();
    let _ = byte(any_unit);

    let u1 = any_quantized(0.0625);
    let u2 = any_quantized(0.0625);
    if u1 <= 0.0 {
        assert_eq!(byte(u1), 0);
    }
    if u1 >= 1.0 {
        assert_eq!(byte(u1), 255);
    }
    if u1 <= u2 {
        assert!(byte(u1) <= byte(u2));
    }
}

#[kani::proof]
#[kani::unwind(8)]
fn crevice_clamping_and_nan_freedom() {
    let p = any_vec3(|| any_quantized(0.25));
    let n = any_vec3(|| any_quantized(0.125));
    let d0 = any_quantized(0.25);

    let shade = crevice(&|_| d0, p, n, 0.5);
    assert!(shade.is_finite());
    assert!(shade >= DARKEST);
    assert!(shade <= 1.0);

    let non_pos: f32 = kani::any();
    kani::assume(non_pos.is_finite() && non_pos <= 0.0);
    assert_eq!(crevice(&|_| d0, p, n, non_pos), 1.0);
}

#[kani::proof]
fn grid_slot_in_bounds_and_bijective() {
    let size: [u16; 3] = [kani::any(), kani::any(), kani::any()];
    kani::assume(size.iter().all(|n| (1..=16).contains(n)));
    let lattice = samples(1.0, size, Vec::new()).lattice;
    let any_slot = || {
        let point: [u16; 3] = [kani::any(), kani::any(), kani::any()];
        kani::assume(point[0] < size[0] && point[1] < size[1] && point[2] < size[2]);
        let slot = lattice.slot(point);
        assert!(slot < lattice.count());
        (point, slot)
    };
    let (first, second) = (any_slot(), any_slot());
    if first.0 != second.0 {
        assert_ne!(first.1, second.1);
    }
}

fn assert_in_cell(at: Vec3, cell: f32) {
    assert!(at.is_finite());
    assert!(at.cmpge(Vec3::splat(-1e-5)).all());
    assert!(at.cmple(Vec3::splat(cell + 1e-5)).all());
}

#[kani::proof]
#[kani::unwind(14)]
fn surface_nets_crossing_contained_in_cell() {
    let cell = 0.5;
    let c0_kind: u8 = kani::any();
    kani::assume(c0_kind < 4);
    let c0 = match c0_kind {
        0 => -1.0,
        1 => 1.0,
        2 => f32::NAN,
        _ => f32::INFINITY,
    };
    let side = || if kani::any::<bool>() { -1.0 } else { 1.0 };
    let d = vec![c0, side(), side(), side(), side(), side(), side(), side()];
    if let Some(at) = samples(cell, [2; 3], d).crossing([0; 3]) {
        assert_in_cell(at, cell);
    }

    let neg = any_small(-4, -1, 0.25);
    let pos = any_small(1, 4, 0.25);
    let asym = samples(cell, [2; 3], vec![neg, pos, pos, pos, pos, pos, pos, pos]);
    let at = asym.crossing([0; 3]).unwrap_or_else(|| unreachable!());
    assert_in_cell(at, cell);
}

#[kani::proof]
#[kani::unwind(10)]
fn surface_nets_index_bounds_all_topologies() {
    let vert_count: u32 = kani::any();
    kani::assume(vert_count > 0 && vert_count < u32::MAX);
    let pick_vertex = || {
        if kani::any::<bool>() {
            let v: u32 = kani::any();
            kani::assume(v < vert_count);
            Some(v)
        } else {
            None
        }
    };
    let cells = [pick_vertex(), pick_vertex(), pick_vertex(), pick_vertex()];
    let outward: bool = kani::any();
    match Samples::quad_triangles(cells, outward) {
        Some([[a0, b0, c0], [a1, b1, c1]]) => {
            assert!(a0 < vert_count && b0 < vert_count && c0 < vert_count);
            assert!(a1 < vert_count && b1 < vert_count && c1 < vert_count);
            assert!(cells.iter().all(Option::is_some));
        }
        None => {
            assert!(cells.iter().any(Option::is_none));
        }
    }

    let flip: bool = kani::any();
    let outside = if flip { -1.0_f32 } else { 1.0_f32 };
    let mut d = Vec::from([outside; 27]);
    d[13] = -outside;

    let mut slots = [u32::MAX; 27];
    let full: bool = kani::any();
    slots[0] = if full { 0 } else { u32::MAX };
    slots[1] = 1;
    slots[3] = 2;
    slots[4] = 3;
    slots[9] = 4;
    slots[10] = 5;
    slots[12] = 6;
    slots[13] = 7;
    let count: u32 = 8;
    let tris = samples(0.5, [3; 3], d).emit_quads(&slots);
    assert!(tris.len() <= 6);
    for idx in 0..6 {
        if let Some(&[a, b, c]) = tris.get(idx) {
            assert!(a < count && b < count && c < count);
        }
    }
}

#[kani::proof]
fn mesh_data_push_keeps_buffers_aligned() {
    let mut mesh = MeshData::default();
    mesh.push(Vec3::ZERO, Vec3::Y, glam::Vec2::ZERO, [255; 4]);
    mesh.push(Vec3::ONE, Vec3::X, glam::Vec2::ONE, [0, 128, 255, 255]);
    assert_eq!(mesh.at.len(), 2);
    assert_eq!(mesh.normal.len(), 2);
    assert_eq!(mesh.uv.len(), 2);
    assert_eq!(mesh.colour.len(), 2);
}

#[kani::proof]
#[kani::unwind(10)]
fn samples_trilinear_index_bounds_and_nan_freedom() {
    let table = [-1.0_f32, -0.5, 0.5, 1.0];
    let mut d = Vec::with_capacity(8);
    for _ in 0..8 {
        let pick: u8 = kani::any();
        d.push(table[usize::from(pick & 3)]);
    }
    let samples = Samples::new(samples(0.5, [2; 3], Vec::new()).lattice, d);
    let samples = samples.unwrap_or_else(|_| unreachable!());
    let query = any_vec3(|| any_small(-2, 4, 0.25));
    let dist = samples.distance(query);
    assert!(dist.is_finite());
}
