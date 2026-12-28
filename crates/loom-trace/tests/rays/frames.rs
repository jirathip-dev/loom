use crate::scenes::{
    all_sorts, flat, frame, lens, looking, meadow, small, stood, strands, thing, world,
};
use crate::tracer;
use loom_trace::{
    Ball, Body, Decal, Dome, Frame, Haze, Kind, Laid, Lamp, Mesh, Moment, PaintError, Painted,
    Painter, Pane, Picture, StrandLook, Strands, Studio, Sun, Surface, Tracer, World,
};

pub fn painted(tracer: Tracer, world: World, frame: &Frame) -> Painted {
    Painter::new(tracer, world).unwrap().paint(frame).unwrap()
}

pub fn middle(film: &Painted) -> [f32; 4] {
    let [width, height] = film.size.map(|side| usize::try_from(side).unwrap());
    let (mut sum, mut many) = ([0.0; 4], 0.0);
    for y in height / 4..height - height / 4 {
        for x in width / 4..width - width / 4 {
            let light = film.light[y * width + x];
            sum = std::array::from_fn(|n| sum[n] + light[n]);
            many += 1.0;
        }
    }
    sum.map(|sum| sum / many)
}

pub fn near(got: [f32; 4], wanted: [f32; 3], by: f32, what: &str) {
    for (got, wanted) in got.into_iter().zip(wanted) {
        assert!((got - wanted).abs() <= by, "{what}: {got}, not {wanted}");
    }
}

fn wall(tracer: &Tracer, surface: Surface, studio: Studio) -> [f32; 4] {
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![surface],
        pictures: vec![Picture {
            size: [1, 1],
            texels: vec![[128, 128, 255, 128]],
        }],
        ..World::default()
    };
    let moment = Moment {
        lens: lens(),
        studio,
        things: vec![thing(Body::Mesh(0), 0)],
    };
    let film = painted(tracer.clone(), world, &frame(0, 256, vec![moment]));
    middle(&film)
}

fn matte() -> Surface {
    Surface {
        colour: [0.5, 0.25, 1.0],
        gloss: 0.0,
        ..Surface::default()
    }
}

#[test]
fn a_frame_is_the_same_twice_and_alone_and_among_others() {
    let Some(tracer) = tracer() else { return };
    let film = |number| all_sorts(number, [96, 54], 8);
    let painter = Painter::new(tracer.clone(), world()).unwrap();
    let range: Vec<Painted> = (3..6)
        .map(|number| painter.paint(&film(number)).unwrap())
        .collect();
    assert_eq!(painter.paint(&film(4)).unwrap(), range[1], "drawn twice");
    let alone = Painter::new(tracer, world()).unwrap();
    assert_eq!(alone.paint(&film(4)).unwrap(), range[1], "drawn alone");
    assert_ne!(range[0].light, range[1].light, "the film moves");
}

#[test]
fn fibres_that_grow_for_one_moment_look_as_the_worlds_own_do() {
    let Some(tracer) = tracer() else { return };
    let mut frame = all_sorts(3, [48, 32], 8);
    let own = painted(tracer.clone(), world(), &frame);
    for moment in &mut frame.moments {
        for thing in &mut moment.things {
            if thing.body == Body::Strands(0) {
                thing.body = Body::Grown(strands(400, 0));
            }
        }
    }
    let grown = painted(tracer, world(), &frame);
    assert!(own.light == grown.light && own.rays == grown.rays);
}

