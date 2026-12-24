use super::{ABOVE, Set, expose, exposed, floor_at, puff, set, unlit};
use crate::modules::{DEFAULT_LIST, Line, SIZE, ran, two_draws};
use crate::stage;
use loom_render::{
    Blend, ContactShadows, DefaultModules, DepthOfField, Emitter, EnvironmentLight, Gpu,
    Hemisphere, Instance, Light, LightBounce, Look, Mat4, PbrSurface, Scene, SmoothEdges,
    SunShafts, Vec2, Vec3, Visibility,
};

fn whole() -> Look {
    Look {
        environment: Some(EnvironmentLight::default()),
        contact: Some(ContactShadows::default()),
        bounce: Some(LightBounce::default()),
        shafts: Some(SunShafts::default()),
        soft_occlusion: true,
        edges: Some(SmoothEdges::default()),
        focus: Some(DepthOfField::default()),
    }
}

#[test]
fn every_finish_records_its_passes_in_order_and_none_when_it_is_off() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    scene.look(whole());
    gpu.render(&scene).unwrap();
    let (hdr, share) = (Some("hdr"), Some("sky share"));
    let mut want: Vec<Line> = DEFAULT_LIST.to_vec();
    let glow = want.iter().rposition(|line| line.0 == "bloom").unwrap();
    want.insert(glow + 1, ("bloom", share, None, 1));
    want.splice(
        7..7,
        [
            ("shafts", Some("shafts"), None, 1),
            ("shafts", hdr, None, 1),
            ("settle", Some("settled"), None, 1),
            ("settle", Some("history"), None, 0),
            ("settle", hdr, None, 0),
            ("settle", Some("sky history"), None, 0),
            ("settle", share, None, 0),
            ("settle", Some("sheer history"), None, 0),
            ("settle", Some("sheer"), None, 0),
            ("focus", Some("blurred"), None, 1),
            ("focus", hdr, None, 0),
            ("focus", share, None, 0),
            ("focus", Some("sheer"), None, 0),
        ],
    );
    want.splice(
        6..6,
        [
            ("bounce", Some("gathered bounce"), None, 1),
            ("bounce", Some("bounce"), None, 1),
            ("bounce", hdr, None, 1),
        ],
    );
    want.splice(
        5..5,
        [
            ("ao", Some("soft occlusion"), None, 1),
            ("ao", Some("occlusion"), None, 0),
        ],
    );
    want.insert(4, ("contact", Some("contact"), None, 1));
    assert_eq!(ran(&gpu.device), want);
    scene.look(Look::default());
    gpu.render(&scene).unwrap();
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

#[test]
fn a_module_given_its_effects_targets_twice_draws_once() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    scene.look(whole());
    let unseen = vec![Visibility::UNSEEN];
    scene.visibility(Visibility::new(unseen, (1, 1), Vec2::ZERO, Vec2::ONE).unwrap());
    gpu.render(&scene).unwrap();
    let once = ran(&gpu.device);
    let (device, modules) = (&mut gpu.device, gpu.modules);
    let (depth, share) = (modules.prepass.depth, modules.sky.share);
    let light = modules.transparent.light;
    gpu.modules = DefaultModules {
        shafts: modules.shafts.with_effects(light),
        settle: modules.settle.with_effects(device, light),
        focus: modules.focus.with_effects(device, light),
        bloom: modules.bloom.with_effects(share),
        exposure: modules.exposure.with_effects(depth),
        tone: modules.tone.with_effects(light, share),
        ..modules
    };
    gpu.render(&scene).unwrap();
    assert_eq!(ran(&gpu.device), once);
}

#[test]
fn an_unusable_look_is_the_default_one() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    let nan = f32::NAN;
    scene.look(Look {
        environment: Some(EnvironmentLight {
            ground: [nan; 3],
            diffuse: nan,
            specular: f32::NEG_INFINITY,
        }),
        contact: Some(ContactShadows { length: nan }),
        bounce: Some(LightBounce {
            strength: 1.0,
            radius: nan,
        }),
        shafts: Some(SunShafts {
            density: nan,
            reach: 9.0,
        }),
        soft_occlusion: false,
        edges: Some(SmoothEdges { history: nan }),
        focus: Some(DepthOfField {
            distance: nan,
            range: nan,
            blur: nan,
        }),
    });
    let frame = gpu.device.frame(&scene).unwrap().unwrap();
    assert_eq!(frame.features().look, Look::default());
}

fn shots<const N: usize>(
    set: &mut Set,
    scene: &mut Scene,
    looks: [Look; N],
) -> [impl Fn(Vec3) -> [u8; 3] + use<N>; N] {
    looks.map(|look| {
        scene.look(look);
        set.shot(scene)
    })
}

