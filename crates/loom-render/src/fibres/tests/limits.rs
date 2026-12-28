use super::{SIDE, count, fur, grown, hard, place, sheet};
use crate::fibres::comb::Skin;
use crate::{
    Around, CURVE_POINTS, Coat, Curves, Fibres, MAX_CURVES, MAX_ROOTS, Posed, Root, Touchable,
    Wind, Worn,
};
use glam::{Mat4, Vec3};

fn on_the_sheet(share: [f32; 2]) -> Root {
    Root {
        corners: [0, 1, 2],
        share,
        colour: [255; 4],
        length: 1.0,
        widest: 0.0,
        number: 0,
    }
}

#[test]
fn a_fibre_keeps_clear_of_every_part_it_was_given_when_a_later_one_takes_roots_out() {
    let (vertices, indices) = sheet();
    let middles = [Vec3::new(0.12, 0.022, 0.12), Vec3::new(0.18, 0.0, 0.18)];
    let beads = middles.map(hard);
    let clear = 0.004;
    for fibres in [fur(), Fibres::wool()] {
        let fibres = Fibres {
            thick: 0.0,
            ..fibres
        };
        let whole = fibres.coat.roots(&vertices, &indices, &[]);
        let cut = |by: &[&[Posed]]| {
            let mut roots = whole.clone();
            for hard in by {
                fibres.keep_clear(&vertices, &mut roots, hard, clear);
                roots.retain(|root| root.length > 0.0);
            }
            roots
        };
        let once = cut(&[&beads.concat()]);
        let moved = once.iter().zip(0..).filter(|(root, at)| root.number > *at);
        assert!(moved.count() > 20, "few roots stand behind one taken out");
        for turns in [[&*beads[0], &beads[1]], [&*beads[1], &beads[0]]] {
            let turns = cut(&turns);
            assert_eq!(turns.len(), once.len());
            let curves = fibres.curves(&vertices, &turns, &Around::default());
            assert_eq!(curves.colours.len(), turns.len());
            let mut held = 0;
            for (root, fibre) in turns.iter().zip(curves.points.chunks(CURVE_POINTS)) {
                let at = Skin::new(&vertices, root).unwrap().at;
                let far = middles.map(|middle| at.distance(middle) - 0.02);
                let far = far[0].min(far[1]);
                let most = (far - clear).max(far * 0.25);
                if fibres.coat.wool <= 0.0 {
                    let reach = fibre.iter().map(|point| at.distance(place(*point)));
                    let reach = reach.fold(0.0, f32::max);
                    assert!(reach < most + 1e-5, "{reach} of {most}: {root:?}");
                    held += usize::from(reach > 0.7 * most);
                }
            }
            for (root, once) in turns.iter().zip(&once) {
                assert_eq!(root.number, once.number);
                assert!((root.length - once.length).abs() < 1e-4, "{root:?}");
            }
            assert!(held > 5 || fibres.coat.wool > 0.0, "{held} held back");
        }
    }
}

#[test]
fn an_upright_thread_pressed_right_at_its_root_lies_along_the_thread() {
    let (vertices, _) = sheet();
    let upright = Fibres {
        thread: Some(0.0),
        coat: Coat {
            lean: 0.0,
            curl: 0.0,
            ..fur().coat
        },
        ..fur()
    };
    let root = on_the_sheet([0.25, 0.25]);
    let at = Skin::new(&vertices, &root).unwrap().at;
    let tip = |pressed| {
        let worn = [Worn {
            at,
            radius: 0.1,
            pressed,
            wet: 0.0,
        }];
        let around = Around {
            worn: &worn,
            ..Around::default()
        };
        let curves = upright.curves(&vertices, &[root], &around);
        (place(curves.points[14]) - at).normalize()
    };
    assert!(tip(0.0).y > 0.999, "{}", tip(0.0));
    for pressed in [0.5, 1.0] {
        let tip = tip(pressed);
        assert!(tip.x > 0.4 && tip.z.abs() < 1e-3, "{pressed}: {tip}");
    }
}

