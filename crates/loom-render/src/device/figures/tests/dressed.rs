use glam::{Mat4, Vec2, Vec3};

use super::combed::{Fibre, drawn, opened};
use super::{seen_from, vertex};
use crate::device::handout::combed as combed_rows;
use crate::fibres::{Combed, RestSkin, Weathered};
use crate::wind::Air;
use crate::{Coat, Device, Fibres, Figure, Instance, Root, Touchable, Vertex, Water, Wind, Worn};

const SKIN: [[f32; 3]; 3] = [
    [-0.21, 0.03, -0.13],
    [0.19, 0.06, -0.09],
    [-0.07, 0.01, 0.18],
];
const BREEZE: Wind = Wind {
    along: Vec2::new(0.6, 0.8),
    speed: 6.0,
    gusts: 0.7,
};

fn skin() -> Vec<Vertex> {
    let normals = [[-0.2, 1.0, -0.1], [0.3, 1.0, 0.0], [0.0, 1.0, 0.3]];
    let corners = SKIN.iter().zip(normals).zip([0.1, 0.9, 0.4]);
    let corners = corners.map(|((at, normal), u)| Vertex {
        normal: Vec3::from(normal).normalize().to_array(),
        uv: [u, 0.0],
        colour: [200, 120, 60, 255],
        ..vertex(*at)
    });
    corners.collect()
}

fn roots(vertices: &[Vertex]) -> Vec<Root> {
    let coat = Coat {
        density: 6_000.0,
        ..Coat::default()
    };
    coat.roots(vertices, &[0, 2, 1], &[1.0, 0.7, 1.0])
}

