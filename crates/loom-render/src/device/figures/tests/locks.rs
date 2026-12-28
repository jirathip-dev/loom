use glam::{IVec3, Mat4, Vec3, Vec4};

use super::combed::{Fibre, SHAPE, fibres, lean_dot, measured, opened, root};
use super::vertex;
use crate::cases::Cases;
use crate::device::skinning::{COMB, Uniform};
use crate::fibres::{nearest_lock, of_cell};
use crate::recipe::{filled, wgsl};
use crate::{Coat, Device, Instance, Root, Skin, Vertex};

const FIBRES: usize = 16;
const LOCKS: Coat = Coat { wool: 0.1, ..SHAPE };
const FURTHEST: f32 = 0.6;
const ROUNDED: f32 = 0.02;

const KERNEL: &str = "
struct Rooted {
    cell: vec3<i32>,
    behind: i32,
    lean: vec4<f32>,
}

@group(0) @binding(4) var<storage, read_write> got: array<Rooted>;

@compute @workgroup_size(1)
fn cs_test(@builtin(global_invocation_id) id: vec3<u32>) {
    let own = id.x * ROOT;
    let a = corner(roots[own]);
    let b = corner(roots[own + 1u]);
    let c = corner(roots[own + 2u]);
    let u = bitcast<f32>(roots[own + 3u]);
    let v = bitcast<f32>(roots[own + 4u]);
    let w = 1.0 - u - v;
    let at = a.rest * w + b.rest * u + c.rest * v;
    let normal = unit(a.rest_normal * w + b.rest_normal * u + c.rest_normal * v, vec3<f32>(0.0, 1.0, 0.0));
    let lock = nearest_lock(at / figure.level.w, normal);
    got[id.x] = Rooted(lock.cell, select(0, 1, lock.behind), vec4<f32>(lock.lean, 0.0));
}
";

const FAR: &str = "
struct Found {
    cell: vec4<i32>,
    to: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> asked: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> found: array<Found>;

@compute @workgroup_size(1)
fn cs_test(@builtin(global_invocation_id) id: vec3<u32>) {
    let lock = nearest_lock(asked[id.x * 2u].xyz, asked[id.x * 2u + 1u].xyz);
    found[id.x] = Found(vec4<i32>(lock.cell, 0), vec4<f32>(lock.to, 0.0));
}
";

const BEFORE: &str = "
fn lock_before(at: vec3<f32>, normal: vec3<f32>) -> Lock {
    let low = vec3<i32>(floor(at));
    var least = 1e9;
    var out: Lock;
    out.cell = low;
    for (var i = 0; i < 27; i++) {
        let cell = low + vec3<i32>(i % 3, (i / 3) % 3, i / 9) - 1;
        let to = vec3<f32>(cell) + 0.15 + 0.7 * hash(vec3<u32>(cell)) - at;
        let far = dot(to, to);
        if far < least {
            least = far;
            out.cell = cell;
            out.to = to;
        }
    }
    let faces = hash(vec3<u32>(out.cell + 911));
    let round = 6.2831853 * faces.y;
    let up = faces.x * 2.0 - 1.0;
    let pole = vec3<f32>(vec2<f32>(cos(round), sin(round)) * sqrt(max(1.0 - up * up, 0.0)), up).xzy;
    out.behind = dot(pole, normal) < 0.0;
    let facing = select(pole, -pole, out.behind);
    let chance = hash(vec3<u32>(out.cell + select(1777, 2887, out.behind)));
    let turn = 6.2831853 * chance.x;
    let across = any_across(facing);
    let lean = across * cos(turn) + cross(facing, across) * sin(turn);
    out.lean = carry(lean, facing, normal);
    out.bend = chance.y;
    return out;
}

struct Told {
    now: vec4<i32>,
    before: vec4<i32>,
}

@group(0) @binding(0) var<storage, read> asked: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> told: array<Told>;

fn changed(at: vec3<f32>, normal: vec3<f32>) -> i32 {
    let now = nearest_lock(at, normal);
    let was = lock_before(at, normal);
    let same = all(now.cell == was.cell) && now.behind == was.behind && now.bend == was.bend;
    return select(1, 0, same && all(now.to == was.to) && distance(now.lean, was.lean) < 1e-5);
}

@compute @workgroup_size(1)
fn cs_test(@builtin(global_invocation_id) id: vec3<u32>) {
    let own = asked[id.x];
    let up = vec3<f32>(0.0, 1.0, 0.0);
    var out: Told;
    out.now = vec4<i32>(nearest_lock(own.xyz, up).cell, 0);
    out.before = vec4<i32>(lock_before(own.xyz, up).cell, changed(own.xyz, up));
    for (var i = 0u; i < 128u; i++) {
        let at = (hash(vec3<u32>(id.x, i, 5u)) * 2.0 - 1.0) * own.w;
        let normal = unit(hash(vec3<u32>(id.x, i, 6u)) * 2.0 - 1.0, up);
        out.before.w += changed(at, normal);
    }
    told[id.x] = out;
}
";

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Rooted {
    lock: [i32; 4],
    lean: [f32; 4],
}

struct Woolly {
    fibre: Fibre,
    lock: [i32; 4],
    lean: Vec3,
}

struct Pose<'a> {
    skins: &'a [Skin],
    place: Mat4,
    palette: &'a [Mat4],
}

