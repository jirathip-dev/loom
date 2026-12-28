use loom_render::{Vec2, Vec3, Vertex};
use std::f32::consts::TAU;

/// A mesh as plain data: its corners, and three of them a triangle.
pub struct Shape {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

fn grid(rows: u16, columns: u16, corner: impl Fn(Vec2) -> [Vec3; 2], paint: [u8; 3]) -> Shape {
    let share = |at: u16, of: u16| f32::from(at) / f32::from(of);
    let mut vertices = Vec::new();
    for row in 0..=rows {
        for column in 0..=columns {
            let at = Vec2::new(share(column, columns), share(row, rows));
            let [place, normal] = corner(at).map(|part| part.to_array());
            let [red, green, blue] = paint;
            vertices.push(Vertex {
                at: place,
                normal,
                uv: at.to_array(),
                colour: [red, green, blue, 255],
            });
        }
    }
    let wide = u32::from(columns) + 1;
    let starts = (0..u32::from(rows)).flat_map(|row| (0..wide - 1).map(move |i| row * wide + i));
    let indices = starts.flat_map(|a| [a, a + wide, a + 1, a + 1, a + wide, a + wide + 1]);
    Shape {
        vertices,
        indices: indices.collect(),
    }
}

/// A ball about its own middle, closed: its last column is the first again, and each pole is one place.
pub fn ball(radius: f32, paint: [u8; 3]) -> Shape {
    let corner = |at: Vec2| {
        let down = if at.y < 1.0 {
            Vec2::from_angle(at.y * TAU * 0.5)
        } else {
            Vec2::NEG_X
        };
        let round = Vec2::from_angle(at.x.fract() * TAU);
        let out = Vec3::new(round.x * down.y, down.x, -round.y * down.y);
        [out * radius, out]
    };
    grid(64, 128, corner, paint)
}

pub(crate) fn wound(post: f32, thick: f32, turns: f32, paint: [u8; 3]) -> Shape {
    let path = |along: f32| {
        let round = Vec2::from_angle(along * turns * TAU);
        Vec3::new(
            round.x * post,
            thick * (along * turns * 2.0 + 1.0),
            round.y * post,
        )
    };
    let corner = |at: Vec2| {
        let (along, round) = (at.x * 0.998, Vec2::from_angle(at.y * TAU));
        let ahead = (path(along + 0.001) - path(along)).normalize();
        let side = ahead.cross(Vec3::Y).normalize();
        let out = side * round.x + side.cross(ahead) * round.y;
        [path(along) + out * thick, out]
    };
    grid(24, 1200, corner, paint)
}

/// How high the ground is.
pub fn hill(at: Vec2) -> f32 {
    0.10 * (at.x * 1.7 + 0.6).sin() * (at.y * 1.3).cos() + 0.05 * (at.x * 3.1 - at.y * 2.3).sin()
}

/// Ground between two corners, seen from above.
pub fn ground(low: Vec2, high: Vec2, paint: [u8; 3]) -> Shape {
    let corner = |at: Vec2| {
        let at = low + (high - low) * at;
        let slope = |by: Vec2| (hill(at + by) - hill(at - by)) / 0.02;
        let normal = Vec3::new(-slope(Vec2::X * 0.01), 1.0, -slope(Vec2::Y * 0.01));
        [Vec3::new(at.x, hill(at), at.y), normal.normalize()]
    };
    grid(120, 120, corner, paint)
}