pub fn kinds() -> [(&'static str, Fibres); 6] {
    let fur = Coat {
        length: 0.05,
        width: 0.004,
        ..Coat::default()
    };
    let mixed = Fibres {
        clump: 0.6,
        tuft: 0.04,
        mottle: 0.5,
        strays: 0.2,
        loose: 0.2,
        under: 0.2,
        pale: [0.5, 1.0, 1.5],
        droop: 0.7,
        stiff: 0.2,
        ..Fibres::from(fur)
    };
    let threaded = Fibres {
        thread: Some(0.6),
        stiff: 0.5,
        ..Fibres::from(fur)
    };
    let larger = Fibres::wool();
    let larger = Fibres {
        coat: Coat {
            length: 0.06,
            wool: 0.03,
            ..larger.coat
        },
        stiff: 0.6,
        ..larger
    };
    [
        ("fur", fur.into()),
        ("mixed", mixed),
        ("threaded", threaded),
        ("wool", larger),
        (
            "upright",
            Fibres {
                coat: Coat { lean: 0.0, ..fur },
                ..mixed
            },
        ),
        (
            "upright thread",
            Fibres {
                thread: Some(0.6),
                ..Fibres::from(Coat { lean: 0.0, ..fur })
            },
        ),
    ]
}

fn combed(
    device: &mut Device,
    fibres: &Fibres,
    place: Mat4,
    worn: &[Worn],
    wind: Wind,
) -> Vec<Fibre> {
    let roots = roots(&skin());
    let combed = combed_from(device, (fibres, &roots), 0.5, place, worn, wind);
    assert_eq!(combed.len(), roots.len());
    combed
}

fn combed_from(
    device: &mut Device,
    (fibres, roots): (&Fibres, &[Root]),
    metres: f32,
    place: Mat4,
    worn: &[Worn],
    wind: Wind,
) -> Vec<Fibre> {
    let vertices = skin();
    let figure = Figure {
        mesh: device.mesh(&vertices, &[0, 2, 1]),
        material: device.water(&Water::default()),
        at: Instance::new(place, [1.0; 4]),
        palette: Vec::new(),
        coat: Some(device.fibres(fibres, roots)),
    };
    let mut scene = seen_from(metres).with_time(3.0);
    scene.wind(wind);
    drawn(device, figure.worn(worn.iter().copied()), scene)
}

/// Where the live ribbon of `film`'s fibre has its middle, which starts a little under the skin.
pub fn ribbon(film: &Combed, skin: &RestSkin, fibres: &Fibres, t: f32) -> Vec3 {
    let sunk = if film.rest.coil > 0.0 { 0.0 } else { 0.08 };
    let under = skin.normal * (sunk * (1.0 - t) * film.rest.stands);
    skin.at + (film.spine(skin.normal, fibres.droop, t) - under) * film.long
}

fn places() -> Vec<Worn> {
    vec![
        Worn {
            at: Vec3::new(-0.1, 0.02, 0.0),
            radius: 0.12,
            pressed: 1.0,
            wet: 0.0,
        },
        Worn {
            at: Vec3::new(0.08, 0.03, 0.0),
            radius: 0.1,
            pressed: 0.3,
            wet: 0.9,
        },
    ]
}

#[test]
fn a_film_combs_each_fibre_as_the_live_coat_does() {
    let Some(mut device) = opened() else { return };
    let turned = Mat4::from_translation(Vec3::new(3.0, 0.0, -2.0))
        * Mat4::from_rotation_y(1.1)
        * Mat4::from_rotation_z(0.4);
    let vertices = skin();
    for (name, fibres) in kinds() {
        for (place, worn, wind) in [
            (Mat4::IDENTITY, vec![], Wind::default()),
            (Mat4::IDENTITY, places(), Wind::default()),
            (turned, places(), BREEZE),
        ] {
            let live = combed(&mut device, &fibres, place, &worn, wind);
            let around = Weathered {
                worn: &worn,
                air: Air::at(wind.sanitized(), 3.0),
                place,
            };
            let mut off = Vec::new();
            for (root, live) in roots(&vertices).iter().zip(&live) {
                let skin = RestSkin::new(&vertices, root).unwrap();
                let film = fibres.sanitized().combed(root.number, &skin, &around);
                let what = format!("{name}, {root:?}, {film:?}");
                assert!((live.long / film.long - 1.0).abs() < 0.01, "{what}");
                assert!((live.wide / film.half - 1.0).abs() < 0.01, "{what}");
                assert!(
                    live.colour.distance(film.colour) < 0.01,
                    "{what}: {}",
                    live.colour
                );
                let furthest = (0..10_u8).zip(live.line).map(|(i, drawn)| {
                    let own = ribbon(&film, &skin, &fibres, f32::from(i) / 9.0);
                    let own = place.transform_point3(own);
                    own.distance(drawn) / film.long
                });
                off.push(furthest.fold(0.0, f32::max));
            }
            assert!(off.len() > 100, "{} fibres", off.len());
            off.sort_by(f32::total_cmp);
            let most = off[off.len() * 98 / 100];
            assert!(most < 0.05, "{name}: {most} of a length apart, {off:?}");
        }
    }
}

#[test]
fn a_fibre_pressed_right_at_its_root_lies_the_same_way_live_and_in_a_film() {
    let Some(mut device) = opened() else { return };
    let vertices = skin();
    let root = roots(&vertices)[0];
    let pressed: Vec<(Root, Worn)> = (0..40)
        .zip([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].into_iter().cycle())
        .map(|(number, share)| {
            let root = Root {
                share,
                number,
                length: 1.0,
                ..root
            };
            let skin = RestSkin::new(&vertices, &root).unwrap();
            let worn = Worn {
                at: skin.at,
                radius: 0.05,
                pressed: 1.0,
                wet: 0.0,
            };
            (root, worn)
        })
        .collect();
    for (name, fibres) in kinds() {
        for (root, worn) in &pressed {
            let still = Mat4::IDENTITY;
            let calm = Wind::default();
            let live = combed_from(&mut device, (&fibres, &[*root]), 0.5, still, &[*worn], calm);
            let around = Weathered {
                worn: &[*worn],
                air: Air::at(calm, 3.0),
                place: still,
            };
            let skin = RestSkin::new(&vertices, root).unwrap();
            let film = fibres.sanitized().combed(root.number, &skin, &around);
            let own = ribbon(&film, &skin, &fibres, 1.0);
            let apart = own.distance(live[0].line[9]) / film.long;
            assert!(apart < 0.05, "{name}: {apart}, {root:?}, {film:?}");
        }
    }
}

#[test]
fn a_coat_alone_is_the_same_whichever_way_it_is_handed_in() {
    let Some(mut device) = opened() else { return };
    let still = |device: &mut Device, fibres: &Fibres, wind| {
        combed(device, fibres, Mat4::IDENTITY, &[], wind)
    };
    let fur = kinds()[0].1;
    let woolly = Coat {
        wool: 0.03,
        ..fur.coat
    };
    for coat in [fur.coat, woolly] {
        let plain = still(&mut device, &coat.into(), Wind::default());
        let windy = still(&mut device, &coat.into(), BREEZE);
        for (one, other) in plain.iter().zip(&windy) {
            assert_eq!(one.line, other.line, "no wind bends a coat alone");
        }
    }
}

#[test]
fn fibres_lie_under_weight_bend_down_the_wind_and_darken_in_the_wet() {
    let Some(mut device) = opened() else { return };
    let grass = Fibres {
        stiff: 0.2,
        droop: 1.0,
        ..Fibres::from(Coat {
            length: 0.1,
            curl: 0.1,
            lean: 0.1,
            ..Coat::default()
        })
    };
    let everywhere = |pressed, wet| Worn {
        radius: 9.0,
        pressed,
        wet,
        ..Worn::default()
    };
    let mut told = |worn: Worn, wind| {
        let got = combed(&mut device, &grass, Mat4::IDENTITY, &[worn], wind);
        let count = f32::from(u16::try_from(got.len()).unwrap());
        let tips = got.iter().map(|one| one.line[9] - one.line[0]);
        let shade: Vec3 = got.iter().map(|one| one.colour).sum();
        (tips.sum::<Vec3>() / count, shade.x / count)
    };
    let (still, dry) = told(everywhere(0.0, 0.0), Wind::default());
    let (flat, _) = told(everywhere(1.0, 0.0), Wind::default());
    let (half, _) = told(everywhere(0.5, 0.0), Wind::default());
    let (_, wet) = told(everywhere(0.0, 1.0), Wind::default());
    let (blown, _) = told(everywhere(0.0, 0.0), BREEZE);
    assert!(flat.y < 0.1 * still.y, "{flat} of {still}");
    assert!(half.y > flat.y && half.y < still.y, "{half}");
    assert!((wet / dry - 0.55).abs() < 0.02, "{wet} of {dry}");
    let along = Vec2::new((blown - still).x, (blown - still).z);
    let down = along.normalize().dot(BREEZE.along.normalize());
    assert!(along.length() > 0.02 && down > 0.95, "{along}, {down}");
}

#[test]
fn what_only_a_film_reads_leaves_the_live_ribbons_as_they_are() {
    let Some(mut device) = opened() else { return };
    let calm = Wind::default();
    let mut told = |fibres: &Fibres, worn: &[Worn]| {
        let combed = combed(&mut device, fibres, Mat4::IDENTITY, worn, calm);
        let each = combed.iter().map(|one| (one.line, one.wide, one.colour));
        each.collect::<Vec<_>>()
    };
    let elsewhere = Worn {
        at: Vec3::splat(9.0),
        radius: 0.1,
        pressed: 1.0,
        wet: 1.0,
    };
    let [(_, fur), _, _, (_, wool), ..] = kinds();
    for lean in [0.0, 0.6, 1.0] {
        for wool in [0.0, wool.coat.wool] {
            let plain = Fibres::from(Coat {
                lean,
                wool,
                ..fur.coat
            });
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
            let still = told(&plain, &[]);
            assert_eq!(told(&film, &[]), still, "{lean} lean, {wool} wool");
            for (one, other) in told(&plain, &[elsewhere]).iter().zip(&still) {
                let off = one.0.iter().zip(other.0).map(|(a, b)| a.distance(b));
                let off = off.fold(0.0, f32::max);
                assert!(off < 1e-3 * fur.coat.length + 1e-6, "{off} m, {lean} lean");
            }
        }
    }
}

#[test]
fn live_fibres_keep_clear_of_a_hard_part_to_their_edges_from_any_distance() {
    let Some(mut device) = opened() else { return };
    let (middle, radius) = (Vec3::new(-0.02, 0.04, -0.01), 0.03);
    let bead = Touchable::hull(&[middle], &[[0, 0, 0]], radius);
    let bead = [bead.pose(Mat4::IDENTITY, &[]).unwrap()];
    let vertices = skin();
    for ((name, fibres), clear) in kinds()
        .into_iter()
        .flat_map(|kind| [(kind, 0.02), (kind, 0.0)])
    {
        let mut roots = roots(&vertices);
        let whole = roots.len();
        fibres.keep_clear(&vertices, &mut roots, &bead, clear);
        roots.retain(|root| root.length > 0.0);
        assert!(roots.len() < whole, "{name}: nothing grows inside");
        let free: Vec<Root> = roots
            .iter()
            .map(|root| Root {
                widest: 0.0,
                ..*root
            })
            .collect();
        let (mut near, mut wider) = (0, 0);
        for metres in [0.5, 2.0, 4.0, 8.0] {
            for (worn, wind) in [
                (vec![], Wind::default()),
                (vec![], BREEZE),
                (places(), BREEZE),
            ] {
                let mut seen = |roots: &[Root]| {
                    let still = Mat4::IDENTITY;
                    combed_from(&mut device, (&fibres, roots), metres, still, &worn, wind)
                };
                let (live, free) = (seen(&roots), seen(&free));
                assert!(!live.is_empty(), "{name}: none from {metres} m");
                for ((root, fibre), free) in roots.iter().zip(&live).zip(&free) {
                    let skin = RestSkin::new(&vertices, root).unwrap();
                    let far = skin.at.distance(middle) - radius;
                    let most = (far - clear).max(far * 0.25) + 1e-4;
                    let reach = fibre.reach;
                    let what = format!("{name}, {clear} clear, from {metres} m, {worn:?}");
                    assert!(reach <= most, "{what}: {reach} of {most}");
                    near += usize::from(far < clear.max(0.01) && reach > 0.1 * far);
                    wider += usize::from(free.reach > most);
                }
            }
        }
        assert!(near > 5, "{name}: {near} fibres beside it");
        assert!(wider > 5, "{name}: {wider} would widen into it");
    }
}

fn triangles_facing(faces: &[Vec3]) -> (Vec<Vertex>, Vec<Root>) {
    let corners = [Vec3::ZERO, Vec3::X * 0.25, Vec3::Z * 0.25];
    let vertices = faces.iter().flat_map(|face| {
        corners.map(|corner| Vertex {
            normal: face.to_array(),
            colour: [255; 4],
            ..vertex(corner.to_array())
        })
    });
    let roots = (0..).take(faces.len()).map(|number| Root {
        corners: [0, 1, 2].map(|corner| 3 * number + corner),
        share: [0.0, 0.0],
        colour: [255; 4],
        length: 1.0,
        widest: 0.0,
        number,
    });
    (vertices.collect(), roots.collect())
}

fn all_ways(count: u16) -> Vec<Vec3> {
    let ways = (0..count).map(|i| {
        let high = 1.0 - 2.0 * (f32::from(i) + 0.5) / f32::from(count);
        let turn = f32::from(i) * 2.399_963;
        let flat = (1.0 - high * high).sqrt();
        Vec3::new(turn.cos() * flat, high, turn.sin() * flat)
    });
    ways.collect()
}

fn grown_on(
    device: &mut Device,
    fibres: &Fibres,
    vertices: &[Vertex],
    roots: &[Root],
) -> Vec<Fibre> {
    let indices: Vec<u32> = (0..).take(vertices.len()).collect();
    let figure = Figure {
        mesh: device.mesh(vertices, &indices),
        material: device.water(&Water::default()),
        at: Instance::new(Mat4::IDENTITY, [1.0; 4]),
        palette: Vec::new(),
        coat: Some(device.fibres(fibres, roots)),
    };
    drawn(device, figure.into(), seen_from(0.5))
}

#[test]
fn a_thin_straight_fibre_on_oblique_skin_stops_at_a_ball_right_ahead_of_it() {
    let Some(mut device) = opened() else { return };
    let (radius, faces) = (0.03, all_ways(400));
    let (vertices, roots) = triangles_facing(&faces);
    for lean in [0.0, 0.3, 0.6, 1.0] {
        let straight = Fibres::from(Coat {
            length: 0.15,
            width: 1e-5,
            curl: 0.0,
            lean,
            ..Coat::default()
        });
        let free = grown_on(&mut device, &straight, &vertices, &roots);
        assert_eq!(free.len(), roots.len());
        let middles: Vec<Vec3> = free
            .iter()
            .map(|fibre| fibre.line[9].normalize() * (0.06 + radius))
            .collect();
        let mut held = roots.clone();
        for (root, middle) in held.iter_mut().zip(&middles) {
            let ball = Touchable::hull(&[*middle], &[[0, 0, 0]], radius);
            let ball = [ball.pose(Mat4::IDENTITY, &[]).unwrap()];
            straight.keep_clear(&vertices, std::slice::from_mut(root), &ball, 0.0);
        }
        let live = grown_on(&mut device, &straight, &vertices, &held);
        let mut near = 0;
        for ((fibre, middle), face) in live.iter().zip(&middles).zip(&faces) {
            let far = fibre.line.map(|at| at.distance(*middle) - radius);
            let far = far.into_iter().fold(f32::INFINITY, f32::min);
            assert!(far > -2e-6, "{lean} lean on {face}: {} m deep", -far);
            near += usize::from(far < 1e-3);
        }
        assert!(near > 300, "{lean} lean: {near} of 400 reach their ball");
    }
}

#[test]
fn each_fibre_is_handed_out_where_its_ribbon_is_drawn_and_in_its_colours() {
    let Some(mut device) = opened() else { return };
    let turned = Mat4::from_rotation_y(1.1) * Mat4::from_rotation_z(0.4);
    let tip = [0.5, 1.0, 1.75];
    for (name, fibres) in kinds() {
        let vertices = skin();
        let figure = Figure {
            mesh: device.mesh(&vertices, &[0, 2, 1]),
            material: device.water(&Water::default()),
            at: Instance::new(turned, [1.0; 4]),
            palette: Vec::new(),
            coat: Some(device.fibres(&Fibres { tip, ..fibres }, &roots(&vertices))),
        };
        let blown = || {
            let mut scene = seen_from(0.5).with_time(3.0);
            scene.wind(BREEZE);
            scene
        };
        let dressed = figure.worn(places());
        let live = drawn(&device, dressed.clone(), blown());
        let mut scene = blown();
        scene.figure(dressed);
        let out = device.hand_out(&scene).unwrap();
        let rows = device.back(device.skinning.strands.as_ref()).unwrap();
        let rings = live[0].line.len();
        let corners = u32::try_from(rings * 2).unwrap();
        let coat = combed_rows(&rows[..live.len()], corners, out.coats[0].material);
        assert!(live.len() > 100, "{} fibres", live.len());
        assert_eq!(out.coats[0].colours, coat.colours, "{name}");
        let off = coat.tip.into_iter().zip(tip);
        let off = off.map(|(got, wanted)| (got - wanted).abs());
        assert!(off.fold(0.0, f32::max) < 0.005, "{name}: {:?}", coat.tip);
        assert_eq!(coat.normals.len(), coat.colours.len(), "{name}");
        for (normal, live) in coat.normals.iter().zip(&live) {
            assert!(Vec3::from_array(*normal).distance(live.normal) < 1e-5);
        }
        for ((line, colour), live) in coat.points.chunks(rings).zip(&coat.colours).zip(&live) {
            assert!(Vec3::from_array(*colour).distance(live.colour) < 1e-5);
            for (own, drawn) in line.iter().zip(live.line) {
                let off = Vec3::from_slice(own).distance(drawn) / live.long;
                assert!(off < 1e-3, "{name}: {off} of a length apart");
            }
        }
    }
}
