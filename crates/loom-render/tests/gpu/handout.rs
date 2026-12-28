use crate::stage::{self, assert_alike, ball, gpu, plush, shot, texel};
use loom_render::{
    Atmosphere, Attach, Decal, Emitter, Exposed, Figure, Finish, Gpu, GpuError, HandedCoat,
    Instance, Mat4, Material, MeshId, PbrSurface, Scene, Stylised, SunShafts, Target, TargetSpec,
    Translucent, Triplanar, Vec2, Vec3, Vertex, Water, Weather, Wind, wgpu::TextureFormat,
};
use plush::{BEND, Plush};
use std::f32::consts::{PI, TAU};

const SIZE: (u32, u32) = (320, 200);
const FROM: Vec3 = Vec3::new(0.0, 1.7, 5.0);
const CLOSE: Vec3 = Vec3::new(0.0, 0.9, 1.7);
const TO: Vec3 = Vec3::new(0.0, 0.75, 0.0);
const LYING: Vec3 = Vec3::new(0.0, 0.42, 0.0);

fn with(plush: &Plush, figure: Figure) -> Scene {
    let mut scene = plush.scene(FROM, TO, SIZE);
    scene.figure(figure);
    scene
}

#[test]
fn a_bent_figure_is_handed_out_as_the_mesh_it_is_drawn_as() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let plain = Figure {
        material: plush.floor,
        ..plush.tube(LYING, BEND, false)
    };
    let scene = with(&plush, plain);
    let wanted = shot(&mut gpu, &scene);
    let out = gpu.hand_out(&scene).unwrap();
    let draw = out.draws.iter().find(|draw| draw.bent.is_some()).unwrap();
    let (_, indices) = gpu.mesh_back(draw.mesh).unwrap();
    let bent = gpu.mesh(draw.bent.as_ref().unwrap(), &indices);
    let mut plain = plush.scene(FROM, TO, SIZE);
    plain.draw(bent, draw.material, &out.placed[draw.instances.clone()]);
    gpu.cut();
    assert_alike(&shot(&mut gpu, &plain), &wanted, "the bent mesh");
}

fn ribbons(gpu: &mut Gpu, coat: &HandedCoat) -> MeshId {
    let (mut corners, mut order) = (Vec::new(), Vec::new());
    let rings = usize::try_from(coat.steps + 1).unwrap();
    for fibre in coat.points.chunks(rings) {
        for pair in fibre.windows(2) {
            let first = u32::try_from(corners.len()).unwrap();
            let [from, to] = [0, 1].map(|n| Vec3::new(pair[n][0], pair[n][1], pair[n][2]));
            let side = (to - from).cross(CLOSE - from).normalize_or_zero();
            for (at, wide) in [(from, pair[0][3]), (to, pair[1][3])] {
                for side in [side * wide, side * -wide] {
                    corners.push(stage::vertex(at + side, Vec3::Y, [0.0; 2]));
                }
            }
            order.extend([0, 1, 2, 2, 1, 3, 0, 2, 1, 2, 3, 1].map(|n| first + n));
        }
    }
    gpu.mesh(&corners, &order)
}

fn apart(a: &[u8], b: &[u8]) -> Vec<bool> {
    let far = |(a, b): (&[u8], &[u8])| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 12);
    a.chunks(4).zip(b.chunks(4)).map(far).collect()
}

#[test]
fn a_coat_is_handed_out_where_its_fibres_are_drawn() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let near = |figure| {
        let mut scene = plush.scene(CLOSE, LYING, SIZE);
        scene.figure(figure);
        scene
    };
    let mut covered = |scene: &Scene| {
        gpu.cut();
        shot(&mut gpu, scene)
    };
    let bare = covered(&near(plush.tube(LYING, BEND, false)));
    let furry = near(plush.tube(LYING, BEND, true));
    let drawn = apart(&covered(&furry), &bare);
    let out = gpu.hand_out(&furry).unwrap();
    let [coat] = &out.coats[..] else {
        panic!("one coat, not {}", out.coats.len())
    };
    let rings = usize::try_from(coat.steps + 1).unwrap();
    assert_eq!(coat.material, plush.cloth);
    assert!(coat.colours.len() > 300, "{} fibres", coat.colours.len());
    assert_eq!(coat.points.len(), coat.colours.len() * rings);
    let fur = ribbons(&mut gpu, coat);
    let glow = stage::surface(&mut gpu, [0.0; 3], [0.0, 4.0, 0.0], [1.0, 0.0]);
    let mut again = near(plush.tube(LYING, BEND, false));
    again.draw_shadowless(fur, glow, &stage::once(Vec3::ZERO));
    gpu.cut();
    let laid = shot(&mut gpu, &again);
    let laid: Vec<bool> = laid.chunks(4).map(|p| p[1] > 150 && p[0] < 100).collect();
    let count = |of: &dyn Fn(bool, bool) -> bool| {
        let both = drawn.iter().zip(&laid);
        both.filter(|(a, b)| of(**a, **b)).count()
    };
    let (both, coat_alone) = (count(&|a, b| a && b), count(&|a, b| a && !b));
    assert!(both > 2_000, "{both} pixels of fur in both");
    assert!(
        coat_alone * 5 < both,
        "{coat_alone} drawn and not handed out"
    );
}

