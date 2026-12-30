use crate::cases::Cases;
pub(crate) use crate::effects::tests::some;
use crate::touch::{Level, Posed, Touchable};
use crate::{Coat, Skin, Vertex};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::collections::BTreeMap;

pub const LEVELS: [Level; 4] = [
    Level::Exact,
    Level::Within(1e-6),
    Level::LIVE,
    Level::Within(0.05),
];

pub const THREE_LEVELS: [Level; 3] = [Level::Exact, Level::LIVE, Level::Within(0.05)];

pub fn vertex(at: Vec3, normal: Vec3) -> Vertex {
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

/// A square of two triangles that share no corner.
pub fn square() -> (Vec<Vertex>, Vec<u32>) {
    let at = [
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
    ];
    let vertices = at.map(|(x, z)| vertex(Vec3::new(x, 0.0, z), Vec3::Y));
    (vertices.to_vec(), (0..6).collect())
}

pub fn turned(cases: &mut Cases) -> Quat {
    let axis = some(cases, 1.0).normalize_or(Vec3::X);
    Quat::from_axis_angle(axis, f32::from(cases.below(628)) / 100.0)
}

/// The eight corners of a box and its twelve sides, seen from outside.
pub fn sides(half: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let signs = |i: u8| [1, 2, 4].map(|bit| if i & bit == 0 { -1.0 } else { 1.0 });
    let points = (0..8).map(|i| Vec3::from(signs(i)) * half).collect();
    let quads: [[u32; 4]; 6] = [
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [2, 6, 7, 3],
        [0, 1, 5, 4],
        [4, 5, 7, 6],
        [0, 2, 3, 1],
    ];
    let split = |[a, b, c, d]: [u32; 4]| [[a, b, c], [a, c, d]];
    (points, quads.into_iter().flat_map(split).collect())
}

/// The corners of a box's twelve sides, three a side: none is shared and all face up.
pub fn torn(half: Vec3) -> Vec<Vertex> {
    let (points, triangles) = sides(half);
    let corners = triangles.as_flattened().iter();
    let corners = corners.map(|i| vertex(points[usize::try_from(*i).unwrap()], Vec3::Y));
    corners.collect()
}

pub fn shifted(vertices: &[Vertex], by: impl Fn(usize) -> Vec3) -> Vec<Vertex> {
    let own = vertices.iter().enumerate().map(|(i, one)| Vertex {
        at: (Vec3::from(one.at) + by(i)).to_array(),
        ..*one
    });
    own.collect()
}

/// A mask for a box that is bare but for its top.
pub fn only_top(half: Vec3) -> Vec<f32> {
    let sides = torn(half);
    let (sides, _) = sides.as_chunks::<3>();
    let grows = |side: &[Vertex; 3]| f32::from(u8::from(side.iter().all(|one| one.at[1] > 0.0)));
    sides.iter().flat_map(|side| [grows(side); 3]).collect()
}

pub fn block(half: Vec3) -> Touchable {
    let (points, triangles) = sides(half);
    Touchable::hull(&points, &triangles, 0.0)
}

pub fn ball(radius: f32) -> Touchable {
    Touchable::hull(&[Vec3::ZERO], &[[0, 0, 0]], radius)
}

pub fn capsule(half: f32, radius: f32) -> Touchable {
    Touchable::hull(&[Vec3::Y * half, Vec3::Y * -half], &[[0, 1, 1]], radius)
}

/// A ball of flat triangles whose corners are all `radius` from its middle.
pub fn globe(radius: f32, halvings: u8) -> (Vec<Vertex>, Vec<u32>) {
    let mut points = vec![
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ];
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    for _ in 0..halvings {
        let mut made = BTreeMap::new();
        let mut middle = |a: u32, b: u32| {
            *made.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let [from, to] = [a, b].map(|i| points[usize::try_from(i).unwrap()]);
                points.push((from + to).normalize());
                u32::try_from(points.len() - 1).unwrap()
            })
        };
        let mut finer = Vec::new();
        for [a, b, c] in faces {
            let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
            finer.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        faces = finer;
    }
    let vertices = points.iter().map(|at| vertex(*at * radius, *at)).collect();
    (vertices, faces.concat())
}

