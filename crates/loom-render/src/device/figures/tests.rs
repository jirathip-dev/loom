use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Quat, Vec3, Vec4};
use std::f32::consts::FRAC_PI_2;

mod combed;
mod dressed;
mod edges;
mod locks;
mod touched;

use super::{Ball, Bend, Cast, FINE_PIXELS, Fur, Growth, Plan, View};
use crate::cases::Cases;
use crate::coat::thinned;
use crate::device::Device;
use crate::device::skinning::Skinning;
use crate::effects::tests::scene;
use crate::wind::Air;
use crate::{
    Coat, Eye, Figure, GpuError, Instance, MAX_SKINNED_VERTICES, MaterialId, MeshId, Root, Scene,
    Skin, Vertex, Water,
};

const ROWS: u32 = 400;

fn vertex(at: [f32; 3]) -> Vertex {
    Vertex {
        at,
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

fn long() -> Coat {
    Coat {
        length: 0.5,
        ..Coat::default()
    }
}

const CORNERS: [[f32; 3]; 4] = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const SIDES: [u32; 12] = [0, 2, 1, 0, 3, 2, 0, 1, 3, 1, 2, 3];

struct Stage {
    device: Device,
    rigid: MeshId,
    bent: MeshId,
    cloth: MaterialId,
}

fn stage() -> Stage {
    let mut device = Device::recording((600, ROWS)).unwrap();
    let vertices = CORNERS.map(vertex);
    let skins = [0, 0, 1, 1].map(Skin::rigid);
    Stage {
        rigid: device.mesh(&vertices, &SIDES),
        bent: device.skinned_mesh(&vertices, &skins, &SIDES),
        cloth: device.water(&Water::default()),
        device,
    }
}

fn roots(count: usize) -> Vec<Root> {
    let root = Root {
        corners: [1, 2, 3],
        share: [0.25, 0.25],
        colour: [255; 4],
        length: 1.0,
        widest: 0.0,
        number: 0,
    };
    vec![root; count]
}

fn seen_from(metres: f32) -> Scene {
    let eye = Eye {
        view: look_at_mat4(Vec3::Z * metres, Vec3::ZERO, Vec3::Y),
        proj: directx::perspective(0.8, 1.5, 0.1, 500.0),
    };
    Scene { eye, ..scene() }
}

impl Stage {
    fn figure(&self, mesh: MeshId, place: Mat4) -> Figure {
        Figure {
            mesh,
            material: self.cloth,
            at: Instance::new(place, [0.1, 0.2, 0.3, 0.4]),
            palette: Vec::new(),
            coat: None,
        }
    }

    fn cast(&self, scene: &Scene, placed: &mut Vec<Instance>) -> Result<Cast, GpuError> {
        let mut encoder = self
            .device
            .wgpu
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.device
            .cast(&mut Skinning::default(), scene, placed, &mut encoder)
    }

    fn plan<'a>(&'a self, figure: &'a Figure, scene: &Scene, bent: &mut u32) -> Option<Plan<'a>> {
        let view = View::new(scene, ROWS);
        self.device
            .plan(figure, &view, bent, &mut Vec::new())
            .unwrap()
    }
}

fn near(got: f32, want: f64, what: &str) {
    assert!(
        (f64::from(got) - want).abs() < 1e-5,
        "{what}: {got}, not {want}"
    );
}

fn pixel(ahead: f64) -> f64 {
    ahead * 2.0 * 0.4_f64.tan() / f64::from(ROWS)
}

#[test]
fn a_pixel_is_as_wide_as_its_distance_and_none_where_the_eye_does_not_look() {
    let mut cases = Cases::new(198);
    let (mut shown, mut hidden) = (0, 0);
    let view = View::new(&seen_from(0.0001), ROWS);
    for case in 0..4_000 {
        let mut any = |reach: f32| (f32::from(cases.below(2_001)) / 1_000.0 - 1.0) * reach;
        let centre = Vec3::new(any(30.0), any(20.0), any(30.0));
        let [radius, roam, long] = [any(2.0), any(3.0), any(1.0)].map(f32::abs);
        let ball = Ball {
            centre,
            radius,
            roam,
        };
        let [x, y, z] = centre.as_dvec3().to_array();
        let ahead = -z;
        let grown = f64::from(radius) + f64::from(long);
        let reach = 1.5 * long;
        let half_pixel = 0.45 * pixel(ahead.max(grown / 4.0));
        let past = f64::from(radius) + f64::from(reach) + f64::from(roam) + half_pixel;
        let half = 0.4_f64.tan();
        let past_side = |aside: f64, half: f64| {
            aside.abs() / half - ahead - past * (1.0 + 1.0 / (half * half)).sqrt()
        };
        let sides = [past_side(x, half * 1.5), past_side(y, half), -ahead - past];
        if sides.iter().any(|side| side.abs() < 1e-3) {
            continue;
        }
        let got = view.pixel_at(&ball, long, reach);
        if sides.iter().any(|side| *side > 0.0) {
            assert_eq!(got, None, "case {case}: {centre} {past}");
            hidden += 1;
        } else {
            let want = pixel(ahead.max(grown / 4.0));
            let got = f64::from(got.unwrap());
            assert!(
                (got - want).abs() < 1e-3 * want,
                "case {case}: {got}, not {want}"
            );
            shown += 1;
        }
    }
    assert!(shown > 500 && hidden > 500, "{shown} and {hidden}");
    let point = Ball {
        centre: Vec3::ZERO,
        radius: 0.0,
        roam: 1.0,
    };
    let least = f64::from(view.pixel_at(&point, 0.0, 0.0).unwrap());
    assert!((least - pixel(1e-4)).abs() < 1e-3 * least, "{least}");
    let blind = View {
        eye: view.eye,
        pixel: f32::INFINITY,
        air: view.air,
    };
    assert_eq!(blind.pixel_at(&point, 0.0, 0.0), None);
    let none = View {
        pixel: 0.0,
        ..blind
    };
    assert_eq!(none.pixel_at(&point, 0.0, 0.0), None);
}

#[test]
fn a_ball_that_touches_the_view_is_in_it_and_is_measured_in_the_eyes_own_scale() {
    let ball = |x: f32, radius| Ball {
        centre: Vec3::X * x,
        radius,
        roam: 1.0,
    };
    let flat = View {
        eye: Mat4::IDENTITY,
        pixel: 1.0,
        air: Air::new(&scene()),
    };
    let met = [-3.4, -3.5].map(|x| flat.pixel_at(&ball(x, 1.0), 0.0, 0.0));
    assert_eq!(met, [Some(1.0), None]);
    let twice = View {
        eye: Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::new(0.0, 0.0, 1.0, -2.0), Vec4::ZERO),
        ..flat
    };
    assert_eq!(twice.pixel_at(&ball(0.0, 4.0), 0.0, 0.0), Some(2.0));
}

fn uniformed(plan: &Plan, figure: &Figure, wide: f64, name: &str) {
    let growth = plan.growth.as_ref().unwrap();
    let bend = Bend {
        first: 9,
        bones: [3, 5],
        ..plan.skin.unwrap()
    };
    let uniform = growth.uniform(&figure.at, 5, Some(bend));
    assert_eq!(uniform.place, figure.at.place);
    assert_eq!(uniform.tint, [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(uniform.life, [0.1, 0.2, 0.3, 0.0]);
    assert_eq!(uniform.shape, [0.1, 0.01, 0.25, 0.5]);
    assert_eq!(uniform.counts, [growth.count, 5, 3, 9]);
    assert_eq!(uniform.skinned, 1);
    let rigid = growth.uniform(&figure.at, 5, None);
    assert_eq!((rigid.counts, rigid.skinned), ([growth.count, 5, 0, 0], 0));
    let placed = figure.at.place.x_axis.length();
    near(uniform.size, placed.into(), name);
    let wider = (1_000.0 / f64::from(growth.count)).sqrt().min(2.5);
    let [got, half, segments, spare] = uniform.level;
    near(got, wider, name);
    near(half * 10.0, wide * 4.5, name);
    assert_eq!((segments, spare), (growth.segments().into(), 0.0));
    let edge = Growth {
        long: FINE_PIXELS,
        pixel: 1.0,
        ..*growth
    };
    assert_eq!(edge.segments(), 2, "as many pixels as two hold");
}

#[test]
fn a_coat_grows_by_its_size_on_the_screen() {
    let mut stage = stage();
    let shape = Coat {
        length: 0.1,
        width: 0.02,
        curl: 0.25,
        lean: 0.5,
        ..Coat::default()
    };
    let coat = stage.device.coat(&shape, &roots(1_000));
    let ends = Vec3::ONE.as_dvec3();
    for (metres, scale, bone, fewer) in [
        (3.0_f32, 1.0_f32, 1.0_f32, false),
        (6.0, 1.0, 2.0, false),
        (12.0, 2.0, 1.0, true),
        (14.0, 1.0, 1.0, true),
        (20.0, 2.0, 0.5, true),
    ] {
        let turn = Quat::from_rotation_y(0.3);
        let mut place = Mat4::from_scale_rotation_translation(Vec3::splat(scale), turn, Vec3::ZERO);
        place.w_axis.y = 0.25;
        let bones = [Mat4::from_scale(Vec3::splat(bone)); 2];
        let mut figure = stage.figure(stage.bent, place);
        (figure.coat, figure.palette) = (Some(coat), bones.to_vec());
        (figure.at.wobble, figure.at.sway, figure.at.blink) = (0.1, 0.2, 0.3);
        let mut bent = 7;
        let scene = seen_from(metres);
        let plan = stage.plan(&figure, &scene, &mut bent).unwrap();
        let growth = plan.growth.as_ref().unwrap();
        assert_eq!(bent, 11);
        let size = f64::from(scale) * f64::from(bone);
        let centre = place.transform_point3(Vec3::splat(bone / 2.0));
        let wide = pixel(f64::from(metres) - f64::from(centre.z));
        let long = 0.1 * size;
        let name = format!("{metres} m, {scale} by {bone}");
        near(growth.long, long, &name);
        near(growth.pixel, wide, &name);
        let count = thinned(1_000, growth.long / growth.pixel);
        assert_eq!((growth.count, count < 1_000), (count, fewer), "{name}");
        let want = if long / wide > 10.0 { 4 } else { 2 };
        assert_eq!(growth.segments(), want, "{name}");
        let reach = f64::from(bone) * ends.length();
        near(plan.reach, reach, &name);
        uniformed(&plan, &figure, wide, &name);
    }
}

#[test]
fn a_woolly_fibre_has_the_segments_to_coil_when_it_is_close() {
    let mut stage = stage();
    let drawn = |stage: &mut Stage, wool, metres| {
        let coat = stage.device.coat(&Coat { wool, ..long() }, &roots(10));
        let figure = Figure {
            coat: Some(coat),
            ..stage.figure(stage.rigid, Mat4::IDENTITY)
        };
        let plan = stage.plan(&figure, &seen_from(metres), &mut 0).unwrap();
        let level = plan.growth.unwrap().uniform(&figure.at, 0, None).level;
        [level[2], level[3]]
    };
    assert_eq!(drawn(&mut stage, 0.0, 3.0), [4.0, 0.0]);
    assert_eq!(drawn(&mut stage, 0.5, 3.0), [9.0, 0.5]);
    assert_eq!(drawn(&mut stage, 99.0, 3.0), [9.0, 10.0]);
    assert_eq!(drawn(&mut stage, 0.5, 30.0), [2.0, 0.5], "far off");
}

#[test]
fn a_coat_grows_only_where_it_shows_on_a_mesh_that_has_its_corners() {
    let mut stage = stage();
    let shape = long();
    let coat = stage.device.coat(&shape, &roots(10));
    let bald = stage.device.coat(&shape, &[]);
    let past = Root {
        corners: [1, 2, 4],
        ..roots(1)[0]
    };
    let wrong = stage.device.coat(&shape, &[past]);
    let flat = Coat {
        length: 0.0,
        ..shape
    };
    let flat = stage.device.coat(&flat, &roots(10));
    let grown = |coat, z: f32, scale: f32| {
        let figure = Figure {
            coat: Some(coat),
            ..stage.figure(
                stage.rigid,
                Mat4::from_translation(Vec3::Z * z) * Mat4::from_scale(Vec3::splat(scale)),
            )
        };
        let scene = seen_from(2.0);
        let plan = stage.plan(&figure, &scene, &mut 0).unwrap();
        plan.growth.map(|growth| growth.count)
    };
    assert_eq!(grown(coat, 0.0, 1.0), Some(10));
    let bare = [bald, wrong, flat].map(|coat| grown(coat, 0.0, 1.0));
    assert_eq!(bare, [None; 3]);
    assert_eq!([20.0, -400.0].map(|z| grown(coat, z, 1.0)), [None; 2]);
    assert_ne!(
        grown(coat, 5.0, 10.0),
        None,
        "large, it reaches round the eye"
    );
    let place = Mat4::from_translation(Vec3::Z * 7.0) * Mat4::from_scale(Vec3::splat(3.0));
    let mut swayed = Figure {
        coat: Some(coat),
        ..stage.figure(stage.rigid, place)
    };
    for sway in [0.0, 1.0] {
        (swayed.at.wobble, swayed.at.sway) = (FRAC_PI_2, sway);
        let plan = stage.plan(&swayed, &seen_from(2.0), &mut 0).unwrap();
        assert_eq!(plan.growth.is_some(), sway > 0.0, "it sways round the eye");
    }
    let most = usize::try_from(crate::MAX_ROOTS).unwrap();
    let many = Fur::new(&stage.device.wgpu, &shape.into(), &roots(most + 1));
    assert_eq!((many.count, many.corners), (crate::MAX_ROOTS, 4));
}

#[test]
fn a_rigid_mesh_ignores_its_figures_palette() {
    let mut stage = stage();
    let coat = stage.device.coat(&long(), &roots(1_000));
    let scene = seen_from(3.0);
    let seen = |palette: &[Mat4]| {
        let figure = Figure {
            coat: Some(coat),
            palette: palette.to_vec(),
            ..stage.figure(stage.rigid, Mat4::IDENTITY)
        };
        let plan = stage.plan(&figure, &scene, &mut 0).unwrap();
        let growth = plan.growth.map(|own| (own.count, own.long, own.pixel));
        let bounds = stage.device.bounds(stage.rigid, palette);
        (plan.reach, growth.unwrap(), bounds.unwrap())
    };
    let still = seen(&[]);
    for bone in [
        Mat4::from_translation(Vec3::X * 100.0),
        Mat4::from_scale(Vec3::ZERO),
        Mat4::from_scale(Vec3::splat(50.0)),
    ] {
        assert_eq!(seen(&[bone; 3]), still, "under {bone}");
    }
}

#[test]
fn bones_the_mesh_does_not_use_leave_its_coat_alone() {
    let mut stage = stage();
    let coat = stage.device.coat(&long(), &roots(1_000));
    let skins = [0, 0, 5, 5].map(Skin::rigid);
    let gapped = stage
        .device
        .skinned_mesh(&CORNERS.map(vertex), &skins, &SIDES);
    let scene = seen_from(3.0);
    let grown = |mesh, palette: Vec<Mat4>| {
        let figure = Figure {
            coat: Some(coat),
            palette,
            ..stage.figure(mesh, Mat4::IDENTITY)
        };
        let growth = stage.plan(&figure, &scene, &mut 0).unwrap().growth;
        let growth = growth.unwrap();
        (growth.count, growth.long, growth.pixel)
    };
    let [first, second] = [0.5, 0.75].map(|scale| Mat4::from_scale(Vec3::splat(scale)));
    let still = grown(stage.bent, vec![first, second]);
    for scale in [0.0, 50.0] {
        let spare = Mat4::from_scale(Vec3::splat(scale));
        let after = vec![first, second, spare, spare, spare, spare];
        let between = vec![first, spare, spare, spare, spare, second, spare];
        assert_eq!(grown(stage.bent, after), still, "after, at {scale}");
        assert_eq!(grown(gapped, between), still, "between, at {scale}");
    }
}

#[test]
fn a_coat_on_a_mesh_too_large_to_bind_draws_only_the_body() {
    let mut stage = stage();
    let coat = stage.device.coat(&long(), &roots(10));
    let limit = stage.device.wgpu.limits().max_storage_buffer_binding_size;
    let most = usize::try_from(limit).unwrap() / size_of::<Vertex>();
    let mut vertices = CORNERS.map(vertex).to_vec();
    for (count, coats) in [(most, 1), (most + 1, 0)] {
        vertices.resize(count, vertex([0.0; 3]));
        let mesh = stage.device.mesh(&vertices, &SIDES);
        let mut scene = seen_from(3.0);
        scene.figure(Figure {
            coat: Some(coat),
            ..stage.figure(mesh, Mat4::IDENTITY)
        });
        let cast = stage.cast(&scene, &mut Vec::new()).unwrap();
        let drawn = (cast.draws.len(), cast.coats.len());
        assert_eq!(drawn, (1, coats), "{count} vertices");
    }
}

#[test]
fn a_figure_with_nothing_to_draw_or_no_room_is_left_out() {
    let mut stage = stage();
    let empty = stage.device.mesh(&CORNERS.map(vertex), &[]);
    let scene = seen_from(5.0);
    let planned = |mesh, bent: u32| {
        let mut next = bent;
        let figure = stage.figure(mesh, Mat4::IDENTITY);
        stage.plan(&figure, &scene, &mut next).map(|_| next)
    };
    assert_eq!(planned(empty, 0), None);
    let most = MAX_SKINNED_VERTICES;
    assert_eq!(planned(stage.bent, most - 4), Some(most));
    assert_eq!(
        [planned(stage.bent, most - 3), planned(stage.bent, most)],
        [None; 2]
    );
    assert_eq!(planned(stage.rigid, most), Some(most));
}

#[test]
fn the_figures_share_one_list_of_bent_vertices_bones_and_fibres() {
    let mut stage = stage();
    let coat = stage.device.coat(&long(), &roots(30));
    let mut scene = seen_from(3.0);
    let far = Mat4::from_translation(Vec3::Z * 50.0);
    for (mesh, coat, place) in [
        (stage.bent, Some(coat), Mat4::IDENTITY),
        (stage.rigid, Some(coat), Mat4::IDENTITY),
        (stage.bent, None, Mat4::IDENTITY),
        (stage.rigid, None, Mat4::IDENTITY),
        (stage.bent, Some(coat), far),
        (stage.rigid, Some(coat), Mat4::IDENTITY),
    ] {
        scene.figure(Figure {
            coat,
            ..stage.figure(mesh, place)
        });
    }
    let first = Instance::new(Mat4::IDENTITY, [9.0; 4]);
    let mut placed = vec![first; 3];
    let cast = stage.cast(&scene, &mut placed).unwrap();
    let ats: Vec<_> = scene
        .figures
        .iter()
        .map(|dressed| dressed.figure.at)
        .collect();
    assert_eq!(placed[3..], ats);
    let drawn = cast.draws.iter().map(|span| {
        assert_eq!(span.material, stage.cloth);
        (
            span.mesh,
            span.instances.clone(),
            span.bent.map(|bent| bent.start),
        )
    });
    let row = u64::try_from(size_of::<Vertex>()).unwrap() * 4;
    let want = [
        (stage.bent, 3..4, Some(0)),
        (stage.rigid, 4..5, None),
        (stage.bent, 5..6, Some(row)),
        (stage.rigid, 6..7, None),
        (stage.bent, 7..8, Some(2 * row)),
        (stage.rigid, 8..9, None),
    ];
    assert_eq!(drawn.collect::<Vec<_>>(), want);
    let coats: Vec<_> = cast.coats.iter().map(|coat| coat.fibres.clone()).collect();
    assert_eq!(coats, [0..30, 30..60, 60..90]);
    for coat in &cast.coats {
        assert_eq!((coat.corners, coat.triangles()), (10, 240));
        assert_eq!(coat.material, stage.cloth);
    }
    let log = cast.log.unwrap();
    assert_eq!((log.pass, log.colour, log.depth), ("figures", None, None));
    assert_eq!(log.draws, 6, "three skins and three combs");
    let mut still = seen_from(3.0);
    still.figure(stage.figure(stage.rigid, Mat4::IDENTITY));
    assert_eq!(stage.cast(&still, &mut Vec::new()).unwrap().log, None);
}