fn crowd(gpu: &mut Gpu, plush: &Plush) -> Scene {
    let mut scene = with(plush, plush.tube(LYING, BEND, true));
    let leaf = Instance {
        sway: 0.3,
        ..Instance::new(Mat4::from_translation(TO), [1.0; 4])
    };
    scene.draw(plush.ball, plush.cloth, &[leaf]);
    scene.wind(Wind {
        speed: 6.0,
        ..Wind::default()
    });
    let glass = gpu.translucent(&Translucent {
        colour: [0.5, 0.6, 0.7, 0.4],
        glow: [0.0; 3],
        edge: 0.5,
    });
    scene.translucent(plush.ball, glass, &stage::once(Vec3::X));
    scene.emitter(Emitter::smoke(3, Vec3::ZERO, 5.0));
    let colour = [1.0, 0.0, 0.0, 1.0];
    scene.decal(Decal::ground(Vec3::Z, Vec2::ONE, 0.5, 0.0, colour));
    scene.look(stage::smooth());
    scene
}

#[test]
fn all_of_a_scene_is_handed_out_and_the_next_frame_does_not_notice() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let scene = crowd(&mut gpu, &plush);
    let mut two = |between: bool| {
        gpu.cut();
        shot(&mut gpu, &scene);
        let out = between.then(|| gpu.hand_out(&scene).unwrap());
        (shot(&mut gpu, &scene), out)
    };
    let (wanted, _) = two(false);
    let (after, out) = two(true);
    assert_alike(&after, &wanted, "the frame after");
    let out = out.unwrap();
    let kinds: Vec<_> = out.draws.iter().map(|d| (d.translucent, d.casts)).collect();
    assert_eq!(
        kinds,
        [(false, true), (false, true), (false, true), (true, false)]
    );
    let leaf = &out.placed[out.draws[1].instances.start];
    assert_ne!(leaf.wobble, 0.0, "the wind leans it");
    assert_eq!((out.decals.len(), out.coats.len()), (1, 1));
    assert!((30..=40).contains(&out.particles.len()));
    assert!(!(out.cutaway || out.masked));
    let glass = gpu.finish(out.draws[3].material).unwrap();
    assert!(matches!(glass, Finish::Translucent(own) if own.edge.to_bits() == 0.5_f32.to_bits()));
}

#[test]
fn a_mesh_and_a_texture_come_back_as_they_were_given() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let (vertices, indices) = ball(1.0);
    let mesh = gpu.mesh(&vertices, &indices);
    let (corners, order): (Vec<Vertex>, _) = gpu.mesh_back(mesh).unwrap();
    assert!(corners == vertices && order == indices);
    let texels: Vec<u8> = (0..60).collect();
    let texture = gpu.texture(&texels, (3, 5));
    let back = gpu.texture_back(texture).unwrap().unwrap();
    assert_eq!((back.size, back.texels), ((3, 5), texels));
    gpu.free(mesh);
    assert_eq!(gpu.mesh_back(mesh), Err(GpuError::FreedMesh(mesh)));
}

