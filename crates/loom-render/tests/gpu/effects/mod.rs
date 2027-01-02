mod apart;
mod lists;
pub mod look;

use crate::modules::{DEFAULT_LIST, Line, ran, recorded, two_draws};
use crate::stage::{
    self, SIZE, alike, assert_alike, assert_brighter, glass, mask, once, pane, shot, sum,
};
use loom_render::{
    Blend, Cel, Decal, Emitter, Eye, Gpu, Instance, LampShadows, Mat4, MaterialId, MeshId, Scene,
    SunShafts, Vec2, Vec3, Visibility,
};
use std::f32::consts::FRAC_PI_2;

const RED: [f32; 4] = [0.9, 0.05, 0.05, 1.0];
const ABOVE: Vec3 = Vec3::new(0.0, 7.0, 7.0);

pub struct Set {
    pub gpu: Gpu,
    floor: MeshId,
    pub ball: MeshId,
    pub grey: MaterialId,
}

pub fn set() -> Option<Set> {
    stage::gpu(SIZE).map(Set::of)
}

impl Set {
    pub fn of(mut gpu: Gpu) -> Self {
        let [floor, ball] = stage::meshes(&mut gpu);
        let grey = stage::felt(&mut gpu, [0.5; 3], 0.0, 0.0);
        Self {
            gpu,
            floor,
            ball,
            grey,
        }
    }

    fn eye(from: Vec3) -> Eye {
        stage::eye(from, Vec3::ZERO, SIZE)
    }

    pub fn ground(&self, sun: f32) -> Scene {
        let light = stage::light(Vec3::new(-1.0, 1.0, 0.0), [sun; 3]);
        let mut scene = Scene::new(Self::eye(ABOVE), light, [0.1; 3], [0.2; 3]);
        scene.draw(self.floor, self.grey, &once(Vec3::ZERO));
        scene
    }

    fn scene(&self, sun: f32, balls: &[Vec3]) -> Scene {
        let mut scene = self.ground(sun);
        let balls: Vec<_> = balls.iter().flat_map(|&ball| once(ball)).collect();
        scene.draw(self.ball, self.grey, &balls);
        scene
    }

    pub fn shot(&mut self, scene: &Scene) -> impl Fn(Vec3) -> [u8; 3] + use<> {
        let image = shot(&mut self.gpu, scene);
        move |world| stage::pixel(&image, SIZE, &Self::eye(ABOVE), world)
    }
}

fn floor_at(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, 0.0, z)
}

fn puff(at: Vec3, colour: [f32; 4], blend: Blend) -> Emitter {
    Emitter {
        at,
        count: 1,
        scatter: 0.0,
        velocity: Vec3::ZERO,
        spread: 0.0,
        colour: [colour; 3],
        size: [0.8; 3],
        blend,
        soft: 0.05,
        ..Emitter::default()
    }
}

fn dress(gpu: &mut Gpu, scene: &mut Scene, mesh: MeshId) {
    let ghost = glass(gpu, [0.2, 0.5, 0.9, 0.4], [0.1; 3], 0.5);
    scene.translucent(mesh, ghost, &once(Vec3::NEG_Z));
    let picture = gpu.texture(&[255; 4], (1, 1));
    let plain = Decal::ground(Vec3::ZERO, Vec2::ONE, 1.0, 0.0, RED);
    (0..3).for_each(|_| scene.decal(plain));
    scene.decal(Decal {
        texture: Some(picture),
        ..plain
    });
    scene.cutaway(stage::cut(Vec3::ZERO));
    scene.visibility(mask(vec![255; 4], (2, 2), 0.0, 1.0));
    for x in [0.5, 50.0] {
        scene.point_light(stage::lamp(Vec3::new(x, 1.0, 1.0), [3.0; 3], 4.0));
    }
    scene.lamp_shadows(LampShadows::default());
    scene.emitter(puff(Vec3::Z * 2.0, [1.0; 4], Blend::Alpha));
    scene.emitter(puff(Vec3::Z * -3.0, [1.0; 4], Blend::Additive));
}

