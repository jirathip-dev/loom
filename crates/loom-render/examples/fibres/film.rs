use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

use loom_render::{Around, CURVE_POINTS, Coat, Fibres, Mat4, Posed, Touchable, Vec3, Vertex};

use crate::kinds;
use crate::shapes::{self, Shape};

const RADIUS: f32 = 0.29;
const CLEAR: f32 = 0.012;

/// A ball of the tracer's scene: its middle, its hard part's middle, its paint and what grows on it.
pub struct Ball {
    middle: Vec3,
    nose: Vec3,
    paint: [u8; 3],
    fibres: Fibres,
}

/// The two pairs of balls that `loom-trace`'s wool example draws.
pub fn pairs() -> [(&'static str, [Ball; 2]); 2] {
    let pair = |paints: [[u8; 3]; 2], fibres: [Fibres; 2]| {
        let [left, right] = fibres;
        let ball = |side: f32, high: [f32; 2], paint, fibres| Ball {
            middle: Vec3::new(0.352 * side, high[0], 0.0),
            nose: Vec3::new(0.0385 * side, high[1], 0.0),
            paint,
            fibres,
        };
        [
            ball(-1.0, [0.0, 0.004], paints[0], left),
            ball(1.0, [0.015, 0.008], paints[1], right),
        ]
    };
    let wool = Fibres::wool();
    let low = Fibres {
        waves: 0.55,
        under: 0.44,
        short: 0.6,
        coat: Coat {
            length: 0.018,
            wool: 0.0072,
            ..wool.coat
        },
        ..wool
    };
    [
        ("wool", pair([[191, 80, 42], [74, 38, 27]], [wool, low])),
        (
            "wild",
            pair([[120, 72, 40], [44, 62, 16]], [kinds::fur(), kinds::moss()]),
        ),
    ]
}

fn nose(ball: &Ball) -> Option<Posed> {
    let Shape { vertices, indices } = shapes::ball(1.0, [255; 3]);
    let size = Mat4::from_scale(Vec3::new(0.036, 0.029, 0.034));
    let place = Mat4::from_translation(ball.nose - ball.middle) * size;
    Touchable::mesh(&vertices, &indices).pose(place, &[])
}

/// Writes each ball's curves as plain numbers, `f32` after `f32`: 15 points of 4, then a colour of 3.
pub fn write(folder: &Path, pair: &[Ball; 2]) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(folder)?;
    for (name, ball) in ["left", "right"].into_iter().zip(pair) {
        let start = Instant::now();
        let hard = nose(ball).ok_or("no hard part")?;
        let Shape { vertices, indices } = shapes::ball(RADIUS, ball.paint);
        let vertices: Vec<Vertex> = vertices;
        let roots = ball.fibres.film_roots(&vertices, &indices, &[]);
        let around = Around {
            hard: &[hard],
            clear: CLEAR,
            ..Around::default()
        };
        let curves = ball.fibres.curves(&vertices, &roots, &around);
        let mut bytes = Vec::new();
        let fibres = curves.points.chunks(CURVE_POINTS).zip(&curves.colours);
        for (points, colour) in fibres {
            for [x, y, z, half] in points {
                let at = Vec3::new(*x, *y, *z) + ball.middle;
                let row = at.extend(*half).to_array();
                bytes.extend(row.iter().flat_map(|part| part.to_le_bytes()));
            }
            bytes.extend(colour.iter().flat_map(|part| part.to_le_bytes()));
        }
        let file = folder.join(name).with_extension("fibres");
        std::fs::write(&file, bytes)?;
        let (count, took) = (curves.colours.len(), start.elapsed().as_secs_f32());
        writeln!(
            io::stdout(),
            "{}: {count} curves in {took:.1} s",
            file.display()
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_grows_in_a_balls_hard_part_from_its_middle_out() {
        for ball in pairs().iter().flat_map(|(_, pair)| pair) {
            let middle = ball.nose - ball.middle;
            let hard = [nose(ball).unwrap()];
            for (from, grows) in [(0.0, false), (0.5, false), (0.9, false), (1.5, true)] {
                let at = middle + Vec3::X * (0.036 * from);
                let corners = [Vec3::ZERO, Vec3::Z, Vec3::X].map(|to| Vertex {
                    at: (at + to * 1e-3).to_array(),
                    normal: [0.0, 1.0, 0.0],
                    uv: [0.0; 2],
                    colour: [255; 4],
                });
                let coat = Coat {
                    density: 4e7,
                    ..Coat::default()
                };
                let fibres = Fibres::from(coat);
                let around = Around {
                    hard: &hard,
                    clear: CLEAR,
                    ..Around::default()
                };
                let roots = coat.roots(&corners, &[0, 1, 2], &[]);
                assert_ne!(roots.len(), 0);
                let curves = fibres.curves(&corners, &roots, &around);
                assert_eq!(!curves.colours.is_empty(), grows, "{from} of the way out");
            }
        }
    }
}
