use super::*;

const WINDS: [[f32; 2]; 4] = [[0., 1.], [3., 1.], [40., 1.6], [90., 2.5]];

fn brushes([blown, breeze]: [f32; 2]) -> Brushes {
    Brushes {
        blown,
        breeze,
        ..Brushes::dry()
    }
}

fn meadow(b: &mut Brushes) {
    for (x, shape) in [(1., Shape::Grass), (2., Shape::Shrub), (3., Shape::Reed)] {
        b.grow(shape, tr(x, 0., x), [1.; 3], 0x0066_9944, 0.06);
    }
}

fn bent(b: &Brushes) -> Vec<[f32; 2]> {
    let all = b.batches.values().chain(b.light.values()).flatten();
    let mut all: Vec<_> = all.map(|one| [one.wobble, one.sway]).collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    all
}

#[test]
fn a_stencil_bends_the_same_whatever_wind_it_was_made_in() {
    for now in WINDS {
        let mut fresh = brushes(now);
        meadow(&mut fresh);
        let fresh = bent(&fresh);
        assert_eq!(fresh.len(), 3);
        for made in WINDS {
            let mut b = brushes(made);
            let stencil = b.stencil(meadow);
            assert_eq!([b.blown, b.breeze], made, "the wind blows on");
            assert!(bent(&b).is_empty(), "nothing is left lying");
            b.begin(now[0], now[1]);
            b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |_, _| true);
            let stamped = bent(&b);
            assert_eq!(stamped.len(), fresh.len());
            for (one, other) in stamped.iter().flatten().zip(fresh.iter().flatten()) {
                assert!((one - other).abs() < 1e-4, "{made:?}: {one}, not {other}");
            }
        }
    }
}

#[test]
fn a_stencil_keeps_what_throws_no_shadow_and_the_callers_own_setting() {
    let mut b = Brushes::dry();
    for own in [true, false] {
        b.shade(own);
        let stencil = b.stencil(|b| {
            b.shade(true);
            b.block(Surface::Wood, tr(1., 0., 0.), [1.; 3], 0);
            b.shade(false);
            b.block(Surface::Wood, tr(2., 0., 0.), [1.; 3], 0);
            b.ball(Surface::Glow, tr(3., 0., 0.), [1.; 3], 0);
            b.shade(!own);
        });
        assert_eq!(b.shade, own);
        assert!(b.batches.is_empty() && b.light.is_empty());
        for _ in 0..2 {
            b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |_, _| true);
            let places = |all: &Batches| -> Vec<f32> {
                all.values()
                    .flatten()
                    .map(|one| one.place.w_axis.x)
                    .collect()
            };
            assert_eq!(places(&b.batches), [1.]);
            assert_eq!(places(&b.light), [2., 3.]);
            (b.batches, b.light) = Default::default();
        }
    }
}

#[test]
fn water_is_open_until_it_is_said_to_be_shallow() {
    let alphas = |b: &Brushes| -> Vec<f32> {
        let all = b.batches.values().chain(b.light.values()).flatten();
        all.map(|one| one.tint[3]).collect()
    };
    for (shape, build) in SHAPES {
        assert!(build().0.iter().all(|one| one.colour[3] == 255));
        let mut b = Brushes::dry();
        let put = |b: &mut Brushes, of| b.put(of, shape, tr(0., 0., 0.), [1.; 3], 0x00ff_ffff);
        put(&mut b, Surface::Water);
        b.shallow(0.4);
        put(&mut b, Surface::Water);
        put(&mut b, Surface::Stone);
        let stencil = b.stencil(|b| {
            put(b, Surface::Water);
            b.shallow(1.);
            put(b, Surface::Water);
        });
        put(&mut b, Surface::Water);
        assert_eq!(alphas(&b), [1., 0., 0.4, 0.4], "{shape:?}");
        b.batches.clear();
        b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |_, _| true);
        assert_eq!(alphas(&b), [0.4, 1.], "{shape:?}");
    }
}

fn reach(b: &mut Brushes, draw: impl FnOnce(&mut Brushes)) -> f32 {
    let stencil = b.stencil(draw);
    let reach = std::cell::Cell::new(0.);
    b.stamp(&stencil, (Vec3::ZERO, 0.), |_, far| {
        reach.set(far);
        true
    });
    reach.get()
}