#[test]
fn a_recording_device_gives_nothing_back() {
    let mut blind = Gpu::recording(SIZE).unwrap();
    let texture = blind.texture(&[255; 4], (1, 1));
    let material = stage::surface(&mut blind, [1.0; 3], [0.0; 3], [1.0, 0.0]);
    let [_, mesh] = stage::meshes(&mut blind);
    let white = Scene::new(
        stage::eye(FROM, TO, SIZE),
        stage::light(Vec3::Y, [0.0; 3]),
        [1.0; 3],
        [0.0; 3],
    );
    blind.render(&white).unwrap();
    let hdr = blind.modules.lit.hdr;
    let scene = *blind.device.frame(&white).unwrap().unwrap().scene();
    let told = [
        ("a scene", blind.hand_out(&white).err()),
        ("its sky", blind.sky_around(&scene, (1, 1)).err()),
        ("a mesh", blind.mesh_back(mesh).err()),
        ("a texture", blind.texture_back(texture).err()),
        ("a target", blind.target_back(hdr).err()),
        ("a material", blind.finish(material).err()),
        ("its exposure", blind.stops().err()),
        ("its pixels", blind.pixels().err()),
    ];
    for (what, why) in told {
        assert!(
            matches!(why, Some(GpuError::Readback(_))),
            "{what}: {why:?}"
        );
    }
}

fn filled_with(gpu: &Gpu, target: Target) -> Option<u8> {
    let texels = gpu.target_back(target).unwrap()?;
    assert_eq!(texels.len(), 5 * 3 * 4);
    let first = texels[0];
    assert!(texels.iter().all(|texel| *texel == first), "{texels:?}");
    Some(first)
}

const EVEN: usize = 5 * 3 * 4;

fn tiles<const N: usize>(gpu: &mut Gpu) -> ([Target; N], Scene) {
    let spec = TargetSpec::fixed("tile", TextureFormat::Rgba8Unorm, (5, 3), 1);
    let scene = Scene::new(
        stage::eye(FROM, TO, SIZE),
        stage::light(Vec3::Y, [0.0; 3]),
        [0.0; 3],
        [0.0; 3],
    );
    ([(); N].map(|()| gpu.device.target(spec)), scene)
}

#[test]
fn a_target_is_filled_in_its_turn_among_the_copies_and_the_passes() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let ([a, b, c, history], scene) = tiles(&mut gpu);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    frame.fill(a, &[1; EVEN]).unwrap();
    frame.copy("copy", a, b);
    frame.keep(a, history);
    frame.fill(a, &[2; EVEN]).unwrap();
    drop(frame.pass("clear", Some(Attach::clear(c)), None));
    frame.copy("copy", c, a);
    frame.fill(c, &[3; EVEN]).unwrap();
    for wrong in [0, 4, EVEN - 1, EVEN + 20] {
        assert!(frame.fill(c, &vec![9; wrong]).is_err(), "{wrong} bytes");
    }
    frame.submit().unwrap();
    let held = [a, b, c, history].map(|target| filled_with(&gpu, target));
    assert_eq!(held, [Some(0), Some(1), Some(3), Some(1)]);
}

#[test]
fn a_kept_image_comes_back_from_its_history_before_the_next_frame_and_after_it() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let ([image, history, other, late], scene) = tiles(&mut gpu);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    frame.fill(history, &[7; EVEN]).unwrap();
    frame.fill(image, &[2; EVEN]).unwrap();
    frame.keep(history, late);
    frame.keep(image, history);
    frame.keep(image, other);
    frame.submit().unwrap();
    let held = |gpu: &Gpu| [image, history, other, late].map(|target| filled_with(gpu, target));
    assert_eq!(held(&gpu), [Some(2), Some(2), Some(2), Some(7)]);
    let frame = gpu.device.frame(&scene).unwrap().unwrap();
    frame.submit().unwrap();
    assert_eq!(held(&gpu), [None, Some(2), Some(2), Some(7)]);
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    frame.fill(image, &[4; EVEN]).unwrap();
    frame.keep(image, history);
    frame.fill(history, &[5; EVEN]).unwrap();
    frame.submit().unwrap();
    assert_eq!(held(&gpu), [Some(4), Some(5), Some(2), Some(7)]);
}

#[test]
fn what_a_resize_took_does_not_come_back() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let (_, scene) = tiles::<0>(&mut gpu);
    gpu.render(&scene).unwrap();
    let hdr = gpu.modules.lit.hdr;
    assert!(gpu.target_back(hdr).unwrap().is_some());
    gpu.resize((64, 32));
    assert_eq!(gpu.target_back(hdr), Ok(None));
}

fn small(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap())
}

fn half(bits: [u8; 2]) -> f32 {
    let bits = u32::from(u16::from_ne_bytes(bits));
    if bits & 0x7C00 == 0 {
        return 0.0;
    }
    f32::from_bits((bits << 13) + (112 << 23))
}