pub const LONG: f32 = 0.5;
pub const THICK: f32 = 0.08;

/// A limb along x with a joint in its middle and round ends: joint 0 holds its near half and joint 1 its far one.
pub fn limb() -> (Touchable, usize) {
    let (mut vertices, indices) = globe(THICK, 4);
    let mut skins = Vec::new();
    for one in &mut vertices {
        let side = one.at[0] / THICK;
        one.at[0] +=
            side.signum() * LONG * side.abs().sqrt().min(1.0) * f32::from(side.abs() > 1e-3);
        let far = (one.at[0] / 0.1 + 0.5).clamp(0.0, 1.0);
        skins.push(Skin {
            joints: [0, 1, 0, 0],
            weights: [1.0 - far, far, 0.0, 0.0],
        });
    }
    let count = vertices.len();
    (Touchable::skinned(&vertices, &skins, &indices), count)
}

pub fn elbow(angle: f32) -> [Mat4; 2] {
    [Mat4::IDENTITY, Mat4::from_rotation_z(angle)]
}

/// A thin leaf that curls: a sheet with open edges, its stem at the origin and its tip up.
pub fn leaf() -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for j in 0..=16_u8 {
        for i in 0..=8_u8 {
            let (u, v) = (f32::from(i) / 4.0 - 1.0, f32::from(j) / 16.0);
            let wide = 0.15 * (1.0 - (2.0 * v - 1.0) * (2.0 * v - 1.0)) + 0.01;
            let at = Vec3::new(u * wide, v * 0.8, 0.1 * v * v + 0.05 * u * u);
            vertices.push(vertex(at, Vec3::Z));
        }
    }
    for j in 0..16_u32 {
        for a in (0..8).map(|i| j * 9 + i) {
            indices.extend([a, a + 1, a + 10, a, a + 10, a + 9]);
        }
    }
    (vertices, indices)
}

pub fn hill(at: Vec2) -> f32 {
    0.3 * (at.x * 1.3).sin() * (at.y * 0.9).cos()
}

pub fn hills() -> Touchable {
    let edge = Vec2::splat(3.0);
    Touchable::heights(|at| Some(hill(at)), -edge, edge, 0.1)
}

/// Level ground from `-wide` to `wide` both ways.
pub fn plain(wide: f32, step: f32) -> Touchable {
    Touchable::heights(|_| Some(0.0), Vec2::splat(-wide), Vec2::splat(wide), step)
}

pub fn still(thing: &Touchable) -> Posed {
    thing.pose(Mat4::IDENTITY, &[]).unwrap()
}

pub fn moved(thing: &Touchable, to: Vec3) -> Posed {
    thing.pose(Mat4::from_translation(to), &[]).unwrap()
}

pub fn placed(thing: &Touchable, turn: Quat, at: Vec3) -> Posed {
    thing
        .pose(Mat4::from_rotation_translation(turn, at), &[])
        .unwrap()
}

/// A coat whose fibres stand straight up, all `length` long.
pub fn upright(length: f32) -> Coat {
    Coat {
        length,
        curl: 0.0,
        lean: 0.0,
        ..Coat::default()
    }
}

/// How far `at` is from the nearest of some lines.
pub fn from_core(core: &[[Vec3; 2]], at: Vec3) -> f32 {
    let far = core.iter().map(|[from, to]| {
        let way = *to - *from;
        let part = (at - *from).dot(way) / way.length_squared().max(1e-12);
        at.distance(*from + way * part.clamp(0.0, 1.0))
    });
    far.fold(f32::INFINITY, f32::min)
}

/// Capsules in one hull, around those lines.
pub fn joined(core: &[[Vec3; 2]], round: f32) -> Touchable {
    let sides = (0..).step_by(2).map(|i| [i, i + 1, i + 1]);
    let sides: Vec<[u32; 3]> = sides.take(core.len()).collect();
    Touchable::hull(&core.concat(), &sides, round)
}