const AT_REST: Pose = Pose {
    skins: &[],
    place: Mat4::IDENTITY,
    palette: &[],
};

fn woolly(device: &mut Device, vertices: &[Vertex], roots: &[Root], pose: &Pose) -> Vec<Woolly> {
    let indices: Vec<u32> = (0..).take(vertices.len()).collect();
    let mesh = if pose.skins.is_empty() {
        device.mesh(vertices, &indices)
    } else {
        device.skinned_mesh(vertices, pose.skins, &indices)
    };
    let at = Instance::new(pose.place, [1.0; 4]);
    let fibres = fibres(device, &LOCKS, mesh, roots, at, pose.palette);
    let coat = device.coat(&LOCKS, roots);
    let gpu = device.wgpu();
    let uniform = Uniform {
        level: [0.0, 0.0, 0.0, LOCKS.wool],
        ..bytemuck::Zeroable::zeroed()
    };
    let usage = wgpu::BufferUsages::UNIFORM;
    let uniform = filled(gpu, "figure", bytemuck::bytes_of(&uniform), usage);
    let rest = &device.meshes[mesh.0].as_ref().unwrap().vertices;
    let grown = &device.coats[coat.0].as_ref().unwrap().roots;
    let encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let [figure, place, dress, comb] = COMB;
    let shader = wgsl("locks", &[figure, place, dress, comb, KERNEL]);
    let count = u32::try_from(roots.len()).unwrap();
    let reads = [&uniform, rest, grown, rest];
    let rooted: Vec<Rooted> = measured(device, encoder, shader, &reads, count);
    let pairs = fibres.into_iter().zip(rooted);
    pairs
        .map(|(fibre, rooted)| Woolly {
            fibre,
            lock: rooted.lock,
            lean: Vec3::from_slice(&rooted.lean),
        })
        .collect()
}

fn rooted(device: &mut Device, spots: &[(Vec3, Vec3)], each: usize) -> Vec<Woolly> {
    let (mut vertices, mut roots) = (Vec::new(), Vec::new());
    for (at, normal) in spots {
        let (e, f) = normal.any_orthonormal_pair();
        let first = u32::try_from(vertices.len()).unwrap();
        let low = *at - (e + f) * 0.25e-3;
        vertices.extend([Vec3::ZERO, e, f].map(|corner| Vertex {
            normal: normal.to_array(),
            ..vertex((low + corner * 1e-3).to_array())
        }));
        roots.extend(vec![root([first, first + 1, first + 2]); each]);
    }
    woolly(device, &vertices, &roots, &AT_REST)
}

fn alike<'a>(pairs: impl Iterator<Item = (&'a Woolly, &'a Woolly)>) -> Vec<f32> {
    pairs
        .filter(|(a, b)| a.lock == b.lock)
        .map(|(a, b)| lean_dot(&a.fibre, &b.fibre))
        .collect()
}

fn least(of: &[f32]) -> f32 {
    of.iter().copied().fold(1.0, f32::min)
}

#[test]
fn neighbours_in_a_lock_lean_alike_however_steep_their_skin_is() {
    let Some(mut device) = opened() else { return };
    let mut met = 0;
    for steep in [-0.94_f32, 0.0, 0.94] {
        for turn in 0..8_u8 {
            let turn = f32::from(turn) * 0.8;
            let [some, others] = [-0.001, 0.001].map(|more| {
                let high = steep + more;
                let flat = (1.0 - high * high).sqrt();
                let normal = Vec3::new(turn.cos() * flat, high, turn.sin() * flat);
                let at = normal * 0.33 + Vec3::X * more * 0.1;
                rooted(&mut device, &[(at, normal)], FIBRES)
            });
            let got = alike(some.iter().zip(&others));
            assert!(least(&got) > 0.98, "{steep} up, turned {turn}: {got:?}");
            met += got.len();
        }
    }
    assert!(met > 20 * FIBRES, "{met} pairs of 384 share a lock");
}