#[test]
fn every_effect_records_its_passes_in_order_and_none_when_it_is_gone() {
    let (mut gpu, mut scene) = recorded();
    let [_, mesh] = stage::meshes(&mut gpu);
    dress(&mut gpu, &mut scene, mesh);
    gpu.render(&scene).unwrap();
    let mut want: Vec<Line> = DEFAULT_LIST.to_vec();
    want.insert(7, ("transparent", Some("hdr"), Some("depth"), 3));
    want.insert(4, ("decals", Some("paint"), None, 2));
    let faces = [1, 1, 0, 2, 0, 2].into_iter().chain([0; 6]);
    want.splice(3..3, faces.map(|n| ("lamps", None, Some("lamps"), n)));
    assert_eq!(ran(&gpu.device), want);
    let plain = two_draws(&mut gpu);
    gpu.render(&plain).unwrap();
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

#[test]
fn a_decal_tints_the_ground_inside_it_and_is_lit_as_the_ground_is() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(3.0, &[Vec3::new(-1.0, 1.0, 0.0)]);
    let plain = set.shot(&scene);
    let mut decal = Decal::ground(floor_at(1.5, 0.0), Vec2::new(5.0, 2.0), 0.5, 0.0, RED);
    decal.soft = 0.6;
    scene.decal(decal);
    let painted = set.shot(&scene);
    let (shaded, lit) = (painted(floor_at(0.8, 0.0)), painted(floor_at(2.4, 0.0)));
    for [r, g, _] in [shaded, lit] {
        assert!(
            r > g + 40,
            "red paint: {shaded:?} in the shadow, {lit:?} out of it"
        );
    }
    assert!(lit[0] > shaded[0] + 60, "lit {lit:?}, shaded {shaded:?}");
    let edge = painted(floor_at(2.4, 0.85));
    assert!(
        edge[1] > lit[1] + 10,
        "the edge {edge:?} fades from {lit:?}"
    );
    for outside in [floor_at(2.4, 1.3), Vec3::new(-1.0, 2.0, 0.0)] {
        assert_alike(&painted(outside), &plain(outside), "outside the box");
    }
}

#[test]
fn a_half_clear_decal_mixes_once_with_the_one_under_it() {
    let Some(mut set) = set() else { return };
    let mut painted = |colours: &[[f32; 4]]| {
        let mut scene = set.scene(3.0, &[]);
        for colour in colours {
            let size = Vec2::splat(4.0);
            scene.decal(Decal::ground(Vec3::ZERO, size, 0.5, 0.0, *colour));
        }
        set.shot(&scene)(Vec3::ZERO)
    };
    let mixed = painted(&[[0.1, 0.65, 0.25, 1.0], [0.9, 0.05, 0.05, 0.5]]);
    let whole = painted(&[[0.5, 0.35, 0.15, 1.0]]);
    let near = mixed.iter().zip(whole).all(|(a, b)| a.abs_diff(b) <= 3);
    assert!(near, "{mixed:?}, not {whole:?}");
}

#[test]
fn a_translucent_ball_is_seen_through_its_near_side_alone() {
    let Some(mut set) = set() else { return };
    let glass = glass(&mut set.gpu, [0.0, 0.0, 0.0, 0.5], [0.0; 3], 0.0);
    let scene = set.scene(0.0, &[]);
    let bare = set.shot(&scene)(Vec3::ZERO);
    let facing = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_4);
    let (ball, floor) = (set.ball, set.floor);
    let mut through = |mesh, place: Mat4| {
        let mut scene = set.scene(0.0, &[]);
        scene.translucent(mesh, glass, &[Instance::new(place, [1.0; 4])]);
        set.shot(&scene)(Vec3::ZERO)
    };
    let lifted = Mat4::from_translation(Vec3::new(0.0, 1.5, 1.5));
    let (ball, pane) = (through(ball, lifted), through(floor, lifted * facing));
    assert_eq!(ball, pane, "one side of the ball is as clear as one pane");
    assert_brighter(sum(bare), sum(ball), 20, "the ground without glass");
}

#[test]
fn a_cutaway_opens_what_hides_its_point_and_leaves_its_shadow() {
    let Some(mut set) = set() else { return };
    let hiding = Vec3::new(0.0, 3.5, 3.5);
    let (mut scene, bare) = (set.scene(3.0, &[hiding]), set.scene(3.0, &[]));
    let (hidden, open) = (set.shot(&scene), set.shot(&bare));
    scene.cutaway(stage::cut(Vec3::ZERO));
    let cut = set.shot(&scene);
    let behind = floor_at(0.0, 0.0);
    assert_ne!(hidden(behind), open(behind), "the ball hides the point");
    assert_eq!(cut(behind), open(behind), "the point shows through");
    let shadow = floor_at(3.5, 3.5);
    assert_eq!(cut(shadow), hidden(shadow));
    assert!(sum(cut(shadow)) + 60 < sum(open(shadow)));
}