#[test]
fn the_environment_lights_from_above_and_below_and_is_mirrored_by_the_smooth() {
    let Some(mut set) = set() else { return };
    let towards = ABOVE.normalize();
    let mut mirror = |roughness| {
        let texture = set.gpu.texture(&[128, 128, 255, 255], (1, 1));
        let ball = set.gpu.surface(&PbrSurface {
            colour: [0.9; 3],
            roughness,
            metallic: 1.0,
            emissive: [0.0; 3],
            texture,
            world_tiles: 0.0,
            bump: 0.0,
            hemisphere: None::<Hemisphere>,
        });
        let mut scene = set.scene(0.0, &[]);
        let place = Mat4::from_translation(towards * 2.0);
        scene.draw(set.ball, ball, &[Instance::new(place, [1.0; 4])]);
        let light = EnvironmentLight {
            ground: [1.0, 0.0, 0.0],
            ..EnvironmentLight::default()
        };
        let look = Look {
            environment: Some(light),
            ..Look::default()
        };
        shots(&mut set, &mut scene, [Look::default(), look])
    };
    let on = |n: Vec3| towards * 2.0 + n.normalize();
    let (up, down) = (on(Vec3::new(0.0, 1.0, 0.3)), on(Vec3::new(0.0, -0.3, 1.0)));
    let [bare, rough] = mirror(1.0);
    let [_, smooth] = mirror(0.1);
    assert!(stage::sum(rough(up)) > stage::sum(bare(up)) + 20);
    let redness = |[r, _, b]: [u8; 3]| i32::from(r) - i32::from(b);
    assert!(redness(bare(down)) <= 2);
    assert!(
        redness(rough(down)) > redness(rough(up)) + 10,
        "the ground is red"
    );
    let contrast = |shot: &dyn Fn(Vec3) -> [u8; 3]| redness(shot(down)) - redness(shot(up));
    assert!(
        contrast(&smooth) > contrast(&rough) + 5,
        "smooth is sharper"
    );
}

#[test]
fn a_lit_ball_throws_its_colour_on_the_floor_beside_it_only() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(3.0, &[]);
    let red = Instance::new(Mat4::from_translation(Vec3::Y), [1.0, 0.02, 0.02, 1.0]);
    scene.draw(set.ball, set.grey, &[red]);
    let bounce = Some(LightBounce {
        strength: 8.0,
        ..LightBounce::default()
    });
    let look = Look {
        bounce,
        ..Look::default()
    };
    let [plain, bounced] = shots(&mut set, &mut scene, [Look::default(), look]);
    let (near, far) = (floor_at(-1.1, 0.5), floor_at(-3.5, 1.0));
    let gained = |c: usize| i32::from(bounced(near)[c]) - i32::from(plain(near)[c]);
    assert!(
        gained(0) > gained(2) + 3,
        "red gains most: {:?} from {:?}",
        bounced(near),
        plain(near)
    );
    assert_eq!(bounced(far), plain(far), "past the radius");
}

#[test]
fn shafts_light_the_air_the_sun_reaches_and_not_the_air_in_shadow() {
    let Some(mut set) = set() else { return };
    let mut open = set.scene(3.0, &[]);
    let mut roofed = set.scene(3.0, &[]);
    let at = Vec3::new(-7.0, 10.5, 3.5);
    let roof = Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(3.3));
    roofed.draw(set.ball, set.grey, &[Instance::new(roof, [1.0; 4])]);
    let shafts = Some(SunShafts {
        density: 0.05,
        reach: 40.0,
    });
    let airy = Look {
        shafts,
        ..Look::default()
    };
    let [bare, sun] = shots(&mut set, &mut open, [Look::default(), airy]);
    let [roofed_bare, shade] = shots(&mut set, &mut roofed, [Look::default(), airy]);
    let ground = Vec3::ZERO;
    stage::assert_alike(&bare(ground), &roofed_bare(ground), "the ground stays lit");
    let of = |rgb| stage::sum(rgb);
    let (none, sun, shade) = (of(bare(ground)), of(sun(ground)), of(shade(ground)));
    assert!(sun > shade + 6 && shade >= none, "{none}, {shade}, {sun}");
}

#[test]
fn a_contact_shadow_falls_where_the_cascades_do_not_reach() {
    let Some(mut set) = set() else { return };
    let ball = Vec3::new(0.0, 1.0, -9.0);
    let mut scene = set.scene(3.0, &[ball]).with_shadow_range(12.0);
    let contact = Some(ContactShadows { length: 2.0 });
    let look = Look {
        contact,
        ..Look::default()
    };
    let [plain, near] = shots(&mut set, &mut scene, [Look::default(), look]);
    let (behind, open) = (floor_at(0.9, -8.6), floor_at(-2.5, -8.0));
    let (with, without) = (stage::sum(near(behind)), stage::sum(plain(behind)));
    assert!(with + 60 < without, "{with} with, {without} without");
    assert_eq!(near(open), plain(open), "nothing stands towards the sun");
}

