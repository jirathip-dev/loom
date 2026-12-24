mod apart;
mod lists;
mod look;

use crate::modules::{DEFAULT_LIST, Line, SIZE, ran, two_draws};
use crate::stage;
use loom_render::{
    Blend, Cutaway, Decal, Emitter, Eye, Gpu, Instance, LampShadows, Light, Look, MAX_DECALS,
    MAX_PARTICLES, Mat4, Material, MaterialId, MeshId, PointLight, Scene, Stylised, SunShafts,
    Translucent, Vec2, Vec3, Visibility,
};

const RED: [f32; 4] = [0.9, 0.05, 0.05, 1.0];
const ABOVE: Vec3 = Vec3::new(0.0, 7.0, 7.0);

struct Set {
    gpu: Gpu,
    floor: MeshId,
    ball: MeshId,
    grey: MaterialId,
}

fn set() -> Option<Set> {
    let mut gpu = stage::gpu(SIZE)?;
    let (vertices, indices) = stage::plane();
    let floor = gpu.mesh(&vertices, &indices);
    let (vertices, indices) = stage::ball(1.0);
    let ball = gpu.mesh(&vertices, &indices);
    let fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let grey = gpu.material(&Material {
        colour: [0.5; 3],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.0,
        fibre,
        stylised: Stylised::default(),
    });
    Some(Set {
        gpu,
        floor,
        ball,
        grey,
    })
}

impl Set {
    fn eye(from: Vec3) -> Eye {
        stage::eye(from, Vec3::ZERO, SIZE)
    }

    fn scene(&self, sun: f32, balls: &[Vec3]) -> Scene {
        let light = Light {
            towards: Vec3::new(-1.0, 1.0, 0.0),
            colour: [sun; 3],
        };
        let mut scene = Scene::new(Self::eye(ABOVE), light, [0.1; 3], [0.2; 3]);
        let at = |at| Instance::new(Mat4::from_translation(at), [1.0; 4]);
        scene.draw(self.floor, self.grey, &[at(Vec3::ZERO)]);
        let balls: Vec<_> = balls.iter().map(|&ball| at(ball)).collect();
        scene.draw(self.ball, self.grey, &balls);
        scene
    }

    fn shot(&mut self, scene: &Scene) -> impl Fn(Vec3) -> [u8; 3] + use<> {
        self.gpu.render_ahead(scene).unwrap();
        let image = self.gpu.pixels().unwrap();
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
    let ghost = gpu.translucent(&Translucent {
        colour: [0.2, 0.5, 0.9, 0.4],
        glow: [0.1; 3],
        edge: 0.5,
    });
    let far = Mat4::from_translation(Vec3::NEG_Z);
    scene.translucent(mesh, ghost, &[Instance::new(far, [1.0; 4])]);
    let picture = gpu.texture(&[255; 4], (1, 1));
    let plain = Decal::ground(Vec3::ZERO, Vec2::ONE, 1.0, 0.0, RED);
    scene.decal(plain);
    scene.decal(plain);
    scene.decal(Decal {
        texture: Some(picture),
        ..plain
    });
    scene.cutaway(Cutaway {
        points: vec![Vec3::ZERO],
        ..Cutaway::default()
    });
    scene.visibility(Visibility::new(vec![255; 4], (2, 2), Vec2::ZERO, Vec2::ONE).unwrap());
    for x in [0.5, 50.0] {
        scene.point_light(PointLight {
            position: Vec3::new(x, 1.0, 1.0),
            colour: [3.0; 3],
            radius: 4.0,
        });
    }
    scene.lamp_shadows(LampShadows::default());
    scene.emitter(puff(Vec3::Z * 2.0, [1.0; 4], Blend::Alpha));
    scene.emitter(puff(Vec3::Z * -3.0, [1.0; 4], Blend::Additive));
}

#[test]
fn every_effect_records_its_passes_in_order_and_none_when_it_is_gone() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    let (vertices, indices) = stage::ball(0.5);
    let mesh = gpu.mesh(&vertices, &indices);
    dress(&mut gpu, &mut scene, mesh);
    gpu.render(&scene).unwrap();
    let mut want: Vec<Line> = DEFAULT_LIST.to_vec();
    want.insert(7, ("transparent", Some("hdr"), Some("depth"), 3));
    want.insert(4, ("decals", Some("paint"), None, 2));
    let faces = [2, 2, 0, 2, 0, 2].into_iter().chain([0; 6]);
    want.splice(3..3, faces.map(|n| ("lamps", None, Some("lamps"), n)));
    assert_eq!(ran(&gpu.device), want);
    let plain = two_draws(&mut gpu);
    gpu.render(&plain).unwrap();
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

#[test]
fn unusable_input_leaves_the_default_list() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    let nan = Vec3::splat(f32::NAN);
    scene.decal(Decal::ground(nan, Vec2::ONE, 1.0, 0.0, RED));
    scene.decal(Decal::ground(Vec3::ZERO, Vec2::ZERO, 1.0, 0.0, RED));
    scene.cutaway(Cutaway {
        points: vec![nan],
        ..Cutaway::default()
    });
    scene.lamp_shadows(LampShadows::default());
    scene.emitter(puff(nan, [1.0; 4], Blend::Alpha));
    scene.emitter(puff(Vec3::ZERO, [f32::NAN; 4], Blend::Alpha));
    scene.emitter(Emitter {
        time: f32::INFINITY,
        ..Emitter::default()
    });
    for stop in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        scene.emitter(Emitter {
            stop: Some(stop),
            time: 50.0,
            ..Emitter::default()
        });
    }
    assert_eq!(
        Visibility::new(vec![0; 3], (2, 2), Vec2::ZERO, Vec2::ONE),
        None
    );
    assert_eq!(
        Visibility::new(vec![0; 4], (2, 2), Vec2::ZERO, Vec2::ZERO),
        None
    );
    gpu.render(&scene).unwrap();
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}

