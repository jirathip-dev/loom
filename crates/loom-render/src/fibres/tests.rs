mod limits;

use super::comb::{Kind, Skin, Weathered};
use super::{Around, CURVE_POINTS, Curves, Fibres, Worn};
use crate::wind::Air;
use crate::{Coat, MAX_ROOTS, Posed, Root, Touchable, Vertex, Wind};
use glam::{Mat4, Vec2, Vec3};

const SIDE: f32 = 0.25;

fn sheet() -> (Vec<Vertex>, Vec<u32>) {
    let corners = [(0.0, 0.0), (SIDE, 0.0), (0.0, SIDE), (SIDE, SIDE)];
    let vertices = corners.map(|(x, z)| Vertex {
        at: [x, 0.0, z],
        normal: [0.0, 1.0, 0.0],
        uv: [x, z],
        colour: [200, 100, 50, 255],
    });
    (vertices.to_vec(), vec![0, 2, 1, 1, 2, 3])
}

fn grown(fibres: &Fibres, around: &Around) -> (Vec<Root>, Curves) {
    let (vertices, indices) = sheet();
    let roots = fibres.film_roots(&vertices, &indices, &[]);
    let curves = fibres.curves(&vertices, &roots, around);
    (roots, curves)
}

fn fur() -> Fibres {
    Fibres::from(Coat {
        length: 0.03,
        density: 2_000.0,
        ..Coat::default()
    })
}

fn place([x, y, z, _]: [f32; 4]) -> Vec3 {
    Vec3::new(x, y, z)
}

fn count(of: usize) -> f32 {
    f32::from(u16::try_from(of).unwrap())
}

fn hard(at: Vec3) -> Vec<Posed> {
    let bead = Touchable::hull(&[Vec3::ZERO], &[[0, 0, 0]], 0.02);
    vec![bead.pose(Mat4::from_translation(at), &[]).unwrap()]
}

#[test]
fn a_film_grows_its_fibres_from_the_live_coats_roots_and_then_more() {
    let (vertices, indices) = sheet();
    let wool = Fibres::wool();
    let live = wool.coat.roots(&vertices, &indices, &[]);
    let film = wool.film_roots(&vertices, &indices, &[]);
    assert_eq!(film[..live.len()], live);
    let area = f64::from(SIDE * SIDE);
    let dense = f64::from(u32::try_from(film.len()).unwrap()) / area;
    assert!(
        (dense - 380_000.0).abs() < 2_000.0,
        "{dense} a square metre"
    );
    let most = Fibres {
        coat: Coat {
            density: 1.2e7,
            ..wool.coat
        },
        finer: 1.0,
        ..wool
    };
    let past = usize::try_from(MAX_ROOTS).unwrap();
    assert_eq!(most.coat.roots(&vertices, &indices, &[]).len(), past);
    assert!(most.film_roots(&vertices, &indices, &[]).len() > past);
}

#[test]
fn a_curve_starts_at_its_root_and_is_round_and_thin() {
    let (_, curves) = grown(&Fibres::wool(), &Around::default());
    assert_eq!(curves.points.len(), curves.colours.len() * CURVE_POINTS);
    assert!(curves.colours.len() > 20_000);
    let mut thick = 0.0;
    for fibre in curves.points.chunks(CURVE_POINTS) {
        assert!(fibre[0][1].abs() < 1e-3, "{:?}", fibre[0]);
        assert!(fibre.is_sorted_by(|a, b| a[3] >= b[3]), "{fibre:?}");
        assert!(fibre.iter().flatten().all(|part| part.is_finite()));
        thick += f64::from(fibre[0][3]) * 2e3;
    }
    let thick = thick / f64::from(u32::try_from(curves.colours.len()).unwrap());
    assert!((0.6..0.8).contains(&thick), "{thick} mm on average");
}

