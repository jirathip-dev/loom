use crate::{
    grain::{hash, mix, rand},
    shape::{Mesh, basic::tinted},
    units,
};
use loom_render::Vec3;
use std::f32::consts::TAU;

type Corner = (Vec3, Vec3);

fn leaf(mesh: &mut Mesh, normal: Vec3, corners: [Corner; 3]) {
    facet(mesh, normal, corners.map(|one| (one, [one.0.x, one.0.z])));
}

fn facet(mesh: &mut Mesh, normal: Vec3, corners: [(Corner, [f32; 2]); 3]) {
    let first = units::vertex_index(mesh.0.len());
    let normal = normal.normalize_or(Vec3::Y);
    for ((at, colour), uv) in corners {
        mesh.0.push(tinted(at, normal, uv, colour));
    }
    mesh.1
        .extend([0, 1, 2, 0, 2, 1].map(|corner| first + corner));
}

fn around(a: f32) -> Vec3 {
    Vec3::new(a.cos(), 0., a.sin())
}
fn blade(
    mesh: &mut Mesh,
    path: impl Fn(f32) -> Vec3,
    across: Vec3,
    normal: Vec3,
    [foot, tip]: [Vec3; 2],
) {
    let (long, half) = (path(0.).distance(path(1.)), across.length());
    let at = |t: f32, side: f32| {
        let wide = side * (1. - 0.62 * t);
        let corner = (path(t) + across * wide, foot.lerp(tip, t));
        (corner, [half * wide, long * t])
    };
    facet(mesh, normal, [at(0., -1.), at(0.58, 1.), at(0., 1.)]);
    facet(mesh, normal, [at(0., -1.), at(0.58, -1.), at(0.58, 1.)]);
    facet(mesh, normal, [at(0.58, -1.), at(1., 0.), at(0.58, 1.)]);
}
pub(crate) fn pine(layers: i32, pairs: i32) -> Mesh {
    let mut mesh = Mesh::default();
    core(&mut mesh);
    for layer in 0..layers {
        let f = units::scalar(layer) / units::scalar(layers);
        let crowd = units::scalar(layers) * 0.95;
        let count = units::sample(mix(crowd, 5., f).round());
        let radius = 0.5 * (1. - f).powf(0.82) + 0.035;
        for i in 0..count {
            let seed = hash(i + 24, layer + 83);
            let turn = units::scalar(i) / units::scalar(count) + 0.38 * units::scalar(layer);
            let angle = TAU * turn + 0.35 * (rand(seed >> 4) - 0.5);
            let out = around(angle);
            let side = Vec3::new(-out.z, 0., out.x);
            let reach = radius * (0.74 + 0.36 * rand(seed));
            let start = 0.19 + 0.74 * f + 0.022 * rand(seed >> 9);
            let droop = mix(0.15, 0.03, f) + 0.04 * rand(seed >> 12);
            let path = |t: f32| {
                out * (reach * t) + Vec3::Y * (start + 0.045 * t - droop * t * t.max(0.25))
            };
            let light = (0.72 + 0.34 * rand(seed >> 7)) * (0.66 + 0.4 * f);
            let green = |t: f32| {
                let tone = light * mix(0.26, 1.02, t);
                Vec3::new(tone * mix(0.8, 1., t), tone, tone * mix(0.95, 0.83, t))
            };
            let width = (reach * mix(0.36, 0.5, f)).min(0.105);
            for j in 0..pairs {
                let t = (units::scalar(j) + 0.35) / units::scalar(pairs);
                let step = 0.9 / units::scalar(pairs);
                for hand in [-1., 1.] {
                    let sag = 0.018 + 0.03 * rand(hash(j + 9, i + layer * 17));
                    let tip = path(t + step * 1.25) + side * (hand * width * (1. - 0.74 * t))
                        - Vec3::Y * sag;
                    leaf(
                        &mut mesh,
                        out * 0.8 + Vec3::Y * 0.8 + side * (hand * 0.4),
                        [
                            (path((t - step * 0.7).max(0.)), green(t * 0.55)),
                            (path(t + step * 0.75), green(t * 0.7 + 0.12)),
                            (tip, green((t + 0.42).min(1.))),
                        ],
                    );
                }
            }
            let neck = path(0.8);
            leaf(
                &mut mesh,
                out + Vec3::Y * 0.8,
                [
                    (neck - side * (width * 0.17), green(0.7)),
                    (neck + side * (width * 0.17), green(0.7)),
                    (path(1.1), green(1.)),
                ],
            );
        }
    }
    mesh
}
fn core(mesh: &mut Mesh) {
    let shade = Vec3::new(0.09, 0.12, 0.10);
    for i in 0..9 {
        let edge = |i: i32| around(units::scalar(i % 9) * TAU / 9.) * 0.25 + Vec3::Y * 0.2;
        let middle = (edge(i) + edge(i + 1)) * Vec3::new(1., 0., 1.);
        leaf(
            mesh,
            middle + Vec3::Y * 0.2,
            [
                (edge(i), shade),
                (edge(i + 1), shade),
                (Vec3::Y * 0.84, shade * 1.6),
            ],
        );
    }
}