#[test]
fn counts_past_the_bounds_are_left_out() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let mut scene = two_draws(&mut gpu);
    for _ in 0..MAX_DECALS + 5 {
        scene.decal(Decal::ground(Vec3::ZERO, Vec2::ONE, 1.0, 0.0, RED));
    }
    for seed in 0..12 {
        scene.emitter(Emitter {
            seed,
            count: u32::MAX,
            time: 5.0,
            colour: [[1.0; 4]; 3],
            ..Emitter::default()
        });
    }
    let frame = gpu.device.frame(&scene).unwrap().unwrap();
    assert_eq!(frame.decals().len(), MAX_DECALS);
    assert_eq!(frame.particles().len(), MAX_PARTICLES);
}

#[test]
fn an_emitter_is_a_pure_function_of_seed_and_time() {
    let fire = |seed, time| Emitter::fire(seed, Vec3::ZERO, time).particles();
    assert_eq!(fire(7, 3.3), fire(7, 3.3));
    assert_ne!(fire(7, 3.3), fire(8, 3.3));
    let falling = |time| {
        let one = Emitter {
            gravity: Vec3::NEG_Y * 10.0,
            life: 4.0,
            burst: true,
            ..puff(Vec3::ZERO, [1.0; 4], Blend::Alpha)
        };
        Emitter { time, ..one }.particles()
    };
    assert!((falling(1.0)[0].at[1] + 5.0).abs() < 1e-4);
    assert!(falling(4.0).is_empty(), "a burst ends with its life");
    let slowed = Emitter {
        velocity: Vec3::X * 2.0,
        drag: 4.0,
        life: 100.0,
        time: 50.0,
        ..puff(Vec3::ZERO, [1.0; 4], Blend::Alpha)
    };
    assert!((slowed.particles()[0].at[0] - 0.5).abs() < 1e-4);
    let stopped = |time| {
        let mut smoke = Emitter::smoke(1, Vec3::ZERO, time);
        smoke.stop = Some(2.0);
        smoke.particles().len()
    };
    assert!(stopped(3.0) > 0 && stopped(6.5) == 0);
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
        assert_eq!(painted(outside), plain(outside), "outside the box");
    }
}

