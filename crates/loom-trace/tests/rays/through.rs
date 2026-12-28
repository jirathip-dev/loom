use crate::frames::{glowing, middle, near, painted};
use crate::scenes::{flat, frame, lens, looking, small, stood, thing};
use crate::tracer;
use loom_trace::{
    Body, Copied, Decal, Dome, Haze, Kind, Lens, Mesh, Moment, PaintError, Painter, Studio,
    Surface, Thing, Tracer, World,
};

fn bright() -> Studio {
    Studio {
        dome: Dome {
            all: [1.0; 3],
            ..Dome::default()
        },
        ..Studio::default()
    }
}

fn stack(surface: usize, many: u32, first: f32, gap: f32) -> Thing {
    let mut own = thing(Body::Mesh(0), surface);
    let copy = |n: u32| stood([0.0, 0.0, first - gap * small(n)], 1.0);
    own.copies = (0..many).map(copy).collect();
    own
}

#[test]
fn any_number_of_clear_layers_leaves_the_sky_and_the_wall_behind_them_as_they_are() {
    let Some(tracer) = tracer() else { return };
    let matte = Surface {
        colour: [0.5, 0.25, 1.0],
        gloss: 0.0,
        ..Surface::default()
    };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![clear([0.0; 3]), glowing([0.0, 1.0, 0.0]), matte],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let seen = |many, behind: Option<usize>| {
        let mut moment = looking(bright());
        moment.things.push(stack(0, many, 3.0, 5e-4));
        moment
            .things
            .extend(behind.map(|own| stack(own, 1, 0.0, 0.0)));
        middle(&painter.paint(&frame(0, 4, vec![moment])).unwrap())
    };
    for many in [1, 95, 96, 97, 1_000, 5_000] {
        for (behind, wanted, cover) in [
            (None, [1.0; 3], 0.0),
            (Some(1), [0.0, 1.0, 0.0], 1.0),
            (Some(2), [0.5, 0.25, 1.0], 1.0),
        ] {
            let got = seen(many, behind);
            let what = format!("{many} layers before {behind:?}");
            near(got, wanted, 0.02, &what);
            assert!((got[3] - cover).abs() < 1e-5, "{what}: covers {}", got[3]);
        }
    }
}

fn clear(glow: [f32; 3]) -> Surface {
    Surface {
        kind: Kind::Sheer {
            opacity: 0.0,
            edge: 0.0,
        },
        ..glowing(glow)
    }
}

#[test]
fn a_wall_close_behind_what_is_clear_is_seen_wherever_it_stands() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![clear([0.125, 0.0, 0.0]), glowing([0.0, 1.0, 0.0])],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    for aside in [0.0, 100.0, 1000.0] {
        for (many, gap) in [(1, 1e-5), (8, 2e-6), (8, 0.0)] {
            let mut panes = stack(0, many, 0.0, gap);
            let mut wall = stack(1, 1, -gap * small(many), 0.0);
            for copy in panes.copies.iter_mut().chain(&mut wall.copies) {
                copy.place[0][3] = aside;
            }
            let mut moment = looking(bright());
            moment.lens.at[0] = aside;
            moment.things = vec![panes, wall];
            let got = middle(&painter.paint(&frame(0, 4, vec![moment])).unwrap());
            let what = format!("{many} panes {gap} m apart, {aside} m aside");
            near(got, [0.125 * small(many), 1.0, 0.0], 1e-3, &what);
            assert!((got[3] - 1.0).abs() < 1e-5, "{what}: covers {}", got[3]);
        }
    }
}

fn backs() -> Mesh {
    let mut mesh = flat();
    mesh.indices = vec![0, 2, 1, 0, 3, 2];
    mesh
}

