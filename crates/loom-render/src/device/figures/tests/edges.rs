use glam::{Mat4, Vec3};

use super::combed::{Fibre, drawn, opened};
use super::dressed::{kinds, ribbon};
use super::{ROWS, View, seen_from, vertex};
use crate::device::face::longest_stretch;
use crate::fibres::{RestSkin, Weathered};
use crate::wind::Air;
use crate::{
    Coat, Device, Fibres, Figure, Instance, MeshId, Root, Scene, Skin, Vertex, Water, Wind,
};

const FACE: [[f32; 3]; 3] = [[-0.01, 0.0, -0.01], [0.01, 0.0, -0.01], [0.0, 0.0, 0.015]];

fn spread(count: u32) -> Vec<Root> {
    let shares = [[0.2, 0.2], [0.6, 0.2], [0.2, 0.6], [0.4, 0.3]];
    let shares = shares.into_iter().cycle();
    let roots = (0..count).zip(shares).map(|(number, share)| Root {
        corners: [0, 1, 2],
        share,
        colour: [255; 4],
        length: 1.0,
        widest: 0.0,
        number,
    });
    roots.collect()
}

fn strays() -> Fibres {
    Fibres {
        strays: 1.0,
        ..Fibres::from(Coat {
            length: 0.1,
            ..Coat::default()
        })
    }
}

fn worn_by(
    device: &mut Device,
    fibres: &Fibres,
    mesh: MeshId,
    place: Mat4,
    palette: &[Mat4],
) -> Figure {
    Figure {
        mesh,
        material: device.water(&Water::default()),
        at: Instance::new(place, [1.0; 4]),
        palette: palette.to_vec(),
        coat: Some(device.fibres(fibres, &spread(512))),
    }
}

fn is_drawn(device: &Device, figure: &Figure, eye: &Scene) -> bool {
    let view = View::new(eye, ROWS);
    let plan = device.plan(figure, &view, &mut 0, &mut Vec::new());
    plan.unwrap().unwrap().growth.is_some()
}

fn shows(eye: &Scene, fibres: &[Fibre]) -> usize {
    let through = eye.eye.proj * eye.eye.view;
    let tips = fibres
        .iter()
        .map(|fibre| through * fibre.line[9].extend(1.0));
    tips.filter(|at| at.x.abs() < at.w && at.y.abs() < at.w)
        .count()
}

#[test]
fn a_coat_is_drawn_while_any_fibre_of_it_is_on_the_screen() {
    let Some(mut device) = opened() else { return };
    let vertices = FACE.map(vertex);
    let mesh = device.mesh(&vertices, &[0, 2, 1]);
    let kinds = kinds().into_iter().chain([("strays", strays())]);
    for (name, fibres) in kinds {
        for size in [1.0, 2.0] {
            let place = Mat4::from_scale(Vec3::splat(size));
            let figure = worn_by(&mut device, &fibres, mesh, place, &[]);
            let live = drawn(&device, figure.clone().into(), seen_from(0.5 * size));
            let (mut last, mut gone) = (0, 0);
            for turn in 0..80_u8 {
                for way in [Vec3::X, Vec3::Y, Vec3::NEG_X, Vec3::NEG_Y] {
                    let mut eye = seen_from(0.5 * size);
                    let turned = Mat4::from_axis_angle(way, f32::from(turn) * 0.02);
                    eye.eye.view = turned * eye.eye.view;
                    let shown = shows(&eye, &live);
                    if is_drawn(&device, &figure, &eye) {
                        last += usize::from(shown > 0);
                    } else {
                        assert_eq!(shown, 0, "{name}, {size} large, {turn} round {way}");
                        gone += 1;
                    }
                }
            }
            assert!(last > 50 && gone > 20, "{name}: {last} shown, {gone} not");
        }
    }
}