struct Light {
    all: Vec<[f32; 4]>,
    front: Vec<[f32; 3]>,
    sky: Vec<[f32; 3]>,
}

impl Light {
    fn of_the_last_frame(gpu: &Gpu) -> Self {
        let texels = |target| {
            let bytes = gpu.target_back(target).unwrap()?;
            let texels = bytes.as_chunks::<8>().0.iter();
            let texel = |t: &[u8; 8]| std::array::from_fn(|n| half([t[2 * n], t[2 * n + 1]]));
            Some(texels.map(texel).collect::<Vec<[f32; 4]>>())
        };
        let all = texels(gpu.modules.lit.hdr).unwrap();
        let front = texels(gpu.modules.transparent.light);
        let front = front.unwrap_or_else(|| vec![[0.0; 4]; all.len()]);
        let front: Vec<[f32; 3]> = front.iter().map(|[r, g, b, _]| [*r, *g, *b]).collect();
        let open = |(t, front): (&[f32; 4], &[f32; 3])| {
            std::array::from_fn(|n| (t[n] - front[n]).max(0.0) * (1.0 - t[3]))
        };
        let sky = all.iter().zip(&front).map(open).collect();
        Self { all, front, sky }
    }

    fn picture(&self) -> Exposed<'_> {
        Exposed {
            size: SIZE,
            light: &self.all,
            front: &self.front,
            sky: &self.sky,
        }
    }
}

#[test]
fn light_from_elsewhere_is_finished_as_the_frames_own() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    (gpu.modules.exposure.min, gpu.modules.exposure.max) = (0.5, 0.5);
    gpu.modules.bloom.intensity = 0.0;
    let scene = with(&plush, plush.tube(LYING, BEND, false));
    let wanted = shot(&mut gpu, &scene);
    assert_eq!(gpu.stops(), Ok(-1.0));
    let light = Light::of_the_last_frame(&gpu);
    let picture = light.picture();
    let by = gpu.settings();
    let own = gpu.develop(picture, -1.0, &by).unwrap();
    assert_alike(&own, &wanted, "the finished light");
    let brighter = gpu.develop(picture, 0.0, &by).unwrap();
    let [low, sky_low] = [(160, 150), (5, 5)].map(|at| texel(&own, SIZE, at));
    let [high, sky_high] = [(160, 150), (5, 5)].map(|at| texel(&brighter, SIZE, at));
    assert!(stage::sum(high) > stage::sum(low) + 30, "{low:?} {high:?}");
    assert_eq!(sky_low, sky_high, "the sky is not exposed");
    let small = Exposed {
        size: (4, 4),
        ..picture
    };
    assert!(gpu.develop(small, 0.0, &by).is_err());
    let flat = Exposed {
        front: &[],
        ..picture
    };
    assert!(gpu.develop(flat, 0.0, &by).is_err());
    let hdr = Attach::clear(gpu.modules.lit.hdr).target;
    assert_eq!(gpu.target_back(hdr), Ok(None), "it is cut after");
}

#[test]
fn light_is_finished_by_the_settings_it_is_given_and_the_list_keeps_its_own() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let grey = Light {
        all: vec![[0.5, 0.5, 0.5, 1.0]; 320 * 200],
        front: vec![[0.0; 3]; 320 * 200],
        sky: vec![[0.0; 3]; 320 * 200],
    };
    gpu.modules.grade.mood(|[r, ..]| [r, 0.0, 0.0]);
    let red = gpu.settings();
    gpu.modules.grade.mood(|[_, g, _]| [0.0, g, 0.0]);
    (gpu.modules.bloom.intensity, gpu.modules.exposure.max) = (0.5, 3.0);
    let green = gpu.settings();
    let mut seen = |by| texel(&gpu.develop(grey.picture(), 0.0, by).unwrap(), SIZE, (9, 9));
    let shown = [&red, &green, &red].map(&mut seen);
    assert!(shown[0][0] > 90 && shown[0][1] == 0, "{shown:?}");
    assert!(shown[1][0] == 0 && shown[1][1] > 90, "{shown:?}");
    assert_eq!(shown[0], shown[2]);
    assert!(gpu.settings() == green && red != green);
    gpu.set(&red);
    assert_eq!(gpu.settings(), red);
}