#[test]
fn any_number_of_backs_hides_nothing_and_shows_nothing_beyond_the_far_plane() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat(), backs()],
        surfaces: vec![glowing([1.0; 3]), glowing([1.0, 0.0, 0.0])],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let seen = |many, gap, wall: f32, far| {
        let mut moment = looking(Studio::default());
        moment.lens.far = far;
        let mut backs = stack(1, many, 3.0, gap);
        backs.body = Body::Mesh(1);
        if gap == 0.0 {
            backs.copies = vec![stood([0.0, 0.0, 2e-6], 1.0)];
        }
        moment.things.push(backs);
        moment.things.push(stack(0, 1, wall, 0.0));
        middle(&painter.paint(&frame(0, 4, vec![moment])).unwrap())
    };
    for many in [1, 63, 64, 65, 2_000] {
        near(seen(many, 1e-3, 0.0, 1e6), [1.0; 3], 1e-4, "behind backs");
        near(seen(many, 1e-3, 0.0, 4.9), [0.0; 3], 1e-4, "too far");
    }
    near(seen(1, 0.0, -2e-6, 1e6), [1.0; 3], 1e-4, "close behind");
    near(seen(1, 0.0, -2e-6, 5.0), [0.0; 3], 1e-4, "just too far");
}

fn even() -> Mesh {
    let mut mesh = flat();
    for corner in &mut mesh.corners {
        corner.uv = [0.0; 2];
    }
    mesh
}

#[test]
fn a_particle_has_as_much_haze_before_it_as_it_covers() {
    let Some(tracer) = tracer() else { return };
    for (alpha, adds, colour) in [
        (0.25, 0.0, 0.0),
        (0.5, 0.0, 0.0),
        (0.75, 0.0, 0.0),
        (1.0, 0.0, 0.0),
        (0.5, 0.0, 1.0),
        (0.8, 0.5, 1.0),
        (0.8, 1.0, 1.0),
    ] {
        let puff = Surface {
            kind: Kind::Puff {
                adds,
                lit: 0.0,
                soft: 0.1,
            },
            ..Surface::default()
        };
        let world = World {
            meshes: vec![even()],
            surfaces: vec![puff],
            ..World::default()
        };
        let mut moment = looking(Studio {
            haze: Haze {
                density: 1000.0,
                colour: [1.0; 3],
                ..Haze::default()
            },
            ..bright()
        });
        let mut own = stack(0, 1, 0.0, 0.0);
        own.copies[0].tint = [colour, colour, colour, alpha];
        moment.things.push(own);
        let film = painted(tracer.clone(), world, &frame(0, 512, vec![moment]));
        let hides = alpha * (1.0 - adds);
        let wanted = colour * alpha * (1.0 - MOST_HAZE) + hides * MOST_HAZE;
        let what = format!("{alpha} there, {adds} of it light");
        near(mean(&film.front), [wanted; 3], 0.01, &what);
        near(mean(&film.open), [1.0 - hides; 3], 0.01, &what);
        assert_eq!(middle(&film)[3], 0.0, "{what}: covers nothing");
    }
}

fn black() -> Surface {
    Surface {
        colour: [0.0; 3],
        gloss: 0.0,
        ..Surface::default()
    }
}

fn puff(soft: f32) -> Surface {
    Surface {
        kind: Kind::Puff {
            adds: 1.0,
            lit: 0.0,
            soft,
        },
        ..Surface::default()
    }
}

#[test]
fn a_particle_fades_before_what_the_eye_sees_and_before_nothing_else() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![even(), backs()],
        surfaces: vec![puff(0.1), black()],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let seen = |walls: &[(usize, f32)], far, parallel| {
        let mut moment = looking(Studio::default());
        (moment.lens.far, moment.lens.parallel) = (far, parallel);
        moment.things.push(stack(0, 1, 0.0, 0.0));
        for (mesh, z) in walls {
            let mut wall = stack(1, 1, *z, 0.0);
            wall.body = Body::Mesh(*mesh);
            moment.things.push(wall);
        }
        middle(&painter.paint(&frame(0, 4, vec![moment])).unwrap())
    };
    let (front, back) = (0, 1);
    for parallel in [false, true] {
        for (walls, far, wanted, what) in [
            (&[][..], 1e6, 1.0, "nothing behind it"),
            (&[(front, -0.05)], 1e6, 0.5, "a wall close behind it"),
            (&[(front, -0.05)], 5.02, 1.0, "a wall past the far plane"),
            (&[(back, -0.01)], 1e6, 1.0, "a wall seen from its back"),
            (
                &[(back, -0.01), (front, -0.05)],
                1e6,
                0.5,
                "a wall behind a back",
            ),
        ] {
            near(seen(walls, far, parallel), [wanted; 3], 0.01, what);
        }
    }
}

