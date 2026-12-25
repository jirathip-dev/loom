use crate::stage::{self, device, once};
use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::recipe::{Binding, Surface, SurfacePass};
use loom_render::wgpu::{CompareFunction, TextureFormat};
use loom_render::{
    Ao, Attach, Device, Eye, Hemisphere, Light, Lit, Material, Module, Prepass, Rim, Scene, Shadow,
    Sky, Stylised, Target, TargetSpec, TextureId, Tone, Triplanar, Vec3,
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

struct TodaysLit {
    to: [Attach; 2],
    reads: [Target; 2],
    pass: SurfacePass,
}

impl Module for TodaysLit {
    fn record(&mut self, frame: &mut loom_render::Frame<'_>) {
        self.pass.record(frame, self.to, &self.reads);
    }
}

fn shoot(device: &mut Device, scene: &Scene, today: bool) -> Vec<u8> {
    let mut shadow = Shadow::new(device);
    let mut prepass = Prepass::new(device);
    let mut ao = Ao::new(device, prepass.depth, prepass.normal);
    let (mut lit, hdr): (Box<dyn Module>, Target) = if today {
        let hdr = device.target(TargetSpec::screen("hdr", TODAY.target));
        let lit = TodaysLit {
            to: [Attach::clear(hdr), Attach::keep(prepass.depth)],
            reads: [shadow.map, ao.occlusion],
            pass: SurfacePass::new(device, TODAY),
        };
        (Box::new(lit), hdr)
    } else {
        let lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion);
        let hdr = lit.hdr;
        (Box::new(lit), hdr)
    };
    let mut sky = Sky::new(device, hdr, prepass.depth);
    let output = device.output();
    let mut tone = Tone::new(device, hdr, output, None, None);
    let mut frame = device.frame(scene).unwrap().unwrap();
    shadow.record(&mut frame);
    prepass.record(&mut frame);
    ao.record(&mut frame);
    lit.record(&mut frame);
    sky.record(&mut frame);
    tone.record(&mut frame);
    frame.submit_ahead().unwrap();
    device.pixels().unwrap()
}

fn view() -> Eye {
    stage::eye(FROM, CENTRE, SIZE)
}

fn scene(device: &mut Device, fibre: TextureId, stylised: Stylised) -> Scene {
    let [ground, ball] = stage::meshes(device);
    let felt = device.material(&Material {
        colour: [0.6, 0.4, 0.3],
        sheen: [0.3; 3],
        roughness: 0.8,
        fuzz: 0.4,
        fibre,
        stylised,
    });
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
        shoot(&mut device, &scene, false)
    });
    Some(move |normal: Vec3| {
        let on_ball = CENTRE + normal.normalize();
        let at = |image: &[u8]| stage::sum(stage::pixel(image, SIZE, &view(), on_ball));
        (at(&off), at(&on))
    })
}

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
    let today = shoot(&mut device, &scene, true);
    let now = shoot(&mut device, &scene, false);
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
    let rim = Some(Rim {
        colour: [1.0; 3],
        strength: 1.0,
    });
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
