use crate::stage::{self, alike, assert_alike, eye, look, once};
use loom_render::{
    Eye, Gpu, Instance, Look, Mat4, MaterialId, MeshId, Module as _, Scene, Vec3, Water,
    WaterReflections,
};

const SIZE: (u32, u32) = (320, 180);
const FROM: Vec3 = Vec3::new(0.0, 3.0, 8.0);
const POST: Vec3 = Vec3::new(0.0, 1.0, -2.0);

struct Pond {
    gpu: Gpu,
    meshes: [MeshId; 2],
    made: [MaterialId; 2],
}

fn pond() -> Option<Pond> {
    let mut gpu = stage::gpu(SIZE)?;
    let meshes = stage::meshes(&mut gpu);
    let water = gpu.water(&Water {
        wave_speed: 0.0,
        ..Water::default()
    });
    let red = stage::surface(&mut gpu, [0.0; 3], [0.6, 0.0, 0.0], [1.0, 0.0]);
    Some(Pond {
        gpu,
        meshes,
        made: [water, red],
    })
}

fn over_the_water() -> Eye {
    eye(FROM, Vec3::ZERO, SIZE)
}

fn mirror(strength: f32) -> Look {
    let reach = 15.0;
    look(|look| look.reflections = Some(WaterReflections { strength, reach }))
}

impl Pond {
    fn after(&mut self, look: Look, wet: bool, frames: usize) -> Vec<u8> {
        let shots = (0..frames).map(|_| self.seen(over_the_water(), look, wet));
        shots.last().unwrap_or_default()
    }

    fn seen(&mut self, eye: Eye, look: Look, wet: bool) -> Vec<u8> {
        let scene = self.scene(eye, look, wet);
        stage::shot(&mut self.gpu, &scene)
    }

    fn scene(&self, eye: Eye, look: Look, wet: bool) -> Scene {
        let mut scene = self.open(eye, look, wet.then_some(Mat4::IDENTITY));
        self.ball(&mut scene, POST);
        scene
    }

    fn open(&self, eye: Eye, look: Look, water: Option<Mat4>) -> Scene {
        let sun = stage::light(Vec3::Y, [1.0; 3]);
        let mut scene = Scene::new(eye, sun, [0.4; 3], [0.1, 0.1, 0.3]);
        if let Some(place) = water {
            let open = Instance::new(place, [1.0, 1.0, 1.0, 0.0]);
            scene.draw(self.meshes[0], self.made[0], &[open]);
        }
        scene.look(look);
        scene
    }

    fn ball(&self, scene: &mut Scene, at: Vec3) {
        scene.draw(self.meshes[1], self.made[1], &once(at));
    }
}

fn red(image: &[u8], world: Vec3) -> u8 {
    let [red, ..] = stage::pixel(image, SIZE, &over_the_water(), world);
    red
}

fn mirrored(at: Vec3) -> Vec3 {
    let below = at.with_y(-at.y);
    FROM.lerp(below, FROM.y / (FROM.y - below.y))
}

#[test]
fn water_shows_what_stands_by_it_where_a_mirror_would() {
    let Some(mut pond) = pond() else { return };
    let plain = pond.after(Look::default(), true, 3);
    let faint = pond.after(mirror(0.2), true, 3);
    let clear = pond.after(mirror(0.8), true, 3);
    let there = mirrored(POST);
    let [none, some, most] = [&plain, &faint, &clear].map(|image| red(image, there));
    assert!(none + 20 < some && some + 20 < most, "{none} {some} {most}");
    for aside in [Vec3::X * 3.5, Vec3::NEG_X * 3.5, Vec3::Z * 3.5] {
        let [before, after] = [&plain, &clear].map(|image| red(image, there + aside));
        assert!(before.abs_diff(after) <= 1, "{aside}: {before} {after}");
    }
}

#[test]
fn water_with_nothing_by_it_is_as_without_reflections() {
    let Some(mut pond) = pond() else { return };
    let wide = Vec3::new(10.0, 1.0, 10.0);
    let views = [
        ("near", FROM, Vec3::ONE, 0.0),
        ("wide", FROM, wide, 0.0),
        ("far", Vec3::new(0.0, 10.0, 60.0), wide, 0.0),
        ("low and far", Vec3::new(0.0, 1.5, 60.0), wide, 0.0),
        ("high up", Vec3::new(0.0, 10.0, 60.0), wide, 1000.0),
        ("high up and steep", Vec3::new(0.0, 40.0, 5.0), wide, 1000.0),
        ("deep down", FROM, wide, -40.0),
    ];
    for (view, from, size, height) in views {
        let up = Vec3::Y * height;
        let water = Mat4::from_translation(up) * Mat4::from_scale(size);
        let mut seen = |look| {
            let scene = pond.open(eye(from + up, up, SIZE), look, Some(water));
            stage::shot(&mut pond.gpu, &scene);
            stage::shot(&mut pond.gpu, &scene)
        };
        let plain = seen(Look::default());
        for strength in [0.35, 1.0] {
            assert_alike(&seen(mirror(strength)), &plain, view);
        }
    }
}