#[test]
fn no_skin_is_turned_so_that_neighbours_in_its_lock_lean_apart() {
    let Some(mut device) = opened() else { return };
    let ways: Vec<Vec3> = (0..4000_u16)
        .map(|i| {
            let high = 1.0 - (f32::from(i) + 0.5) / 2000.0;
            let turn = f32::from(i) * 2.399_963;
            let flat = (1.0 - high * high).sqrt();
            Vec3::new(turn.cos() * flat, high, turn.sin() * flat)
        })
        .collect();
    let mut facing = |at: Vec3, tilt: f32| {
        let tilted = |way: &Vec3| (*way + way.any_orthonormal_pair().0 * tilt).normalize();
        let spots: Vec<_> = ways.iter().map(|way| (at, tilted(way))).collect();
        rooted(&mut device, &spots, 1)
    };
    for at in [0.05, 0.25, -0.15].map(|far| Vec3::new(far, 0.05, 0.05)) {
        let still = facing(at, 0.0);
        for tilt in [0.06, -0.06] {
            let tilted = facing(at, tilt);
            let met = alike(still.iter().zip(&tilted));
            assert!(met.len() > 3800, "{} of 4000 share a lock", met.len());
            let least = least(&met);
            assert!(least > 0.98, "{least}, tilted {tilt} at {at}");
        }
    }
}

#[test]
fn a_whole_lock_leans_one_way() {
    let Some(mut device) = opened() else { return };
    let mut pairs = vec![[
        Vec3::new(0.521_882_6, 0.078_429_51, 0.087_586_88),
        Vec3::new(0.485_037_9, 0.078_429_51, 0.007_671_51),
    ]];
    for lock in 0..100_u8 {
        let across = Vec3::new(f32::from(lock % 10), 0.5, f32::from(lock / 10));
        let middle = (across - Vec3::X * 4.5) * LOCKS.wool;
        for way in [Vec3::X, Vec3::Z] {
            pairs.push([-0.4, 0.4].map(|far| middle + way * far * LOCKS.wool));
        }
    }
    let [some, others] = [0, 1].map(|end| {
        let spots: Vec<_> = pairs.iter().map(|ends| (ends[end], Vec3::Y)).collect();
        rooted(&mut device, &spots, FIBRES)
    });
    let ends = some.chunks(FIBRES).zip(others.chunks(FIBRES));
    let met: Vec<Vec<f32>> = ends
        .map(|(some, others)| alike(some.iter().flat_map(|a| others.iter().map(move |b| (a, b)))))
        .collect();
    assert!(!met[0].is_empty(), "the first two share a lock");
    let shared = met.iter().filter(|dots| !dots.is_empty()).count();
    assert!(shared > 20, "{shared} pairs share a lock");
    assert!(met.iter().all(|dots| least(dots) > 0.34), "{met:?}");
}

