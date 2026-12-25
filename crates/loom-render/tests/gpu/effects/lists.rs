use super::{towards_the_sky, unlit};
use crate::modules::SIZE;
use crate::stage::{self, device};
use loom_render::recipe::{FullscreenPass, Recipe, Shared};
use loom_render::{
    Ao, Attach, Device, Frame, Light, Lit, Module, Prepass, Scene, Shadow, Target, Tone, Vec2,
    Vec3, Visibility,
};

const VEIL: &str = "@fragment fn fs_main() -> @location(0) vec4<f32> {
    let white = veiled(vec3<f32>(1.0), vec3<f32>(0.0));
    return vec4<f32>(white.r, effects.right.x, effects.up.y, 1.0);
}";

struct Veil(Target, FullscreenPass);

impl Module for Veil {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.1.record(frame, Attach::clear(self.0), &[]);
    }
}

#[test]
fn a_callers_module_reads_this_frames_effects_and_never_the_last_ones() {
    let Some(mut device) = device(SIZE) else {
        return;
    };
    let output = device.output();
    let recipe = Recipe::screen("veil", VEIL, device.format(output));
    let pass = FullscreenPass::new(&device, &[], Shared::Effects, recipe);
    let mut veil = Veil(output, pass);
    let bare = unlit(0.0, &[]);
    let mut masked = unlit(0.0, &[]);
    let unseen = vec![Visibility::UNSEEN];
    masked.visibility(Visibility::new(unseen, (1, 1), Vec2::ZERO, Vec2::ONE).unwrap());
    for (what, scene, want) in [
        ("no effect yet", &bare, [255, 255, 255]),
        ("an unseen mask", &masked, [0, 255, 255]),
        ("the mask is gone", &bare, [255, 255, 255]),
    ] {
        assert_eq!(centre(&mut device, scene, &mut [&mut veil]), want, "{what}");
    }
}

fn centre(device: &mut Device, scene: &Scene, list: &mut [&mut dyn Module]) -> [u8; 3] {
    let mut frame = device.frame(scene).unwrap().unwrap();
    for module in list {
        module.record(&mut frame);
    }
    frame.submit_ahead().unwrap();
    let image = device.pixels().unwrap();
    stage::pixel(&image, SIZE, &towards_the_sky(), Vec3::ZERO)
}

fn lit_by(device: &mut Device, scene: &Scene, cuts: bool) -> [u8; 3] {
    let mut shadow = Shadow::new(device);
    let mut prepass = Prepass::new(device);
    if cuts {
        prepass = prepass.with_effects();
    }
    let mut ao = Ao::new(device, prepass.depth, prepass.normal);
    let mut lit = Lit::new(device, prepass.depth, shadow.map, ao.occlusion);
    let output = device.output();
    let mut tone = Tone::new(device, lit.hdr, output, None, None);
    let mut modules: [&mut dyn Module; 5] =
        [&mut shadow, &mut prepass, &mut ao, &mut lit, &mut tone];
    centre(device, scene, &mut modules)
}

#[test]
fn a_lit_pass_without_effects_never_shows_a_far_surface_through_a_near_one() {
    let Some(mut device) = device(SIZE) else {
        return;
    };
    let [_, ball] = stage::meshes(&mut device);
    let [red, green] =
        [[0.9, 0.0, 0.0], [0.0, 0.9, 0.0]].map(|colour| stage::felt(&mut device, colour, 0.0, 0.0));
    let balls = |cut: Option<f32>| {
        let light = Light {
            towards: Vec3::Z,
            colour: [3.0; 3],
        };
        let mut scene = Scene::new(towards_the_sky(), light, [0.0; 3], [0.2; 3]);
        for (material, z) in [(red, 0.0), (green, -4.0)] {
            scene.draw(ball, material, &stage::once(Vec3::Z * z));
        }
        if let Some(z) = cut {
            scene.cutaway(stage::cut(Vec3::new(0.0, 0.01, z)));
        }
        scene
    };
    let whole = lit_by(&mut device, &balls(None), false);
    assert!(whole[0] > whole[1] + 60, "red is in front: {whole:?}");
    for cut in [None, Some(-2.0), Some(-20.0)] {
        assert_eq!(lit_by(&mut device, &balls(cut), false), whole, "{cut:?}");
    }
    assert_eq!(lit_by(&mut device, &balls(None), true), whole);
    let behind = lit_by(&mut device, &balls(Some(-2.0)), true);
    assert!(behind[1] > behind[0] + 60, "only red is cut: {behind:?}");
    let through = lit_by(&mut device, &balls(Some(-20.0)), true);
    assert_eq!(through, [0; 3], "both are cut");
}
