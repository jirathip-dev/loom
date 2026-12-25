use crate::effects::expose;
use crate::stage::{self, eye, felt, gpu, once, pane, plush, total_apart};
use glam::camera::rh::proj::directx;
use loom_render::{
    DepthOfField, EnvironmentLight, Eye, Gpu, Instance, Look, Mat4, MaterialId, MeshId,
    Module as _, Scene, Vec3, Water, WaterReflections, Weather,
};
use std::f32::consts::{FRAC_PI_2, PI};

const SIZE: (u32, u32) = (320, 180);
const TICK: f32 = 1.0 / 1_024.0;
const DRY: Weather = Weather {
    rain: 0.0,
    snow: 0.0,
    wet: 0.0,
    lying: 0.0,
};
const WET: Weather = Weather { wet: 1.0, ..DRY };
const SNOWY: Weather = Weather { lying: 1.0, ..DRY };
const BALL: Vec3 = Vec3::new(-2.0, 0.0, 0.0);
const ROOF: Vec3 = Vec3::new(3.0, 2.5, 0.0);

struct Yard {
    gpu: Gpu,
    meshes: [MeshId; 2],
    brown: MaterialId,
    water: MaterialId,
    along: f32,
}

fn yard() -> Option<Yard> {
    let mut gpu = gpu(SIZE)?;
    let meshes = stage::meshes(&mut gpu);
    let brown = felt(&mut gpu.device, [0.3, 0.15, 0.05], 0.0, 0.0);
    let water = gpu.water(&Water::default());
    Some(Yard {
        gpu,
        meshes,
        brown,
        water,
        along: 0.0,
    })
}

fn before_it() -> Eye {
    eye(Vec3::new(0.0, 3.0, 9.0), Vec3::ZERO, SIZE)
}

fn clear(eye: Eye, sun: (Vec3, f32), [sky, ambient]: [f32; 2], weather: Weather) -> Scene {
    let sun = stage::light(sun.0, [sun.1; 3]);
    let mut scene = Scene::new(eye, sun, [sky; 3], [ambient; 3]);
    scene.weather(weather);
    scene
}

impl Yard {
    fn scene(&self, weather: Weather, time: f32) -> Scene {
        let sun = (Vec3::new(0.0, 1.0, 1.0), 1.5);
        let mut eye = before_it();
        eye.view *= Mat4::from_translation(Vec3::NEG_X * self.along);
        let mut scene = clear(eye, sun, [0.2; 2], weather).with_time(time);
        let [flat, ball] = self.meshes;
        let roof = pane(ROOF, 0.0, Vec3::splat(0.12));
        scene.draw(flat, self.brown, &[once(Vec3::ZERO)[0], roof]);
        scene.draw(ball, self.brown, &once(BALL));
        let mut pond = pane(Vec3::new(0.0, 0.05, 4.0), 0.0, Vec3::splat(0.1));
        pond.tint[3] = 0.0;
        scene.draw(flat, self.water, &[pond]);
        scene
    }

    fn seen(&mut self, weather: Weather, time: f32) -> Vec<u8> {
        let scene = self.scene(weather, time);
        stage::shot(&mut self.gpu, &scene)
    }

    fn dropped(&mut self, weather: Weather) {
        let scene = self.scene(weather, 0.0);
        let mut lost = self.gpu.device.frame(&scene).unwrap().unwrap();
        self.gpu.modules.record(&mut lost);
    }

    fn passes(&self) -> Vec<(&'static str, u32)> {
        let ran = self.gpu.recorded().iter();
        let own = ran.filter(|line| ["cover", "falling"].contains(&line.pass));
        own.map(|line| (line.pass, line.triangles)).collect()
    }
}

const FALLS: [Weather; 2] = [Weather { snow: 1.0, ..DRY }, Weather { rain: 1.0, ..DRY }];

fn looks() -> [Look; 3] {
    let focus = stage::look(|look| look.focus = Some(DepthOfField::default()));
    [Look::default(), stage::smooth(), focus]
}