#[test]
fn wool_is_locks_over_a_short_paler_coat_with_a_few_alone() {
    let (vertices, indices) = sheet();
    let wool = Fibres::wool();
    let still = Weathered {
        worn: &[],
        air: Air::at(Wind::default(), 0.0),
        place: Mat4::IDENTITY,
    };
    let roots = wool.film_roots(&vertices, &indices, &[]);
    let fibres = roots.iter().map(|root| {
        let skin = Skin::new(&vertices, root).unwrap();
        wool.combed(root.number, &skin, &still)
    });
    let fibres: Vec<_> = fibres.collect();
    for (kind, share, long, red) in [
        (Kind::Under, 0.28, 0.006, 0.775),
        (Kind::Stray, 0.04, 0.048, 1.0),
        (Kind::Loose, 0.02, 0.015, 1.0),
        (Kind::Locked, 0.66, 0.030, 1.0),
    ] {
        let own: Vec<_> = fibres.iter().filter(|fibre| fibre.kind == kind).collect();
        let part = count(own.len()) / count(fibres.len());
        assert!((part - share).abs() < 0.01, "{kind:?}: {part}");
        let mean = own.iter().map(|fibre| fibre.long).sum::<f32>() / count(own.len());
        assert!((mean / long - 1.0).abs() < 0.12, "{kind:?}: {mean} m");
        let tint = own.iter().map(|fibre| fibre.colour.x).sum::<f32>() / count(own.len());
        let tint = tint / (200.0 / 255.0);
        assert!((tint - red).abs() < 0.05, "{kind:?}: {tint} red");
    }
}

#[test]
fn the_fibres_of_a_lock_run_together_and_locks_differ() {
    let wool = Fibres {
        strays: 0.0,
        loose: 0.0,
        under: 0.0,
        ..Fibres::wool()
    };
    let (vertices, _) = sheet();
    let (roots, curves) = grown(&wool, &Around::default());
    let mut locks = std::collections::BTreeMap::<_, Vec<_>>::new();
    for (root, fibre) in roots.iter().zip(curves.points.chunks(CURVE_POINTS)) {
        let skin = Skin::new(&vertices, root).unwrap();
        let cell = super::nearest_lock(skin.at / wool.coat.wool, Vec3::Y);
        let cell = (cell.cell, cell.lean.x.to_bits());
        locks.entry(cell).or_default().push(fibre);
    }
    let full = locks.values().filter(|lock| lock.len() > 15);
    let mut middles = Vec::new();
    for lock in full {
        let spread = |slot: usize| {
            let mean = lock.iter().map(|fibre| place(fibre[slot])).sum::<Vec3>();
            let mean = mean / count(lock.len());
            let far = lock.iter().map(|fibre| place(fibre[slot]).distance(mean));
            far.sum::<f32>() / count(lock.len())
        };
        assert!(
            spread(7) < 0.8 * spread(0),
            "{} of {}",
            spread(7),
            spread(0)
        );
        middles.push(place(lock[0][14]) - place(lock[0][0]));
    }
    assert!(middles.len() > 200, "{} locks", middles.len());
    let mean = middles.iter().sum::<Vec3>() / count(middles.len());
    assert!(
        Vec2::new(mean.x, mean.z).length() < 0.005,
        "all one way: {mean}"
    );
}

#[test]
fn fibres_keep_clear_of_a_hard_part_and_a_short_nap_goes_up_to_it() {
    let (vertices, indices) = sheet();
    let at = Vec3::new(0.12, 0.022, 0.12);
    let bead = hard(at);
    let kinds = [fur(), Fibres::wool()];
    for (fibres, clear) in kinds.into_iter().flat_map(|own| [(own, 0.03), (own, 0.0)]) {
        let around = Around {
            hard: &bead,
            clear,
            ..Around::default()
        };
        let (roots, free) = grown(&fibres, &Around::default());
        let (_, curves) = grown(&fibres, &around);
        assert_eq!(curves.colours, free.colours, "no fibre is lost");
        let fibres_of = |of: &Curves| of.points.as_chunks::<CURVE_POINTS>().0.to_vec();
        let both = fibres_of(&curves).into_iter().zip(fibres_of(&free));
        let (mut near, mut whole) = (0, 0);
        for (root, (fibre, was)) in roots.iter().zip(both) {
            let root = Skin::new(&vertices, root).unwrap().at;
            let far = at.distance(root) - 0.02;
            let most = (far - clear).max(far * 0.25);
            let reach = |of: &[[f32; 4]; CURVE_POINTS]| {
                let far = of.iter().map(|p| root.distance(place(*p)) + p[3]);
                far.fold(0.0, f32::max)
            };
            let (reach, free) = (reach(&fibre), reach(&was));
            assert!((reach - most.min(free)).abs() < 2e-5, "{reach} of {most}");
            near += usize::from(far < clear);
            whole += usize::from(fibre == was);
        }
        assert!(whole > 50, "{whole} as before");
        assert!(near > 5 || clear <= 0.0, "{near} near");

        let mut roots = fibres.coat.roots(&vertices, &indices, &[]);
        let before = roots.clone();
        fibres.keep_clear(&vertices, &mut roots, &bead, clear);
        for (root, was) in roots.iter().zip(&before) {
            let skin = Skin::new(&vertices, root).unwrap();
            let far = at.distance(skin.at) - 0.02;
            assert!(
                root.length <= was.length && root.length >= 0.0,
                "{far} m off"
            );
            if far > clear + 2.0 * fibres.coat.length * 1.6 {
                assert!(root.length >= was.length, "{far} m off");
            }
        }
    }
}