fn steps(image: &[u8]) -> u32 {
    let row = usize::try_from(SIZE.0).unwrap() * 4;
    let green: Vec<i32> = image.iter().skip(1).step_by(4).map(|&c| c.into()).collect();
    green
        .chunks(row / 4)
        .flat_map(|line| line.windows(3))
        .map(|w| (w[0] - 2 * w[1] + w[2]).unsigned_abs())
        .sum()
}

fn after(set: &mut Set, scene: &mut Scene, look: Look, frames: u32) -> Vec<u8> {
    scene.look(look);
    for _ in 0..frames {
        set.gpu.render_ahead(scene).unwrap();
    }
    set.gpu.pixels().unwrap()
}

#[test]
fn soft_occlusion_smooths_the_crease() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(0.0, &[Vec3::Y * 0.8]);
    let soft = Look {
        soft_occlusion: true,
        ..Look::default()
    };
    let (plain, soft) = (
        after(&mut set, &mut scene, Look::default(), 1),
        after(&mut set, &mut scene, soft, 1),
    );
    assert!(steps(&soft) < steps(&plain));
    let crease = |image: &[u8], z| {
        stage::sum(stage::pixel(
            image,
            SIZE,
            &Set::eye(ABOVE),
            floor_at(0.0, z),
        ))
    };
    assert!(crease(&soft, 0.9) + 10 < crease(&soft, 4.0), "still dark");
    assert_eq!(crease(&soft, 4.0), crease(&plain, 4.0));
}

#[test]
fn smooth_edges_step_less_than_fxaa_and_leave_no_trail() {
    let Some(mut set) = set() else { return };
    let smooth = Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    };
    let mut ball = set.scene(3.0, &[Vec3::Y]);
    let mut empty = set.scene(3.0, &[]);
    let fxaa = after(&mut set, &mut ball, Look::default(), 1);
    let settled = after(&mut set, &mut ball, smooth, 48);
    let (rough, fine) = (steps(&fxaa), steps(&settled));
    assert!(
        fine * 10 < rough * 9,
        "{fine} settled, {rough} with FXAA alone"
    );
    let at = |image: &[u8], world| stage::pixel(image, SIZE, &Set::eye(ABOVE), world);
    let flat = floor_at(-3.0, 2.0);
    let apart = at(&settled, flat)[0].abs_diff(at(&fxaa, flat)[0]);
    assert!(apart <= 1, "a flat place moved by {apart}");
    let gone = after(&mut set, &mut empty, smooth, 1);
    let bare = after(&mut set, &mut empty, Look::default(), 1);
    stage::assert_alike(&at(&gone, Vec3::Y), &at(&bare, Vec3::Y), "no ghost");
}

#[test]
fn focus_blurs_what_is_far_from_its_distance_and_not_what_is_at_it() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(3.0, &[Vec3::Y, Vec3::new(3.0, 1.0, -9.0)]);
    let focus = |distance| Look {
        focus: Some(DepthOfField {
            distance,
            range: 4.0,
            blur: 0.02,
        }),
        ..Look::default()
    };
    let sharp = after(&mut set, &mut scene, Look::default(), 1);
    let half = sharp.len() / 100 * 28;
    let near = after(&mut set, &mut scene, focus(9.0), 1);
    let far = after(&mut set, &mut scene, focus(18.0), 1);
    let top = |image: &[u8]| steps(&image[..half]);
    assert!(top(&near) * 5 < top(&sharp) * 4, "the far ball is blurred");
    assert!(top(&far) * 20 > top(&sharp) * 19, "and sharp when focused");
    let ball = Vec3::Y + ABOVE.normalize();
    let at = |image: &[u8]| stage::pixel(image, SIZE, &Set::eye(ABOVE), ball);
    stage::assert_alike(&at(&near), &at(&sharp), "the near ball keeps its pixels");
}

#[test]
fn a_glow_before_the_sky_is_blurred_with_the_sky_behind_it() {
    let Some(mut set) = set() else { return };
    let look = Look {
        focus: Some(DepthOfField {
            distance: 1.0,
            range: 1.0,
            blur: 0.03,
        }),
        ..Look::default()
    };
    let glow = Emitter {
        size: [0.1; 3],
        ..puff(Vec3::ZERO, [0.6, 0.6, 0.6, 1.0], Blend::Additive)
    };
    let mut seen = |sky, look| {
        let mut scene = unlit(sky, std::slice::from_ref(&glow));
        scene.look(look);
        stage::sum(exposed(&mut set.gpu, &scene, 1.0)(0.0))
    };
    let (sharp, blurred) = (seen(0.0, Look::default()), seen(0.0, look));
    assert!(blurred + 60 < sharp, "{blurred} blurred, {sharp} sharp");
    let over = seen(0.3, look);
    assert!(
        over > blurred + 60,
        "{over} over a sky, {blurred} over none"
    );
}