#[test]
fn a_reflection_never_shows_what_was_behind_the_last_eye() {
    let Some(mut pond) = pond() else { return };
    let plain = pond.after(Look::default(), true, 1);
    let behind = 2.0 * FROM;
    let mut away = pond.scene(eye(FROM, behind, SIZE), mirror(0.8), true);
    pond.ball(&mut away, behind - POST);
    let before = stage::shot(&mut pond.gpu, &away);
    let [red, ..] = stage::pixel(&before, SIZE, &eye(FROM, behind, SIZE), behind - POST);
    assert!(red > 100, "something bright was in view: {red}");
    let turned = pond.seen(over_the_water(), mirror(0.8), true);
    assert_alike(&turned, &plain, "the last frame saw none of this");
}

#[test]
fn a_reflection_needs_water_and_a_last_frame_to_show() {
    let Some(mut pond) = pond() else { return };
    let dry = pond.after(Look::default(), false, 1);
    assert_alike(&pond.after(mirror(0.8), false, 3), &dry, "no water");
    let plain = pond.after(Look::default(), true, 1);
    let first = pond.after(mirror(0.8), true, 1);
    assert_alike(&first, &plain, "nothing was kept yet");
    assert!(!alike(&pond.after(mirror(0.8), true, 1), &plain));
    pond.gpu.device.resize(SIZE);
    let resized = pond.after(mirror(0.8), true, 1);
    assert_alike(&resized, &plain, "after a resize");
}

#[test]
fn a_reflection_stays_in_place_when_the_eye_turns() {
    let Some(mut pond) = pond() else { return };
    let still = pond.after(mirror(0.8), true, 3);
    let turned = eye(FROM, Vec3::X * 1.5, SIZE);
    pond.seen(turned, mirror(0.8), true);
    let back = pond.seen(over_the_water(), mirror(0.8), true);
    for across in [-1.2, -0.6, 0.0, 0.6, 1.2] {
        let there = mirrored(POST + Vec3::X * across);
        let [before, after] = [&still, &back].map(|image| red(image, there));
        assert!(before.abs_diff(after) <= 6, "{across}: {before} {after}");
    }
}

#[test]
fn bug_248_water_that_mirrors_the_sun_sparkles_softly_and_is_never_a_white_sheet() {
    let Some(mut pond) = pond() else { return };
    let sun = stage::light(Vec3::new(0.0, FROM.y, -FROM.z), [3.0; 3]);
    let mut scene = Scene::new(over_the_water(), sun, [0.4; 3], [0.1; 3]);
    let open = Instance::new(loom_render::Mat4::IDENTITY, [1.0, 1.0, 1.0, 0.0]);
    scene.draw(pond.meshes[0], pond.made[0], &[open]);
    let image = stage::shot(&mut pond.gpu, &scene);
    let path = image.chunks(320 * 4).skip(70).take(60);
    let mut path: Vec<u8> = path
        .flat_map(|row| row[145 * 4..180 * 4].iter().step_by(4).copied())
        .collect();
    path.sort_unstable();
    let [middle, bright, most] = [50, 95, 99].map(|share| path[path.len() * share / 100]);
    assert!(
        bright > middle.saturating_add(30),
        "sparkles: {middle}, then {bright}"
    );
    assert!(most < 225, "nearly white: {most}");
}

#[test]
fn a_broken_pixel_of_the_last_frame_is_not_reflected() {
    let Some(mut pond) = pond() else { return };
    let plain = pond.after(Look::default(), true, 1);
    pond.after(mirror(0.8), true, 1);
    let scene = pond.scene(over_the_water(), mirror(0.8), true);
    let mut frame = pond.gpu.device.frame(&scene).unwrap().unwrap();
    let broken = [0, 0x7e].repeat(4 * 320 * 180);
    frame.write(pond.gpu.modules.reflections.seen, &broken);
    pond.gpu.modules.record(&mut frame);
    frame.submit().unwrap();
    assert_alike(&pond.gpu.pixels().unwrap(), &plain, "nothing to show");
}
