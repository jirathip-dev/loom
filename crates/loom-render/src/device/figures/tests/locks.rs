use glam::{Mat4, Vec3};

use super::combed::{Fibre, SHAPE, fibres, lean_dot, measured, opened, root};
use super::vertex;
use crate::device::skinning::{COMB, Uniform};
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
    let [figure, place, comb] = COMB;
    let shader = wgsl("locks", &[figure, place, comb, KERNEL]);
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
