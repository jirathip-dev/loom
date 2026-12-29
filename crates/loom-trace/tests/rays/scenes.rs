use crate::tracer;
use loom_trace::{
    Ball, Body, Copied, Corner, Dome, Frame, Haze, Kind, Laid, Lamp, Lens, Mesh, Moment, Painter,
    Pane, Picture, StrandLook, Strands, Studio, Sun, Surface, Thing, World,
};

pub fn small(n: u32) -> f32 {
    f32::from(u16::try_from(n).unwrap())
}

pub fn world_of(meshes: Vec<Mesh>, surfaces: Vec<Surface>) -> World {
    World {
        meshes,
        surfaces,
        ..World::default()
    }
}

pub fn painter(meshes: Vec<Mesh>, surfaces: Vec<Surface>) -> Option<Painter> {
    tracer().map(|tracer| Painter::new(tracer, world_of(meshes, surfaces)).unwrap())
}

pub fn corner(at: [f32; 3], uv: [f32; 2]) -> Corner {
    Corner {
        at,
        normal: [0.0, 0.0, 1.0],
        uv,
        colour: [255; 4],
    }
}

/// A square from -4 to 4 that looks at the camera of `lens`.
pub fn flat() -> Mesh {
    Mesh {
        corners: vec![
            corner([-4.0, -4.0, 0.0], [-1.0, -1.0]),
            corner([4.0, -4.0, 0.0], [1.0, -1.0]),
            corner([4.0, 4.0, 0.0], [1.0, 1.0]),
            corner([-4.0, 4.0, 0.0], [-1.0, 1.0]),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

pub fn lens() -> Lens {
    Lens {
        at: [0.0, 0.0, 5.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        ahead: [0.0, 0.0, -1.0],
        tall: 0.4,
        opening: 0.0,
        focus: 5.0,
        ..Lens::default()
    }
}

pub fn stood([x, y, z]: [f32; 3], size: f32) -> Copied {
    Copied {
        place: [
            [size, 0.0, 0.0, x],
            [0.0, size, 0.0, y],
            [0.0, 0.0, size, z],
        ],
        tint: [1.0; 4],
    }
}

pub fn thing(body: Body, surface: usize) -> Thing {
    Thing {
        body,
        surface,
        copies: vec![stood([0.0; 3], 1.0)],
        casts: true,
    }
}

pub fn looking(studio: Studio) -> Moment {
    Moment {
        lens: lens(),
        studio,
        things: Vec::new(),
    }
}

pub fn frame(number: u32, samples: u32, moments: Vec<Moment>) -> Frame {
    Frame {
        size: [32, 32],
        samples,
        grain: 0.0,
        number,
        moments,
    }
}

/// A tuft of straight fibres, spread by `seed`.
pub fn strands(many: u32, seed: u32) -> Strands {
    let mut points = Vec::new();
    for fibre in 0..many {
        let (sin, cos) = (small(fibre * 7 + seed) * 2.399).sin_cos();
        let out = 0.05 * small(fibre).sqrt();
        let [x, z] = [cos * out, sin * out];
        for step in 0..4_u8 {
            points.push([x, 0.2 * f32::from(step), z, 0.01]);
        }
    }
    Strands {
        steps: 3,
        points,
        colours: vec![[0.7, 0.5, 0.3]; usize::try_from(many).unwrap()],
        look: StrandLook {
            tip: [0.6, 1.0, 1.4],
            ..StrandLook::default()
        },
        ..Strands::default()
    }
}

/// As many shapes as `shapes`, meshes and fibres by turns, each built and made smaller before its scene.
pub fn meadow(shapes: u32, seed: u32) -> (World, Moment) {
    let count = usize::try_from(shapes).unwrap();
    let world = World {
        meshes: vec![flat(); count],
        strands: (0..shapes).map(|n| strands(20 + n, seed + n)).collect(),
        surfaces: vec![Surface::default()],
        pictures: Vec::new(),
    };
    let mut moment = looking(Studio::default());
    for which in 0..count {
        moment.things.push(thing(Body::Mesh(which), 0));
        moment.things.push(thing(Body::Strands(which), 0));
    }
    (world, moment)
}

/// One of each kind of thing.
pub fn world() -> World {
    let surface = |kind, laid| Surface {
        kind,
        colour: [0.6, 0.5, 0.4],
        roughness: 0.4,
        sheen: [0.1; 3],
        picture: Some(0),
        laid,
        ..Surface::default()
    };
    World {
        meshes: vec![flat()],
        strands: vec![strands(400, 0)],
        surfaces: vec![
            surface(Kind::Solid, Laid::World(2.0)),
            surface(
                Kind::Sheer {
                    opacity: 0.3,
                    edge: 0.4,
                },
                Laid::Uv,
            ),
            surface(
                Kind::Puff {
                    adds: 0.5,
                    lit: 0.5,
                    soft: 0.3,
                },
                Laid::Uv,
            ),
            surface(
                Kind::Water {
                    deep: [0.04, 0.17, 0.24],
                    foam: [0.9; 3],
                    waves: 0.45,
                    speed: 1.0,
                    clarity: 0.65,
                },
                Laid::Uv,
            ),
            surface(Kind::Solid, Laid::Own(1.0)),
        ],
        pictures: vec![Picture {
            size: [2, 2],
            texels: vec![
                [128, 128, 255, 255],
                [150, 128, 250, 200],
                [128, 100, 250, 230],
                [128, 128, 255, 180],
            ],
        }],
    }
}

fn lights(time: f32) -> Studio {
    Studio {
        dome: Dome {
            all: [0.3, 0.4, 0.5],
            ..Dome::default()
        },
        balls: vec![Ball {
            at: [3.0, 3.0, 3.0],
            radius: 0.3,
            light: [20.0; 3],
        }],
        pane: Some(Pane {
            towards: [-0.3, 0.6, 0.7],
            half: 0.2,
            light: [8.0; 3],
        }),
        sun: Some(Sun {
            towards: [0.4, 0.8, 0.5],
            light: [2.0; 3],
            half: 0.01,
        }),
        lamps: vec![
            Lamp {
                at: [-1.0, 1.0, 1.0],
                radius: 0.05,
                light: [4.0, 2.0, 1.0],
                reach: 6.0,
                casts: true,
                clear: 0.0,
            };
            2
        ],
        haze: Haze {
            density: 0.02,
            colour: [0.5; 3],
            ..Haze::default()
        },
        time,
        ..Studio::default()
    }
}

/// Everything at once, moving, with the lens and the shutter open.
pub fn all_sorts(number: u32, size: [u32; 2], samples: u32) -> Frame {
    let moment = |nth: u32| {
        let time = (small(number) + 0.1 * small(nth)) / 24.0;
        let at = |body, surface, place, size| Thing {
            copies: vec![stood(place, size)],
            ..thing(body, surface)
        };
        let bent = flat().corners.into_iter().map(|corner| {
            let [x, y, _] = corner.at;
            [0.1 * x + 1.0, 0.1 * y - 0.5 + time, 1.0, 0.0, 0.0, 1.0]
        });
        let mut water = at(Body::Mesh(0), 3, [0.0; 3], 1.0);
        water.copies[0].place = [
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, -1.0],
            [0.0, -2.0, 0.0, 0.0],
        ];
        Moment {
            lens: Lens {
                opening: 0.05,
                at: [0.2 * time, 0.0, 5.0],
                ..lens()
            },
            studio: lights(time),
            things: vec![
                at(Body::Mesh(0), 0, [0.0, 0.0, -2.0], 1.0),
                at(Body::Mesh(0), 1, [0.5 + time, 0.0, 1.5], 0.2),
                at(Body::Mesh(0), 2, [-0.5, 0.5 * time, 1.0], 0.2),
                at(Body::Mesh(0), 4, [0.0, 0.8, 0.5], 0.1),
                at(Body::Posed(0, bent.collect()), 0, [0.0; 3], 1.0),
                at(Body::Strands(0), 0, [-0.5 + time, -0.8, 0.5], 1.2),
                water,
            ],
        }
    };
    Frame {
        size,
        samples,
        grain: 0.0,
        number,
        moments: (0..4).map(moment).collect(),
    }
}