#[test]
fn a_fibre_goes_over_to_the_colour_of_its_tip_within_one_step() {
    let Some(tracer) = tracer() else { return };
    let across = (0..9_u8).map(|n| 0.1 * f32::from(n) - 0.4);
    let reds = [[1.0; 3], [0.2, 1.0, 1.0]].map(|tip| {
        let fibres = Strands {
            steps: 1,
            points: across
                .clone()
                .flat_map(|x| [[x, -1.6, 0.0, 0.05], [x, 1.6, 0.0, 0.05]])
                .collect(),
            colours: vec![[0.5; 3]; 9],
            look: StrandLook {
                tip,
                ..StrandLook::default()
            },
            ..Strands::default()
        };
        let world = World {
            strands: vec![fibres],
            surfaces: vec![Surface::default()],
            ..World::default()
        };
        let mut moment = looking(Studio {
            dome: Dome {
                all: [1.0; 3],
                ..Dome::default()
            },
            ..Studio::default()
        });
        moment.things.push(thing(Body::Strands(0), 0));
        let film = painted(tracer.clone(), world, &frame(0, 256, vec![moment]));
        [24, 16, 7].map(|row| {
            let pixels = &film.light[row * 32 + 14..row * 32 + 18];
            let sum = |n: usize| pixels.iter().map(|light| light[n]).sum::<f32>();
            sum(0) / sum(1)
        })
    });
    let [plain, [root, middle, tip]] = reds;
    assert!(
        plain.iter().all(|red| (red - 1.0).abs() < 1e-3),
        "{plain:?}"
    );
    assert!(root > 0.95 && tip < 0.9, "{root} to {tip}");
    let evenly = root > middle + 0.02 && middle > tip + 0.02;
    assert!(evenly, "{root}, {middle}, {tip}");
}

fn marked_fibres(
    tracer: &Tracer,
    (colour, normals): ([f32; 3], &[[f32; 3]]),
    mark: Option<[f32; 4]>,
    (lift, place): (f32, [[f32; 4]; 3]),
) -> Vec<[f32; 4]> {
    let across = (0..9_u8).map(|n| 0.1 * f32::from(n) - 0.4);
    let fibres = Strands {
        steps: 1,
        points: across
            .flat_map(|x| [[x, -1.6, 0.0, 0.05], [x, 1.6, 0.0, 0.05]])
            .collect(),
        colours: vec![colour; 9],
        normals: normals.to_vec(),
        look: StrandLook {
            rise: 0.0,
            lift,
            ..StrandLook::default()
        },
    };
    let world = World {
        strands: vec![fibres],
        surfaces: vec![Surface::default()],
        ..World::default()
    };
    let decals = mark.map(|colour| Decal {
        inverse: [
            [0.1, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.1, 0.0],
            [0.0, 0.1, 0.0, 0.0],
        ],
        place: [
            [10.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 10.0, 0.0],
            [0.0, 10.0, 0.0, 0.0],
        ],
        colour,
        ..Decal::default()
    });
    let mut moment = looking(Studio {
        dome: Dome {
            all: [1.0; 3],
            ..Dome::default()
        },
        decals: decals.into_iter().collect(),
        ..Studio::default()
    });
    let mut own = thing(Body::Strands(0), 0);
    own.copies[0].place = place;
    moment.things.push(own);
    painted(tracer.clone(), world, &frame(0, 16, vec![moment])).light
}

#[test]
fn a_mark_on_fibres_gives_them_its_colour_where_their_skin_faces_it() {
    let Some(tracer) = tracer() else { return };
    let (grey, red) = ([0.5; 3], [0.8, 0.1, 0.05]);
    let still = stood([0.0; 3], 1.0).place;
    let turned = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
    ];
    let aside = [
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0, 0.0],
    ];
    let whole = |[r, g, b]: [f32; 3]| Some([r, g, b, 1.0]);
    let plain = |colour, place| marked_fibres(&tracer, (colour, &[]), None, (0.0, place));
    let far = |a: &[[f32; 4]], b: &[[f32; 4]]| {
        let pairs = a.as_flattened().iter().zip(b.as_flattened());
        pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    };
    let (own, other) = (plain(grey, still), plain(red, still));
    assert!(far(&own, &other) > 0.2, "the mark is seen");
    let (to, from, past) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.6, -0.8, 0.0]);
    let row = |n| vec![n; 9];
    for (what, normals, place, wanted) in [
        ("no normals", vec![], still, &other),
        ("towards it", row(to), still, &other),
        ("away from it", row(from), still, &other),
        ("beside it", row(past), still, &own),
        ("a copy turned round", row(to), turned, &plain(red, turned)),
        ("a copy turned aside", row(to), aside, &plain(grey, aside)),
    ] {
        let got = marked_fibres(&tracer, (grey, &normals), whole(red), (0.0, place));
        assert!(far(&got, wanted) < 1e-3, "{what}: {}", far(&got, wanted));
    }
    let lifted = red.map(|c| c + 0.45 * c * (1.0 - c));
    let got = marked_fibres(&tracer, (grey, &[]), whole(red), (0.45, still));
    assert!(far(&got, &plain(lifted, still)) < 1e-3, "lifted");
}

