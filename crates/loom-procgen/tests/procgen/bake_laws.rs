use std::cell::RefCell;

use glam::{DVec3, Vec2, Vec3};
use loom_procgen::{
    Bake, BakeError, Lattice, Samples, Sdf, sdf_box, sdf_capsule, sdf_intersect, sdf_smooth_min,
    sdf_sphere, sdf_subtract, sdf_union,
};

use crate::cases::Cases;

fn metres(cases: &mut Cases, low: f32, high: f32) -> f32 {
    low + (high - low) * f32::from(cases.below(1_001)) / 1_000.0
}

fn place(cases: &mut Cases, reach: f32) -> Vec3 {
    let mut any = || metres(cases, -reach, reach);
    Vec3::new(any(), any(), any())
}

fn close(got: f32, want: f64, name: &str) {
    assert!(
        (f64::from(got) - want).abs() < 1e-5,
        "{name}: {got}, not {want}"
    );
}

#[test]
fn each_shapes_distance_is_the_way_to_its_nearest_point() {
    let mut cases = Cases::new(198);
    for case in 0..3_000 {
        let (at, centre, to) = (
            place(&mut cases, 3.0),
            place(&mut cases, 2.0),
            place(&mut cases, 2.0),
        );
        let radius = metres(&mut cases, 0.0, 1.0);
        let name = format!("case {case}");
        let [p, c, t] = [at, centre, to].map(Vec3::as_dvec3);
        close(
            sdf_sphere(at, centre, radius),
            p.distance(c) - f64::from(radius),
            &name,
        );
        let (ends, along) = (p.distance(c).min(p.distance(t)), (t - c).length());
        let on = (p - c).dot(t - c) / along;
        let line = if (0.0..=along).contains(&on) {
            (p.distance_squared(c) - on * on).max(0.0).sqrt()
        } else {
            ends
        };
        let rod = sdf_capsule(at, centre, to, radius);
        assert!(
            (f64::from(rod) - (line - f64::from(radius))).abs() < 1e-3,
            "{name}: {rod}"
        );
        close(
            sdf_capsule(at, centre, centre, radius),
            p.distance(c) - f64::from(radius),
            &name,
        );
        let half = (to.abs() + 0.1).as_dvec3();
        let nearest = p.clamp(c - half, c + half);
        let sides = (half - (p - c).abs()).min_element();
        let want = if sides > 0.0 {
            -sides
        } else {
            p.distance(nearest)
        };
        close(sdf_box(at, centre, to.abs() + 0.1), want, &name);
    }
}

#[test]
fn joins_are_their_sets_and_a_smooth_one_bulges_by_a_quarter_of_its_blend() {
    let mut cases = Cases::new(199);
    for case in 0..2_000 {
        let (a, b) = (metres(&mut cases, -2.0, 2.0), metres(&mut cases, -2.0, 2.0));
        let (low, high) = if a < b { (a, b) } else { (b, a) };
        assert_eq!(sdf_union(a, b), low);
        assert_eq!(sdf_intersect(a, b), high);
        assert_eq!(sdf_subtract(a, b), if a > -b { a } else { -b });
        let blend = cases.pick(&[0.3, 1.0, 2.5]);
        let apart = (f64::from(high) - f64::from(low)).min(blend.into());
        let bulge = (f64::from(blend) - apart).powi(2) / (4.0 * f64::from(blend));
        close(
            sdf_smooth_min(a, b, blend),
            f64::from(low) - bulge,
            &format!("case {case}"),
        );
        for none in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(sdf_smooth_min(a, b, none), low);
        }
    }
}

const UNIT: Bake = Bake {
    low: Vec3::ZERO,
    high: Vec3::ONE,
    cell: 1.0,
    crevice: 0.0,
};

#[test]
fn a_lattice_is_its_box_and_two_cells_on_each_side() {
    let mut cases = Cases::new(200);
    for case in 0..500 {
        let low = place(&mut cases, 4.0);
        let cells = [(); 3].map(|()| cases.below(30) + 1);
        let cell = cases.pick(&[0.125, 0.5, 2.0]);
        let short = cell * cases.pick(&[0.01, 0.5, 0.9]);
        let high = low + Vec3::from(cells.map(f32::from)) * cell - Vec3::splat(short);
        let lattice = Bake {
            low,
            high,
            cell,
            ..UNIT
        }
        .lattice()
        .unwrap();
        assert_eq!(lattice.size, cells.map(|n| n + 5), "case {case}");
        assert_eq!(lattice.cell, cell);
        assert!(lattice.origin.distance(low - 2.0 * cell) < 1e-5);
        let [x, y, z] = lattice.size.map(usize::from);
        assert_eq!(lattice.count(), x * y * z);
    }
}

