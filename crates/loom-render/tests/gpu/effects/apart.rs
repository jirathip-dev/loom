use super::{AIR, Set, expose, puff, set, under, unlit};
use crate::modules::{SIZE, ran};
use loom_render::{
    Blend, DepthOfField, Gpu, Hemisphere, Instance, Look, Mat4, PbrSurface, Scene, SmoothEdges,
    SunShafts, Vec3,
};
use std::f32::consts::FRAC_PI_2;

const GAINS: [f32; 7] = [0.02, 0.25, 1.0, 2.0, 4.0, 8.0, 32.0];

fn blends() -> [(&'static str, Look, u8); 3] {
    let edges = Some(SmoothEdges::default());
    let focus = Some(DepthOfField {
        distance: 1.0,
        range: 1.0,
        blur: 0.03,
    });
    let bare = Look::default();
    [
        ("smooth edges", Look { edges, ..bare }, 24),
        ("depth of field", Look { focus, ..bare }, 1),
        (
            "both",
            Look {
                edges,
                focus,
                ..bare
            },
            24,
        ),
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

fn a_silhouette_stays_between_its_sides(surface: f32, sky: f32) {
    let Some(mut set) = set() else { return };
    for (what, look, frames) in blends() {
        let mut scene = unlit(sky, &[]);
        cliff(&mut set, &mut scene, surface);
        let mut plain = unlit(sky, &[]);
        cliff(&mut set, &mut plain, surface);
        scene.look(look);
        expose(&mut set.gpu, 1.0);
        for _ in 0..frames {
            set.gpu.render_ahead(&scene).unwrap();
        }
        let blended = GAINS.map(|gain| {
            expose(&mut set.gpu, gain);
            green(&mut set.gpu, &scene)
        });
        for (gain, image) in GAINS.into_iter().zip(blended) {
            expose(&mut set.gpu, gain);
            let sides = ends(&green(&mut set.gpu, &plain));
            let (low, high) = (sides[0].min(sides[1]), sides[0].max(sides[1]));
            let (least, most) = (image.iter().min().unwrap(), image.iter().max().unwrap());
            assert!(
                *least + 1 >= low && *most <= high.saturating_add(1),
                "{what}, {surface} before {sky}, gain {gain}: {least} to {most}, sides {sides:?}"
            );
        }
    }
}

#[test]
fn a_dim_silhouette_is_never_brighter_or_darker_than_both_its_sides() {
    a_silhouette_stays_between_its_sides(0.05, 0.5);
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