#[test]
fn the_shortest_coat_anywhere_has_a_colour_of_plain_numbers() {
    let (mut vertices, _) = sheet();
    for off in [0.0, 1.0, -1.0, 1e30] {
        for (vertex, was) in vertices.iter_mut().zip(sheet().0) {
            vertex.at[0] = was.at[0] + off;
        }
        for (length, wool) in [(1e-40, 0.01), (1e-40, 0.0), (1e-45, 0.01), (0.03, 0.01)] {
            let fibres = Fibres::from(Coat {
                length,
                wool,
                ..Coat::default()
            });
            let root = on_the_sheet([0.0, 0.0]);
            let curves = fibres.curves(&vertices, &[root], &Around::default());
            assert_eq!(curves.colours.len(), 1, "{length} long, {off} off");
            let colour = curves.colours[0];
            let fair = colour.iter().all(|part| (0.2..=1.5).contains(part));
            assert!(fair, "{length} long, {off} off: {colour:?}");
        }
    }
}

#[test]
fn a_curve_with_a_broken_colour_is_left_out() {
    let points = [[0.0; 4]; CURVE_POINTS];
    let mut curves = Curves::default();
    for part in 0..3 {
        for bad in [f32::NAN, f32::INFINITY] {
            let mut colour = [0.5; 3];
            colour[part] = bad;
            curves.add(points, colour.into());
        }
    }
    assert_eq!(curves, Curves::default());
    curves.add(points, Vec3::splat(0.5));
    assert_eq!(curves.points.len(), CURVE_POINTS);
    assert_eq!(curves.colours, [[0.5; 3]]);
}

#[test]
fn roots_past_the_most_grow_no_curves_whoever_made_the_list() {
    let (vertices, _) = sheet();
    let whole = on_the_sheet([0.25, 0.25]);
    let off_the_mesh = Root {
        corners: [9; 3],
        ..whole
    };
    let bare = Root {
        length: 0.0,
        ..whole
    };
    let most = usize::try_from(MAX_CURVES).unwrap();
    let mut roots = vec![off_the_mesh; most - 2];
    roots.extend([whole, bare, whole, whole, whole]);
    let curves = fur().curves(&vertices, &roots, &Around::default());
    assert!((count(curves.colours.len()) - 2.0).abs() < 0.5);
    assert_eq!(curves.points.len(), 2 * CURVE_POINTS);
}

fn dug(to: Vec3, clear: f32) -> [usize; 2] {
    let (vertices, indices) = sheet();
    let ground = Touchable::ground(&vertices, &indices);
    let ground = [ground.pose(Mat4::from_translation(to), &[]).unwrap()];
    let fur = fur();
    let mut live = fur.coat.roots(&vertices, &indices, &[]);
    fur.keep_clear(&vertices, &mut live, &ground, clear);
    live.retain(|root| root.length > 0.0);
    let around = Around {
        hard: &ground,
        clear,
        ..Around::default()
    };
    let (_, film) = grown(&fur, &around);
    [live.len(), film.colours.len()]
}

#[test]
fn nothing_grows_in_solid_ground_however_deep() {
    for high in [0.001, 0.5, 1.0, 100.0] {
        for clear in [0.0, 0.01] {
            assert_eq!(dug(Vec3::Y * high, clear), [0, 0], "{high} m deep");
        }
    }
    let [live, film] = dug(Vec3::Y * -1.0, 0.0);
    assert!(live > 100 && film > 1_000, "{live}, {film} over the ground");
}