#[test]
fn a_cutaway_opens_what_hides_its_point_and_leaves_its_shadow() {
    let Some(mut set) = set() else { return };
    let hiding = Vec3::new(0.0, 3.5, 3.5);
    let (mut scene, bare) = (set.scene(3.0, &[hiding]), set.scene(3.0, &[]));
    let (hidden, open) = (set.shot(&scene), set.shot(&bare));
    scene.cutaway(Cutaway {
        points: vec![Vec3::ZERO],
        ..Cutaway::default()
    });
    let cut = set.shot(&scene);
    let behind = floor_at(0.0, 0.0);
    assert_ne!(hidden(behind), open(behind), "the ball hides the point");
    assert_eq!(cut(behind), open(behind), "the point shows through");
    let shadow = floor_at(3.5, 3.5);
    assert_eq!(cut(shadow), hidden(shadow));
    assert!(stage::sum(cut(shadow)) + 60 < stage::sum(open(shadow)));
}

#[test]
fn a_mask_hides_the_unseen_greys_the_remembered_and_leaves_the_seen() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(3.0, &[]);
    scene.decal(Decal::ground(Vec3::ZERO, Vec2::splat(20.0), 0.5, 0.0, RED));
    let glow = |x| {
        puff(
            Vec3::new(x, 0.8, 1.5),
            [0.0, 0.5, 0.0, 1.0],
            Blend::Additive,
        )
    };
    let plain = set.shot(&scene);
    let texels = vec![
        Visibility::UNSEEN,
        Visibility::REMEMBERED,
        Visibility::SEEN,
        Visibility::SEEN,
    ];
    scene.visibility(
        Visibility::new(texels, (4, 1), Vec2::new(-4.0, -4.0), Vec2::splat(8.0)).unwrap(),
    );
    let masked = set.shot(&scene);
    assert_eq!(masked(floor_at(-3.4, 0.0)), [0; 3], "unseen");
    let [r, _, b] = masked(floor_at(-1.0, 0.0));
    assert!(b >= r && r > 5, "remembered is a dim grey: {r}, {b}");
    assert_eq!(
        masked(floor_at(2.5, 0.0)),
        plain(floor_at(2.5, 0.0)),
        "seen"
    );
    let ramp = [-3.0, -2.5, -2.0].map(|x| stage::sum(masked(floor_at(x, 0.0))));
    assert!(
        ramp.is_sorted() && ramp[0] < ramp[2],
        "a soft edge: {ramp:?}"
    );
    for x in [-1.0, 2.5] {
        scene.emitter(glow(x));
    }
    let glowing = set.shot(&scene);
    let at = |x| Vec3::new(x, 0.8, 1.5);
    assert_eq!(glowing(at(-1.0)), masked(at(-1.0)), "no effect in memory");
    assert!(glowing(at(2.5))[1] > masked(at(2.5))[1] + 40);
}