#[test]
fn a_frame_kept_in_a_file_is_drawn_as_it_was() {
    let Some(tracer) = tracer() else { return };
    let frame = all_sorts(2, [64, 36], 4);
    let kept = World::from_bytes(&world().into_bytes().unwrap()).unwrap();
    let again = Frame::from_bytes(&frame.clone().into_bytes().unwrap()).unwrap();
    let direct = painted(tracer.clone(), world(), &frame);
    assert_eq!(painted(tracer, kept, &again), direct);
}

#[test]
fn a_matte_face_gives_back_its_share_of_the_light_all_around() {
    let Some(tracer) = tracer() else { return };
    let dome = Dome {
        all: [1.0; 3],
        ..Dome::default()
    };
    let studio = Studio {
        dome,
        ..Studio::default()
    };
    near(
        wall(&tracer, matte(), studio.clone()),
        [0.5, 0.25, 1.0],
        0.01,
        "matte",
    );
    let laid = Surface {
        picture: Some(0),
        ..matte()
    };
    for way in [Laid::Uv, Laid::World(1.0)] {
        let laid = Surface { laid: way, ..laid };
        let shade = 128.0 / 255.0;
        near(
            wall(&tracer, laid, studio.clone()),
            [0.5 * shade, 0.25 * shade, shade],
            0.01,
            "with a picture",
        );
    }
}

#[test]
fn the_sun_and_a_ball_light_a_face_as_much_as_they_say() {
    let Some(tracer) = tracer() else { return };
    let part = |light: f32| [0.5 * light, 0.25 * light, light];
    let sun = Studio {
        sun: Some(Sun {
            towards: [0.0, 0.0, 1.0],
            light: [3.0; 3],
            half: 0.005,
        }),
        ..Studio::default()
    };
    near(
        wall(&tracer, matte(), sun),
        part(3.0 / std::f32::consts::PI),
        0.01,
        "sun",
    );
    let far: f32 = 50.0;
    let ball = Studio {
        balls: vec![Ball {
            at: [0.0, 0.0, far],
            radius: 1.0,
            light: [2500.0; 3],
        }],
        ..Studio::default()
    };
    near(
        wall(&tracer, matte(), ball),
        part(2500.0 / (far * far)),
        0.02,
        "ball",
    );
}

#[test]
fn a_window_and_a_lamp_that_fades_light_a_face_as_much_as_they_say() {
    let Some(tracer) = tracer() else { return };
    let part = |light: f32| [0.5 * light, 0.25 * light, light];
    let open = 0.04 * 0.95 * 0.95;
    let pane = Studio {
        pane: Some(Pane {
            towards: [0.0, 0.0, 1.0],
            half: 0.1,
            light: [10.0; 3],
        }),
        ..Studio::default()
    };
    near(
        wall(&tracer, matte(), pane),
        part(10.0 * open / std::f32::consts::PI),
        0.01,
        "window",
    );
    let lamp = Studio {
        lamps: vec![Lamp {
            at: [0.0, 0.0, 10.0],
            radius: 0.1,
            light: [10.0; 3],
            reach: 1000.0,
            casts: true,
            clear: 0.0,
        }],
        ..Studio::default()
    };
    near(
        wall(&tracer, matte(), lamp),
        part(10.0 / std::f32::consts::PI / 15.0),
        0.01,
        "lamp",
    );
}