pub(crate) fn grass() -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..24 {
        let seed = hash(i + 8, 7);
        let angle = TAU * rand(seed);
        let foot = around(angle * 2.7) * (rand(seed >> 15) * 0.42);
        let out = around(angle);
        let (tall, lean) = (0.4 + 0.6 * rand(seed >> 5), 0.12 + 0.3 * rand(seed >> 10));
        let dry = rand(seed >> 9);
        let tip = Vec3::new(0.76, 0.86, 0.54).lerp(Vec3::new(1., 0.94, 0.72), dry);
        blade(
            &mut mesh,
            |t| foot + out * (lean * t * t) + Vec3::Y * (tall * (t - 0.18 * t * t)),
            Vec3::new(-out.z, 0., out.x) * 0.026,
            Vec3::Y + out * 0.3,
            [Vec3::new(0.26, 0.36, 0.2), tip],
        );
    }
    mesh
}

pub(crate) fn fern() -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..9 {
        let seed = hash(i + 60, 21);
        let out = around(TAU * units::scalar(i) / 9. + 0.5 * rand(seed));
        let side = Vec3::new(-out.z, 0., out.x);
        let (reach, tall) = (0.4 + 0.2 * rand(seed >> 6), 0.55 + 0.35 * rand(seed >> 11));
        let path = |t: f32| out * (reach * t) + Vec3::Y * (tall * (1.7 * t - 1.25 * t * t));
        let light = 0.72 + 0.28 * rand(seed >> 14);
        for j in 0..8 {
            let t = (units::scalar(j) + 1.) / 9.;
            let wide = 0.17 * (1. - t * t) + 0.02;
            let green = |k: f32| Vec3::new(0.62 + 0.2 * t, 1., 0.42) * (light * k);
            for hand in [-1., 1.] {
                leaf(
                    &mut mesh,
                    Vec3::Y + out * 0.4 + side * (hand * 0.3),
                    [
                        (path(t - 0.075), green(0.42)),
                        (path(t + 0.045), green(0.5)),
                        (
                            path(t + 0.07) + side * (hand * wide) - Vec3::Y * 0.035,
                            green(1.),
                        ),
                    ],
                );
            }
        }
    }
    mesh
}
pub(crate) fn shrub() -> Mesh {
    bunch(|warm| Vec3::new(0.66 + warm, 1., 0.46))
}
pub(crate) fn blossom() -> Mesh {
    bunch(|warm| {
        if (0.27..).contains(&warm) {
            Vec3::new(0.42, 0.62, 0.26)
        } else {
            Vec3::splat(0.9 + 0.3 * warm)
        }
    })
}
fn bunch(tint: impl Fn(f32) -> Vec3) -> Mesh {
    let mut mesh = Mesh::default();
    let leaves = 190;
    for i in 0..leaves {
        let seed = hash(i + 5, 97);
        let y = 1. - 1.12 * (units::scalar(i) + 0.5) / units::scalar(leaves);
        let ring = (1. - y * y).max(0.).sqrt();
        let dir = around(units::scalar(i) * 2.399) * ring + Vec3::Y * y;
        let lobe = 0.8 + 0.2 * (dir.x * 5.1 + dir.z * 3.7).sin() * (dir.y * 4.3 + 1.).cos();
        let deep = 0.72 + 0.3 * rand(seed >> 3);
        let at = dir * Vec3::new(0.46, 0.56, 0.46) * lobe * deep + Vec3::Y * 0.26;
        let along = (dir.cross(Vec3::Y) * (rand(seed) - 0.5) + dir * 0.35 - Vec3::Y * 0.25)
            .normalize_or(Vec3::X);
        let across = along.cross(dir).normalize_or(Vec3::Z) * (0.052 + 0.02 * rand(seed >> 8));
        let tone = mix(0.36, 1., (deep - 0.72) / 0.3) * (0.62 + 0.38 * dir.y.max(0.));
        let warm = rand(seed >> 12) * 0.3;
        let hue = tint(warm) * tone;
        let (foot, tip) = (at - along * 0.075, at + along * 0.095);
        let mid = at + dir * 0.014;
        leaf(
            &mut mesh,
            dir + Vec3::Y * 0.35,
            [(foot, hue * 0.6), (mid - across, hue), (tip, hue)],
        );
        leaf(
            &mut mesh,
            dir + Vec3::Y * 0.35,
            [(foot, hue * 0.6), (mid + across, hue), (tip, hue)],
        );
    }
    mesh
}
pub(crate) fn litter() -> Mesh {
    let mut mesh = Mesh::default();
    let spot = |seed: u32, lift: f32| {
        around(TAU * rand(seed)) * (0.52 * rand(seed >> 13).sqrt()) + Vec3::Y * lift
    };
    for i in 0..26 {
        let seed = hash(i + 3, 151);
        let (at, along) = (spot(seed, 0.018), around(9. * rand(seed >> 7)));
        let across = Vec3::new(-along.z, 0.12, along.x);
        let hue = [
            Vec3::new(0.38, 0.20, 0.09),
            Vec3::new(0.36, 0.28, 0.13),
            Vec3::new(0.20, 0.13, 0.08),
        ]
        .into_iter()
        .cycle()
        .nth(usize::try_from(seed % 3).unwrap_or_default())
        .unwrap_or(Vec3::ONE);
        let size = 0.032 + 0.03 * rand(seed >> 10);
        leaf(
            &mut mesh,
            Vec3::Y + along * 0.2,
            [
                (at - along * size, hue),
                (at + across * (size * 0.6), hue),
                (at + along * (size * 1.3), hue * 0.8),
            ],
        );
    }
    for i in 0..7 {
        let seed = hash(i + 40, 163);
        let (at, along) = (spot(seed, 0.022), around(7. * rand(seed >> 7)));
        let bark = Vec3::new(0.15, 0.11, 0.08);
        blade(
            &mut mesh,
            |t| at + along * ((t - 0.5) * 0.24) + Vec3::Y * (0.03 * t),
            Vec3::new(-along.z, 0., along.x) * 0.013,
            Vec3::Y,
            [bark, bark * 1.5],
        );
    }
    mesh
}
pub(crate) fn flower() -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..9 {
        let seed = hash(i + 14, 181);
        let foot = around(TAU * rand(seed)) * (0.46 * rand(seed >> 9));
        let lean = around(5. * rand(seed >> 5)) * 0.12;
        let head = foot + lean + Vec3::Y * (0.5 + 0.5 * rand(seed >> 12));
        let stem = Vec3::new(0.13, 0.22, 0.05);
        blade(
            &mut mesh,
            |t| foot.lerp(head, t),
            around(rand(seed) * 6.) * 0.018,
            Vec3::Y,
            [stem * 0.6, stem],
        );
        let petal = match i % 3 {
            0 => Vec3::new(0.92, 0.88, 0.76),
            1 => Vec3::new(0.86, 0.55, 0.10),
            _ => Vec3::new(0.42, 0.26, 0.68),
        };
        for k in 0..5 {
            let a = around(TAU * units::scalar(k) / 5.);
            let b = around(TAU * (units::scalar(k) + 0.85) / 5.);
            leaf(
                &mut mesh,
                Vec3::Y,
                [
                    (head, petal * 0.55),
                    (head + a * 0.105 + Vec3::Y * 0.02, petal),
                    (head + b * 0.105 + Vec3::Y * 0.02, petal),
                ],
            );
        }
    }
    mesh
}

pub(crate) fn reed() -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..17 {
        let seed = hash(i + 31, 199);
        let out = around(TAU * rand(seed));
        let foot = around(17. * rand(seed >> 4)) * (0.3 * rand(seed >> 8));
        let tall = 0.6 + 0.4 * rand(seed >> 12);
        let lean = 0.08 + 0.2 * rand(seed >> 2);
        let path = |t: f32| foot + out * (lean * t * t) + Vec3::Y * (tall * t);
        blade(
            &mut mesh,
            path,
            Vec3::new(-out.z, 0., out.x) * 0.02,
            Vec3::Y * 0.7 + out,
            [Vec3::new(0.2, 0.3, 0.14), Vec3::new(0.82, 0.84, 0.44)],
        );
        if i % 4 == 0 {
            let brown = Vec3::new(0.34, 0.17, 0.08);
            for turn in 0..3 {
                blade(
                    &mut mesh,
                    |t| path(0.96) + Vec3::Y * (0.17 * t - 0.05),
                    around(units::scalar(turn) * 2.1) * 0.03,
                    out + Vec3::Y * 0.4,
                    [brown, brown * 1.4],
                );
            }
        }
    }
    mesh
}