#[test]
fn the_nearest_lamps_cast_shadows_only_when_asked() {
    let Some(mut set) = set() else { return };
    let mut scene = set.scene(0.0, &[Vec3::new(0.0, 1.0, 0.0)]);
    scene.point_light(PointLight {
        position: Vec3::new(-2.5, 2.0, 0.0),
        colour: [12.0; 3],
        radius: 12.0,
    });
    let without = set.shot(&scene);
    scene.lamp_shadows(LampShadows::default());
    let with = set.shot(&scene);
    let (behind, open) = (floor_at(2.2, 0.0), floor_at(-1.5, 2.0));
    let (dark, bright) = (with(behind), without(behind));
    assert!(
        stage::sum(dark) + 40 < stage::sum(bright),
        "behind the ball {dark:?}, {bright:?} without shadows"
    );
    stage::assert_alike(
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
    let glass = set.gpu.translucent(&Translucent {
        colour: [0.0, 0.0, 0.0, 0.9],
        glow: [0.0; 3],
        edge: 0.0,
    });
    let pane = [Instance::new(
        Mat4::from_translation(toward * 2.8),
        [1.0; 4],
    )];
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
    assert!(
        smoked[2] + 40 < open[2],
        "the pane darkens {open:?} to {smoked:?}"
    );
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
    assert_eq!(behind(top), plain(top), "behind the ball");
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
    set.gpu.render(&plain).unwrap();
    let before = set.gpu.pixels().unwrap();
    let mut dressed = set.scene(3.0, &[Vec3::Y]);
    let ball = set.ball;
    dress(&mut set.gpu, &mut dressed, ball);
    set.gpu.render(&dressed).unwrap();
    assert!(!stage::alike(&set.gpu.pixels().unwrap(), &before));
    set.gpu.render(&plain).unwrap();
    stage::assert_alike(&set.gpu.pixels().unwrap(), &before, "an effect stayed on");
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
    assert!(
        stage::sum(fixed) + 60 < stage::sum(open),
        "a dim ground is brightened: {fixed:?} to {open:?}"
    );
    let near = |got: [u8; 3]| got.iter().zip(open).all(|(a, b)| a.abs_diff(b) <= 6);
    let mut mask = |hidden: usize, texel| {
        let texels = (0..8).map(|at| if at < hidden { texel } else { Visibility::SEEN });
        let area = (Vec2::splat(-8.0), Vec2::splat(16.0));
        scene.visibility(Visibility::new(texels.collect(), (8, 1), area.0, area.1).unwrap());
        set.shot(&scene)(place)
    };
    for texel in [Visibility::UNSEEN, Visibility::REMEMBERED] {
        for hidden in [0, 2, 4, 5] {
            let got = mask(hidden, texel);
            assert!(near(got), "{hidden} of 8 at {texel}: {got:?} for {open:?}");
        }
        for _ in 0..3 {
            mask(8, texel);
        }
        let held = mask(8, Visibility::REMEMBERED);
        assert!(
            stage::sum(held) < stage::sum(open),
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
    let light = Light {
        towards: Vec3::new(0.0, 1.0, -0.01),
        colour: [sun; 3],
    };
    let mut scene = Scene::new(towards_the_sky(), light, [sky; 3], [0.0; 3]);
    for one in emitters {
        scene.emitter(*one);
    }
    scene
}

fn expose(gpu: &mut Gpu, gain: f32) {
    gpu.modules.bloom.intensity = 0.0;
    gpu.modules.exposure.min = gain;
    gpu.modules.exposure.max = gain;
    gpu.modules.exposure.adapt = 1.0;
}

fn exposed(gpu: &mut Gpu, scene: &Scene, gain: f32) -> impl Fn(f32) -> [u8; 3] + use<> {
    expose(gpu, gain);
    gpu.render_ahead(scene).unwrap();
    let image = gpu.pixels().unwrap();
    move |x| stage::pixel(&image, SIZE, &towards_the_sky(), Vec3::X * x)
}

const AIR: SunShafts = SunShafts {
    density: 0.05,
    reach: 10.0,
};

#[test]
fn a_glow_has_the_same_colour_over_the_sky_as_over_a_dark_wall() {
    let Some(mut set) = set() else { return };
    let ghost = set.gpu.translucent(&Translucent {
        colour: [0.0, 0.0, 0.0, 0.2],
        glow: [0.5, 0.2, 0.05],
        edge: 0.0,
    });
    let facing = Mat4::from_translation(Vec3::Z * -10.0)
        * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2)
        * Mat4::from_scale(Vec3::splat(3.0));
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
        let mut shot = |walled: bool| {
            let mut scene = under(*sun, 0.0, emitters);
            scene.look(Look {
                shafts: (*sun > 0.0).then_some(AIR),
                ..Look::default()
            });
            if walled {
                scene.draw(set.floor, set.grey, &[Instance::new(facing, [1.0; 4])]);
            }
            if *haunted {
                scene.translucent(set.ball, ghost, &[Instance::new(Mat4::IDENTITY, [1.0; 4])]);
            }
            exposed(&mut set.gpu, &scene, gain)
        };
        let (sky, wall) = (shot(false), shot(true));
        assert!(stage::sum(wall(0.0)) > 60, "{what} shows");
        for x in [0.0, 0.2, 0.4] {
            let (sky, wall) = (sky(x), wall(x));
            assert!(
                sky.iter().zip(wall).all(|(a, b)| a.abs_diff(b) <= 2),
                "{what}, gain {gain}, {x}: {sky:?} over the sky, {wall:?} over a wall"
            );
        }
    }
}

#[test]
fn smoke_darkens_the_sky_whatever_the_exposure() {
    let Some(mut set) = set() else { return };
    let smoke = puff(Vec3::ZERO, [0.0, 0.0, 0.0, 0.5], Blend::Alpha);
    for gain in [0.25, 1.0, 8.0] {
        let sky = exposed(&mut set.gpu, &unlit(0.3, &[]), gain)(0.0);
        let smoked = exposed(&mut set.gpu, &unlit(0.3, &[smoke]), gain)(0.0);
        assert!(
            stage::sum(smoked) + 60 < stage::sum(sky),
            "gain {gain}: {sky:?} to {smoked:?}"
        );
    }
}

#[test]
fn a_lamp_sees_a_stretched_caster_however_its_mesh_is_turned() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let (vertices, indices) = stage::ball(1.0);
    let ball = gpu.mesh(&vertices, &indices);
    let fibre = gpu.texture(&[255; 4], (1, 1));
    let cloth = gpu.material(&Material {
        colour: [0.5; 3],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.0,
        fibre,
        stylised: Stylised::default(),
    });
    let mut faces = |turn| {
        let light = Light {
            towards: Vec3::Y,
            colour: [1.0; 3],
        };
        let mut scene = Scene::new(Set::eye(ABOVE), light, [0.0; 3], [0.0; 3]);
        let stretched = Mat4::from_translation(Vec3::X * 9.5)
            * Mat4::from_scale(Vec3::new(8.0, 1.0, 1.0))
            * Mat4::from_rotation_z(turn);
        scene.draw(ball, cloth, &[Instance::new(stretched, [1.0; 4])]);
        scene.point_light(PointLight {
            position: Vec3::ZERO,
            colour: [3.0; 3],
            radius: 2.0,
        });
        scene.lamp_shadows(LampShadows::default());
        gpu.render(&scene).unwrap();
        let lamps = ran(&gpu.device)
            .into_iter()
            .filter(|line| line.0 == "lamps");
        lamps.map(|line| line.3).collect::<Vec<_>>()
    };
    let straight = faces(0.0);
    assert_eq!((straight.len(), straight[0]), (6, 1), "{straight:?}");
    for turn in [0.3, std::f32::consts::FRAC_PI_4, 1.2] {
        assert_eq!(faces(turn), straight, "turned by {turn}");
    }
}