#[test]
fn a_lamp_that_casts_no_shadow_shines_through_what_stands_before_it() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![matte()],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let seen = |casts, clear| {
        let lamp = Lamp {
            at: [0.0, 0.0, 10.0],
            radius: 0.1,
            light: [10.0; 3],
            reach: 1000.0,
            casts,
            clear,
        };
        let mut moment = looking(Studio {
            lamps: vec![lamp],
            ..Studio::default()
        });
        let mut shade = thing(Body::Mesh(0), 0);
        shade.copies = vec![stood([0.0, 0.0, 9.0], 1.0)];
        moment.things = vec![thing(Body::Mesh(0), 0), shade];
        middle(&painter.paint(&frame(0, 64, vec![moment])).unwrap())
    };
    let open = 10.0 / std::f32::consts::PI / 15.0;
    let open = [0.5 * open, 0.25 * open, open];
    near(seen(true, 0.0), [0.0; 3], 1e-6, "a shadow");
    near(seen(true, 2.0), open, 0.01, "what holds the lamp");
    near(seen(false, 0.0), open, 0.01, "no shadow");
}

#[test]
fn a_glow_and_haze_mix_as_they_say() {
    let Some(tracer) = tracer() else { return };
    let glows = Surface {
        colour: [0.0; 3],
        gloss: 0.0,
        glow: [1.0, 2.0, 3.0],
        ..Surface::default()
    };
    let dark = Studio::default();
    near(wall(&tracer, glows, dark), [1.0, 2.0, 3.0], 1e-4, "glow");
    let haze = Haze {
        density: 1000.0,
        colour: [1.0; 3],
        ..Haze::default()
    };
    let misty = Studio {
        haze,
        ..Studio::default()
    };
    near(
        wall(&tracer, glows, misty),
        [0.72 + 0.28, 0.72 + 0.56, 0.72 + 0.84],
        1e-3,
        "haze",
    );
}

#[test]
fn a_mark_and_a_sheer_face_mix_as_they_say() {
    let Some(tracer) = tracer() else { return };
    let lit = Studio {
        dome: Dome {
            all: [1.0; 3],
            ..Dome::default()
        },
        decals: vec![Decal {
            place: [
                [9.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 9.0, 0.0],
                [0.0, 9.0, 0.0, 0.0],
            ],
            inverse: [
                [1.0 / 9.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0 / 9.0, 0.0],
                [0.0, 1.0 / 9.0, 0.0, 0.0],
            ],
            colour: [1.0, 1.0, 0.0, 0.5],
            ..Decal::default()
        }],
        ..Studio::default()
    };
    near(
        wall(&tracer, matte(), lit),
        [0.75, 0.625, 0.5],
        0.02,
        "mark",
    );
    let glass = Surface {
        kind: Kind::Sheer {
            opacity: 0.25,
            edge: 0.0,
        },
        ..matte()
    };
    let bright = Studio {
        dome: Dome {
            all: [1.0; 3],
            ..Dome::default()
        },
        ..Studio::default()
    };
    near(
        wall(&tracer, glass, bright),
        [0.75 + 0.125, 0.75 + 0.0625, 1.0],
        0.02,
        "glass",
    );
}

#[test]
fn an_open_shutter_smears_what_moves_and_an_open_lens_what_is_near() {
    let Some(tracer) = tracer() else { return };
    let white = Surface {
        colour: [0.0; 3],
        glow: [1.0; 3],
        gloss: 0.0,
        ..Surface::default()
    };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![white],
        ..World::default()
    };
    let at = |x: f32, opening: f32| {
        let mut thing = thing(Body::Mesh(0), 0);
        thing.copies = vec![stood([x, 0.0, 0.0], 0.05)];
        Moment {
            lens: loom_trace::Lens {
                opening,
                focus: 2.5,
                ..lens()
            },
            studio: Studio::default(),
            things: vec![thing],
        }
    };
    let painter = Painter::new(tracer, world).unwrap();
    let lit = |moments| {
        let film = painter.paint(&frame(0, 64, moments)).unwrap();
        let some = film.light.iter().filter(|light| light[0] > 0.001).count();
        let whole = film.light.iter().filter(|light| light[0] > 0.999).count();
        let sum: f32 = film.light.iter().map(|light| light[0]).sum();
        (some, whole, sum)
    };
    let still = lit(vec![at(0.0, 0.0)]);
    let moving = lit((0..16).map(|n| at(0.05 * small(n), 0.0)).collect());
    let blurred = lit(vec![at(0.0, 0.5)]);
    assert!(still.1 > 0, "a sharp picture has whole pixels: {still:?}");
    for (what, other) in [("shutter", moving), ("lens", blurred)] {
        assert!(other.0 > still.0 * 2, "{what}: {other:?} beside {still:?}");
        assert_eq!(other.1, 0, "{what}: {other:?}");
        assert!((other.2 / still.2 - 1.0).abs() < 0.1, "{what}: {other:?}");
    }
}