#[test]
fn a_mask_hides_the_unseen_greys_the_remembered_and_leaves_the_seen() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(3.0, &[]);
    scene.decal(Decal::ground(Vec3::ZERO, Vec2::splat(20.0), 0.5, 0.0, RED));
    let at = |x| Vec3::new(x, 0.8, 1.5);
    let glow = |x| puff(at(x), [0.0, 0.5, 0.0, 1.0], Blend::Additive);
    let plain = set.shot(&scene);
    let texels = vec![
        Visibility::UNSEEN,
        Visibility::REMEMBERED,
        Visibility::SEEN,
        Visibility::SEEN,
    ];
    scene.visibility(mask(texels, (4, 1), -4.0, 8.0));
    let masked = set.shot(&scene);
    assert_eq!(masked(floor_at(-3.4, 0.0)), [0; 3], "unseen");
    let [r, _, b] = masked(floor_at(-1.0, 0.0));
    assert!(b >= r && r > 5, "remembered is a dim grey: {r}, {b}");
    let seen = floor_at(2.5, 0.0);
    assert_eq!(masked(seen), plain(seen), "seen");
    let ramp = [-3.0, -2.5, -2.0].map(|x| sum(masked(floor_at(x, 0.0))));
    assert!(
        ramp.is_sorted() && ramp[0] < ramp[2],
        "a soft edge: {ramp:?}"
    );
    for x in [-1.0, 2.5] {
        scene.emitter(glow(x));
    }
    let glowing = set.shot(&scene);
    assert_eq!(glowing(at(-1.0)), masked(at(-1.0)), "no effect in memory");
    assert!(glowing(at(2.5))[1] > masked(at(2.5))[1] + 40);
}

#[test]
fn the_nearest_lamps_cast_shadows_only_when_asked() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(0.0, &[Vec3::new(0.0, 1.0, 0.0)]);
    scene.point_light(stage::lamp(Vec3::new(-2.5, 2.0, 0.0), [12.0; 3], 12.0));
    let without = set.shot(&scene);
    scene.lamp_shadows(LampShadows::default());
    let with = set.shot(&scene);
    let (behind, open) = (floor_at(2.2, 0.0), floor_at(-1.5, 2.0));
    let (dark, bright) = (with(behind), without(behind));
    assert_brighter(sum(bright), sum(dark), 40, "without shadows");
    assert_alike(
        &with(open),
        &without(open),
        "nothing stands before the lamp",
    );
}

#[test]
fn particles_and_translucent_meshes_blend_far_to_near_whatever_their_order() {
    let Some(mut set) = set() else { return };
    let toward = ABOVE.normalize();
    let [green, blue] = [[0.0, 0.8, 0.0, 1.0], [0.0, 0.0, 0.8, 1.0]];
    let near = puff(toward * 4.0, green, Blend::Alpha);
    let far = puff(toward * 1.5, blue, Blend::Alpha);
    let glass = glass(&mut set.gpu, [0.0, 0.0, 0.0, 0.9], [0.0; 3], 0.0);
    let pane = once(toward * 2.8);
    let bare = set.scene(1.0, &[]);
    let ground = set.shot(&bare)(Vec3::ZERO);
    let mut seen = Vec::new();
    for order in [[near, far], [far, near]] {
        let mut scene = set.scene(1.0, &[]);
        for one in order {
            scene.emitter(one);
        }
        seen.push(set.shot(&scene)(Vec3::ZERO));
        scene.translucent(set.ball, glass, &pane);
        seen.push(set.shot(&scene)(Vec3::ZERO));
    }
    assert_eq!(seen[..2], seen[2..], "the order added");
    let [_, g, b] = seen[0];
    assert!(
        g > b + 40 && g > ground[1] + 20,
        "green is in front: {seen:?}"
    );
    let mut behind = set.scene(1.0, &[]);
    behind.emitter(far);
    let open = set.shot(&behind)(Vec3::ZERO);
    behind.translucent(set.ball, glass, &pane);
    let smoked = set.shot(&behind)(Vec3::ZERO);
    assert_brighter(open[2].into(), smoked[2].into(), 40, "without the pane");
}

