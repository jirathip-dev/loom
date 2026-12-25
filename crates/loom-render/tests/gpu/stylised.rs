use crate::stage::{self, device, once};
use glam::Quat;
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::recipe::{Binding, LIT_PLAIN, PLACE, STYLE, Surface, SurfacePass, read_texture};
use loom_render::wgpu::{CompareFunction, Texture, TextureFormat};
use loom_render::{
    Ao, Attach, Device, Eye, Hemisphere, Instance, Light, Lit, Mat4, Material, MaterialId, Module,
    Prepass, Rim, Scene, Shadow, Sky, Stylised, Target, TargetSpec, TextureId, Tone, Triplanar,
    Vec3,
};

const SIZE: (u32, u32) = (640, 360);
const CENTRE: Vec3 = Vec3::new(0.0, 1.0, 0.0);
const FROM: Vec3 = Vec3::new(0.0, 1.0, 6.0);

const TODAY: Surface = Surface {
    label: "today's lit",
    target: TextureFormat::Rgba16Float,
    depth: CompareFunction::LessEqual,
    reads: Some(&[Binding::DepthLayers, Binding::Compare, Binding::Texels]),
    effects: false,
    solid: &[include_str!("today/lit.wgsl")],
    coat: &[],
};

struct OtherLit {
    to: [Attach; 2],
    reads: [Target; 2],
    pass: SurfacePass,
}

impl Module for OtherLit {
    fn record(&mut self, frame: &mut loom_render::Frame<'_>) {
        self.pass.record(frame, self.to, &self.reads);
    }
}

struct Booth {
    passes: [Box<dyn Module>; 6],
    hdr: Target,
}

impl Booth {
    fn new(device: &mut Device, other: Option<Surface>) -> Self {
        let shadow = Shadow::new(device);
        let prepass = Prepass::new(device);
        let ao = Ao::new(device, prepass.depth, prepass.normal);
        let (lit, hdr): (Box<dyn Module>, Target) = if let Some(surface) = other {
            let hdr = device.target(TargetSpec::screen("hdr", surface.target));
            let lit = OtherLit {
                to: [Attach::clear(hdr), Attach::keep(prepass.depth)],
                reads: [shadow.map, ao.occlusion],
                pass: SurfacePass::new(device, surface),
            };
            (Box::new(lit), hdr)
        } else {
            let lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion);
            let hdr = lit.hdr;
            (Box::new(lit), hdr)
        };
        let sky = Box::new(Sky::new(device, hdr, prepass.depth));
        let output = device.output();
        let tone = Box::new(Tone::new(device, hdr, output, None, None));
        let [shadow, prepass, ao]: [Box<dyn Module>; 3] =
            [Box::new(shadow), Box::new(prepass), Box::new(ao)];
        let passes = [shadow, prepass, ao, lit, sky, tone];
        Self { passes, hdr }
    }

    fn shoot(&mut self, device: &mut Device, scene: &Scene) -> Texture {
        let mut frame = device.frame(scene).unwrap().unwrap();
        for pass in &mut self.passes {
            pass.record(&mut frame);
        }
        let hdr = frame.view(self.hdr).texture().clone();
        frame.submit_ahead().unwrap();
        hdr
    }
}

fn shoot(device: &mut Device, scene: &Scene, other: Option<Surface>) -> Vec<u8> {
    Booth::new(device, other).shoot(device, scene);
    device.pixels().unwrap()
}

fn view() -> Eye {
    stage::eye(FROM, CENTRE, SIZE)
}

fn cloth(device: &mut Device, fibre: TextureId, stylised: Stylised) -> MaterialId {
    device.material(&Material {
        colour: [0.6, 0.4, 0.3],
        sheen: [0.3; 3],
        roughness: 0.8,
        fuzz: 0.4,
        fibre,
        stylised,
    })
}

fn scene(device: &mut Device, fibre: TextureId, stylised: Stylised) -> Scene {
    let [ground, ball] = stage::meshes(device);
    let felt = cloth(device, fibre, stylised);
    let floor = stage::felt(device, [0.4, 0.4, 0.35], 0.0, 0.5);
    let light = Light {
        towards: Vec3::new(-1.0, 1.0, 0.3),
        colour: [3.0; 3],
    };
    let mut scene = Scene::new(view(), light, [0.4, 0.6, 0.9], [0.3; 3]);
    scene.draw(ball, felt, &once(CENTRE));
    scene.draw(ground, floor, &once(Vec3::ZERO));
    scene
}

fn flat(device: &mut Device) -> TextureId {
    device.texture(&[128, 128, 255, 255], (1, 1))
}

fn turned_on(stylised: Stylised) -> Option<impl Fn(Vec3) -> (u32, u32)> {
    let mut device = stage::device(SIZE)?;
    let fibre = flat(&mut device);
    let [off, on] = [Stylised::default(), stylised].map(|stylised| {
        let scene = scene(&mut device, fibre, stylised);
        shoot(&mut device, &scene, None)
    });
    Some(move |normal: Vec3| {
        let on_ball = CENTRE + normal.normalize();
        let at = |image: &[u8]| stage::sum(stage::pixel(image, SIZE, &view(), on_ball));
        (at(&off), at(&on))
    })
}

const RIM: Rim = Rim {
    colour: [1.0; 3],
    strength: 1.0,
};
const SHADE: Vec3 = Vec3::new(0.7, -0.1, 0.7);
const SUNNY: Vec3 = Vec3::new(-0.6, 0.3, 0.75);
const FACING: Vec3 = Vec3::new(0.0, 0.0, 1.0);
const LOW: Vec3 = Vec3::new(0.3, -0.6, 0.75);