#[test]
fn none_of_many_shapes_is_lost_when_a_scene_is_built() {
    let Some(tracer) = tracer() else { return };
    for round in 0..8 {
        let (world, moment) = meadow(40, round);
        let frame = Frame {
            size: [8, 8],
            ..frame(round, 1, vec![moment])
        };
        painted(tracer.clone(), world, &frame);
    }
}

#[test]
fn what_cannot_be_drawn_is_refused_with_a_reason() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![Surface::default()],
        strands: vec![strands(1, 0)],
        ..World::default()
    };
    let painter = Painter::new(tracer.clone(), world).unwrap();
    let asked = |thing| {
        let moment = Moment {
            lens: lens(),
            studio: Studio::default(),
            things: vec![thing],
        };
        painter.paint(&frame(0, 1, vec![moment]))
    };
    let mut squashed = thing(Body::Mesh(0), 0);
    squashed.copies[0].place[1] = [0.0; 4];
    for (what, thing) in [
        ("no such mesh", thing(Body::Mesh(1), 0)),
        ("no such surface", thing(Body::Mesh(0), 1)),
        ("no such strands", thing(Body::Strands(1), 0)),
        ("too few corners", thing(Body::Posed(0, Vec::new()), 0)),
        ("a flat place", squashed),
        (
            "endless fibres",
            thing(
                Body::Grown(Strands {
                    steps: u32::MAX,
                    ..Strands::default()
                }),
                0,
            ),
        ),
    ] {
        let why = asked(thing).unwrap_err();
        assert!(matches!(why, PaintError::Broken(_)), "{what}: {why}");
    }
    let mut broken = flat();
    broken.indices[2] = 9;
    let world = World {
        meshes: vec![broken],
        ..World::default()
    };
    assert!(matches!(
        Painter::new(tracer, world).err(),
        Some(PaintError::Broken(_))
    ));
    let mut blind = looking(Studio::default());
    blind.lens.far = blind.lens.near;
    for (samples, moment) in [(0, looking(Studio::default())), (1, blind)] {
        let nothing = painter.paint(&frame(0, samples, vec![moment]));
        assert!(matches!(nothing, Err(PaintError::Broken(_))));
    }
}

#[test]
fn a_leaf_of_two_faces_in_one_place_is_seen_from_either_side() {
    let Some(tracer) = tracer() else { return };
    let studio = Studio {
        dome: Dome {
            all: [1.0; 3],
            ..Dome::default()
        },
        ..Studio::default()
    };
    let one = flat();
    let back = one
        .indices
        .chunks(3)
        .flat_map(|face| [face[0], face[2], face[1]]);
    let back: Vec<u32> = back.collect();
    for order in [
        [one.indices.clone(), back.clone()],
        [back.clone(), one.indices.clone()],
    ] {
        let world = World {
            meshes: vec![Mesh {
                corners: one.corners.clone(),
                indices: order.concat(),
            }],
            surfaces: vec![matte()],
            ..World::default()
        };
        let moment = Moment {
            lens: lens(),
            studio: studio.clone(),
            things: vec![thing(Body::Mesh(0), 0)],
        };
        let film = painted(tracer.clone(), world, &frame(0, 16, vec![moment]));
        near(middle(&film), [0.5, 0.25, 1.0], 0.01, "a leaf");
    }
}

pub fn glowing(glow: [f32; 3]) -> Surface {
    Surface {
        colour: [0.0; 3],
        gloss: 0.0,
        glow,
        ..Surface::default()
    }
}