#[test]
fn a_bake_is_refused_by_what_is_wrong_with_it() {
    let refused = |bake: Bake| bake.lattice().err();
    let bad = |what| Some(BakeError::Bad(what));
    for cell in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(refused(Bake { cell, ..UNIT }), bad("cell"));
    }
    for crevice in [-0.1, f32::NAN, f32::INFINITY] {
        assert_eq!(refused(Bake { crevice, ..UNIT }), bad("crevice"));
    }
    for wrong in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        for high in [
            Vec3::ONE.with_x(wrong),
            Vec3::ONE.with_y(wrong),
            Vec3::ONE.with_z(wrong),
        ] {
            assert_eq!(refused(Bake { high, ..UNIT }), bad("low, high"));
        }
    }
    let low = Vec3::ZERO.with_y(f32::NEG_INFINITY);
    assert_eq!(refused(Bake { low, ..UNIT }), bad("low, high"));
    let most = Bake {
        high: Vec3::new(251.0, 251.0, 123.0),
        ..UNIT
    };
    assert_eq!(most.lattice().unwrap().count(), 1 << 23);
    let more = Bake {
        high: Vec3::new(251.0, 251.0, 124.0),
        ..UNIT
    };
    assert_eq!(refused(more), Some(BakeError::TooFine));
    let long = |x| Bake {
        high: Vec3::new(x, 1.0, 1.0),
        ..UNIT
    };
    assert_eq!(long(65_530.0).lattice().unwrap().size, [65_535, 6, 6]);
    assert_eq!(refused(long(65_531.0)), Some(BakeError::TooFine));
    let told = [
        (
            BakeError::Bad("cell"),
            "bake: `cell` is not finite or out of range",
        ),
        (BakeError::TooFine, "bake: more than 8388608 samples"),
        (BakeError::Open, "bake: the surface reaches the box's sides"),
        (
            BakeError::Samples {
                expected: 8,
                got: 3,
            },
            "bake: 3 samples for a lattice of 8",
        ),
    ];
    for (error, text) in told {
        assert_eq!(error.to_string(), text);
    }
}

