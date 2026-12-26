use crate::{
    grain::{hash, mix, ramp, rand},
    shape::{
        Mesh,
        basic::{cap, flip, lathe, lid, seam, sheet, tinted},
    },
    units,
};
use loom_render::Vec3;
use std::f32::consts::{PI, TAU};

const FRESH: Vec3 = Vec3::new(1., 0.97, 0.92);
const DUSTY: Vec3 = Vec3::new(0.74, 0.71, 0.66);
const MOSS: Vec3 = Vec3::new(0.34, 0.47, 0.13);
fn lumps(at: Vec3, channel: i32) -> f32 {
    let cell = at.floor();
    let part = at - cell;
    let [x, y, z] = cell.to_array().map(units::sample);
    let corner = |i: i32, j: i32, k: i32| rand(hash(x + i + 59 * (z + k), y + j + 83 * channel));
    let [across, up, along] = part.to_array().map(|t| ramp(0., 1., t));
    let row = |j, k| mix(corner(0, j, k), corner(1, j, k), across);
    let layer = |k| mix(row(0, k), row(1, k), up);
    mix(layer(0), layer(1), along)
}

pub(crate) fn block(moss: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let axis = [-0.5, -0.46, -0.4, -0.16, 0.16, 0.4, 0.46, 0.5];
    for normal in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
        let u = if normal.x.abs() > 0.9 {
            Vec3::Z
        } else {
            Vec3::X
        };
        let v = normal.cross(u);
        sheet(&mut mesh, 7, 7, |i, j| {
            let at = |n: i32| {
                axis.get(usize::try_from(n).unwrap_or_default())
                    .copied()
                    .unwrap_or(0.5)
            };
            let p = normal * 0.5 + u * at(i) + v * at(j);
            let core = p.clamp(Vec3::splat(-0.42), Vec3::splat(0.42));
            let n = (p - core).normalize_or(normal);
            let edge = ramp(0.78, 1., 1. - n.abs().max_element() + 0.78);
            let chip = lumps(p * 4.3 + 9., 1);
            let point = core + n * (0.08 - 0.055 * edge * chip - 0.022 * lumps(p * 3. + 5., 2));
            let worn = ramp(0.02, 0.16, 1. - n.abs().max_element());
            let stain = 0.72 + 0.28 * ramp(-0.5, 0.1, p.y + 0.3 * lumps(p * 5., 3));
            let face = DUSTY.lerp(FRESH, 0.25 + 0.75 * worn) * stain;
            let cover = ramp(0.52, 0.68, p.y + 0.62 * lumps(p * 4.1, 4) - 0.2) * moss;
            let green = MOSS * (0.7 + 0.6 * lumps(p * 9., 5));
            tinted(point, n, [at(i), at(j)], face.lerp(green, cover))
        });
    }
    mesh
}
pub(crate) fn rock(columns: i32, rows: i32, form: i32, moss: f32) -> Mesh {
    let planes: Vec<(Vec3, f32)> = (0..15)
        .map(|i| {
            let s = hash(i + 7 * form, 211 + form);
            let y = 1. - 2. * (units::scalar(i) + 0.5) / 15.;
            let turn = units::scalar(i) * 2.399 + rand(s) * 0.7;
            let r = (1. - y * y).sqrt();
            let n = Vec3::new(turn.cos() * r, y, turn.sin() * r);
            (n, 0.36 + 0.13 * rand(s >> 11))
        })
        .collect();
    let reach = |dir: Vec3| {
        let (mut near, mut next) = (0.6_f32, 0.6_f32);
        for &(n, d) in &planes {
            let facing = dir.dot(n);
            if facing > 0.05 {
                let r = d / facing;
                next = next.min(r.max(near));
                near = near.min(r);
            }
        }
        let gap = ((next - near) / 0.055).clamp(0., 1.);
        let round = 0.016 * (1. - gap) * (1. - gap);
        (near - round, 1. - gap)
    };
    let direction = |i: i32, j: i32| {
        let (s, c) = (units::scalar(i % columns) * TAU / units::scalar(columns)).sin_cos();
        let (radius, y) = (units::scalar(j) * PI / units::scalar(rows)).sin_cos();
        Vec3::new(radius * c, y, radius * s)
    };
    let mut mesh = Mesh::default();
    sheet(&mut mesh, columns, rows, |i, j| {
        let dir = direction(i, j);
        let (r, edge) = reach(dir);
        let p = dir * r;
        let east = dir.cross(Vec3::Y).normalize_or(Vec3::X);
        let north = east.cross(dir);
        let step = 0.045;
        let side = |to: Vec3| {
            let d = (dir + to * step).normalize();
            d * reach(d).0
        };
        let n = (side(east) - side(-east))
            .cross(side(north) - side(-north))
            .normalize_or(dir);
        let n = if n.dot(dir) < 0. { -n } else { n };
        let stone = DUSTY.lerp(FRESH, 0.2 + 0.8 * edge) * (0.76 + 0.3 * lumps(p * 5.3 + 3., 6));
        let earth = 0.62 + 0.38 * ramp(-0.42, -0.1, p.y);
        let cover = ramp(0.55, 0.95, n.y + 0.9 * (lumps(p * 4.6 + 11., 7) - 0.42));
        let green = MOSS * (0.62 + 0.7 * lumps(p * 11., 8));
        let uv = [
            units::scalar(i) / units::scalar(columns),
            units::scalar(j) / units::scalar(rows),
        ];
        tinted(p, n, uv, (stone * earth).lerp(green, cover * moss))
    });
    mesh
}
pub(crate) fn moss() -> Mesh {
    let mut mesh = Mesh::default();
    let point = |i: i32, j: i32| {
        let (s, c) = (units::scalar(i % 22) * TAU / 22.).sin_cos();
        let r = units::scalar(j) / 6.;
        let rim = 0.27 + 0.26 * lumps(Vec3::new(c, 0., s) * 2.6 + 4., 9);
        let flat = Vec3::new(c, 0., s) * r * rim;
        let bumps = 0.7 + 0.6 * lumps(flat * 13. + 2., 10);
        flat + Vec3::Y * ((1. - r * r).max(0.).sqrt() * 0.42 * bumps - 0.06)
    };
    sheet(&mut mesh, 22, 6, |i, j| {
        let p = point(i, j);
        let n = (p * Vec3::new(1.6, 2.4, 1.6) + Vec3::Y * 0.35).normalize_or(Vec3::Y);
        let tone = 0.3 + 0.52 * lumps(p * 12. + 7., 11);
        tinted(p, n, [p.x * 2., p.z * 2.], Vec3::new(0.86, 1., 0.66) * tone)
    });
    mesh
}
pub(crate) fn trunk() -> Mesh {
    let mut mesh = Mesh::default();
    let round = |i: i32| {
        let turn = units::scalar(i % 15) * TAU / 15.;
        (turn, Vec3::new(turn.cos(), 0., turn.sin()))
    };
    let point = |i: i32, up: f32| {
        let (turn, out) = round(i);
        let roots = 0.5 + 0.5 * (turn * 3.).cos();
        let girth = 0.5 * (1. - 0.52 * up) + (1. - up).powi(5) * (0.24 + 0.62 * roots);
        out * girth + Vec3::Y * (up - 0.5)
    };
    sheet(&mut mesh, 15, 7, |i, j| {
        let up = units::scalar(j) / 7.;
        let (_, out) = round(i);
        let foot = (1. - up).powi(5);
        let normal = (out + Vec3::Y * (0.12 + foot * 0.8)).normalize();
        let tone = 0.62 + 0.38 * ramp(0., 0.25, up);
        let green = ramp(0.55, 0.2, up + 0.4 * lumps(out * 1.7 + 6., 12)) * 0.6;
        let colour = (Vec3::ONE * tone).lerp(MOSS * 1.25, green);
        tinted(point(i, up), normal, [units::scalar(i) / 15., up], colour)
    });
    flip(&mut mesh.1);
    for (up, face, tone) in [(0., -Vec3::Y, 0.62), (1., Vec3::Y, 1.)] {
        let middle = Vec3::Y * (up - 0.5);
        let rim = |i| point(i, up);
        cap(&mut mesh, (middle, face), 15, rim, |_| Vec3::splat(tone));
    }
    mesh
}
pub(crate) fn flame() -> Mesh {
    let profile = [0.05, 0.36, 0.5, 0.42, 0.25, 0.09, 0.];
    let colour = |t: f32| {
        Vec3::new(1., 0.92 - 0.55 * t, 0.62 - 0.55 * t.sqrt()).max(Vec3::ZERO) * (1.05 - 0.4 * t)
    };
    let mut mesh = lathe(&profile, 12, colour);
    lid(&mut mesh, 0.05, 12, -Vec3::Y, |_| colour(0.));
    mesh
}
pub(crate) fn tent() -> Mesh {
    const LONG: i32 = 18;
    const DOWN: i32 = 10;
    const OVER: i32 = 2 * DOWN + 1;
    let half = |k: i32| {
        if k > DOWN {
            (1., k - DOWN - 1)
        } else {
            (-1., DOWN - k)
        }
    };
    let point = |hand: f32, i: i32, j: i32, inside: bool| {
        let (z, t) = (units::scalar(i) / 18. - 0.5, units::scalar(j) / 10.);
        let slack = (t * PI).sin() * (0.05 + 0.03 * (z * 21.).sin());
        let hem = 0.045 * (z * PI * 5.).cos().abs() * t.powi(6);
        let ridge = 1.42 - 0.07 * (1. - 4. * z * z);
        let sink = if inside { 0.018 } else { 0. };
        Vec3::new(
            hand * (0.02 + 1.02 * t - slack - sink),
            ridge * (1. - t) + hem - slack * 0.5 - sink,
            z * 2.36,
        )
    };
    let mut mesh = Mesh::default();
    let cloth = Vec3::new(1., 0.97, 0.9);
    for inside in [false, true] {
        let first = mesh.1.len();
        sheet(&mut mesh, LONG, OVER, |i, k| {
            let (hand, j) = half(k);
            let edge = |a: i32, b: i32| point(hand, a.clamp(0, LONG), b.clamp(0, DOWN), inside);
            let n = (edge(i, j + 1) - edge(i, j - 1))
                .cross(edge(i + 1, j) - edge(i - 1, j))
                .normalize_or(Vec3::Y);
            let n = if (n.x * hand < 0.) == inside { n } else { -n };
            let stripe = if (i / 3) % 2 == 0 { 1. } else { 0.74 };
            let soil = 1. - 0.45 * ramp(0.72, 1., units::scalar(j) / 10.);
            let shade = if inside { 0.6 } else { 1. };
            tinted(
                edge(i, j),
                n,
                [units::scalar(i) / 6., units::scalar(k) / 5.],
                cloth * (stripe * soil * shade),
            )
        });
        if inside {
            flip(mesh.1.get_mut(first..).unwrap_or_default());
        }
    }
    let over = |i: i32, k: i32, inside: bool| {
        let (hand, j) = half(k);
        point(hand, i, j, inside)
    };
    let (hem, gable) = (cloth * 0.5, cloth * 0.7);
    seam(&mut mesh, LONG, hem, |i, outer| over(i, 0, !outer));
    seam(&mut mesh, LONG, hem, |i, inner| over(i, OVER, inner));
    seam(&mut mesh, OVER, gable, |k, inner| over(0, k, inner));
    seam(&mut mesh, OVER, gable, |k, outer| over(LONG, k, !outer));
    mesh
}
pub(crate) fn barrel() -> Mesh {
    let profile = [0.40, 0.455, 0.49, 0.5, 0.49, 0.455, 0.40];
    let mut mesh = lathe(&profile, 24, |t| Vec3::ONE * (0.72 + 0.28 * (t * PI).sin()));
    lid(&mut mesh, 0.4, 24, Vec3::Y, |i| {
        Vec3::splat(if i % 4 < 2 { 0.92 } else { 0.72 })
    });
    lid(&mut mesh, 0.4, 24, -Vec3::Y, |_| Vec3::splat(0.72));
    mesh
}