#[test]
fn two_locks_whose_fibres_bend_alike_are_told_apart() {
    let Some(mut device) = opened() else { return };
    let spots: Vec<_> = (0..1024_u16)
        .map(|i| Vec3::new(f32::from(i % 32), 0.5, f32::from(i / 32)) * LOCKS.wool)
        .map(|at| (at, Vec3::Y))
        .collect();
    let got = rooted(&mut device, &spots, 1);
    let pairs = || (0..got.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
    let bends = |(i, j): (usize, usize)| (got[i].fibre.bend - got[j].fibre.bend).abs() < 1e-3;
    let apart = |&(i, j): &(usize, usize)| got[i].lock != got[j].lock && bends((i, j));
    assert!(pairs().filter(apart).count() > 100, "no two locks collide");
}

fn over(corners: [Vec3; 3], normals: [Vec3; 3]) -> (Vec<Vertex>, Vec<Root>) {
    let vertices = corners.iter().zip(normals).map(|(at, normal)| Vertex {
        normal: normal.normalize().to_array(),
        ..vertex(at.to_array())
    });
    let spread = (0..40_u8).flat_map(|i| (0..40_u8 - i).map(move |j| [i, j]));
    let roots = spread.map(|share| Root {
        share: share.map(|part| (f32::from(part) + 0.25) / 40.0),
        ..root([0, 1, 2])
    });
    (vertices.collect(), roots.collect())
}

fn by_lock(fibres: &[Woolly]) -> Vec<Vec<&Woolly>> {
    let mut locks = std::collections::BTreeMap::<_, Vec<_>>::new();
    for one in fibres {
        locks.entry(one.lock).or_default().push(one);
    }
    locks.into_values().collect()
}

const FACE: [Vec3; 3] = [
    Vec3::new(-0.41, 0.03, -0.13),
    Vec3::new(-0.11, 0.03, -0.09),
    Vec3::new(-0.37, 0.03, 0.18),
];

#[test]
fn a_lock_on_smoothly_shaded_skin_leans_one_way() {
    let Some(mut device) = opened() else { return };
    let turn = Mat4::from_rotation_z(0.7) * Mat4::from_rotation_x(2.4);
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let bones = [
        Mat4::IDENTITY,
        turn,
        Mat4::from_scale(Vec3::new(3.0, 1.0, 1.0)),
        Mat4::from_cols_array_2d(&[
            [1.0, 0.0, 0.0, 0.0],
            [0.8, 1.0, 0.0, 0.0],
            [0.5, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]),
    ];
    for way in 0..8_u8 {
        let around = f32::from(way) * std::f32::consts::FRAC_PI_4;
        let normal = Vec3::new(around.cos(), 1.0, around.sin());
        let (vertices, roots) = over(FACE, [normal; 3]);
        for place in [Mat4::IDENTITY, turn, mirror] {
            for bone in bones {
                let pose = Pose {
                    skins: &[Skin::rigid(0); 3],
                    place,
                    palette: &[bone],
                };
                let got = woolly(&mut device, &vertices, &roots, &pose);
                let locks = by_lock(&got);
                assert!(locks.len() > 4, "{} locks", locks.len());
                for lock in locks {
                    let pairs = lock.iter().flat_map(|a| lock.iter().map(move |b| (*a, *b)));
                    let least = least(&alike(pairs));
                    assert!(least > 0.34, "{least}: {normal}, {bone}, at {place}");
                }
            }
        }
    }
}

#[test]
fn a_fibre_keeps_near_its_locks_lean_whatever_the_shading() {
    let Some(mut device) = opened() else { return };
    let turn = Mat4::from_rotation_z(0.7) * Mat4::from_rotation_x(2.4);
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let middle = (FACE[0] + FACE[1] + FACE[2]) / 3.0;
    for splay in [-4.0, -1.0, 0.0, 1.0, 4.0] {
        let normals = FACE.map(|at| Vec3::Y + (at - middle).normalize() * splay);
        let (vertices, roots) = over(FACE, normals);
        let still = woolly(&mut device, &vertices, &roots, &AT_REST);
        for place in [Mat4::IDENTITY, turn, mirror] {
            let pose = Pose { place, ..AT_REST };
            let got = woolly(&mut device, &vertices, &roots, &pose);
            for (one, still) in got.iter().zip(&still) {
                let leans = one.fibre.leans.normalize();
                let [lean, was] = [still.lean, still.fibre.leans.normalize()]
                    .map(|way| place.transform_vector3(way));
                let off = lean.dot(leans).clamp(-1.0, 1.0).acos();
                assert!(
                    off < FURTHEST + ROUNDED,
                    "{off}, splayed {splay} at {place}"
                );
                assert!(was.dot(leans) > 0.999, "splayed {splay} at {place}");
            }
        }
    }
}

#[test]
fn a_film_finds_the_locks_that_the_comb_does() {
    let Some(mut device) = opened() else { return };
    let mut cases = Cases::new(293);
    let spots: Vec<(Vec3, Vec3)> = (0..600)
        .map(|case| {
            let mut any = || f32::from(cases.below(2_001)) / 1_000.0 - 1.0;
            let far = if case % 2 == 0 { 0.5 } else { 0.05 };
            let at = Vec3::new(any(), any(), any()) * far;
            (at, Vec3::new(any(), any(), any()).normalize_or(Vec3::Y))
        })
        .collect();
    let drawn = rooted(&mut device, &spots, 1);
    let mut met = 0;
    for ((at, normal), drawn) in spots.iter().zip(&drawn) {
        let told = nearest_lock(*at / LOCKS.wool, *normal);
        if told.cell != drawn.lock[..3] {
            continue;
        }
        met += 1;
        let off = told.lean.distance(drawn.lean);
        assert!(
            off < 2e-2,
            "{at}, {normal}: {} for {}",
            told.lean,
            drawn.lean
        );
    }
    assert!(met > 590, "{met} of 600 in the same lock");
}

fn middle_off(cell: [i32; 3], at: Vec3) -> f64 {
    let hashed = of_cell(cell, 0).as_dvec3();
    (IVec3::from_array(cell).as_dvec3() + 0.15 + 0.7 * hashed - at.as_dvec3()).length()
}

#[test]
fn a_film_finds_the_very_locks_that_the_comb_does_however_far_off() {
    let Some(device) = opened() else { return };
    let mut cases = Cases::new(316);
    let sizes = (0..34_i32).map(|bits| 2.0_f32.powi(bits));
    let asked: Vec<[Vec4; 2]> = sizes
        .chain([40_000_000.0; 6])
        .flat_map(|far| [Vec3::splat(far), Vec3::new(far, 9.0, 9.0)])
        .flat_map(|far| [far; 500])
        .map(|far| {
            let mut any = || {
                let ways = [(); 3].map(|()| f32::from(cases.below(2_001)) / 1_000.0 - 1.0);
                Vec3::from_array(ways)
            };
            let at = any() * far;
            let at = if far.x > far.y { at.with_x(far.x) } else { at };
            [at, any().normalize_or(Vec3::Y)].map(|part| part.extend(0.0))
        })
        .collect();
    let gpu = device.wgpu();
    let rows = bytemuck::cast_slice(asked.as_flattened());
    let given = filled(gpu, "asked", rows, wgpu::BufferUsages::STORAGE);
    let encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let [figure, place, dress, comb] = COMB;
    let shader = wgsl("far locks", &[figure, place, dress, comb, FAR]);
    let count = u32::try_from(asked.len()).unwrap();
    let found: Vec<Rooted> = measured(&device, encoder, shader, &[&given], count);
    let exact = gpu.adapter_info().backend == wgpu::Backend::Metal;
    for ([at, normal], drawn) in asked.iter().zip(found) {
        let at = at.truncate();
        let told = nearest_lock(at, normal.truncate());
        let [x, y, z, _] = drawn.lock;
        let rounded = 1.2e-6 * at.abs().max_element();
        if told.cell == [x, y, z] {
            let off = told.to.distance(Vec3::from_slice(&drawn.lean));
            assert!(off < 1e-5 + rounded, "{at}: {off} locks apart");
        } else {
            assert!(!exact, "{at}: {:?} for {:?}", told.cell, drawn.lock);
            let further = middle_off(told.cell, at) - middle_off([x, y, z], at);
            assert!(further.abs() < f64::from(rounded), "{at}: {further}");
        }
    }
}

#[test]
fn wool_keeps_the_very_tufts_it_had_before_there_were_fibres() {
    let Some(device) = opened() else { return };
    let gpu = device.wgpu();
    let mut cases = Cases::new(3164);
    let tie = Vec3::new(-40.774_998, 73.315, -89.579);
    let far_tie = Vec3::new(4_259.25, 4_437.0, -322.499_88);
    let sizes = [4.0, 98.0, 1_000.0, 4_096.0, 65_536.0, 16_777_216.0, 4e9];
    let any = sizes
        .into_iter()
        .flat_map(|far: f32| std::iter::repeat_n(far, 9_000))
        .map(|far| {
            let any = [(); 3].map(|()| f32::from(cases.below(40_001)) / 20_000.0 - 1.0);
            (Vec3::from_array(any) * far).extend(far)
        });
    let asked: Vec<Vec4> = [tie.extend(98.0), far_tie.extend(65_536.0)]
        .into_iter()
        .chain(any)
        .collect();
    let rows = bytemuck::cast_slice(&asked);
    let given = filled(gpu, "asked", rows, wgpu::BufferUsages::STORAGE);
    let encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let [figure, place, dress, comb] = COMB;
    let shader = wgsl("locks before", &[figure, place, dress, comb, BEFORE]);
    let count = u32::try_from(asked.len()).unwrap();
    let told: Vec<[[i32; 4]; 2]> = measured(&device, encoder, shader, &[&given], count);
    for (at, [now, before]) in asked.iter().zip(&told) {
        assert_eq!(before[3], 0, "changed within {} tufts, or at {at}", at.w);
        assert_eq!(now[..3], before[..3], "{at}");
    }
    for ((at, cell), [now, _]) in [(tie, [-42, 73, -90]), (far_tie, [4_259, 4_437, -323])]
        .into_iter()
        .zip(&told)
    {
        assert_eq!(now[..3], cell, "two are equally near {at}");
        assert_eq!(nearest_lock(at, Vec3::Y).cell, cell, "{at}");
    }
}
