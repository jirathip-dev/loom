use super::{WORLD, least};
use crate::take::{
    Ball, Beam, Body, Copied, Corner, Decal, Frame, Kind, Laid, Lamp, Mesh, Moment, Pane, Picture,
    Shafts, Sky, StrandLook, Strands, Studio, Sun, Surface, Thing, Weather, World,
};
use crate::{Detail, Painted};

fn surfaces() -> Vec<Surface> {
    let surface = |kind, laid, picture| Surface {
        kind,
        laid,
        picture,
        sheen: [0.1, 0.2, 0.3],
        colour: [0.4, 0.5, 0.6],
        glow: [0.7, 0.8, 0.9],
        roughness: 0.15,
        metallic: 0.25,
        gloss: 0.35,
        fuzz: 0.45,
        bump: 0.55,
    };
    vec![
        surface(Kind::Solid, Laid::Uv, None),
        surface(
            Kind::Sheer {
                opacity: 0.25,
                edge: 0.5,
            },
            Laid::Own(2.0),
            Some(0),
        ),
        surface(
            Kind::Puff {
                adds: 1.0,
                lit: 0.5,
                soft: 0.25,
            },
            Laid::World(3.0),
            None,
        ),
        surface(
            Kind::Water {
                deep: [0.1, 0.2, 0.3],
                foam: [0.4, 0.5, 0.6],
                waves: 0.7,
                speed: 0.8,
                clarity: 0.9,
            },
            Laid::Uv,
            None,
        ),
        surface(Kind::Falling { flake: true }, Laid::Uv, None),
        surface(Kind::Falling { flake: false }, Laid::Uv, None),
    ]
}

fn world() -> World {
    World {
        meshes: vec![Mesh {
            corners: vec![
                Corner {
                    at: [1.0, -2.0, 3.0],
                    colour: [1, 2, 3, 4],
                    ..Corner::default()
                };
                3
            ],
            indices: vec![0, 1, 2],
        }],
        strands: vec![Strands {
            steps: 1,
            points: vec![[0.0, 1.0, 2.0, 0.1]; 2],
            colours: vec![[0.5; 3]],
            normals: vec![[0.6, 0.0, -0.8]],
            look: StrandLook {
                lift: 0.3,
                ..StrandLook::default()
            },
        }],
        surfaces: surfaces(),
        pictures: vec![Picture {
            size: [2, 1],
            texels: vec![[1, 2, 3, 4], [5, 6, 7, 8]],
        }],
    }
}

fn frame() -> Frame {
    let thing = |body| Thing {
        body,
        surface: 1,
        copies: vec![Copied {
            place: [[1.0, 2.0, 3.0, 4.0]; 3],
            tint: [0.5; 4],
        }],
        casts: true,
    };
    let studio = Studio {
        balls: vec![Ball::default()],
        pane: Some(Pane::default()),
        beam: Some(Beam::default()),
        sun: Some(Sun {
            towards: [0.0, 1.0, 0.0],
            light: [3.0, 2.0, 1.0],
            half: 0.01,
        }),
        lamps: vec![Lamp::default(); 2],
        sky: Some(Sky {
            size: [1, 1],
            texels: vec![[0.1, 0.2, 0.3]],
        }),
        decals: vec![Decal::default()],
        shafts: Shafts {
            density: 0.1,
            reach: 40.0,
        },
        weather: Weather {
            rain: 0.1,
            wet: 0.2,
            lying: 0.3,
        },
        time: 12.5,
        ..Studio::default()
    };
    Frame {
        size: [16, 9],
        samples: 4,
        grain: 0.05,
        number: 77,
        moments: vec![Moment {
            studio,
            things: vec![
                thing(Body::Mesh(0)),
                thing(Body::Posed(0, vec![[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]; 3])),
                thing(Body::Strands(0)),
                thing(Body::Grown(world().strands.remove(0))),
            ],
            ..Moment::default()
        }],
    }
}

#[test]
fn a_film_comes_back_from_its_bytes_as_it_was() {
    let bytes = world().into_bytes().unwrap();
    assert_eq!(World::from_bytes(&bytes).unwrap(), world());
    let bytes = frame().into_bytes().unwrap();
    assert_eq!(Frame::from_bytes(&bytes).unwrap(), frame());
}

#[test]
fn what_falls_is_snow_over_a_half_and_rain_up_to_it() {
    let falling = |flake: f32| {
        let words = [WORLD, 0, 0, 1, 4, 0, 0, 0, 0, 0, 0, flake.to_bits()];
        let mut bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        bytes.resize(
            4 * (least::<World>().unwrap() + 1 + least::<Surface>().unwrap()),
            0,
        );
        World::from_bytes(&bytes).unwrap().surfaces[0].kind
    };
    for rain in [f32::NAN, -1.0, 0.0, f32::MIN_POSITIVE, 0.25, 0.5] {
        assert_eq!(falling(rain), Kind::Falling { flake: false }, "{rain}");
    }
    for snow in [0.5_f32.next_up(), 0.75, 1.0, f32::INFINITY] {
        assert_eq!(falling(snow), Kind::Falling { flake: true }, "{snow}");
    }
}