#[test]
fn a_particle_falls_smoothly_at_any_drag() {
    let place = |drag, time| {
        let one = Emitter {
            velocity: Vec3::X * 3.0,
            gravity: Vec3::NEG_Y * 9.8,
            drag,
            life: 100.0,
            burst: true,
            time,
            ..puff(Vec3::ZERO, [1.0; 4], Blend::Alpha)
        };
        let [x, y, _] = one.particles()[0].at;
        [f64::from(x), f64::from(y)]
    };
    let stuck = place(f32::MAX, 4.0);
    assert!(stuck.iter().all(|at| at.abs() < 1e-5), "stuck: {stuck:?}");
    let fall = -f64::from(9.8_f32);
    for step in 1..=200_u8 {
        let time = f32::from(step) * 0.02;
        let t = f64::from(time);
        let free = [3.0 * t, fall * t * t * 0.5];
        for drag in [
            0.0, 1e-7, 0.0009, 0.0011, 0.002, 0.01, 0.1, 0.24, 0.26, 1.0, 5.0,
        ] {
            let k = f64::from(drag);
            let want = if drag < 1e-6 {
                free
            } else {
                let slowed = -(-k * t).exp_m1() / k;
                [3.0 * slowed, fall / k * (t - slowed)]
            };
            for (got, want) in place(drag, time).into_iter().zip(want) {
                assert!(
                    (got - want).abs() < 1e-4,
                    "drag {drag} at {time} s: {got} for {want}"
                );
            }
        }
    }
}