#[test]
fn light_that_covers_nothing_is_finished_before_an_empty_sky() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    gpu.modules.bloom.intensity = 0.0;
    let [_, ball] = stage::meshes(&mut gpu);
    let ward = gpu.translucent(&Translucent {
        colour: [0.0; 4],
        glow: [0.2, 0.5, 0.9],
        edge: 0.0,
    });
    let mut dark = |set: &dyn Fn(&mut Scene)| {
        let sun = stage::light(Vec3::Y, [3.0; 3]);
        let mut scene = Scene::new(stage::eye(FROM, TO, SIZE), sun, [0.0; 3], [0.0; 3]);
        set(&mut scene);
        gpu.cut();
        let wanted = shot(&mut gpu, &scene);
        let light = Light::of_the_last_frame(&gpu);
        let by = gpu.settings();
        (gpu.develop(light.picture(), 0.0, &by).unwrap(), wanted)
    };
    let sparks = dark(&|scene| scene.emitter(Emitter::magic(3, TO, 5.0, [1.0; 3])));
    let glow = dark(&|scene| scene.translucent(ball, ward, &stage::once(TO)));
    let shafts = dark(&|scene| {
        scene.look(stage::look(|look| {
            look.shafts = Some(SunShafts {
                density: 0.1,
                ..SunShafts::default()
            });
        }));
    });
    for (what, (own, wanted)) in [("sparks", sparks), ("a glow", glow), ("shafts", shafts)] {
        assert_alike(&own, &wanted, what);
        let seen = own.chunks(4).filter(|p| p[0] > 30).count();
        assert!(seen > 100, "{what}: {seen} pixels are lit");
    }
}

const WILD: [f32; 3] = [f32::NAN, -2.0, 3.0];
const LIT: [f32; 3] = [0.0, 0.0, 3.0];

#[test]
fn a_cloth_and_a_surface_come_back_as_they_are_drawn() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let fibre = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let cloth = |colour, [roughness, fuzz]: [f32; 2], tiles| Material {
        colour,
        sheen: colour,
        roughness,
        fuzz,
        fibre,
        stylised: Stylised {
            triplanar: Some(Triplanar { tiles }),
            ..Stylised::default()
        },
    };
    let own = gpu.material(&cloth(WILD, [f32::NAN, 7.0], -1.0));
    let wanted = cloth([0.0, -2.0, 3.0], [0.0, 1.0], 0.0);
    assert_eq!(gpu.finish(own), Ok(Finish::Material(wanted)));
    let surface = |colour, [roughness, metallic, world_tiles, bump]: [f32; 4]| PbrSurface {
        colour,
        roughness,
        metallic,
        emissive: colour,
        texture: fibre,
        world_tiles,
        bump,
        hemisphere: None,
    };
    let own = gpu.surface(&surface(WILD, [f32::INFINITY, -1.0, f32::NAN, 9.0]));
    let wanted = surface(LIT, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(gpu.finish(own), Ok(Finish::Surface(wanted)));
}

#[test]
fn water_and_glass_come_back_as_they_are_drawn() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let water = |colour, [wave_scale, wave_speed, clarity]: [f32; 3]| Water {
        shallow: colour,
        deep: colour,
        foam: colour,
        wave_scale,
        wave_speed,
        clarity,
    };
    let own = gpu.water(&water(WILD, [-1.0, f32::NAN, 2.0]));
    let wanted = water(LIT, [0.0, 0.0, 1.0]);
    assert_eq!(gpu.finish(own), Ok(Finish::Water(wanted)));
    let glass = |colour, glow, edge| Translucent { colour, glow, edge };
    let own = gpu.translucent(&glass([f32::NAN, -2.0, 3.0, 4.0], WILD, -1.0));
    let wanted = glass([0.0, 0.0, 1.0, 1.0], LIT, 0.0);
    assert_eq!(gpu.finish(own), Ok(Finish::Translucent(wanted)));
}