#[test]
fn a_field_is_open_when_it_comes_within_a_cell_of_any_side() {
    let middle = Vec3::splat(0.5);
    for (face, axis) in [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .flat_map(|axis| [(1.0, axis), (-1.0, axis)])
    {
        let inmost = Vec3::ONE + axis * (face * 2.5 - 0.5);
        let near = move |gap: f32| {
            move |p: Vec3| {
                let side = (p - inmost).length() + gap;
                side.min((p - middle).length() - 0.4)
            }
        };
        assert!(UNIT.mesh(&near(1.01)).is_ok(), "{axis} {face}");
        assert_eq!(UNIT.mesh(&near(1.0)), Err(BakeError::Open), "{axis} {face}");
    }
}

fn spot([i, j, k]: [u16; 3]) -> DVec3 {
    DVec3::new(i.into(), j.into(), k.into())
}

fn slot([i, j, k]: [u16; 3], [nx, ny, _]: [u16; 3]) -> usize {
    usize::from(i) + usize::from(nx) * (usize::from(j) + usize::from(ny) * usize::from(k))
}

fn corners(cell: [u16; 3]) -> Vec<[u16; 3]> {
    let one = |on: u16| (0..=1).map(move |step| on + step);
    let [i, j, k] = cell;
    one(k)
        .flat_map(|k| one(j).flat_map(move |j| one(i).map(move |i| [i, j, k])))
        .collect()
}

#[test]
fn samples_read_between_their_points_in_proportion_and_outside_by_the_way_back() {
    let mut cases = Cases::new(201);
    for case in 0..60 {
        let size = [(); 3].map(|()| 2 + cases.below(4));
        let lattice = Lattice {
            origin: place(&mut cases, 2.0),
            cell: cases.pick(&[0.25, 1.0, 3.0]),
            size,
        };
        let d: Vec<f32> = (0..lattice.count())
            .map(|_| metres(&mut cases, -1.0, 1.0))
            .collect();
        let samples = Samples::new(lattice, d.clone()).unwrap();
        let top = spot(size) - 1.0;
        for _ in 0..60 {
            let on = DVec3::new(
                metres(&mut cases, -1.5, 6.0).into(),
                metres(&mut cases, -1.5, 6.0).into(),
                metres(&mut cases, -1.5, 6.0).into(),
            );
            let on = if cases.below(4) == 0 { on.round() } else { on };
            let at = lattice.origin.as_dvec3() + on * f64::from(lattice.cell);
            let inside = on.clamp(DVec3::ZERO, top);
            let mut want = on.distance(inside) * f64::from(lattice.cell);
            for point in (0..lattice.count()).map(|n| {
                let [nx, ny, _] = size.map(usize::from);
                [n % nx, n / nx % ny, n / nx / ny].map(|n| u16::try_from(n).unwrap())
            }) {
                let near = (DVec3::ONE - (inside - spot(point)).abs()).max(DVec3::ZERO);
                want += near.element_product() * f64::from(d[slot(point, size)]);
            }
            let got = f64::from(samples.distance(at.as_vec3()));
            assert!(
                (got - want).abs() < 1e-4,
                "case {case} at {on} of {size:?}: {got}, not {want}"
            );
        }
    }
}

#[test]
fn a_lattice_one_point_thick_reads_as_its_one_sheet() {
    let lattice = Lattice {
        origin: Vec3::ZERO,
        cell: 1.0,
        size: [1, 1, 1],
    };
    let samples = Samples::new(lattice, vec![0.25]).unwrap();
    assert_eq!(samples.distance(Vec3::ZERO), 0.25);
    assert_eq!(samples.colour(Vec3::ZERO), [1.0; 4]);
}

#[test]
fn a_broken_sample_reaches_no_point_it_has_no_part_in() {
    let cube = [4, 4, 4];
    for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        for broken in grid(cube) {
            let lattice = Lattice {
                origin: Vec3::ZERO,
                cell: 1.0,
                size: cube,
            };
            let mut d = vec![1.0; lattice.count()];
            d[slot(broken, cube)] = bad;
            let samples = Samples::new(lattice, d).unwrap();
            for on in grid([10; 3]) {
                let on = spot(on);
                let inside = on.min(DVec3::splat(3.0));
                let got = samples.distance(on.as_vec3());
                if inside == spot(broken) {
                    assert!(!got.is_finite(), "{bad} at {broken:?} read {got} at {on}");
                } else {
                    let want = 1.0 + on.distance(inside);
                    assert!(
                        (f64::from(got) - want).abs() < 1e-5,
                        "{bad} at {broken:?} from {on}: {got}, not {want}"
                    );
                }
            }
        }
    }
}

struct Blob {
    balls: Vec<(Vec3, f32)>,
    steep: f32,
}

impl Sdf for Blob {
    fn distance(&self, p: Vec3) -> f32 {
        let far = |(at, radius): &(Vec3, f32)| p.distance(*at) - radius;
        self.steep * self.balls.iter().map(far).fold(f32::MAX, f32::min)
    }

    fn colour(&self, p: Vec3) -> [f32; 4] {
        [0.5 + 0.2 * p.x, 0.5 + 0.2 * p.y, 0.5 + 0.2 * p.z, 0.25]
    }
}

fn slope(field: &Blob, at: Vec3, h: f32) -> Vec3 {
    let along = |way: Vec3| field.distance(at + way * h) - field.distance(at - way * h);
    Vec3::new(along(Vec3::X), along(Vec3::Y), along(Vec3::Z)).normalize()
}

fn lit(field: &Blob, at: Vec3, normal: Vec3, reach: f32) -> f32 {
    let taps = [1.0_f32, 0.75, 0.5625, 0.421_875, 0.316_406_25];
    let hidden = |(n, weight): (u16, f32)| {
        let h = reach * f32::from(n) / 5.0;
        weight * (h - field.distance(at + normal * h)).max(0.0)
    };
    let dark: f32 = (1..).zip(taps).map(hidden).sum();
    if reach > 0.0 {
        (1.0 - 1.6 * dark / reach).clamp(0.5, 1.0)
    } else {
        1.0
    }
}

fn byte(unit: f32) -> f32 {
    unit.clamp(0.0, 1.0) * 255.0
}

