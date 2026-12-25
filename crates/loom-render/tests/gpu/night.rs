use crate::stage::{self, apart, eye, felt, gpu};
use glam::camera::rh::proj::directx;
use loom_procgen::{Day, DayNow};
use loom_render::{Atmosphere, Eye, Gpu, Mat4, Scene, Vec3};
use std::f32::consts::FRAC_PI_2;

const SIZE: (u32, u32) = (320, 180);
const MIDDLE: usize = (90 * 320 + 160) * 4;

fn sky(gpu: &mut Gpu, eye: Eye, night: f32, moon: Vec3) -> Vec<u8> {
    let moon = stage::light(moon, [0.5, 0.7, 1.1]);
    let scene = Scene::new(eye, moon, [0.02, 0.03, 0.08], [0.1; 3]);
    stage::shot(gpu, &scene.with_night(night).with_moon(true))
}

fn scene_at(now: &DayNow, eye: Eye, cloud_cover: f32) -> Scene {
    let air = Atmosphere {
        horizon: now.horizon,
        fog_density: now.fog * 100.0,
        sun_glow: now.glow * 2.0,
        cloud_cover,
        ..Atmosphere::none()
    };
    Scene::new(
        eye,
        stage::light(now.towards, now.light),
        now.sky,
        now.ambient,
    )
    .with_atmosphere(air)
    .with_night(now.night)
    .with_moon(now.moon)
}

fn lit(image: &[u8]) -> usize {
    let bright = |pixel: &&[u8]| pixel[0].saturating_sub(image[0]) > 30;
    image.chunks(4).filter(bright).count()
}

#[test]
fn stars_and_a_round_moon_come_out_as_night_falls() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let slant = Vec3::new(0.0, 1.0, -1.0);
    let raised = eye(Vec3::ZERO, slant, SIZE);
    let [day, dusk, night] =
        [0.0, 0.5, 1.0].map(|night| lit(&sky(&mut gpu, raised, night, -slant)));
    assert_eq!(day, 0, "a sky by day is as it was");
    assert!(
        night > 20 && dusk < night,
        "{dusk} then {night} star pixels"
    );
    let overhead = Eye {
        view: Mat4::from_rotation_x(-FRAC_PI_2),
        ..raised
    };
    let leaning = Vec3::new(1e-4, 1.0, 0.0);
    for (eye, up) in [(raised, slant), (overhead, Vec3::Y), (overhead, leaning)] {
        let stars = lit(&sky(&mut gpu, eye, 1.0, -up));
        let moonlit = sky(&mut gpu, eye, 1.0, up);
        let moon = lit(&moonlit).saturating_sub(stars);
        assert!((150..2_000).contains(&moon), "{moon} pixels of moon, {up}");
        let [red, _, blue] = [0, 1, 2].map(|part| moonlit[MIDDLE + part]);
        assert!(
            red > 150 && red >= blue,
            "a cream moon: {red}, {blue}, {up}"
        );
    }
}

#[test]
fn clouds_and_fog_stay_as_they_are_when_the_sun_and_the_moon_change_places() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let [ground, _] = stage::meshes(&mut gpu);
    let grey = felt(&mut gpu.device, [0.5; 3], 0.0, 0.0);
    let day = Day::storybook();
    let mut seen = |hour: f32| {
        let west = eye(Vec3::Y, Vec3::new(-10.0, 1.0, 0.0), SIZE);
        let mut scene = scene_at(&day.at(hour), west, 1.0);
        scene.draw(ground, grey, &stage::once(Vec3::ZERO));
        stage::shot(&mut gpu, &scene)
    };
    for change in [day.rises, day.sets] {
        let shots = [-3.0, -1.0, 1.0, 3.0].map(|half| seen(change + half / 240.0));
        for two in shots.windows(2) {
            let [before, after] = [&two[0], &two[1]].map(|shot| shot.split_at(shot.len() / 2));
            let [sky, land] =
                [(before.0, after.0), (before.1, after.1)].map(|(a, b)| apart(a, b).1);
            assert!(
                sky < 8 && land < 8,
                "{change} h: {sky} of sky, {land} of land"
            );
        }
    }
}

#[test]
fn no_shift_by_whole_cells_brings_the_stars_back_onto_themselves() {
    const SIDE: usize = 480;
    const CELL: usize = 16;
    let Some(mut gpu) = gpu((480, 480)) else {
        return;
    };
    let level = eye(Vec3::ZERO, Vec3::X, (480, 480));
    let across = 2.0 * (240.0_f32 / (34.0 * 16.0)).atan();
    let proj = directx::perspective(across, 1.0, 0.1, 100.0);
    let up = Mat4::from_rotation_x(-FRAC_PI_2);
    for view in [up, level.view] {
        let image = sky(&mut gpu, Eye { view, proj }, 1.0, Vec3::NEG_ONE);
        let bright = |x: usize, y: usize| image[(y * SIDE + x) * 4] > image[0].saturating_add(30);
        let stars: Vec<_> = (0..SIDE * SIDE)
            .map(|at| (at % SIDE, at / SIDE))
            .filter(|&(x, y)| bright(x, y))
            .collect();
        for by in (1..=14).map(|cells| cells * CELL) {
            for (right, down) in [(by, 0), (0, by)] {
                let inside = stars.iter().map(|(x, y)| (x + right, y + down));
                let inside: Vec<_> = inside.filter(|(x, y)| x.max(y) < &SIDE).collect();
                let back = inside.iter().filter(|(x, y)| bright(*x, *y)).count();
                assert!(
                    inside.len() > 100 && back * 10 < inside.len(),
                    "{back} of {} star pixels are back, {right} right and {down} down",
                    inside.len()
                );
            }
        }
    }
}

#[test]
fn a_low_sun_wears_no_moon_and_a_low_moon_no_sun() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let day = Day::storybook();
    let (around, within) = (12..59, 8..12);
    for (hour, steps) in [
        (5.75, &around),
        (5.85, &around),
        (19.0, &around),
        (19.2, &around),
        (19.7, &within),
    ] {
        let now = day.at(hour);
        let facing = eye(Vec3::ZERO, now.towards, SIZE);
        let image = stage::shot(&mut gpu, &scene_at(&now, facing, 0.0));
        let green = |right: usize| image[MIDDLE + right * 4 + 1];
        let step = |at| green(at).abs_diff(green(at + 1));
        let most = steps.clone().map(step).max();
        assert!(
            most < Some(4),
            "{hour} h: an edge of {most:?} beside the disc"
        );
    }
}