#[test]
fn a_particle_is_hidden_by_what_stands_before_it_and_softens_where_it_meets_it() {
    let Some(mut set) = set() else { return };
    let ball = Vec3::Y;
    let bare = set.scene(1.0, &[ball]);
    let plain = set.shot(&bare);
    let mut glows = |at, soft| {
        let mut scene = set.scene(1.0, &[ball]);
        let one = puff(at, [0.0, 0.3, 0.0, 1.0], Blend::Additive);
        scene.emitter(Emitter { soft, ..one });
        set.shot(&scene)
    };
    let top = ball + ABOVE.normalize();
    let behind = glows(ball - ABOVE.normalize() * 2.0, 0.05);
    assert_alike(&behind(top), &plain(top), "behind the ball");
    let at = top + ABOVE.normalize() * 0.2;
    let (hard, soft) = (glows(at, 0.05)(top)[1], glows(at, 1.0)(top)[1]);
    assert!(
        hard > soft + 10 && soft > plain(top)[1],
        "hard {hard}, soft {soft}, none {:?}",
        plain(top)
    );
}

#[test]
fn a_scene_without_effects_is_the_same_before_and_after_one_with_them() {
    let Some(mut set) = set() else { return };
    let plain = set.scene(3.0, &[Vec3::Y]);
    let before = shot(&mut set.gpu, &plain);
    let mut dressed = set.scene(3.0, &[Vec3::Y]);
    let ball = set.ball;
    dress(&mut set.gpu, &mut dressed, ball);
    assert!(!alike(&shot(&mut set.gpu, &dressed), &before));
    assert_alike(&shot(&mut set.gpu, &plain), &before, "an effect stayed on");
}

#[test]
fn bug_364_glass_is_drawn_beside_any_of_the_other_effects() {
    let Some(mut set) = set() else { return };
    let ghost = glass(&mut set.gpu, [0.05, 0.05, 0.05, 0.9], [0.0; 3], 0.0);
    let at = floor_at(2.5, 1.0);
    for others in 0..64_u8 {
        let has = |nth: u8| others >> nth & 1 == 1;
        let [without, with] = [false, true].map(|glazed| {
            let mut scene = set.scene(3.0, &[Vec3::Y]);
            if glazed {
                scene.translucent(set.ball, ghost, &once(at));
            }
            if has(0) {
                scene.visibility(mask(vec![255; 4], (2, 2), -8.0, 16.0));
            }
            if has(1) {
                scene.cutaway(stage::cut(Vec3::ZERO));
            }
            if has(2) {
                scene.decal(Decal::ground(Vec3::ZERO, Vec2::ONE, 1.0, 0.0, RED));
            }
            if has(3) {
                scene.point_light(stage::lamp(Vec3::new(0.5, 1.0, 1.0), [3.0; 3], 4.0));
                scene.lamp_shadows(LampShadows::default());
            }
            if has(4) {
                scene.emitter(puff(Vec3::Z * 3.0, [1.0; 4], Blend::Alpha));
            }
            if has(5) {
                scene.look(stage::smooth());
            }
            set.shot(&scene)(at)
        });
        assert_brighter(sum(without), sum(with), 90, &format!("{others:06b}"));
    }
}

#[test]
fn a_seen_place_keeps_its_brightness_as_the_unseen_and_remembered_grow() {
    let Some(mut set) = set() else { return };
    let limits = Gpu::recording(SIZE).unwrap().modules.exposure;
    let mut scene = set.scene(0.3, &[]);
    let place = floor_at(3.0, 0.0);
    let fixed = set.shot(&scene)(place);
    set.gpu.modules.exposure.min = limits.min;
    set.gpu.modules.exposure.max = limits.max;
    set.gpu.modules.exposure.adapt = 1.0;
    let open = set.shot(&scene)(place);
    assert_brighter(sum(open), sum(fixed), 60, "a dim ground");
    let near = |got: [u8; 3]| got.iter().zip(open).all(|(a, b)| a.abs_diff(b) <= 6);
    let mut hiding = |hidden: usize, texel| {
        let texels = (0..8).map(|at| if at < hidden { texel } else { Visibility::SEEN });
        scene.visibility(mask(texels.collect(), (8, 1), -8.0, 16.0));
        set.shot(&scene)(place)
    };
    for texel in [Visibility::UNSEEN, Visibility::REMEMBERED] {
        for hidden in [0, 2, 4, 5] {
            let got = hiding(hidden, texel);
            assert!(near(got), "{hidden} of 8 at {texel}: {got:?} for {open:?}");
        }
        for _ in 0..3 {
            hiding(8, texel);
        }
        let held = hiding(8, Visibility::REMEMBERED);
        assert!(
            sum(held) < sum(open),
            "a view with nothing in sight holds the exposure: {held:?} for {open:?}"
        );
    }
}