#[test]
fn snow_lies_on_tops_and_rain_darkens_the_ground_but_not_under_a_roof() {
    let Some(mut yard) = yard() else { return };
    let bare = yard.seen(DRY, 0.0);
    assert_eq!(yard.passes(), [], "no weather costs no pass");
    let [white, soaked] = [SNOWY, WET].map(|weather| yard.seen(weather, 0.0));
    let at = |image, at| stage::pixel(image, SIZE, &before_it(), at).map(i32::from);
    let gain = |place| at(&white, place)[2] - at(&bare, place)[2];
    let (open, under) = (Vec3::X * 0.5, ROOF.with_y(0.0));
    let tops = [open, BALL + Vec3::Y * 0.98].map(gain);
    assert!(tops.iter().all(|&gain| gain > 60), "{tops:?}");
    let kept = [BALL + Vec3::new(0.0, 0.1, 0.99), under].map(gain);
    assert!(kept.iter().all(|gain| gain.abs() < 12), "{kept:?}");
    let [dark, dry] = [open, under].map(|place| at(&bare, place)[0] - at(&soaked, place)[0]);
    assert!(dark > 20 && dry.abs() < 6, "{dark} darker, {dry} under it");
}

#[test]
fn the_map_from_above_is_drawn_again_in_turn_after_a_move_and_after_a_dropped_frame() {
    let Some(mut yard) = yard() else { return };
    yard.dropped(SNOWY);
    let [drawn, held] = [0; 2].map(|_| yard.seen(SNOWY, 0.0));
    stage::assert_alike(&drawn, &held, "the map is kept");
    yard.seen(DRY, 0.0);
    let again = yard.seen(SNOWY, 0.0);
    stage::assert_alike(&drawn, &again, "a dropped frame drew no map");
    yard.seen(DRY, 0.0);
    let mut drew = |along: f32| {
        yard.along = along;
        yard.seen(SNOWY, 0.0);
        yard.passes().len()
    };
    let still: Vec<usize> = (0..10).map(|_| drew(0.0)).collect();
    assert_eq!(still, [1, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    assert_eq!([0.5, 6.0, 6.0].map(drew), [0, 1, 0]);
    yard.along = 0.0;
    yard.seen(SNOWY, 0.0);
    yard.along = 6.0;
    yard.dropped(SNOWY);
    let after = yard.seen(SNOWY, 0.0);
    assert_eq!(yard.passes().len(), 1, "the map is drawn for the new place");
    yard.seen(DRY, 0.0);
    let right = yard.seen(SNOWY, 0.0);
    stage::assert_alike(&after, &right, "the snow lies by the new map");
}

#[test]
fn what_falls_is_bounded_keeps_its_place_in_time_and_stays_out_of_the_dry() {
    let Some(mut yard) = yard() else { return };
    let storm = Weather {
        rain: 9.0,
        snow: f32::INFINITY,
        wet: 1.0,
        lying: f32::NAN,
    };
    let first = yard.seen(storm, 0.0);
    let [_, ("falling", 1), (falling, triangles)] = yard.passes()[..] else {
        panic!("{:?}", yard.passes());
    };
    assert_eq!((falling, triangles), ("falling", 18_000));
    let [after, before] =
        [TICK, 4_096.0 - TICK].map(|time| total_apart(&yard.seen(storm, time), &first));
    assert!(
        after > 0 && before < after * 3 / 2,
        "{before}, then {after}"
    );
}

#[test]
fn a_room_is_dry_right_up_to_its_roof_however_thin_and_an_outer_wall_gets_wet() {
    let Some(mut yard) = yard() else { return };
    let eye = eye(Vec3::new(0.0, 1.5, 4.0), Vec3::Y * 1.8, SIZE);
    let on_wall = [2.45, 2.35, 1.0].map(|y| Vec3::new(0.5, y, 0.0));
    let on_ceiling = [0.3, 1.5].map(|z| Vec3::new(0.5, 2.5, z));
    let mut darker = |thick: f32, before: f32, places: &[Vec3]| {
        let middle = Vec3::new(0.0, 2.5, (before - 5.0) / 2.0);
        let wide = Vec3::new(0.5, 1.0, (before + 5.0) / 20.0);
        let wall = pane(Vec3::Y * 1.25, FRAC_PI_2, wide.with_z(0.125));
        let top = pane(middle + Vec3::Y * thick, 0.0, wide);
        let [dry, wet] = [DRY, WET].map(|weather| {
            let mut scene = clear(eye, (Vec3::Y, 0.0), [0.2, 0.6], weather);
            let room = [wall, pane(middle, PI, wide), top];
            scene.draw(yard.meshes[0], yard.brown, &room);
            stage::shot(&mut yard.gpu, &scene)
        });
        let red = |image, at| i32::from(stage::pixel(image, SIZE, &eye, at)[0]);
        let by = places.iter().map(|&at| red(&dry, at) - red(&wet, at));
        by.collect::<Vec<_>>()
    };
    for thick in [0.0, 0.2, 1.0] {
        let inside = darker(thick, 5.0, &[&on_wall[..], &on_ceiling].concat());
        let outside = darker(thick, 0.0, &on_wall);
        let dry = inside.iter().all(|by| by.abs() < 3);
        let wet = outside.iter().all(|by| *by > 15);
        assert!(dry && wet, "{thick} m: {inside:?}, outside {outside:?}");
    }
}

#[test]
fn deep_snow_looks_the_same_whatever_it_lies_on() {
    let Some(mut yard) = yard() else { return };
    let colour = [0.3, 0.15, 0.05];
    let finishes = [[0.9, 0.0], [0.1, 0.0], [0.1, 1.0]];
    let [dull, polished, metal] =
        finishes.map(|finish| stage::surface(&mut yard.gpu, colour, [0.0; 3], finish));
    let velvet = felt(&mut yard.gpu.device, colour, 1.0, 1.0);
    for environment in [None, Some(EnvironmentLight::default())] {
        let mut seen = |weather, material| {
            let sun = (Vec3::new(0.0, 1.0, -1.0), 1.5);
            let mut scene = clear(before_it(), sun, [0.6, 0.1], weather);
            scene.draw(yard.meshes[0], material, &once(Vec3::ZERO));
            scene.look(stage::look(|look| look.environment = environment));
            let image = stage::shot(&mut yard.gpu, &scene);
            stage::pixel(&image, SIZE, &before_it(), Vec3::X * 0.5)
        };
        for (name, other) in [("polish", polished), ("metal", metal), ("velvet", velvet)] {
            let [bare, snowed] = [DRY, SNOWY]
                .map(|weather| stage::apart(&seen(weather, dull), &seen(weather, other)).1);
            let what = format!("{name}, {environment:?}: {bare} apart bare, {snowed} under snow");
            assert!(bare > 5 && snowed <= 1, "{what}");
        }
    }
}

#[test]
fn a_bent_body_and_its_coat_are_dusted_on_top_only_and_go_dark_in_rain() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let (from, to) = (Vec3::new(0.0, 2.6, 4.0), Vec3::new(0.0, 0.8, 0.0));
    let eye = eye(from, to, SIZE);
    for coat in [false, true] {
        let mut along = |weather: Weather, up: Vec3| {
            let mut scene = plush.scene(from, to, SIZE);
            scene.figure(plush.tube(to, plush::BEND, coat));
            scene.weather(weather);
            let image = stage::shot(&mut gpu, &scene);
            let on = (3u8..9).map(|i| to + Vec3::NEG_X * 0.1 * f32::from(i) + up * 0.35);
            on.map(|at| i32::from(stage::pixel(&image, SIZE, &eye, at)[2]))
                .sum::<i32>()
                / 6
        };
        let front = Vec3::new(0.0, -0.3, 0.95);
        let [top, side] = [Vec3::Y, front].map(|up| along(SNOWY, up) - along(DRY, up));
        assert!(top > 15 && side.abs() < 6, "top {top}, side {side}, {coat}");
        let soaked = along(WET, Vec3::Y) - along(DRY, Vec3::Y);
        assert!(soaked < -5, "{soaked}, {coat}");
    }
}

#[test]
fn a_puddle_shows_what_stands_by_it_and_never_the_ground_it_lies_on() {
    let Some(mut yard) = yard() else { return };
    let glow = stage::surface(&mut yard.gpu, [0.0; 3], [0.0, 0.0, 3.0], [1.0, 0.0]);
    let far = eye(Vec3::new(0.0, 1.5, 12.0), Vec3::ZERO, SIZE);
    let mut seen = |eye: Eye, reflects: bool, posts: &[Instance]| {
        let mut scene = clear(eye, (Vec3::Y, 1.5), [0.2; 2], WET);
        scene.draw(yard.meshes[0], yard.brown, &once(Vec3::ZERO));
        scene.draw(yard.meshes[1], glow, posts);
        let [strength, reach] = [1.0, 15.0];
        let mirror = reflects.then_some(WaterReflections { strength, reach });
        scene.look(stage::look(|look| look.reflections = mirror));
        stage::shot(&mut yard.gpu, &scene);
        stage::shot(&mut yard.gpu, &scene)
    };
    let posts = [-4.0, -2.0, 0.0, 2.0, 4.0].map(|x| once(Vec3::new(x, 1.0, 0.0))[0]);
    for eye in [before_it(), far] {
        let mut gap = |posts: &[Instance]| {
            let [with, without] = [true, false].map(|reflects| seen(eye, reflects, posts));
            total_apart(&with, &without)
        };
        let [bare, beside] = [gap(&[]), gap(&posts)];
        assert!(bare < 64 && beside > 10_000, "{bare}, then {beside}");
    }
}

#[test]
fn snow_lies_on_ground_however_far_it_is_below_the_eye() {
    let Some(mut yard) = yard() else { return };
    let wide = pane(Vec3::ZERO, 0.0, Vec3::splat(100.0));
    for height in [40.0, 100.0, 110.0, 400.0] {
        let mut eye = eye(Vec3::new(0.0, height, 0.1), Vec3::ZERO, SIZE);
        eye.proj = directx::perspective(1.0, 16.0 / 9.0, 0.1, 1_000.0);
        let mut scene = clear(eye, (Vec3::Y, 1.0), [0.0, 0.2], SNOWY);
        scene.draw(yard.meshes[0], yard.brown, &[wide]);
        let image = stage::shot(&mut yard.gpu, &scene);
        let blues = [0.0, 0.6].map(|x| stage::pixel(&image, SIZE, &eye, Vec3::X * x * height)[2]);
        assert!(
            blues.iter().all(|blue| *blue > 100),
            "{height} m up: {blues:?}"
        );
    }
}

fn ahead(light: [f32; 2], weather: Weather) -> Scene {
    let eye = eye(Vec3::ZERO, Vec3::NEG_Z, SIZE);
    clear(eye, (Vec3::Y, 0.0), light, weather)
}

fn exposed(gpu: &mut Gpu, mut scene: Scene, look: Look, gain: f32) -> Vec<u8> {
    expose(gpu, gain);
    for look in [Look::default(), look] {
        scene.look(look);
        gpu.render_ahead(&scene).unwrap();
    }
    stage::shot(gpu, &scene)
}

#[test]
fn what_falls_hides_the_sky_and_is_as_bright_as_before_a_wall_in_every_look_and_exposure() {
    let Some(mut yard) = yard() else { return };
    let black = stage::surface(&mut yard.gpu, [0.0; 3], [0.0; 3], [1.0, 0.0]);
    let wall = |x| pane(Vec3::new(x, 0.0, -40.0), FRAC_PI_2, Vec3::splat(5.0));
    for look in looks() {
        let cases = FALLS.map(|falls| [(falls, 1.0), (falls, 16.0)]);
        for (falls, gain) in cases.into_iter().flatten() {
            let mut seen = |weather, walls: &[Instance]| {
                let mut scene = ahead([0.0, 0.05], weather);
                scene.draw(yard.meshes[0], black, walls);
                exposed(&mut yard.gpu, scene, look, gain)
            };
            let what = format!("{look:?}, gain {gain}, {falls:?}");
            let open = seen(falls, &[]);
            let shown = total_apart(&open, &seen(DRY, &[]));
            assert!(shown > 20_000, "{what}: {shown} before the sky");
            for x in [0.0, 50.0] {
                let (_, most) = stage::apart(&open, &seen(falls, &[wall(x)]));
                assert!(most <= 2, "{what}, a wall at {x}: {most} apart");
            }
        }
        let scene = ahead([0.6, 0.0], FALLS[0]);
        let image = exposed(&mut yard.gpu, scene, look, 1.0 / 16.0);
        let (dark, bright) = (image.iter().min().unwrap(), image.iter().max().unwrap());
        assert!(dark + 80 < *bright, "{look:?}: a flake hides no sky");
    }
}