#[test]
fn no_fibre_gets_further_than_its_coat_is_thought_to_reach() {
    let Some(mut device) = opened() else { return };
    let vertices = FACE.map(vertex);
    let skins = [0, 1, 1].map(Skin::rigid);
    let mesh = device.skinned_mesh(&vertices, &skins, &[0, 2, 1]);
    let larger = Mat4::from_scale(Vec3::new(1.0, 3.0, 2.0));
    let apart = Mat4::from_translation(Vec3::new(0.2, 0.1, 0.3));
    let mut most = 0.0_f32;
    for (name, fibres) in kinds().into_iter().chain([("strays", strays())]) {
        for curl in [0.0, 0.5, 1.0] {
            for lean in [0.0, 0.6] {
                let coat = Coat {
                    curl,
                    lean,
                    ..fibres.coat
                };
                let fibres = Fibres { coat, ..fibres };
                for (place, palette) in [
                    (Mat4::IDENTITY, [Mat4::IDENTITY; 2]),
                    (larger, [Mat4::IDENTITY; 2]),
                    (Mat4::IDENTITY, [larger; 2]),
                    (Mat4::IDENTITY, [Mat4::IDENTITY, apart]),
                ] {
                    let figure = worn_by(&mut device, &fibres, mesh, place, &palette);
                    let bones = palette.map(longest_stretch);
                    let stretched = longest_stretch(place) * bones[0].max(bones[1]);
                    let furthest = fibres.sanitized().furthest() * stretched;
                    for fibre in drawn(&device, figure.into(), seen_from(0.5)) {
                        let share = fibre.reach / furthest;
                        assert!(share < 1.0, "{name}, {coat:?}, {place}: {share}");
                        most = most.max(share);
                    }
                }
            }
        }
    }
    assert!(most > 0.6, "{most}: far too wide a reach");
}

fn facing(normals: [[f32; 3]; 3]) -> Vec<Vertex> {
    let corners = [
        [-0.21, 0.03, -0.13],
        [0.19, 0.06, -0.09],
        [-0.07, 0.01, 0.18],
    ];
    let corners = corners.into_iter().zip(normals);
    let corners = corners.map(|(at, normal)| Vertex {
        normal,
        ..vertex(at)
    });
    corners.collect()
}

#[test]
fn a_film_and_both_kinds_of_live_mesh_read_a_normal_of_any_length_alike() {
    let Some(mut device) = opened() else { return };
    let up = [0.0, 1.0, 0.0];
    let turned = Mat4::from_rotation_y(1.1) * Mat4::from_rotation_z(0.4);
    let still = Weathered {
        worn: &[],
        air: Air::at(Wind::default(), 0.0),
        place: Mat4::IDENTITY,
    };
    for (what, normals) in [
        ("a long one", [[10.0, 1.0, 0.0], up, up]),
        ("three lengths", [[3.0, 4.0, 0.0], [0.0, 0.2, 0.1], up]),
        ("none", [[0.0; 3], [0.6, 0.8, 0.0], up]),
        ("one too short", [[1e-15, 0.0, 0.0], [0.6, 0.8, 0.0], up]),
        ("one too long", [[1e25, 0.0, 0.0], [0.6, 0.8, 0.0], up]),
    ] {
        let vertices = facing(normals);
        let rigid = device.mesh(&vertices, &[0, 2, 1]);
        let bent = device.skinned_mesh(&vertices, &[Skin::rigid(0); 3], &[0, 2, 1]);
        let straight = Fibres::from(Coat {
            length: 0.1,
            curl: 0.0,
            lean: 0.0,
            ..Coat::default()
        });
        for (name, fibres) in kinds().into_iter().chain([("straight", straight)]) {
            for (mesh, place) in [rigid, bent]
                .into_iter()
                .flat_map(|mesh| [(mesh, Mat4::IDENTITY), (mesh, turned)])
            {
                let figure = worn_by(&mut device, &fibres, mesh, place, &[]);
                let live = drawn(&device, figure.into(), seen_from(0.5));
                let tips = spread(512).into_iter().zip(&live).map(|(root, live)| {
                    let skin = RestSkin::new(&vertices, &root).unwrap();
                    let film = fibres.sanitized().combed(root.number, &skin, &still);
                    let own = place.transform_point3(ribbon(&film, &skin, &fibres, 1.0));
                    own.distance(live.line[9]) / film.long
                });
                let mut off: Vec<f32> = tips.collect();
                assert_eq!(off.len(), 512);
                off.sort_by(f32::total_cmp);
                let most = off[off.len() * 98 / 100];
                assert!(most < 0.05, "{what}, {name}: {most} of a length apart");
            }
        }
    }
}