fn towards_the_sky() -> Eye {
    stage::eye(Vec3::Z * 6.0, Vec3::ZERO, SIZE)
}

fn unlit(sky: f32, emitters: &[Emitter]) -> Scene {
    under(0.0, sky, emitters)
}

fn under(sun: f32, sky: f32, emitters: &[Emitter]) -> Scene {
    let light = stage::light(Vec3::new(0.0, 1.0, -0.01), [sun; 3]);
    let mut scene = Scene::new(towards_the_sky(), light, [sky; 3], [0.0; 3]);
    for one in emitters {
        scene.emitter(*one);
    }
    scene
}

pub fn expose(gpu: &mut Gpu, gain: f32) {
    gpu.modules.bloom.intensity = 0.0;
    stage::fix_exposure(gpu, gain);
    gpu.modules.exposure.adapt = 1.0;
}

fn exposed(gpu: &mut Gpu, scene: &Scene, gain: f32) -> impl Fn(f32) -> [u8; 3] + use<> {
    expose(gpu, gain);
    let image = shot(gpu, scene);
    move |x| stage::pixel(&image, SIZE, &towards_the_sky(), Vec3::X * x)
}

const AIR: SunShafts = SunShafts {
    density: 0.05,
    reach: 10.0,
};

#[test]
fn a_glow_has_the_same_colour_over_the_sky_as_over_a_dark_wall_or_ink() {
    let Some(mut set) = set() else { return };
    let ink = set.gpu.cel(&Cel::ink([0.0; 3]));
    let ghost = glass(&mut set.gpu, [0.0, 0.0, 0.0, 0.2], [0.5, 0.2, 0.05], 0.0);
    let facing = pane(Vec3::Z * -10.0, FRAC_PI_2, Vec3::splat(3.0));
    let flame = puff(Vec3::ZERO, [2.0, 0.7, 0.2, 0.6], Blend::Additive);
    let smoke = puff(Vec3::Z, [0.2, 0.2, 0.2, 0.5], Blend::Alpha);
    let glows = [
        ("a flame", vec![flame], false, 0.0),
        ("five flames", vec![flame; 5], false, 0.0),
        ("a flame in smoke", vec![flame, smoke], false, 0.0),
        ("a ghost", Vec::new(), true, 0.0),
        ("shafts", Vec::new(), false, 9.0),
        (
            "a flame in smoke and shafts",
            vec![flame, smoke],
            false,
            9.0,
        ),
    ];
    for (gain, (what, emitters, haunted, sun)) in [0.25, 1.0, 8.0]
        .iter()
        .flat_map(|gain| glows.iter().map(move |glow| (*gain, glow)))
    {
        let mut shot = |wall: Option<MaterialId>| {
            let mut scene = under(*sun, 0.0, emitters);
            let shafts = (*sun > 0.0).then_some(AIR);
            scene.look(stage::look(|look| look.shafts = shafts));
            if let Some(wall) = wall {
                scene.draw(set.floor, wall, &[facing]);
            }
            if *haunted {
                scene.translucent(set.ball, ghost, &once(Vec3::ZERO));
            }
            exposed(&mut set.gpu, &scene, gain)
        };
        let (sky, grey, inked) = (shot(None), shot(Some(set.grey)), shot(Some(ink)));
        assert!(sum(grey(0.0)) > 60, "{what} shows");
        for x in [0.0, 0.2, 0.4] {
            let (sky, walls) = (sky(x), [grey(x), inked(x)]);
            assert!(
                (walls.iter()).all(|wall| sky.iter().zip(wall).all(|(a, b)| a.abs_diff(*b) <= 2)),
                "{what}, gain {gain}, {x}: {sky:?} over the sky, {walls:?} over a grey wall and ink"
            );
        }
    }
}

#[test]
fn smoke_darkens_the_sky_whatever_the_exposure() {
    let Some(mut set) = set() else { return };
    let smoke = puff(Vec3::ZERO, [0.0, 0.0, 0.0, 0.5], Blend::Alpha);
    for gain in [0.25, 1.0, 8.0] {
        let mut shot = |scene| sum(exposed(&mut set.gpu, &scene, gain)(0.0));
        let (sky, smoked) = (shot(unlit(0.3, &[])), shot(unlit(0.3, &[smoke])));
        assert_brighter(sky, smoked, 60, &format!("gain {gain}"));
    }
}