fn crossed(d: &[f32], lattice: &Lattice, cell: [u16; 3]) -> Option<Vec3> {
    let ends = corners(cell);
    let mut met = Vec::new();
    for (n, a) in ends.iter().enumerate() {
        for b in &ends[n + 1..] {
            let (da, db) = (
                f64::from(d[slot(*a, lattice.size)]),
                f64::from(d[slot(*b, lattice.size)]),
            );
            let edge = spot(*a).distance_squared(spot(*b)) < 1.5;
            if edge && (da < 0.0) != (db < 0.0) {
                met.push(spot(*a).lerp(spot(*b), da / (da - db)));
            }
        }
    }
    let count = f64::from(u16::try_from(met.len()).unwrap());
    let mean = met.iter().sum::<DVec3>() / count;
    let at = lattice.origin.as_dvec3() + mean * f64::from(lattice.cell);
    (!met.is_empty()).then(|| at.as_vec3())
}

fn grid(size: [u16; 3]) -> impl Iterator<Item = [u16; 3]> {
    let [nx, ny, nz] = size;
    (0..nz).flat_map(move |k| (0..ny).flat_map(move |j| (0..nx).map(move |i| [i, j, k])))
}

#[test]
fn a_bake_has_one_vertex_a_crossed_cell_and_one_quad_a_crossed_edge() {
    let mut cases = Cases::new(202);
    for case in 0..12 {
        let balls = (0..=cases.below(4))
            .map(|_| (place(&mut cases, 0.45), metres(&mut cases, 0.2, 0.5)))
            .collect();
        let steep = cases.pick(&[1.0, 1.0, 3.0]);
        let field = Blob { balls, steep };
        let bake = Bake {
            low: Vec3::splat(-1.0),
            high: Vec3::new(1.0, 1.1, 1.2),
            cell: cases.pick(&[0.11, 0.17, 0.25]),
            crevice: cases.pick(&[0.0, 0.05, 0.3]),
        };
        let lattice = bake.lattice().unwrap();
        let point = |at: [u16; 3]| lattice.origin + Vec3::from(at.map(f32::from)) * lattice.cell;
        let d: Vec<f32> = grid(lattice.size)
            .map(|at| field.distance(point(at)))
            .collect();
        let mesh = bake.mesh(&field).unwrap();
        let cells: Vec<_> = grid(lattice.size.map(|n| n - 1))
            .filter_map(|cell| crossed(&d, &lattice, cell).map(|at| (cell, at)))
            .collect();
        assert_eq!(mesh.at.len(), cells.len(), "case {case}");
        let h = bake.cell / 4.0;
        for (n, (_, net)) in cells.iter().enumerate() {
            let mut at = *net;
            for _ in 0..2 {
                at -= slope(&field, at, h) * field.distance(at).clamp(-2.0 * h, 2.0 * h);
            }
            let normal = slope(&field, at, 2.0 * h);
            let name = format!("case {case}, vertex {n}");
            if at.distance(mesh.at[n]) > 1e-3 {
                assert!(
                    creased(&field, *net, bake.cell),
                    "{name}: {}, not {at}",
                    mesh.at[n]
                );
                continue;
            }
            let at = mesh.at[n];
            assert_eq!(mesh.uv[n], Vec2::new(at.x + at.z, at.y), "{name}");
            if mesh.normal[n].distance(normal) > 1e-2 {
                assert!(creased(&field, at, bake.cell), "{name}: {}", mesh.normal[n]);
                continue;
            }
            let shade = lit(&field, at, mesh.normal[n], bake.crevice);
            let [red, green, blue, still] = field.colour(at);
            let want = [red * shade, green * shade, blue * shade, still].map(byte);
            for (got, want) in mesh.colour[n].iter().zip(want) {
                assert!(
                    (f32::from(*got) - want).abs() < 1.5,
                    "{name}: {got}, not {want}"
                );
            }
        }
        quads(&mesh.index, &d, &lattice, &cells, &format!("case {case}"));
    }
}

#[test]
fn a_bake_closes_any_set_of_points_even_with_the_surface_on_them() {
    let mut cases = Cases::new(203);
    let bake = Bake {
        high: Vec3::splat(3.0),
        ..UNIT
    };
    let lattice = bake.lattice().unwrap();
    for case in 0..8 {
        let d: Vec<f32> = grid(lattice.size)
            .map(|at| {
                let rim = at.iter().any(|n| [0, 1, 7].contains(n));
                cases.pick(if rim { &[1.5] } else { &[-1.0, 0.0, 1.0] })
            })
            .collect();
        let field = |p: Vec3| {
            let [i, j, k] = (p - lattice.origin).round().to_array();
            let near = |n: f32| (0..7).find(|at| f32::from(*at) >= n).unwrap_or(7);
            d[slot([near(i), near(j), near(k)], lattice.size)]
        };
        let mesh = bake.mesh(&field).unwrap();
        let cells: Vec<_> = grid(lattice.size.map(|n| n - 1))
            .filter_map(|cell| crossed(&d, &lattice, cell).map(|at| (cell, at)))
            .collect();
        assert_eq!(mesh.at.len(), cells.len(), "case {case}");
        quads(&mesh.index, &d, &lattice, &cells, &format!("case {case}"));
    }
}