fn mean(of: &[[f32; 3]]) -> [f32; 4] {
    let many: f32 = of.iter().map(|_| 1.0).sum();
    let sum = |n: usize| of.iter().map(|light| light[n]).sum::<f32>() / many;
    [sum(0), sum(1), sum(2), 0.0]
}

#[test]
fn what_is_clear_covers_nothing_but_where_something_solid_is_behind_it() {
    let Some(tracer) = tracer() else { return };
    let clear = |kind| Surface {
        kind,
        gloss: 0.0,
        ..Surface::default()
    };
    let (opacity, edge) = (0.25, 0.0);
    let (adds, lit, soft) = (0.0, 0.0, 0.1);
    let world = World {
        meshes: vec![even(), backs()],
        surfaces: vec![
            clear(Kind::Sheer { opacity, edge }),
            clear(Kind::Puff { adds, lit, soft }),
            glowing([0.0, 1.0, 0.0]),
        ],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let (before, back) = (0, 1);
    for (clear, there) in [(0, 1.0), (1, 0.25)] {
        for (wall, far, solid, what) in [
            (None, 1e6, false, "the sky"),
            (Some((before, -1.0)), 1e6, true, "a wall"),
            (Some((before, -1.0)), 5.5, false, "a wall past the far end"),
            (Some((back, -1.0)), 1e6, false, "the back of a wall"),
        ] {
            let mut moment = looking(bright());
            moment.lens.far = far;
            let mut own = stack(clear, 1, 0.0, 0.0);
            own.copies[0].tint = [1.0, 1.0, 1.0, there];
            moment.things.push(own);
            moment.things.extend(wall.map(|(mesh, z)| {
                let mut wall = stack(2, 1, z, 0.0);
                wall.body = Body::Mesh(mesh);
                wall
            }));
            let film = painter.paint(&frame(0, 512, vec![moment])).unwrap();
            let what = format!("{what} behind surface {clear}");
            let got = middle(&film);
            if solid {
                near(got, [0.25, 1.0, 0.25], 0.01, &what);
                near(mean(&film.front), [0.0; 3], 1e-6, &what);
                near(mean(&film.open), [0.0; 3], 1e-6, &what);
            } else {
                near(mean(&film.front), [0.25; 3], 0.01, &what);
                near(mean(&film.open), [0.75; 3], 0.01, &what);
            }
            let cover = if solid { 1.0 } else { 0.0 };
            assert!((got[3] - cover).abs() < 1e-5, "{what}: covers {}", got[3]);
        }
    }
}

type Aslant = ([f32; 4], [f32; 3], f32);

fn aslant(tracer: &Tracer, surface: Surface, wall: Option<f32>) -> Vec<Aslant> {
    let world = World {
        meshes: vec![even()],
        surfaces: vec![surface, black()],
        ..World::default()
    };
    let mut moment = looking(bright());
    (moment.lens.parallel, moment.lens.tall) = (true, 3.9);
    moment.things.push(stack(0, 1, 0.0, 0.0));
    moment.things.extend(wall.map(|z| stack(1, 1, z, 0.0)));
    let film = painted(tracer.clone(), world, &frame(0, 256, vec![moment]));
    let place = |n: u32| (small(n) + 0.5 - 16.0) / 16.0 * 3.9;
    let cells = (0..32).flat_map(|y| (0..32).map(move |x| [x, y].map(place)));
    let far = cells.map(|[x, y]| (x * x + y * y + 25.0).sqrt());
    let light = film.light.into_iter().zip(film.open).zip(far);
    light.map(|((all, open), far)| (all, open, far)).collect()
}

#[test]
fn a_parallel_lens_has_edges_and_soft_spots_as_far_aside_as_its_draft() {
    let Some(tracer) = tracer() else { return };
    let pane = Surface {
        kind: Kind::Sheer {
            opacity: 0.1,
            edge: 0.8,
        },
        ..glowing([1.0; 3])
    };
    for ([r, .., cover], [open, ..], far) in aslant(&tracer, pane, None) {
        let edge = (1.0 - 5.0 / far).powf(2.5);
        near([r - open; 4], [0.2 + 0.8 * edge; 3], 0.01, "the glow");
        let hides = 0.1 + 0.8 * edge;
        assert!((1.0 - open - hides).abs() < 0.11, "{open}, {far}");
        assert_eq!(cover, 0.0, "only the sky is behind it");
    }
    for (got, _, far) in aslant(&tracer, puff(0.2), Some(-0.1)) {
        let behind = (far * far - 25.0 + 5.1 * 5.1).sqrt();
        near(got, [(behind - far) / 0.2; 3], 0.01, "a wall behind");
    }
}

const MOST_HAZE: f32 = 0.72;
const DEEP: [f32; 3] = [0.04, 0.17, 0.24];

fn pool(tracer: &Tracer, deep: [f32; 3], mark: Option<[f32; 4]>, wind: f32) -> Vec<[f32; 4]> {
    let water = Surface {
        kind: Kind::Water {
            deep,
            foam: [0.9; 3],
            waves: 0.45,
            speed: 1.0,
            clarity: 0.65,
        },
        ..Surface::default()
    };
    let mut mesh = flat();
    for corner in &mut mesh.corners {
        corner.normal = [0.0, 1.0, 0.0];
        corner.at = [corner.at[0], 0.0, -corner.at[1]];
        corner.colour = [255, 255, 255, 0];
    }
    let world = World {
        meshes: vec![mesh],
        surfaces: vec![water],
        ..World::default()
    };
    let whole = |size: f32| {
        [
            [size, 0.0, 0.0, 0.0],
            [0.0, size, 0.0, 0.0],
            [0.0, 0.0, size, 0.0],
        ]
    };
    let mut studio = bright();
    studio.dome.glow = [3.0; 3];
    studio.dome.glow_towards = [0.0, 1.0, 0.3];
    studio.dome.glow_power = 40.0;
    studio.time = 3.0;
    studio.wind = wind;
    studio.decals.extend(mark.map(|colour| Decal {
        place: whole(50.0),
        inverse: whole(0.02),
        colour,
        ..Decal::default()
    }));
    let moment = Moment {
        lens: Lens {
            at: [0.0, 5.0, 0.0],
            up: [0.0, 0.0, -1.0],
            ahead: [0.0, -1.0, 0.0],
            ..lens()
        },
        studio,
        things: vec![thing(Body::Mesh(0), 0)],
    };
    painted(tracer.clone(), world, &frame(0, 16, vec![moment])).light
}

fn apart(a: &[[f32; 4]], b: &[[f32; 4]]) -> f32 {
    let pairs = a.as_flattened().iter().zip(b.as_flattened());
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
fn a_mark_on_water_is_the_colour_of_the_water_under_its_foam_and_its_gloss() {
    let Some(tracer) = tracer() else { return };
    let red = [0.6, 0.1, 0.05];
    let own = |[r, g, b]: [f32; 3], alpha| Some([r, g, b, alpha]);
    let marked = pool(&tracer, DEEP, own(red, 1.0), 0.0);
    let plain = pool(&tracer, DEEP, None, 0.0);
    assert!(apart(&marked, &plain) > 0.3, "the mark is seen");
    assert!(apart(&marked, &pool(&tracer, red, None, 0.0)) < 1e-3);
    let mut half = [0.0; 3];
    for ((half, deep), red) in half.iter_mut().zip(DEEP).zip(red) {
        *half = f32::midpoint(deep, red);
    }
    let part = pool(&tracer, DEEP, own(red, 0.5), 0.0);
    assert!(apart(&part, &pool(&tracer, half, None, 0.0)) < 1e-3);
}

#[test]
fn wind_makes_water_rough_up_to_the_drafts_most() {
    let Some(tracer) = tracer() else { return };
    let blown = |wind| pool(&tracer, DEEP, None, wind);
    let (still, breeze, gale) = (blown(0.0), blown(5.0), blown(14.0));
    assert!(apart(&still, &breeze) > 0.02, "a breeze is seen");
    assert!(apart(&breeze, &gale) > 0.02, "a gale is seen");
    assert!(
        apart(&gale, &blown(40.0)) < 1e-6,
        "three times as rough at most"
    );
}

#[test]
fn a_parallel_lens_sees_things_as_large_however_far_off_they_are() {
    let Some(tracer) = tracer() else { return };
    let world = World {
        meshes: vec![flat()],
        surfaces: vec![glowing([1.0; 3])],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let cells = |parallel, z: f32, [near, far]: [f32; 2]| {
        let mut moment = looking(Studio::default());
        moment.lens = Lens {
            tall: if parallel { 2.0 } else { 0.4 },
            parallel,
            near,
            far,
            ..lens()
        };
        let mut own = thing(Body::Mesh(0), 0);
        own.copies = vec![stood([0.0, 0.0, z], 0.25)];
        moment.things.push(own);
        let film = painter.paint(&frame(0, 1, vec![moment])).unwrap();
        film.light.iter().filter(|light| light[0] > 0.5).count()
    };
    let all = [0.0, 1e6];
    assert_eq!(cells(true, 4.0, all), 16 * 16);
    assert_eq!(cells(true, -95.0, all), 16 * 16);
    assert!(cells(false, 0.0, all) > 9 * cells(false, -20.0, all));
    for (ends, wanted) in [([4.9, 5.1], 256), ([5.1, 9.0], 0), ([0.0, 4.9], 0)] {
        assert_eq!(cells(true, 0.0, ends), wanted, "from {ends:?}");
    }
    assert_eq!(cells(true, 7.0, [-3.0, 1.0]), 256, "behind the eye's plane");
    assert_eq!(cells(true, 7.0, all), 0, "and not from the plane on");
    let blind = |parallel, near| {
        let mut moment = looking(Studio::default());
        (moment.lens.parallel, moment.lens.near) = (parallel, near);
        painter.paint(&frame(0, 1, vec![moment])).is_err()
    };
    assert!(blind(false, -1.0) && !blind(true, -1.0));
    assert!(blind(true, f32::NEG_INFINITY) && blind(true, f32::NAN));
}

#[test]
fn copies_that_are_too_many_for_one_shape_are_refused_before_there_is_room_for_them() {
    let Some(tracer) = tracer() else { return };
    let mesh = Mesh {
        corners: flat().corners[..3].to_vec(),
        indices: [0, 1, 2].repeat(1_000_000),
    };
    let world = World {
        meshes: vec![mesh],
        surfaces: vec![Surface::default()],
        ..World::default()
    };
    let painter = Painter::new(tracer, world).unwrap();
    let many = 400;
    let corner = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let mut own = thing(Body::Posed(0, vec![corner; 3 * many]), 0);
    own.copies = vec![Copied { ..own.copies[0] }; many];
    let mut moment = looking(Studio::default());
    moment.things.push(own);
    let why = painter.paint(&frame(0, 1, vec![moment])).unwrap_err();
    assert!(matches!(why, PaintError::TooBig(_)), "{why}");
}