#[test]
fn every_term_off_draws_todays_picture() {
    let Some(mut device) = device(SIZE) else {
        return;
    };
    let map = fibre_map(Seed(21), 64);
    let fibre = device.texture(&map.rgba, map.size);
    let scene = scene(&mut device, fibre, Stylised::default());
    let today = shoot(&mut device, &scene, Some(TODAY));
    let now = shoot(&mut device, &scene, None);
    assert_eq!(today.len(), now.len());
    let differ = today.iter().zip(&now).filter(|(a, b)| a != b).count();
    assert!(
        differ * 2000 < today.len(),
        "{differ} of {} bytes differ from today's lit pass",
        today.len()
    );
}

#[test]
fn wrap_alone_lights_the_shade_side() {
    let wrap = Some(0.5);
    let Some(at) = turned_on(Stylised {
        wrap,
        ..Stylised::default()
    }) else {
        return;
    };
    let (off, on) = at(SHADE);
    assert!(on > off + 20, "{on} {off}");
}

#[test]
fn the_hemisphere_alone_darkens_what_looks_down_and_not_what_looks_up() {
    let hemisphere = Some(Hemisphere {
        warm: [1.0; 3],
        cool: [0.0; 3],
    });
    let Some(at) = turned_on(Stylised {
        hemisphere,
        ..Stylised::default()
    }) else {
        return;
    };
    let ((off, on), (off_up, on_up)) = (at(LOW), at(Vec3::new(0.0, 1.0, 0.2)));
    assert!(on + 10 < off, "{on} {off}");
    assert!(on_up.abs_diff(off_up) <= 6, "{on_up} {off_up}");
}

#[test]
fn the_rim_alone_brightens_the_edge_and_not_the_middle() {
    let rim = Some(RIM);
    let Some(at) = turned_on(Stylised {
        rim,
        ..Stylised::default()
    }) else {
        return;
    };
    let ((off, on), (off_mid, on_mid)) = (at(Vec3::new(0.9, 0.0, 0.44)), at(FACING));
    assert!(on > off + 20, "{on} {off}");
    assert!(on_mid.abs_diff(off_mid) <= 3, "{on_mid} {off_mid}");
}

#[test]
fn triplanar_alone_shades_with_the_fuzzed_fibre() {
    let triplanar = Some(Triplanar { tiles: 9.0 });
    let Some(at) = turned_on(Stylised {
        triplanar,
        ..Stylised::default()
    }) else {
        return;
    };
    for (off, on) in [SUNNY, SHADE].map(at) {
        assert!(on > off && on < off * 11 / 10, "{on} {off}");
    }
}

type Sun = (&'static str, fn(Vec3) -> Vec3);

fn checked() -> Surface {
    let entry = "@fragment\nfn fs_main(o: Out) -> @location(0) vec4<f32>";
    let lit = include_str!("../../src/shaders/lit.wgsl");
    assert!(lit.contains(entry));
    let lit = [PLACE, STYLE, LIT_PLAIN, lit]
        .join("\n")
        .replace(entry, "fn drawn(o: Out) -> vec4<f32>")
        .replace("pow(", "checked_pow(")
        .replace("checked_pow(abs(", "pow(abs(")
        .replace("normalize(", "checked_normalize(");
    Surface {
        label: "checked lit",
        solid: vec![&*lit.leak(), include_str!("today/checked.wgsl")].leak(),
        ..TODAY
    }
}

#[test]
fn a_wall_square_to_the_camera_is_finite_wherever_the_sun_is() {
    let Some(mut device) = device((49, 49)) else {
        return;
    };
    let [wall, _] = stage::meshes(&mut device);
    let fibre = flat(&mut device);
    let mut booths = [None, Some(checked())].map(|other| Booth::new(&mut device, other));
    let suns: [Sun; 4] = [
        ("aside", |along| along + along.any_orthonormal_vector()),
        ("behind", |along| along),
        ("ahead", |along| -along),
        ("nowhere", |_| Vec3::ZERO),
    ];
    let mut broken = Vec::new();
    for (wrap, rim) in [(None, None), (Some(0.5), None), (None, Some(RIM))] {
        let term = Stylised {
            wrap,
            rim,
            ..Stylised::default()
        };
        let felt = cloth(&mut device, fibre, term);
        for ((sun, towards), i) in suns
            .iter()
            .flat_map(|sun| (0..24_u16).map(move |i| (sun, i)))
        {
            let (sin, cos) = (f32::from(i) * 2.4).sin_cos();
            let along = Vec3::new(cos, f32::from(i) / 12.0, sin).normalize();
            let eye = Eye {
                view: look_at_mat4(along * 4.0, Vec3::ZERO, along.any_orthonormal_vector()),
                proj: directx::perspective(0.001, 1.0, 0.1, 100.0),
            };
            let light = Light {
                towards: towards(along),
                colour: [3.0; 3],
            };
            let mut scene = Scene::new(eye, light, [0.4, 0.6, 0.9], [0.3; 3]);
            let square = Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, along));
            scene.draw(wall, felt, &[Instance::new(square, [1.0; 4])]);
            let bad = booths.each_mut().map(|booth| {
                let hdr = booth.shoot(&mut device, &scene);
                let bytes = read_texture(device.wgpu(), device.queue(), &hdr).unwrap();
                let texels: Vec<[u16; 4]> = bytemuck::pod_collect_to_vec(&bytes);
                let good =
                    |t: &&[u16; 4]| t[3] == 0x3c00 && t.iter().all(|half| half & 0x7c00 < 0x7c00);
                texels.len() - texels.iter().filter(good).count()
            });
            if bad != [0; 2] {
                broken.push((*sun, wrap, rim.is_some(), i, bad));
            }
        }
    }
    assert!(
        broken.is_empty(),
        "sun, wrap, rim, camera, [drawn, checked]: {broken:?}"
    );
}