#[test]
fn roots_inside_a_hard_part_leave_both_levels_with_the_same_fibres() {
    let (vertices, indices) = sheet();
    let bead = hard(Vec3::new(0.12, 0.0, 0.12));
    let fur = fur();
    let mut live = fur.coat.roots(&vertices, &indices, &[]);
    let film = fur.film_roots(&vertices, &indices, &[]);
    fur.keep_clear(&vertices, &mut live, &bead, 0.0);
    let around = Around {
        hard: &bead,
        ..Around::default()
    };
    let curves = fur.curves(&vertices, &film, &around);
    let whole = live.len();
    live.retain(|root| root.length > 0.0);
    assert!(live.len() < whole, "none of {whole} was inside");
    let alone = fur.curves(&vertices, &live, &Around::default());
    for (one, other) in alone.colours.iter().zip(&curves.colours) {
        assert_eq!(one, other);
    }
}

#[test]
fn nothing_grows_inside_a_hard_part() {
    let (vertices, indices) = sheet();
    let cube = Touchable::mesh(&vertices, &indices);
    let block = [cube
        .pose(Mat4::from_translation(Vec3::Y * 0.5), &[])
        .unwrap()];
    let around = Around {
        hard: &block,
        clear: 0.01,
        ..Around::default()
    };
    let (_, free) = grown(&fur(), &around);
    assert_eq!(
        free,
        grown(&fur(), &Around::default()).1,
        "half a metre off"
    );
    let bead = hard(Vec3::new(0.12, 0.0, 0.12));
    for clear in [0.01, 0.0] {
        let around = Around {
            hard: &bead,
            clear,
            ..around
        };
        for fibre in grown(&fur(), &around).1.points.chunks(CURVE_POINTS) {
            for point in fibre {
                let far = place(*point).distance(Vec3::new(0.12, 0.0, 0.12));
                assert!(far > 0.0199, "{far} m from its middle, {clear} clear");
            }
        }
    }
}

#[test]
fn a_root_keeps_the_closest_of_the_bounds_it_was_given() {
    let (vertices, indices) = sheet();
    let fur = fur();
    let beads = [0.10, 0.14].map(|x| hard(Vec3::new(x, 0.022, 0.12)));
    let both = beads.concat();
    let whole = fur.coat.roots(&vertices, &indices, &[]);
    let cut = |by: &[&[Posed]]| {
        let mut roots = whole.clone();
        for hard in by {
            fur.keep_clear(&vertices, &mut roots, hard, 0.0);
        }
        roots
    };
    let turns = cut(&[&beads[0], &beads[1]]);
    let mut bound = 0;
    for (once, turns) in cut(&[&both]).iter().zip(&turns) {
        let apart = (once.length - turns.length).abs();
        assert!(apart < 1e-4, "{once:?}, {turns:?}");
        if once.length > 0.0 && once.widest > 0.0 {
            bound += 1;
            assert!(turns.widest > 0.0, "{turns:?}");
            assert!(turns.widest <= once.widest + 1e-6, "{once:?}, {turns:?}");
        }
    }
    assert!(bound > 20, "{bound} roots with a bound");
}

fn tips_apart(fibres: &Fibres, across: f32, around: &Around) -> f32 {
    let (vertices, _) = sheet();
    let (roots, curves) = grown(fibres, around);
    let mut tufts = std::collections::BTreeMap::<_, Vec<Vec2>>::new();
    for (root, fibre) in roots.iter().zip(curves.points.chunks(CURVE_POINTS)) {
        let skin = Skin::new(&vertices, root).unwrap();
        let cell = super::nearest_lock(skin.at / across, Vec3::Y).cell;
        let [x, _, z, _] = fibre[14];
        tufts.entry(cell).or_default().push(Vec2::new(x, z));
    }
    let full = tufts.values().filter(|tips| tips.len() > 15);
    let apart = full.map(|tips| {
        let mean = tips.iter().sum::<Vec2>() / count(tips.len());
        tips.iter().map(|tip| tip.distance(mean)).sum::<f32>() / count(tips.len())
    });
    let apart: Vec<f32> = apart.collect();
    assert!(apart.len() > 20, "{} tufts", apart.len());
    apart.iter().sum::<f32>() / count(apart.len())
}