#[test]
fn the_eye_sees_from_the_near_plane_to_the_far_one_and_through_what_is_sheer() {
    let Some(tracer) = tracer() else { return };
    let glass = Surface {
        kind: Kind::Sheer {
            opacity: 0.0,
            edge: 0.0,
        },
        ..glowing([0.0, 0.0, 1.0])
    };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![glowing([1.0, 0.0, 0.0]), glowing([0.0, 1.0, 0.0]), glass],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let seen = |near: f32, far: f32| {
        let mut moment = looking(Studio::default());
        (moment.lens.near, moment.lens.far) = (near, far);
        for (surface, z) in [(0, 3.0), (2, 1.0), (1, -5.0)] {
            let mut own = thing(Body::Mesh(0), surface);
            own.copies = vec![stood([0.0, 0.0, z], 2.0)];
            moment.things.push(own);
        }
        painter.paint(&frame(0, 4, vec![moment])).unwrap()
    };
    let corners = [0, 31, 32 * 31, 32 * 32 - 1];
    for (from, to, wanted, cover) in [
        (0.0, 1e6, [1.0, 0.0, 0.0], 1.0),
        (1.99, 1e6, [1.0, 0.0, 0.0], 1.0),
        (2.01, 1e6, [0.0, 1.0, 1.0], 1.0),
        (4.01, 10.01, [0.0, 1.0, 0.0], 1.0),
        (2.01, 9.99, [0.0, 0.0, 1.0], 0.0),
        (4.01, 9.99, [0.0, 0.0, 0.0], 0.0),
    ] {
        let film = seen(from, to);
        let what = format!("from {from} to {to}");
        near_all(&corners.map(|at| film.light[at]), wanted, cover, &what);
        let front = if cover > 0.0 { [0.0; 3] } else { wanted };
        for at in corners {
            let [r, g, b] = film.front[at];
            near([r, g, b, 0.0], front, 1e-4, &what);
        }
    }
}

fn near_all(got: &[[f32; 4]], wanted: [f32; 3], cover: f32, what: &str) {
    for light in got {
        near(*light, wanted, 1e-4, what);
        assert!((light[3] - cover).abs() < 1e-6, "{what}: covers {light:?}");
    }
}

#[test]
fn a_posed_copy_with_no_room_hides_no_other() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![glowing([1.0; 3])],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let whole = flat().corners.into_iter().map(|corner| {
        let [x, y, z] = corner.at;
        [x, y, z, 0.0, 0.0, 1.0]
    });
    let whole: Vec<_> = whole.collect();
    let none = vec![[0.0, 0.0, 0.0, 0.0, 0.0, 1.0]; whole.len()];
    for copies in [[&none, &whole], [&whole, &none]] {
        let mut both = thing(Body::Posed(0, copies.map(Clone::clone).concat()), 0);
        both.copies = vec![both.copies[0]; 2];
        let mut moment = looking(Studio::default());
        moment.things.push(both);
        let film = painter.paint(&frame(0, 1, vec![moment])).unwrap();
        near(middle(&film), [1.0; 3], 1e-4, "the copy that is there");
    }
}

#[test]
fn a_mark_ends_at_its_pictures_edges() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![Surface {
            colour: [0.0; 3],
            ..matte()
        }],
        pictures: vec![Picture {
            size: [2, 1],
            texels: vec![[255, 0, 0, 255], [0, 255, 0, 255]],
        }],
        ..World::default()
    };
    let dome = Dome {
        all: [1.0; 3],
        ..Dome::default()
    };
    let studio = Studio {
        dome,
        decals: vec![Decal {
            place: [
                [4.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 4.0, 0.0],
                [0.0, 4.0, 0.0, 0.0],
            ],
            inverse: [
                [0.25, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.25, 0.0],
                [0.0, 0.25, 0.0, 0.0],
            ],
            colour: [1.0; 4],
            soft: 0.0,
            picture: Some(0),
        }],
        ..Studio::default()
    };
    let moment = Moment {
        lens: lens(),
        studio,
        things: vec![thing(Body::Mesh(0), 0)],
    };
    let film = painted(tracer, world, &frame(0, 64, vec![moment]));
    let row = &film.light[16 * 32..17 * 32];
    for (at, wanted) in [(1, [1.0, 0.0, 0.0]), (30, [0.0, 1.0, 0.0])] {
        near(row[at], wanted, 0.02, "by the edge");
    }
    let [red, green, ..] = row[16];
    assert!(
        red > 0.3 && green > 0.3,
        "both in the middle: {red} {green}"
    );
}
