use crate::{
    grain::{hash, rand},
    shape::Mesh,
    units,
};
use loom_render::{Vec3, Vertex};
use std::f32::consts::{PI, TAU};

fn vertex(at: Vec3, n: Vec3, uv: [f32; 2]) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: n.to_array(),
        uv,
        colour: [255; 4],
    }
}

pub(crate) const SIDES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Z),
    (Vec3::Y, Vec3::X),
    (Vec3::Z, Vec3::X),
    (Vec3::NEG_X, Vec3::Z),
    (Vec3::NEG_Y, Vec3::X),
    (Vec3::NEG_Z, Vec3::X),
];

pub(crate) fn block() -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let axis = [-0.5, -0.43, 0.43, 0.5];
    for (normal, u) in SIDES {
        let v = normal.cross(u);
        let offset = units::vertex_index(vertices.len());
        for &y in &axis {
            for &x in &axis {
                let p = normal * 0.5 + u * x + v * y;
                let core = p.clamp(Vec3::splat(-0.43), Vec3::splat(0.43));
                let n = (p - core).normalize();
                vertices.push(vertex(core + n * 0.07, n, [x, y]));
            }
        }
        for j in 0..3 {
            for i in 0..3 {
                let a = offset + i + 4 * j;
                indices.extend([a, a + 1, a + 5, a, a + 5, a + 4]);
            }
        }
    }
    (vertices, indices)
}

/// Adds a grid of `columns` by `rows` cells to `mesh`, with a vertex from `corner` at each of its crossings.
pub fn sheet(mesh: &mut Mesh, columns: i32, rows: i32, corner: impl Fn(i32, i32) -> Vertex) {
    let first = units::vertex_index(mesh.0.len());
    let stride = columns.unsigned_abs() + 1;
    for row in 0..=rows {
        for column in 0..=columns {
            mesh.0.push(corner(column, row));
            if row < rows && column < columns {
                let a = first + row.unsigned_abs() * stride + column.unsigned_abs();
                mesh.1
                    .extend([a, a + 1, a + stride + 1, a, a + stride + 1, a + stride]);
            }
        }
    }
}

pub(crate) fn flip(corners: &mut [u32]) {
    for corner in corners.as_chunks_mut::<3>().0 {
        corner.swap(1, 2);
    }
}

pub(crate) fn seam(mesh: &mut Mesh, steps: i32, colour: Vec3, edge: impl Fn(i32, bool) -> Vec3) {
    sheet(mesh, steps, 1, |i, j| {
        let along = edge((i + 1).min(steps), false) - edge((i - 1).max(0), false);
        let across = edge(i, true) - edge(i, false);
        let at = edge(i, j == 1);
        let normal = along.cross(across).normalize_or(Vec3::Y);
        let wide = if j == 1 { across.length() } else { 0. };
        tinted(
            at,
            normal,
            [units::scalar(i) / units::scalar(steps), wide],
            colour,
        )
    });
}

pub(crate) fn stitch(mesh: &mut Mesh, corners: [(Vec3, Vec3, Vec3); 3]) {
    for (at, normal, colour) in corners {
        mesh.1.push(units::vertex_index(mesh.0.len()));
        let uv = if normal.y.abs() > 0.5 {
            [at.x, at.z]
        } else {
            [at.x - at.z, at.y]
        };
        mesh.0.push(tinted(at, normal, uv, colour));
    }
}