#[test]
fn a_films_locks_draw_together_in_the_wet_and_when_clumped() {
    let soaked = [Worn {
        radius: 9.0,
        wet: 1.0,
        ..Worn::default()
    }];
    let wet = Around {
        worn: &soaked,
        ..Around::default()
    };
    let locks = Fibres {
        strays: 0.0,
        loose: 0.0,
        under: 0.0,
        ..Fibres::wool()
    };
    let cell = locks.coat.wool;
    for lean in [0.0, locks.coat.lean] {
        let own = Fibres {
            coat: Coat { lean, ..locks.coat },
            ..locks
        };
        let wide = Fibres {
            tuft: 3.0 * cell,
            ..own
        };
        for (what, fibres, across, share) in [
            ("a lock", own, cell, 0.35),
            ("a tuft of locks", wide, 3.0 * cell, 0.85),
        ] {
            let clumped = Fibres {
                clump: 0.7,
                ..fibres
            };
            let dry = tips_apart(&fibres, across, &Around::default());
            let ends = [
                tips_apart(&fibres, across, &wet),
                tips_apart(&clumped, across, &Around::default()),
            ];
            for end in ends {
                assert!(end < share * dry, "{what}, {lean} lean: {end} of {dry}");
            }
        }
    }
}

#[test]
fn a_place_without_an_inverse_grows_whole_curves_in_any_wind() {
    let gale = Wind {
        speed: 30.0,
        ..Wind::default()
    };
    let flat = |x, y, z| Mat4::from_scale(Vec3::new(x, y, z));
    let turned = Mat4::from_rotation_z(0.7) * flat(1.0, 1e-30, 1.0);
    for fibres in [fur(), Fibres::wool()] {
        let limp = Fibres {
            stiff: 0.0,
            ..fibres
        };
        let (_, still) = grown(&limp, &Around::default());
        for place in [flat(1.0, 0.0, 1.0), flat(0.0, 0.0, 0.0), turned, Mat4::NAN] {
            for wind in [Wind::default(), gale] {
                let around = Around {
                    wind,
                    place,
                    ..Around::default()
                };
                let (_, curves) = grown(&limp, &around);
                assert_eq!(curves.colours.len(), still.colours.len(), "{place}");
                assert!(
                    curves
                        .points
                        .as_flattened()
                        .iter()
                        .all(|part| part.is_finite())
                );
                if wind.speed <= 0.0 {
                    assert_eq!(curves, still, "{place}");
                }
            }
        }
    }
}

#[test]
fn a_curve_with_a_broken_coordinate_is_left_out() {
    let root = Vec3::ZERO;
    let whole = [[0.0, 0.01, 0.0, 0.001]; CURVE_POINTS];
    let bead = hard(Vec3::Y * 0.025);
    for hard in [&[][..], &bead] {
        let around = Around {
            hard,
            ..Around::default()
        };
        assert!(super::curves::kept(&whole, root, &around).is_some());
        for (point, part) in (0..CURVE_POINTS).flat_map(|i| (0..4).map(move |j| (i, j))) {
            for bad in [f32::NAN, f32::INFINITY] {
                let mut broken = whole;
                broken[point][part] = bad;
                assert_eq!(super::curves::kept(&broken, root, &around), None);
            }
        }
    }
}