#[test]
fn bytes_that_are_cut_or_changed_are_refused() {
    let bytes = frame().into_bytes().unwrap();
    for end in 0..bytes.len() {
        assert!(Frame::from_bytes(&bytes[..end]).is_err(), "{end} bytes");
    }
    assert!(Frame::from_bytes(&[bytes.as_slice(), &[0; 4]].concat()).is_err());
    assert!(World::from_bytes(&bytes).is_err(), "a frame is no world");
    let mut endless = world().into_bytes().unwrap();
    endless[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(
        World::from_bytes(&endless).is_err(),
        "a list without an end"
    );
}

#[test]
fn a_list_that_the_bytes_cannot_hold_is_refused_before_there_is_room_for_it() {
    let moment = least::<Moment>().unwrap();
    for (words, room) in [
        (moment, size_of::<Moment>()),
        (least::<Thing>().unwrap(), size_of::<Thing>()),
        (least::<Surface>().unwrap(), size_of::<Surface>()),
        (least::<Mesh>().unwrap(), size_of::<Mesh>()),
        (least::<Strands>().unwrap(), size_of::<Strands>()),
        (least::<Picture>().unwrap(), size_of::<Picture>()),
    ] {
        assert!(room <= 8 * 4 * words, "{room} bytes for {words} words");
    }
    let words = |many: u32, words: usize| {
        let mut bytes = Frame::default().into_bytes().unwrap();
        let count = bytes.len() - 4;
        bytes[count..].copy_from_slice(&many.to_le_bytes());
        bytes.resize(bytes.len() + words * 4, 0);
        Frame::from_bytes(&bytes)
    };
    let two = words(2, 2 * moment).unwrap();
    assert_eq!(two.moments.len(), 2, "as short as moments can be");
    for (many, left) in [(3, 2 * moment), (1000, 1000), (u32::MAX, 1 << 16)] {
        let why = words(many, left).unwrap_err().to_string();
        assert!(why.contains("longer than all"), "{many} moments: {why}");
    }
}

fn drawn() -> Painted {
    Painted {
        number: 7,
        size: [2, 1],
        light: vec![[1.0, 2.0, 3.0, 1.0], [0.5, 0.25, 0.125, 0.0]],
        front: vec![[0.5, 0.0, 0.25], [0.0; 3]],
        open: vec![[0.0; 3], [0.5, 0.25, 0.125]],
        detail: vec![
            Detail {
                error: 0.25,
                parts: 0.375,
                cover: 0.0625,
                normal: [0.0, 0.6, 0.8],
                fibre: 0.5,
                lies: [-0.25, 0.125],
                colour: [0.1, 0.2, 0.3],
                errors: [0.01, 0.02, 0.03, 0.04],
            },
            Detail::default(),
        ],
        rays: 5_000_000_007,
        samples: 6_000_000_005,
        over: 1,
        grain: Some(0.1),
    }
}

#[test]
fn a_drawn_frame_comes_back_from_its_bytes_as_it_was() {
    let film = drawn();
    for film in [
        Painted {
            grain: None,
            ..film.clone()
        },
        film,
    ] {
        let bytes = film.clone().into_bytes().unwrap();
        assert_eq!(Painted::from_bytes(&bytes).unwrap(), film);
        assert!(Frame::from_bytes(&bytes).is_err(), "a picture is no frame");
    }
}

#[test]
fn the_bytes_of_a_file_stay_what_older_files_hold() {
    let mut one = drawn();
    one.size = [1, 1];
    one.open.remove(0);
    one.light.truncate(1);
    one.front.truncate(1);
    one.detail.truncate(1);
    let kept = [
        world().into_bytes(),
        every_number().into_bytes(),
        one.into_bytes(),
    ];
    let sums = kept.map(|bytes| {
        let bytes = bytes.unwrap();
        let sum = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
            (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
        (bytes.len(), sum)
    });
    assert_eq!(
        sums,
        [
            (924, 0xf72e_824c_6821_1a00),
            (1120, 0xbfc8_c5bc_bc01_4f61),
            (168, 0x23ea_a9df_7b4d_30ba),
        ]
    );
}

fn every_number() -> Frame {
    let mut count = 0.0;
    let mut next = || {
        count += 1.0;
        count
    };
    let mut own = frame();
    let moment = &mut own.moments[0];
    let mut three = || [next(), next(), next()];
    let lens = &mut moment.lens;
    (lens.at, lens.right, lens.up, lens.ahead) = (three(), three(), three(), three());
    ([lens.tall, lens.opening, lens.focus], lens.parallel) = (three(), true);
    [lens.near, lens.far, moment.studio.wind] = three();
    let dome = &mut moment.studio.dome;
    (dome.all, dome.glow, dome.glow_towards, dome.floor) = (three(), three(), three(), three());
    let haze = &mut moment.studio.haze;
    [haze.density, haze.start, haze.falloff] = three();
    haze.colour = three();
    [haze.sun, dome.glow_power, own.grain] = three();
    let studio = &mut moment.studio;
    studio.balls = vec![Ball {
        at: three(),
        radius: 0.5,
        light: three(),
    }];
    studio.pane = Some(Pane {
        towards: three(),
        half: 0.75,
        light: three(),
    });
    studio.beam = Some(Beam {
        towards: three(),
        light: three(),
        at: three(),
        right: three(),
        up: three(),
        soft: 0.25,
    });
    studio.lamps = vec![Lamp {
        at: three(),
        radius: 0.125,
        light: three(),
        reach: 9.5,
        casts: true,
        clear: 0.375,
    }];
    let four = |[x, y, z]: [f32; 3]| [x, y, z, 0.5];
    studio.decals = vec![Decal {
        place: [four(three()), four(three()), four(three())],
        inverse: [four(three()), four(three()), four(three())],
        colour: four(three()),
        soft: 0.625,
        picture: Some(3),
    }];
    own
}