fn creased(field: &Blob, at: Vec3, cell: f32) -> bool {
    let mut near: Vec<f32> = field
        .balls
        .iter()
        .map(|(centre, radius)| at.distance(*centre) - radius)
        .collect();
    near.sort_by(f32::total_cmp);
    near.len() > 1 && near[1] - near[0] < 2.0 * cell
}

fn quads(index: &[u32], d: &[f32], lattice: &Lattice, cells: &[([u16; 3], Vec3)], name: &str) {
    let mut left = index.as_chunks::<6>().0.iter();
    let vertex = |cell: [u16; 3]| cells.iter().position(|(at, _)| *at == cell).unwrap();
    for at in grid(lattice.size.map(|n| n - 1)) {
        for axis in 0..3 {
            let mut to = at;
            to[axis] += 1;
            let ends = [at, to].map(|end| d[slot(end, lattice.size)] < 0.0);
            if ends[0] == ends[1] {
                continue;
            }
            let quad = left.next().expect(name);
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut around = Vec::new();
            for (du, dv) in [(1, 1), (0, 1), (0, 0), (1, 0)] {
                let mut cell = at;
                cell[u] -= du;
                cell[v] -= dv;
                around.push(vertex(cell));
            }
            let mut used: Vec<usize> = quad.iter().map(|i| usize::try_from(*i).unwrap()).collect();
            for tri in used.as_chunks::<3>().0 {
                let steps = tri.map(|n| around.iter().position(|a| *a == n).expect(name));
                let forward = steps.iter().zip(steps.iter().cycle().skip(1));
                let turns: usize = forward.map(|(a, b)| (b + 4 - a) % 4).sum();
                assert_eq!(
                    turns,
                    if ends[0] { 4 } else { 8 },
                    "{name}: {at:?} along {axis}"
                );
            }
            used.sort_unstable();
            used.dedup();
            assert_eq!(used.len(), 4, "{name}: {at:?} along {axis}");
        }
    }
    assert!(left.next().is_none(), "{name}: a quad of no edge");
}

fn asked(bake: Bake, field: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let asked = RefCell::new(Vec::new());
    let watched = |p: Vec3| {
        asked.borrow_mut().push(p);
        field(p)
    };
    assert_eq!(bake.mesh(&watched).unwrap().at.len(), 0);
    asked.into_inner()
}

#[test]
fn a_bake_asks_every_fourth_point_then_only_those_within_twelve_cells() {
    let bake = Bake {
        low: Vec3::new(1.0, 2.0, 3.0),
        high: Vec3::new(24.0, 13.0, 14.0),
        cell: 0.5,
        crevice: 0.0,
    };
    let lattice = bake.lattice().unwrap();
    let point = |at: [u16; 3]| lattice.origin + Vec3::from(at.map(f32::from)) * lattice.cell;
    let wide = lattice.size.map(|n| n.div_ceil(4) + 1);
    let first: Vec<_> = grid(wide).map(|at| point(at.map(|n| n * 4))).collect();
    let field = |p: Vec3| 1.0 + p.distance(Vec3::new(3.0, 5.0, 6.0));
    let near = |at: &[u16; 3]| field(point(at.map(|n| (n + 2) / 4 * 4))) <= 6.0;
    let then = grid(lattice.size).filter(near).map(point);
    let want: Vec<_> = first.iter().copied().chain(then).collect();
    assert_eq!(asked(bake, field), want);
    let all = first.len() + lattice.count();
    assert!(want.len() > first.len() && want.len() < all);
    assert_eq!(asked(bake, |_| 6.0).len(), all, "at the reach itself");
    assert_eq!(asked(bake, |_| 6.0_f32.next_up()), first, "just past it");
}

#[test]
fn a_point_with_no_distance_makes_no_surface() {
    let field = |p: Vec3| {
        if p.distance(Vec3::splat(0.5)) < 0.7 {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        }
    };
    let bake = Bake { cell: 0.25, ..UNIT };
    assert_eq!(bake.mesh(&field).unwrap().at.len(), 0);
}