#[test]
fn no_shape_reaches_out_of_what_a_stamp_tells() {
    let turned = tr(4., 1., -3.) * Mat4::from_rotation_x(0.7) * Mat4::from_rotation_z(0.4);
    let slanted = Mat4::from_scale(Vec3::new(3., 1., 0.5)) * turned;
    let size = [0.6, 1.8, 1.1];
    let mut b = brushes([3., 2.]);
    for (shape, build) in SHAPES {
        for (at, sway) in [turned, slanted].into_iter().zip([0., 0.3]) {
            let told = reach(&mut b, |b| b.grow(shape, at, size, 0, sway));
            let place = at * Mat4::from_scale(size.into());
            let furthest = build().0.into_iter().flat_map(|one| {
                let [x, y, z] = one.at;
                let lean = sway * 2. * y.max(0.).powi(2);
                [-lean, lean].map(|lean| Vec3::new(x + lean, y, z))
            });
            let furthest = furthest.map(|at| place.transform_vector3(at).length());
            let furthest = furthest.fold(0., f32::max);
            assert!(told >= furthest * 0.9999, "{shape:?}: {told} < {furthest}");
            assert!(told < furthest * 2.5, "{shape:?}: {told} for {furthest}");
        }
    }
}

#[test]
fn a_stamp_leaves_room_for_the_scenes_wind() {
    let mut b = Brushes::dry();
    let mut told = |speed, sway| {
        b.wind(Wind { speed, ..STILL });
        reach(&mut b, |b| {
            b.grow(Shape::Reed, tr(0., 0., 0.), [1.; 3], 0, sway);
        })
    };
    let still = told(0., 0.1);
    assert!(told(8., 0.1) > still + 0.4, "{still}");
    assert!((told(8., 0.) - told(0., 0.)).abs() < 1e-6);
}

#[test]
fn a_tent_at_the_edge_of_the_view_is_stamped() {
    let eye = loom_render::Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::from_translation(Vec3::Z * 0.5) * Mat4::from_scale(Vec3::new(1., 1., 0.1)),
    };
    let mut b = Brushes::dry();
    let stencil = b.stencil(|b| {
        b.put(Surface::Cloth, Shape::Tent, tr(0., -2.4, 0.), [1.; 3], 0);
    });
    b.stamp(&stencil, (Vec3::ZERO, f32::MAX), |at, reach| {
        eye.sees(at, reach)
    });
    assert_eq!(b.placed().len(), 1, "its ridge rises into view");
}

#[test]
fn a_colour_is_made_linear_as_srgb_says() {
    let expected = [0.003_035_3, 0.215_860_5, 1., 1.];
    for (one, other) in paint(0x000a_80ff).into_iter().zip(expected) {
        assert!((one - other).abs() < 1e-6, "{one}, not {other}");
    }
    assert_eq!(paint(0), [0., 0., 0., 1.]);
}

type Told = (bool, (Surface, Shape), Vec3, [f32; 2]);

fn told(b: &Brushes) -> Vec<Told> {
    let lists = [(true, &b.batches), (false, &b.light)];
    let all = lists.into_iter().flat_map(|(casts, lists)| {
        let each = lists
            .iter()
            .flat_map(|(key, all)| all.iter().map(|one| (*key, one)));
        each.map(move |(key, one)| {
            (
                casts,
                key,
                one.place.w_axis.truncate(),
                [one.wobble, one.sway],
            )
        })
    });
    all.collect()
}

#[test]
fn each_brush_puts_down_the_shape_it_is_named_for() {
    let (at, size) = (tr(1., 2., 3.), [0.5, 2., 4.]);
    let key = |draw: fn(&mut Brushes, Mat4, [f32; 3])| {
        let mut b = Brushes::dry();
        draw(&mut b, at, size);
        assert_eq!(b.light.len(), 0);
        let mut all = b.batches.into_iter();
        let own = all
            .next()
            .map(|(key, all)| (key, all.iter().map(|one| one.place).collect::<Vec<_>>()));
        assert!(all.next().is_none());
        own
    };
    let sized = |[x, y, z]: [f32; 3]| vec![at * Mat4::from_scale(Vec3::new(x, y, z))];
    let of = |surface, shape, size| Some(((surface, shape), sized(size)));
    let block = key(|b, at, size| b.block(Surface::Wood, at, size, 7));
    assert_eq!(block, of(Surface::Wood, Shape::Block, size));
    let ball = key(|b, at, size| b.ball(Surface::Fur, at, size, 7));
    assert_eq!(ball, of(Surface::Fur, Shape::Ball, size));
    let post = key(|b, at, size| b.post(Surface::Metal, at, size, 7));
    assert_eq!(post, of(Surface::Metal, Shape::Post, size));
    let cone = key(|b, at, size| b.cone(Surface::Bark, at, size, 7));
    assert_eq!(cone, of(Surface::Bark, Shape::Cone, size));
    let ring = key(|b, at, _| b.ring(at, 3., 7));
    assert_eq!(ring, of(Surface::Mark, Shape::Ring, [3., 1., 3.]));
}