pub(crate) fn tinted(at: Vec3, normal: Vec3, uv: [f32; 2], colour: Vec3) -> Vertex {
    let [red, green, blue] = (colour * 255.).to_array().map(units::channel);
    Vertex {
        colour: [red, green, blue, 255],
        ..vertex(at, normal, uv)
    }
}
pub(crate) fn lathe(profile: &[f32], sides: i32, colour: impl Fn(f32) -> Vec3) -> Mesh {
    let mut mesh = Mesh::default();
    let rows = i32::try_from(profile.len()).unwrap_or(1) - 1;
    let radius = |j: i32| {
        let j = usize::try_from(j.clamp(0, rows)).unwrap_or_default();
        profile.get(j).copied().unwrap_or_default()
    };
    sheet(&mut mesh, sides, rows, |i, j| {
        let (s, c) = (-units::scalar(i % sides) * TAU / units::scalar(sides)).sin_cos();
        let t = units::scalar(j) / units::scalar(rows);
        let rise = units::scalar((j + 1).min(rows) - (j - 1).max(0)) / units::scalar(rows);
        let normal = Vec3::new(c * rise, radius(j - 1) - radius(j + 1), s * rise);
        let r = radius(j);
        tinted(
            Vec3::new(c * r, t - 0.5, s * r),
            normal.normalize_or(Vec3::Y),
            [units::scalar(i) / units::scalar(sides), t],
            colour(t),
        )
    });
    mesh
}
pub(crate) fn sphere(columns: i32, rows: i32, nap: f32) -> Mesh {
    let mut mesh = Mesh::default();
    sheet(&mut mesh, columns, rows, |i, j| {
        let latitude = units::scalar(j) / units::scalar(rows);
        let turn = |i: i32| units::scalar(i) / units::scalar(columns);
        let (s, c) = (turn(i % columns) * TAU).sin_cos();
        let (radius, y) = (latitude * PI).sin_cos();
        let normal = Vec3::new(radius * c, y, radius * s);
        let pole = j == 0 || j == rows;
        let seed = hash(if pole { 0 } else { i % columns }, j + 401);
        let dent = nap * rand(seed);
        let tone = 1. - dent * 4.;
        tinted(
            normal * (0.5 - dent),
            normal,
            [turn(i), latitude],
            Vec3::splat(tone),
        )
    });
    mesh
}

pub(crate) fn cap(
    mesh: &mut Mesh,
    (middle, face): (Vec3, Vec3),
    sides: i32,
    rim: impl Fn(i32) -> Vec3,
    colour: impl Fn(i32) -> Vec3,
) {
    for i in 0..sides {
        let (one, next) = (rim(i), rim((i + 1) % sides));
        let [from, to] = if face.y > 0. {
            [next, one]
        } else {
            [one, next]
        };
        stitch(mesh, [middle, from, to].map(|at| (at, face, colour(i))));
    }
}

pub(crate) fn lid(
    mesh: &mut Mesh,
    radius: f32,
    sides: i32,
    up: Vec3,
    colour: impl Fn(i32) -> Vec3,
) {
    let middle = up * 0.5;
    let rim = |i: i32| {
        let (s, c) = (units::scalar(i) * TAU / units::scalar(sides)).sin_cos();
        middle + Vec3::new(c, 0., s) * radius
    };
    cap(mesh, (middle, up), sides, rim, colour);
}

pub(crate) fn round(top: f32) -> Mesh {
    let mut mesh = lathe(&[0.5, top], 20, |_| Vec3::ONE);
    lid(&mut mesh, top, 20, Vec3::Y, |_| Vec3::ONE);
    lid(&mut mesh, 0.5, 20, -Vec3::Y, |_| Vec3::ONE);
    mesh
}

pub(crate) fn corner() -> Mesh {
    let mut mesh = Mesh::default();
    let points = [Vec3::ZERO, Vec3::Z, Vec3::X];
    let half = Vec3::Y * 0.5;
    let mut face = |corners: [Vec3; 3], normal: Vec3| {
        stitch(&mut mesh, corners.map(|at| (at, normal, Vec3::ONE)));
    };
    let [a, b, c] = points;
    face([a + half, b + half, c + half], Vec3::Y);
    face([a - half, c - half, b - half], -Vec3::Y);
    for (from, to, out) in [
        (a, b, -Vec3::X),
        (b, c, Vec3::X + Vec3::Z),
        (c, a, -Vec3::Z),
    ] {
        let out = out.normalize();
        face([from - half, to - half, to + half], out);
        face([from - half, to + half, from + half], out);
    }
    mesh
}

pub(crate) fn ring() -> Mesh {
    let mut vertices = vec![];
    let mut indices = vec![];
    for i in 0..=48 {
        let (s, c) = (units::scalar(i) * TAU / 48.0).sin_cos();
        for radius in [0.45, 0.5] {
            vertices.push(vertex(
                Vec3::new(c * radius, 0., s * radius),
                Vec3::Y,
                [c * radius, s * radius],
            ));
        }
        if i < 48 {
            let index = i * 2;
            indices.extend([index, index + 2, index + 1, index + 1, index + 2, index + 3]);
        }
    }
    (vertices, indices)
}
