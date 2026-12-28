use std::error::Error;
use std::f32::consts::{PI, TAU};
use std::path::Path;

use loom_trace::{
    Ball, Beam, Body, Copied, Corner, Dome, Frame, Lens, Mesh, Moment, Pane, Strands, Studio,
    Surface, Thing, World,
};

use crate::limit::{GRAIN, SAMPLES};
use crate::number::real;
use crate::vector::{V, add, cross, mul, sub, unit};

const STEPS: u32 = 14;
const BALLS: [(V, f32); 2] = [([-0.352, 0.0, 0.0], 0.29), ([0.352, 0.015, 0.0], 0.29)];
const SKINS: [V; 2] = [[0.6355, 0.3307, 0.2202], [0.25, 0.138, 0.1]];
const NAMES: [&str; 2] = ["peach", "brown"];
const BETWEEN: V = [0.0, 0.006, 0.0];
const NOSES: [V; 2] = [[-0.0385, -0.002, 0.0], [0.0385, 0.002, 0.0]];
const NOSE: V = [0.036, 0.029, 0.034];
const EYE: V = [0.0, 0.05, 2.7];
const WALL: f32 = -2.6;
const ZOOM: f32 = 1.12;

fn round() -> Mesh {
    let (tall, wide) = (96_u32, 192_u32);
    let mut mesh = Mesh::default();
    for row in 0..=tall {
        let (sin, up) = (PI * real(row) / real(tall)).sin_cos();
        for step in 0..=wide {
            let (z, x) = (TAU * real(step) / real(wide)).sin_cos();
            let at = [sin * x, up, sin * z];
            mesh.corners.push(Corner {
                at,
                normal: at,
                colour: [255; 4],
                ..Corner::default()
            });
        }
    }
    for row in 0..tall {
        for step in 0..wide {
            let a = row * (wide + 1) + step;
            let b = a + wide + 1;
            mesh.indices.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    mesh
}

fn wall() -> Mesh {
    let corner = |x, y| Corner {
        at: [x, y, WALL],
        normal: [0.0, 0.0, 1.0],
        colour: [255; 4],
        ..Corner::default()
    };
    Mesh {
        corners: vec![
            corner(-1000.0, -1000.0),
            corner(1000.0, -1000.0),
            corner(1000.0, 1000.0),
            corner(-1000.0, 1000.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

fn numbers<const N: usize>(file: &Path) -> Result<Vec<[f32; N]>, Box<dyn Error>> {
    let bytes = std::fs::read(file).map_err(|why| format!("{}: {why}", file.display()))?;
    let numbers = bytes.as_chunks::<4>().0.iter();
    let numbers: Vec<f32> = numbers.map(|n| f32::from_le_bytes(*n)).collect();
    Ok(numbers.as_chunks::<N>().0.to_vec())
}

fn fibres(folder: &Path, name: &str) -> Result<Strands, Box<dyn Error>> {
    Ok(Strands {
        steps: STEPS,
        points: numbers(&folder.join(format!("{name}.points.f32")))?,
        colours: numbers(&folder.join(format!("{name}.colours.f32")))?,
        ..Strands::default()
    })
}

fn stood(at: V, size: V) -> Copied {
    Copied {
        place: [
            [size[0], 0.0, 0.0, at[0]],
            [0.0, size[1], 0.0, at[1]],
            [0.0, 0.0, size[2], at[2]],
        ],
        tint: [1.0; 4],
    }
}

fn camera() -> Lens {
    let ahead = unit(sub([0.0, 0.012, 0.0], EYE));
    let right = unit(cross(ahead, [0.0, 1.0, 0.0]));
    Lens {
        at: EYE,
        right,
        up: cross(right, ahead),
        ahead,
        tall: 0.325 / 2.7 / ZOOM,
        opening: 0.017,
        focus: 2.58,
        ..Lens::default()
    }
}

fn studio() -> Studio {
    let fill = [0.36, 0.42, 0.50];
    Studio {
        dome: Dome {
            all: mul(fill, 0.45),
            glow: mul(fill, 1.6),
            glow_towards: [0.25, 0.75, 0.6],
            glow_power: 2.0,
            floor: [0.42, 0.20, 0.085],
        },
        balls: vec![Ball {
            at: [-2.1, 0.92, -0.86],
            radius: 0.26,
            light: mul([1.0, 0.58, 0.30], 210.0),
        }],
        pane: Some(Pane {
            towards: [-0.30, 0.62, 0.72],
            half: 0.16,
            light: [26.0, 23.5, 20.5],
        }),
        beam: Some(Beam {
            towards: [-0.35, 0.40, 0.85],
            light: mul([1.0, 0.72, 0.42], 5.0),
            at: [-0.16, 0.42, WALL],
            right: [0.42, 0.0, 0.0],
            up: [0.0, 0.55, 0.0],
            soft: 0.12,
        }),
        ..Studio::default()
    }
}

pub(crate) fn balls(folder: &Path) -> Result<(World, Frame), Box<dyn Error>> {
    let matte = |colour| Surface {
        colour,
        gloss: 0.0,
        ..Surface::default()
    };
    let nose = Surface {
        colour: [0.075, 0.026, 0.015],
        roughness: 0.004_f32.sqrt().sqrt(),
        ..Surface::default()
    };
    let paint = mul([0.42, 0.98, 1.12], 0.075);
    let world = World {
        meshes: vec![round(), wall()],
        strands: vec![fibres(folder, NAMES[0])?, fibres(folder, NAMES[1])?],
        surfaces: vec![matte(SKINS[0]), matte(SKINS[1]), nose, matte(paint)],
        pictures: Vec::new(),
    };
    let thing = |body, surface, copies| Thing {
        body,
        surface,
        copies,
        casts: true,
    };
    let mut things = vec![
        thing(
            Body::Mesh(0),
            2,
            NOSES.map(|at| stood(add(BETWEEN, at), NOSE)).to_vec(),
        ),
        thing(Body::Mesh(1), 3, vec![stood([0.0; 3], [1.0; 3])]),
    ];
    for (which, (at, radius)) in BALLS.into_iter().enumerate() {
        things.push(thing(Body::Mesh(0), which, vec![stood(at, [radius; 3])]));
        let still = vec![stood([0.0; 3], [1.0; 3])];
        things.push(thing(Body::Strands(which), 0, still));
    }
    let moment = Moment {
        lens: camera(),
        studio: studio(),
        things,
    };
    let frame = Frame {
        size: [1920, 1080],
        samples: SAMPLES,
        grain: GRAIN,
        number: 1,
        moments: vec![moment],
    };
    Ok((world, frame))
}