#[test]
fn what_grows_swings_by_the_time_and_by_where_it_stands() {
    let mut b = brushes([2.5, 1.5]);
    b.grow(Shape::Fern, tr(3., 9., -4.), [2.; 3], 0, 0.2);
    let all = told(&b);
    let [(true, (Surface::Leaf, Shape::Fern), at, [wobble, sway])] = all.as_slice() else {
        unreachable!("one fern: {all:?}")
    };
    assert_eq!(*at, Vec3::new(3., 9., -4.));
    let wanted = 2.5 * 1.7 + 3. * 0.7 - 4. * 0.45;
    assert!(
        (wobble - wanted).abs() < 1e-6 && (sway - 0.3).abs() < 1e-6,
        "{wobble} {sway}"
    );
    let place = Mat4::from_scale_rotation_translation(Vec3::splat(2.), glam::Quat::IDENTITY, *at);
    assert_eq!(b.placed(), [place]);
}

#[test]
fn a_stamp_throws_shadows_as_far_as_it_is_told_and_grass_throws_none() {
    let mut b = Brushes::dry();
    let stencil = b.stencil(|b| {
        for shape in [Shape::Fern, Shape::Grass, Shape::Litter, Shape::Flower] {
            b.grow(shape, tr(3., 0., 4.), [1.; 3], 0, 0.);
        }
        b.shade(false);
        b.block(Surface::Wood, tr(3., 0., 4.), [1.; 3], 0);
    });
    let mut casting = |shade: f32| {
        b.stamp(&stencil, (Vec3::ZERO, shade), |_, _| true);
        let all = told(&b);
        (b.batches, b.light) = Default::default();
        assert_eq!(all.len(), 5);
        let casts = all.into_iter().filter(|one| one.0);
        casts.map(|(_, (_, shape), ..)| shape).collect::<Vec<_>>()
    };
    assert_eq!(casting(5.), [Shape::Fern], "at the very edge");
    assert_eq!(casting(4.999), []);
    assert_eq!(casting(6.), [Shape::Fern]);
}

#[test]
fn a_flush_draws_each_shape_once_with_its_shadow_or_without() -> Result<(), String> {
    let mut gpu = match Gpu::offscreen((8, 8)) {
        Err(why) if std::env::var("LOOM_GPU").as_deref() != Ok("required") => {
            eprintln!("GPU test skipped: {why}");
            return Ok(());
        }
        opened => opened.map_err(|why| why.to_string())?,
    };
    let mut b = Brushes::new(&mut gpu);
    let eye = loom_render::Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::IDENTITY,
    };
    let light = loom_render::Light {
        towards: Vec3::Y,
        colour: [1.; 3],
    };
    for _ in 0..2 {
        b.shade(true);
        b.block(Surface::Wood, tr(1., 0., 0.), [1.; 3], 0);
        b.block(Surface::Wood, tr(2., 0., 0.), [1.; 3], 0);
        b.shade(false);
        b.ball(Surface::Fur, tr(3., 0., 0.), [1.; 3], 0);
        let mut scene = Scene::new(eye, light, [0.; 3], [0.; 3]);
        b.flush(&mut scene);
        assert!(told(&b).is_empty(), "it starts anew");
        let out = gpu.hand_out(&scene).map_err(|why| why.to_string())?;
        let drawn = out.draws.iter().map(|draw| {
            let places = out.placed.get(draw.instances.clone()).unwrap_or_default();
            let places: Vec<_> = places.iter().map(|one| one.place.w_axis.x).collect();
            (Some(draw.mesh), Some(draw.material), draw.casts, places)
        });
        let of = |surface, shape, casts, places: &[f32]| {
            (
                b.meshes.get(&shape).copied(),
                b.material(surface),
                casts,
                places.to_vec(),
            )
        };
        let wanted = [
            of(Surface::Wood, Shape::Block, true, &[1., 2.]),
            of(Surface::Fur, Shape::Ball, false, &[3.]),
        ];
        assert_eq!(drawn.collect::<Vec<_>>(), wanted);
    }
    Ok(())
}
