use super::{AIR, Set, expose, puff, set, under, unlit};
use crate::modules::{SIZE, ran};
use crate::stage;
use loom_render::{
    Blend, DepthOfField, Gpu, Hemisphere, Instance, Look, Mat4, PbrSurface, Scene, SmoothEdges,
    SunShafts, Vec3,
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_8};

const GAINS: [f32; 7] = [0.02, 0.25, 1.0, 2.0, 4.0, 8.0, 32.0];
const STEPS: [f32; 5] = [0.0, 0.37, 0.5, 1.0, 1.3];

fn blends() -> [(&'static str, Look, u8); 3] {
    let edges = Some(SmoothEdges::default());
    let focus = Some(DepthOfField {
        distance: 1.0,
        range: 1.0,
        blur: 0.03,
    });
    let look = |edges, focus| stage::look(|look| (look.edges, look.focus) = (edges, focus));
    [
        ("smooth edges", look(edges, None), 24),
        ("depth of field", look(None, focus), 1),
        ("both", look(edges, focus), 24),
    ]
}

fn cliff(set: &mut Set, scene: &mut Scene, glow: f32) {
    let texture = set.gpu.texture(&[128, 128, 255, 255], (1, 1));
    let surface = set.gpu.surface(&PbrSurface {
        colour: [0.0; 3],
        roughness: 1.0,
        metallic: 0.0,
        emissive: [glow; 3],
        texture,
        world_tiles: 0.0,
        bump: 0.0,
        hemisphere: None::<Hemisphere>,
    });
    let place = Mat4::from_translation(Vec3::Z * -10.0)
        * Mat4::from_rotation_z(0.1)
        * Mat4::from_translation(Vec3::X * -30.0)
        * Mat4::from_rotation_x(FRAC_PI_2)
        * Mat4::from_scale(Vec3::splat(3.0));
    scene.draw(set.floor, surface, &[Instance::new(place, [1.0; 4])]);
}

fn green(gpu: &mut Gpu, scene: &Scene) -> Vec<u8> {
    gpu.render_ahead(scene).unwrap();
    let image = gpu.pixels().unwrap();
    image.iter().skip(1).step_by(4).copied().collect()
}

fn ends(green: &[u8]) -> [u8; 2] {
    let width = usize::try_from(SIZE.0).unwrap();
    let row = &green[green.len() / 2..][..width];
    [row[2], row[width - 3]]
}

fn beside(across: f32, sky: f32) -> Scene {
    let from = Vec3::new(across, 0.0, 6.0);
    let sun = stage::light(Vec3::Y, [0.0; 3]);
    let eye = stage::eye(from, from - Vec3::Z, SIZE);
    Scene::new(eye, sun, [sky; 3], [0.0; 3])
}

fn a_silhouette_stays_between_its_sides(surface: f32, sky: f32) {
    let Some(mut set) = set() else { return };
    let mut plain = beside(0.0, sky);
    cliff(&mut set, &mut plain, surface);
    let sides = GAINS.map(|gain| {
        expose(&mut set.gpu, gain);
        let [a, b] = ends(&green(&mut set.gpu, &plain));
        [a.min(b), a.max(b)]
    });
    let pixel = 32.0 * FRAC_PI_8.tan() / 180.0;
    for ((what, look, frames), step) in blends().into_iter().flat_map(|b| STEPS.map(|s| (b, s))) {
        let mut across = 0.0;
        let mut next = |gain| {
            let mut scene = beside(across, sky);
            across += step * pixel;
            cliff(&mut set, &mut scene, surface);
            scene.look(look);
            expose(&mut set.gpu, gain);
            green(&mut set.gpu, &scene)
        };
        (0..frames).for_each(|_| drop(next(1.0)));
        for (gain, [low, high]) in GAINS.into_iter().zip(sides) {
            let image = next(gain);
            let (least, most) = (image.iter().min().unwrap(), image.iter().max().unwrap());
            assert!(
                *least + 1 >= low && *most <= high.saturating_add(1),
                "{what}, {surface} before {sky}, gain {gain}, {step} pixels a frame: {least} to {most}, sides {low} and {high}"
            );
        }
    }
}

#[test]
fn a_dim_silhouette_is_never_brighter_or_darker_than_both_its_sides() {
    a_silhouette_stays_between_its_sides(0.05, 0.5);
}

#[test]
fn a_backlit_silhouette_is_never_brighter_or_darker_than_both_its_sides() {
    a_silhouette_stays_between_its_sides(0.05, 5.0);
}

#[test]
fn a_black_silhouette_is_never_brighter_or_darker_than_both_its_sides() {
    a_silhouette_stays_between_its_sides(0.005, 0.3);
}

#[test]
fn a_grey_silhouette_is_never_brighter_or_darker_than_both_its_sides() {
    a_silhouette_stays_between_its_sides(0.2, 0.4);
}

#[test]
fn a_glowing_silhouette_is_never_brighter_or_darker_than_both_its_sides() {
    a_silhouette_stays_between_its_sides(3.0, 0.1);
}

#[test]
fn a_bright_silhouette_glows_over_the_sky_as_it_does_unblended() {
    let Some(mut set) = set() else { return };
    for (gain, most_edge, most_rise) in [(1.0, 255, 3), (0.004, 169, 255)] {
        let mut scene = unlit(0.02, &[]);
        cliff(&mut set, &mut scene, 6.0);
        expose(&mut set.gpu, gain);
        let dark = ends(&green(&mut set.gpu, &scene))[1];
        set.gpu.modules.bloom.intensity = 0.2;
        let width = usize::try_from(SIZE.0).unwrap();
        let mut row = |look, frames| {
            scene.look(look);
            for _ in 1..frames {
                set.gpu.render_ahead(&scene).unwrap();
            }
            let image = green(&mut set.gpu, &scene);
            image[image.len() / 2..][..width].to_vec()
        };
        let plain = row(Look::default(), 1);
        let near = width / 2 + 20;
        assert!(plain[near] > dark + 40, "no glow: {plain:?}");
        for (what, look, frames) in blends() {
            let got = row(look, frames);
            let apart = got[near].abs_diff(plain[near]);
            assert!(apart <= 8, "{what}: {got:?} for {plain:?}");
            let edge = got[width / 2 - 5];
            let rise = got.windows(4).map(|w| w[3].saturating_sub(w[0])).max();
            assert!(
                edge <= most_edge && rise <= Some(most_rise),
                "{what}: edge {edge}, rises by {rise:?} in {got:?}"
            );
        }
    }
}

fn shafts_cross_a_blended_skyline_unbroken(gain: f32) {
    let Some(mut set) = set() else { return };
    for (what, mut look, frames) in blends() {
        look.shafts = Some(AIR);
        let mut scene = under(9.0, 0.0, &[]);
        cliff(&mut set, &mut scene, 0.0);
        scene.look(look);
        expose(&mut set.gpu, gain);
        for _ in 1..frames {
            set.gpu.render_ahead(&scene).unwrap();
        }
        let image = green(&mut set.gpu, &scene);
        let mut open = under(9.0, 0.0, &[]);
        open.look(look);
        for _ in 1..frames {
            set.gpu.render_ahead(&open).unwrap();
        }
        let sky = green(&mut set.gpu, &open);
        assert!(
            sky.iter().all(|lit| *lit > 20),
            "{what} shows at gain {gain}"
        );
        let apart = image.iter().zip(&sky).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(apart <= Some(3), "{what}, gain {gain}: {apart:?} apart");
    }
}

#[test]
fn faint_shafts_cross_a_blended_skyline_unbroken() {
    shafts_cross_a_blended_skyline_unbroken(0.25);
}

#[test]
fn plain_shafts_cross_a_blended_skyline_unbroken() {
    shafts_cross_a_blended_skyline_unbroken(1.0);
}

#[test]
fn bright_shafts_cross_a_blended_skyline_unbroken() {
    shafts_cross_a_blended_skyline_unbroken(8.0);
}

#[test]
fn shafts_that_stop_leave_no_light_behind() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let glow = [puff(Vec3::ZERO, [1.0; 4], Blend::Additive)];
    let mut scene = under(1.0, 0.0, &glow);
    let light = gpu.modules.transparent.light;
    let mut wrote = |shafts: Option<SunShafts>, glows: bool| {
        if !glows {
            scene = under(1.0, 0.0, &[]);
        }
        scene.look(Look {
            shafts,
            ..Look::default()
        });
        gpu.render_ahead(&scene).unwrap();
        let passes = ran(&gpu.device).len();
        let frame = gpu.device.frame(&scene).unwrap().unwrap();
        (passes, frame.wrote(light), frame.last_wrote(light))
    };
    let (all, ..) = wrote(Some(AIR), true);
    let (glowing, now, last) = wrote(None, true);
    assert_eq!((now, last, all), (false, true, glowing + 2));
    assert_eq!(wrote(Some(AIR), false), (all - 1, false, true));
    assert_eq!(wrote(None, false), (glowing - 1, false, false));
}