#[test]
fn what_finishes_the_image_finishes_the_light_before_the_sky_only_when_there_is_any() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    let mut look = whole();
    look.shafts = None;
    scene.look(look);
    gpu.render(&scene).unwrap();
    let finished: Vec<Line> = ran(&gpu.device)
        .into_iter()
        .filter(|line| ["settle", "focus"].contains(&line.0))
        .collect();
    let line = |pass, colour, draws| (pass, Some(colour), None, draws);
    let want = [
        line("settle", "settled", 1),
        line("settle", "history", 0),
        line("settle", "hdr", 0),
        line("settle", "sky history", 0),
        line("settle", "sky share", 0),
        line("focus", "blurred", 1),
        line("focus", "hdr", 0),
        line("focus", "sky share", 0),
    ];
    assert_eq!(finished, want);
}

#[test]
fn a_glow_that_comes_back_never_darkens_the_sky() {
    let Some(mut set) = set() else { return };
    let smooth = Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    };
    for gain in [0.25, 0.1] {
        expose(&mut set.gpu, gain);
        let mut frames = |glow: Option<f32>, frames| {
            let glow = glow.map(|x| puff(Vec3::X * x, [4.0, 1.2, 0.2, 1.0], Blend::Additive));
            let mut scene = unlit(0.3, glow.as_slice());
            after(&mut set, &mut scene, smooth, frames)
        };
        let glowing = frames(Some(0.0), 20);
        let bare = frames(None, 32);
        assert!(!stage::alike(&glowing, &bare), "the glow shows");
        for frame in 1..=8 {
            let back = frames(Some(0.4), 1);
            assert!(!stage::alike(&back, &bare), "the glow is back");
            let both = bare.iter().zip(&back);
            let darker: Vec<u8> = both.map(|(sky, lit)| *sky.min(lit)).collect();
            let what = format!("darker at gain {gain}, frame {frame}");
            stage::assert_alike(&darker, &bare, &what);
        }
    }
}

fn lit_middle(image: &[u8]) -> [f64; 2] {
    let width = usize::try_from(SIZE.0).unwrap();
    let mut sums = [0.0; 3];
    for (row, line) in (0_u32..).zip(image.chunks(width * 4)) {
        for (column, pixel) in (0_u32..).zip(line.chunks(4)) {
            let light = f64::from(pixel[1]) / 255.0;
            sums[0] += light * f64::from(column);
            sums[1] += light * f64::from(row);
            sums[2] += light;
        }
    }
    let [x, y, all] = sums;
    [x / all, y / all]
}

#[test]
fn smooth_edges_keep_a_thing_in_its_place_while_the_camera_moves() {
    let Some(mut set) = set() else { return };
    let texture = set.gpu.texture(&[128, 128, 255, 255], (1, 1));
    let lamp = set.gpu.surface(&PbrSurface {
        colour: [0.0; 3],
        roughness: 1.0,
        metallic: 0.0,
        emissive: [1.0; 3],
        texture,
        world_tiles: 0.0,
        bump: 0.0,
        hemisphere: None::<Hemisphere>,
    });
    let small = Mat4::from_scale(Vec3::splat(0.4));
    let smooth = Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    };
    set.gpu.modules.bloom.intensity = 0.0;
    let dark = Light {
        towards: Vec3::Y,
        colour: [0.0; 3],
    };
    let last = [Vec3::new(0.5, 0.3, 6.0), Vec3::new(0.5, 0.3, 0.0)];
    let mut seen_from = |[at, to]: [Vec3; 2], frames| {
        let eye = stage::eye(at, to, SIZE);
        let mut scene = Scene::new(eye, dark, [0.0; 3], [0.0; 3]);
        scene.draw(set.ball, lamp, &[Instance::new(small, [1.0; 4])]);
        lit_middle(&after(&mut set, &mut scene, smooth, frames))
    };
    let still = seen_from(last, 32);
    for (what, step) in [
        ("across", [Vec3::X * 0.1; 2]),
        ("up", [Vec3::Y * 0.1; 2]),
        ("in", [Vec3::Z * -0.3, Vec3::ZERO]),
        ("round", [Vec3::ZERO, Vec3::X * 0.1]),
    ] {
        for back in (1_u8..=16).rev() {
            let ago = [0, 1].map(|end| last[end] - step[end] * f32::from(back));
            seen_from(ago, 1);
        }
        let moved = seen_from(last, 1);
        let apart = [0, 1].map(|axis| (moved[axis] - still[axis]).abs());
        assert!(
            apart.iter().all(|pixels| *pixels < 0.6),
            "{what}: at {moved:?}, {still:?} when still"
        );
    }
}