#[test]
fn a_fibre_beside_deep_ground_stops_at_its_side() {
    let (vertices, indices) = sheet();
    let ground = Touchable::ground(&vertices, &indices);
    let fibres = Fibres {
        thick: 0.0,
        ..fur()
    };
    let edge = 0.1;
    for high in [0.05, 1.0, 100.0] {
        let to = Mat4::from_translation(Vec3::new(edge, high, -0.1));
        let ground = [ground.pose(to, &[]).unwrap()];
        let around = Around {
            hard: &ground,
            ..Around::default()
        };
        let (mut live, free) = grown(&fibres, &Around::default());
        fibres.keep_clear(&vertices, &mut live, &ground, 0.0);
        live.retain(|root| root.length > 0.0);
        let kept = fibres.curves(&vertices, &live, &Around::default());
        let film = grown(&fibres, &around).1;
        let deepest = |curves: &Curves| {
            let within = |at: &Vec3| at.z < SIDE - 0.1;
            let points = curves.points.iter().map(|point| place(*point));
            let deep = points.filter(within).map(|at| at.x - edge);
            deep.fold(f32::NEG_INFINITY, f32::max)
        };
        assert!(deepest(&free) > 0.02, "none grows there");
        for curves in [&kept, &film] {
            let deep = deepest(curves);
            assert!(deep < 1e-6, "{deep} m in, under {high} m");
            assert!(deep > -1e-3, "none comes near the side");
        }
    }
}

#[test]
fn the_densest_coat_keeps_its_live_fibres_in_a_film() {
    let (vertices, indices) = sheet();
    for density in [f32::MAX, f32::MAX / 10.0, 1e30] {
        let dense = Fibres::from(Coat {
            density,
            ..Coat::default()
        });
        let live = dense.coat.roots(&vertices, &indices, &[]);
        let film = dense.film_roots(&vertices, &indices, &[]);
        assert_eq!(live.len(), usize::try_from(MAX_ROOTS).unwrap());
        assert_eq!(film.len(), usize::try_from(MAX_CURVES).unwrap());
        assert_eq!(film[..live.len()], live);
    }
}

#[test]
fn every_curve_starts_right_at_its_root() {
    let (vertices, _) = sheet();
    let bead = hard(Vec3::new(0.12, 0.022, 0.12));
    let soaked = [Worn {
        at: Vec3::new(0.1, 0.0, 0.1),
        radius: 0.1,
        pressed: 0.6,
        wet: 0.8,
    }];
    let mixed = Fibres {
        strays: 0.2,
        loose: 0.2,
        under: 0.2,
        clump: 0.5,
        droop: 0.5,
        stiff: 0.2,
        ..fur()
    };
    let breeze = Wind {
        speed: 6.0,
        ..Wind::default()
    };
    for fibres in [fur(), mixed, Fibres::wool()] {
        for around in [
            Around::default(),
            Around {
                worn: &soaked,
                wind: breeze,
                hard: &bead,
                clear: 0.01,
                ..Around::default()
            },
        ] {
            let (roots, curves) = grown(&fibres, &around);
            assert_eq!(curves.colours.len(), roots.len(), "each root has its curve");
            for (root, fibre) in roots.iter().zip(curves.points.chunks(CURVE_POINTS)) {
                let [first, second, third] = root.corners.map(|corner| {
                    let corner = usize::try_from(corner).unwrap();
                    Vec3::from_array(vertices[corner].at)
                });
                let [onto, over] = root.share;
                let at = first * (1.0 - onto - over) + second * onto + third * over;
                assert_eq!(place(fibre[0]), at, "{root:?}: {fibre:?}");
                let free = around.worn.is_empty() && fibres.coat.wool <= 0.0;
                assert!(!free || fibre[1][1] > at.y, "{root:?}: {fibre:?}");
            }
        }
    }
}

#[test]
fn a_film_never_has_fewer_fibres_than_the_live_coat() {
    let (vertices, indices) = sheet();
    let live = fur().coat.roots(&vertices, &indices, &[]);
    let film = |finer| {
        let own = Fibres { finer, ..fur() };
        own.film_roots(&vertices, &indices, &[])
    };
    for finer in [
        0.5,
        0.0,
        -3.0,
        1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        assert_eq!(film(finer), live, "{finer} for each live one");
    }
    let more = film(1.5);
    assert!(more.len() > live.len());
    assert_eq!(more[..live.len()], live);
}