#[test]
fn the_sky_all_around_is_the_one_the_eye_sees() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let eye = stage::eye(Vec3::ZERO, Vec3::new(0.4, 0.3, 1.0), SIZE);
    let sun = stage::light(Vec3::new(0.3, 0.5, 1.0), [1.0; 3]);
    let day = Atmosphere::clear_day();
    let scene = Scene::new(eye, sun, [0.3, 0.4, 0.6], [0.1; 3]).with_atmosphere(day);
    gpu.modules.bloom.intensity = 0.0;
    gpu.render(&scene).unwrap();
    let hdr = gpu.target_back(gpu.modules.lit.hdr).unwrap().unwrap();
    let out = gpu.hand_out(&scene).unwrap();
    let (wide, tall) = (1024, 512);
    let around = gpu.sky_around(&out.scene, (1024, 512)).unwrap();
    assert_eq!(around.len(), wide * tall);
    let mut most: f32 = 0.0;
    for at in [(20, 20), (160, 100), (300, 40), (90, 180), (240, 150)] {
        let towards = |x: usize, y: usize, z| {
            let [x, y] = [(x, SIZE.0), (y, SIZE.1)].map(|(at, side)| {
                let [at, side] = [at, usize::try_from(side).unwrap()].map(small);
                (at + 0.5) / side * 2.0 - 1.0
            });
            (eye.proj * eye.view)
                .inverse()
                .project_point3(Vec3::new(x, -y, z))
        };
        let way = towards(at.0, at.1, 0.5).normalize();
        let round = (way.z.atan2(way.x) / TAU).rem_euclid(1.0) * small(wide);
        let down = way.y.acos() / PI * small(tall);
        let slot = |at: f32| (0..wide).take_while(|n| small(n + 1) <= at).count();
        let own = around[slot(down) * wide + slot(round)];
        let texel = &hdr[(at.1 * 320 + at.0) * 8..];
        let seen: [f32; 3] = std::array::from_fn(|n| half([texel[2 * n], texel[2 * n + 1]]));
        for (own, seen) in own.into_iter().zip(seen) {
            assert!((own - seen).abs() < 0.03, "{at:?}: {own}, not {seen}");
            most = most.max(seen);
        }
    }
    assert!(most > 0.5, "the sky is lit");
    assert!(gpu.sky_around(&out.scene, (0, 4)).is_err());
    let most = gpu.wgpu().limits().max_buffer_size;
    if most < 1 << 30 {
        let why = gpu.sky_around(&out.scene, (8192, 8192)).unwrap_err();
        let told = why.to_string().contains(&most.to_string());
        assert!(told, "more than a buffer holds: {why}");
    }
}

#[test]
fn rain_and_snow_are_handed_out_where_they_are_drawn() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let dark = |gpu: &mut Gpu, weather| {
        let sun = stage::light(Vec3::Y, [3.0; 3]);
        let mut scene = Scene::new(stage::eye(FROM, TO, SIZE), sun, [0.0; 3], [0.0; 3]);
        scene = scene.with_time(77.0);
        scene.wind(Wind {
            speed: 6.0,
            ..Wind::default()
        });
        scene.weather(weather);
        gpu.cut();
        (shot(gpu, &scene), scene)
    };
    let (rain, snow) = (1.0, 1.0);
    let none = Weather::default();
    for (weather, flake) in [
        (Weather { rain, ..none }, false),
        (Weather { snow, ..none }, true),
    ] {
        let (drawn, scene) = dark(&mut gpu, weather);
        let out = gpu.hand_out(&scene).unwrap();
        assert!(out.falling.len() > 2_000 && out.falling.iter().all(|one| one.flake == flake));
        let (mut corners, mut order) = (Vec::new(), Vec::new());
        for one in &out.falling {
            let first = u32::try_from(corners.len()).unwrap();
            let [at, across, along] = [one.at, one.across, one.along].map(Vec3::from_array);
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                corners.push(stage::vertex(
                    at + across * x + along * y,
                    Vec3::Y,
                    [0.0; 2],
                ));
            }
            order.extend([0, 1, 2, 0, 2, 3].map(|n| first + n));
        }
        let glow = stage::surface(&mut gpu, [0.0; 3], [0.0, 4.0, 0.0], [1.0, 0.0]);
        let mesh = gpu.mesh(&corners, &order);
        let (_, mut again) = dark(&mut gpu, none);
        again.draw_shadowless(mesh, glow, &stage::once(Vec3::ZERO));
        gpu.cut();
        let laid = shot(&mut gpu, &again);
        let seen = |own: &[u8]| {
            own.chunks(4)
                .map(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
                .collect::<Vec<_>>()
        };
        let both: Vec<_> = seen(&drawn).into_iter().zip(seen(&laid)).collect();
        let wet = both.iter().filter(|(drawn, _)| *drawn > 40).count();
        let strays = both
            .iter()
            .filter(|(drawn, laid)| *drawn > 40 && *laid < 20);
        let strays = strays.count();
        assert!(wet > 300, "{wet} pixels of {weather:?}");
        assert!(strays * 50 < wet, "{strays} of {wet} are not handed out");
    }
}