#[test]
fn curves_lie_under_weight_bend_down_the_wind_and_darken_in_the_wet() {
    let everywhere = |pressed, wet| {
        [Worn {
            radius: 9.0,
            pressed,
            wet,
            ..Worn::default()
        }]
    };
    let breeze = Wind {
        along: Vec2::X,
        speed: 8.0,
        gusts: 0.0,
    };
    for fibres in [fur(), Fibres::wool()] {
        let limp = Fibres {
            stiff: 0.0,
            ..fibres
        };
        let told = |worn: &[Worn], wind| {
            let around = Around {
                worn,
                wind,
                ..Around::default()
            };
            let (_, curves) = grown(&limp, &around);
            let many = f64::from(u32::try_from(curves.colours.len()).unwrap());
            let ends = curves.points.chunks(CURVE_POINTS);
            let ends = ends.map(|fibre| (place(fibre[14]) - place(fibre[0])).as_dvec3());
            let red = curves.colours.iter().map(|colour| f64::from(colour[0]));
            (ends.sum::<glam::DVec3>() / many, red.sum::<f64>() / many)
        };
        let calm = Wind::default();
        let (still, dry) = told(&[], calm);
        let (flat, _) = told(&everywhere(1.0, 0.0), calm);
        let (_, wet) = told(&everywhere(0.0, 1.0), calm);
        let (blown, _) = told(&[], breeze);
        assert!(flat.y < 0.25 * still.y, "{flat} of {still}");
        assert!((wet / dry - 0.55).abs() < 0.01, "{wet} of {dry}");
        assert!(blown.x - still.x > 0.004, "{blown} from {still}");
        assert_eq!(told(&[Worn::default()], calm), (still, dry), "no place");
    }
}

#[test]
fn a_pressed_fibre_rises_at_its_own_speed_in_steps_of_any_length() {
    let quick = Fibres {
        rises: 0.5,
        ..Fibres::default()
    };
    let slow = Fibres {
        rises: 8.0,
        ..Fibres::default()
    };
    assert!((quick.risen(0.8, 0.5) - 0.4).abs() < 1e-6);
    assert!((slow.risen(0.8, 8.0) - 0.4).abs() < 1e-6);
    let steps = (0..80).fold(0.8, |left, _| slow.risen(left, 0.1));
    assert!((steps - slow.risen(0.8, 8.0)).abs() < 1e-5, "{steps}");
    let still = |seconds| slow.risen(0.8, seconds);
    assert!((still(f32::NAN) - 0.8).abs() < 1e-6 && (still(-3.0) - 0.8).abs() < 1e-6);
    let at_once = Fibres {
        rises: 0.0,
        ..quick
    };
    assert!(at_once.risen(1.0, 0.01).abs() < 1e-9);
    assert!((at_once.risen(1.0, 0.0) - 1.0).abs() < 1e-9);
}

#[test]
fn broken_numbers_grow_no_broken_curve() {
    let bad = f32::NAN;
    let broken = Fibres {
        tuft: bad,
        clump: f32::INFINITY,
        strays: bad,
        pale: [bad; 3],
        tip: [f32::INFINITY; 3],
        thread: Some(bad),
        thick: bad,
        turn: f32::INFINITY,
        open: bad,
        stiff: bad,
        ..Fibres::wool()
    };
    let around = Around {
        worn: &[Worn {
            at: Vec3::NAN,
            radius: 1.0,
            pressed: 1.0,
            wet: bad,
        }],
        time: bad,
        clear: bad,
        ..Around::default()
    };
    let (_, curves) = grown(&broken, &around);
    assert_ne!(curves.colours.len(), 0);
    assert!(curves.points.iter().flatten().all(|part| part.is_finite()));
    assert!(curves.colours.iter().flatten().all(|part| part.is_finite()));
    let naked = Fibres::from(Coat {
        length: 0.0,
        ..Coat::default()
    });
    assert_eq!(grown(&naked, &around).1.points.len(), 0);
}

#[test]
fn only_what_a_live_coat_reads_dresses_it() {
    let plain = fur();
    let film = Fibres {
        thick: 0.002,
        finer: 3.0,
        bundle: 0.5,
        turn: 1.0,
        waves: 1.0,
        open: 2.0,
        rises: 9.0,
        ..plain
    };
    assert!(!plain.dressed() && !film.dressed());
    let with = |set: fn(&mut Fibres)| {
        let mut own = film;
        set(&mut own);
        own.dressed()
    };
    assert!(with(|own| own.clump = 0.1) && with(|own| own.mottle = 0.1));
    assert!(with(|own| own.strays = 0.1) && with(|own| own.loose = 0.1));
    assert!(with(|own| own.under = 0.1) && with(|own| own.tip = [1.1, 1.0, 1.0]));
    assert!(with(|own| own.stiff = 0.9) && with(|own| own.droop = 0.1));
    assert!(with(|own| own.thread = Some(0.0)));
}
