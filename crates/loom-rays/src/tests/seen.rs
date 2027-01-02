use super::stage::{self, Plush, SMALL};
use crate::{Cast, Live, Rays};
use loom_render::{Device, Flesh, Gpu, Instance, Mat4, MaterialId, MeshId, Module, Scene, Vec3};

const SIDEWAYS: Vec3 = Vec3::new(-1.0, 1.0, 0.0);
const DUSK: u32 = 480;

pub struct Set {
    pub live: Live,
    pub ground: MeshId,
    pub block: MeshId,
    pub grey: MaterialId,
    pub plush: Plush,
}

impl Set {
    pub fn of(mut live: Live) -> Self {
        let (ground, block) = (stage::ground(&mut live, 10.0), stage::block(&mut live));
        let grey = stage::plain(&mut live, [0.5; 3]);
        let plush = stage::plush(&mut live);
        Self {
            live,
            ground,
            block,
            grey,
            plush,
        }
    }

    pub fn traced() -> Option<Self> {
        stage::traced(SMALL).map(Self::of)
    }

    pub fn floor(&self) -> Scene {
        let mut scene = under(SIDEWAYS);
        scene.draw(self.ground, self.grey, &[stage::at(Vec3::ZERO)]);
        scene
    }

    pub fn blocks(&self, all: &[Instance]) -> Scene {
        let mut scene = self.floor();
        scene.draw(self.block, self.grey, all);
        scene
    }

    pub fn cast(&mut self) -> &mut Cast {
        &mut self.live.rays.cast
    }

    pub fn shot(&mut self, scene: &Scene) -> Vec<u8> {
        for _ in 0..4 {
            self.live.render(scene).unwrap();
        }
        self.live.pixels().unwrap()
    }

    pub fn passes(&self) -> Vec<&'static str> {
        self.live.recorded().iter().map(|one| one.pass).collect()
    }

    pub fn reads_the_map(&self) -> bool {
        !self.passes().contains(&"no shadow map")
    }
}

fn under(towards: Vec3) -> Scene {
    let eye = stage::eye(Vec3::new(0.0, 5.0, 6.0), Vec3::ZERO, SMALL);
    stage::sunny(eye, towards)
}

fn dark(image: &[u8]) -> Vec<bool> {
    let sum = |pixel: &[u8]| pixel[..3].iter().map(|c| u32::from(*c)).sum::<u32>();
    image.chunks(4).map(|pixel| sum(pixel) < DUSK).collect()
}

fn count(all: impl Iterator<Item = bool>) -> usize {
    all.filter(|own| *own).count()
}

pub fn apart(a: &[u8], b: &[u8]) -> (usize, usize) {
    let (a, b) = (dark(a), dark(b));
    let unlike = count(a.iter().zip(&b).map(|(a, b)| a != b));
    (count(a.into_iter()), unlike)
}

pub fn astray(a: &[u8], b: &[u8]) -> (usize, usize) {
    let (a, b) = (dark(a), dark(b));
    let wide = usize::try_from(SMALL.0).unwrap();
    let near = |at: usize| {
        let rows = (0..5).filter_map(move |y| (at + y * wide).checked_sub(2 * wide + 2));
        rows.flat_map(|row| row..row + 5)
    };
    let met = |at: usize, own: bool| near(at).any(|by| b.get(by) == Some(&own));
    let astray = count(a.iter().enumerate().map(|(at, own)| !met(at, *own)));
    (count(a.into_iter()), astray)
}

pub fn placed(at: Vec3, by: Mat4) -> Instance {
    Instance::new(Mat4::from_translation(at) * by, [1.0; 4])
}

#[test]
fn a_hard_shape_darkens_the_ground_behind_it_and_not_beside_it() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let scene = set.blocks(&[stage::at(Vec3::Y * 0.5)]);
    for frame in 0..4 {
        set.live.render(&scene).unwrap();
        let image = set.live.pixels().unwrap();
        let eye = stage::eye(Vec3::new(0.0, 5.0, 6.0), Vec3::ZERO, SMALL);
        let light = |x, z| stage::seen(&image, &eye, SMALL, Vec3::new(x, 0.0, z));
        let (behind, beside) = (light(1.0, 0.0), light(1.0, 2.0));
        assert!(
            behind * 3 < beside * 2,
            "frame {frame}: {behind} behind, {beside} beside"
        );
        assert_eq!(set.reads_the_map(), frame == 0, "frame {frame}");
    }
    assert_eq!((set.live.rays.lost().1, set.live.rays.searched()), (0, 2));
}

#[test]
fn every_kind_of_thing_throws_the_shadow_that_the_map_has() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let Some(off) = stage::opened(SMALL, Rays::Off) else {
        return;
    };
    let mut off = Set::of(off);
    *set.cast() = Cast {
        soft: 0.0,
        fibres: false,
        ..Cast::default()
    };
    let middle = Vec3::Y * 0.7;
    let tall = Mat4::from_scale(Vec3::new(0.5, 1.6, 0.5));
    let leans = Instance {
        wobble: 1.2,
        sway: 0.3,
        ..placed(middle, tall)
    };
    let blinks = Instance {
        blink: 1.0,
        ..placed(middle, tall)
    };
    let flat = Mat4::from_rotation_y(1.0) * Mat4::from_scale(Vec3::new(1.5, 1.2, 0.0));
    let turned = Mat4::from_rotation_z(0.6) * Mat4::from_rotation_y(0.5);
    let mirrored = turned * Mat4::from_scale(Vec3::new(-1.0, 1.3, 0.7));
    for (what, one) in [
        ("hard", stage::at(middle)),
        ("turned", placed(middle, turned)),
        ("mirrored", placed(middle, mirrored)),
        ("swaying", leans),
        ("blinking", blinks),
        ("flat", placed(middle, flat)),
        ("small", placed(middle, Mat4::from_scale(Vec3::splat(0.3)))),
    ] {
        let scene = set.blocks(&[one]);
        let (traced, mapped) = (set.shot(&scene), off.shot(&scene));
        let (size, far) = astray(&traced, &mapped);
        assert!(size > 100 && far == 0, "{what}: {far} of {size}");
        assert!(!set.reads_the_map(), "{what}");
    }
    for bend in [0.0, 0.9] {
        let mut scene = set.floor();
        let place = Mat4::from_translation(middle);
        scene.figure(set.plush.figure(place, bend, false));
        let (traced, mapped) = (set.shot(&scene), off.shot(&scene));
        let (size, far) = astray(&traced, &mapped);
        assert!(size > 100 && far == 0, "{bend}: {far} of {size}");
        assert!(!set.reads_the_map(), "a figure bent by {bend}");
    }
}

#[test]
fn a_coat_darkens_the_ground_that_its_body_alone_does_not() {
    let size = (960, 540);
    let Some(live) = stage::traced(size) else {
        return;
    };
    let mut set = Set::of(live);
    let eye = stage::eye(Vec3::new(0.0, 1.6, 1.6), Vec3::new(0.0, 0.3, 0.0), size);
    let mut scene = stage::sunny(eye, Vec3::new(0.0, 1.0, -0.6));
    scene.draw(set.ground, set.grey, &[stage::at(Vec3::ZERO)]);
    let place = Mat4::from_translation(Vec3::new(0.0, 0.45, 0.0));
    let place = place * Mat4::from_scale(Vec3::splat(0.55));
    scene.figure(set.plush.figure(place, 0.4, true));
    let with = set.shot(&scene);
    set.cast().fibres = false;
    let without = set.shot(&scene);
    set.live.rays.effects.shadows = false;
    let mapped = set.shot(&scene);
    let (own, fringe) = apart(&without, &with);
    let (_, unlike) = apart(&without, &mapped);
    let more = apart(&with, &without).0 - own;
    assert!(more * 20 > own, "{more} more pixels than {own}");
    assert!(
        unlike * 3 < fringe,
        "{unlike} unlike the map's, {fringe} of {own}"
    );
}

#[test]
fn light_shines_through_thin_skin_by_rays_as_by_the_map_and_not_past_a_wall() {
    let (Some(live), Some(off)) = (stage::traced(SMALL), stage::opened(SMALL, Rays::Off)) else {
        return;
    };
    let eye = stage::eye(Vec3::Z * 3.0, Vec3::ZERO, SMALL);
    let glow = |live: Live| {
        let mut set = Set::of(live);
        let pores = set.live.texture(&[128, 128, 255, 255], (1, 1));
        let skin = set.live.flesh(&Flesh {
            colour: [0.6; 3],
            scatter: [0.8, 0.5, 0.3],
            roughness: 0.6,
            oil: 0.0,
            pores,
            tiles: 1.0,
            depth: 0.0,
        });
        let ear = Mat4::from_scale(Vec3::new(1.0, 1.0, 0.01));
        let wall = Mat4::from_scale(Vec3::new(3.0, 3.0, 0.1));
        [false, true].map(|walled| {
            let mut scene = stage::sunny(eye, Vec3::NEG_Z);
            scene.draw(set.block, skin, &[placed(Vec3::ZERO, ear)]);
            if walled {
                scene.draw(set.block, set.grey, &[placed(Vec3::NEG_Z, wall)]);
            }
            let image = set.shot(&scene);
            stage::seen(&image, &eye, SMALL, Vec3::new(0.35, 0.1, 0.0))
        })
    };
    let ([free, walled], [usual, blocked]) = (glow(live), glow(off));
    assert!(free > walled + 25, "{free} free, {walled} behind a wall");
    assert!(
        free.abs_diff(usual) <= 6 && walled.abs_diff(blocked) <= 6,
        "{free} {walled}, by the map {usual} {blocked}"
    );
}

#[test]
fn what_moves_whole_throws_its_shadow_from_where_it_stands_now() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let scene = |set: &Set, x: f32| set.blocks(&[stage::at(Vec3::new(x, 0.5, 0.0))]);
    for x in [-2.0, -1.0, 0.0] {
        let moved = scene(&set, x);
        set.live.render(&moved).unwrap();
    }
    let moving = set.live.pixels().unwrap();
    let still = scene(&set, 0.0);
    let (size, far) = astray(&set.shot(&still), &moving);
    assert!(size > 100 && far == 0, "{far} of {size}");
}

#[test]
fn a_thing_that_comes_or_goes_brings_or_takes_its_shadow_in_that_frame() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let floor = set.floor();
    let bare = set.shot(&floor);
    assert_eq!(count(dark(&bare).into_iter()), 0);
    let scene = set.blocks(&[stage::at(Vec3::Y * 0.5)]);
    set.live.render(&scene).unwrap();
    let first = set.live.pixels().unwrap();
    assert!(set.reads_the_map(), "it has no shape yet");
    let (size, unlike) = apart(&set.shot(&scene), &first);
    assert!(size > 100 && unlike * 10 < size, "{unlike} of {size}");
    set.live.render(&floor).unwrap();
    assert_eq!(apart(&set.live.pixels().unwrap(), &bare), (0, 0));
    let block = set.block;
    set.live.free(block);
    assert_eq!(apart(&set.shot(&floor), &bare), (0, 0));
    let world = set.live.rays.world();
    assert_eq!(world.meshes().collect::<Vec<_>>(), [set.ground]);
}

#[test]
fn a_body_past_what_a_frame_may_build_is_shadowed_by_the_map() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let mut scene = set.floor();
    let place = Mat4::from_translation(Vec3::Y * 0.7);
    scene.figure(set.plush.figure(place, 0.4, false));
    let traced = set.shot(&scene);
    assert!(!set.reads_the_map());
    set.cast().most = 0;
    let mapped = set.shot(&scene);
    assert!(set.reads_the_map());
    let (size, far) = astray(&traced, &mapped);
    assert!(size > 100 && far == 0, "{far} of {size}");
}

#[test]
fn a_frame_with_nothing_to_trace_is_drawn_as_without_rays() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let Some(off) = stage::opened(SMALL, Rays::Off) else {
        return;
    };
    let mut off = Set::of(off);
    let empty = under(SIDEWAYS);
    let mut night = under(Vec3::ZERO);
    night.draw(set.ground, set.grey, &[stage::at(Vec3::ZERO)]);
    night.draw(set.block, set.grey, &[stage::at(Vec3::Y * 0.5)]);
    for (what, scene, far) in [
        ("nothing", &empty, 0),
        ("the floor alone", &set.floor(), 0),
        ("no sun", &night, 8),
    ] {
        let (a, b) = (set.shot(scene), off.shot(scene));
        let most = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most <= Some(far), "{what}: {most:?} apart");
    }
}

#[test]
fn the_shadow_stays_through_every_way_to_draw_a_frame() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let scene = set.blocks(&[stage::at(Vec3::Y * 0.5)]);
    let usual = set.shot(&scene);
    let alike = |image: &[u8], what: &str| {
        let (size, unlike) = apart(&usual, image);
        assert!(unlike * 50 < size, "{what}: {unlike} of {size}");
    };
    for _ in 0..6 {
        assert_eq!(set.live.render_ahead(&scene).unwrap().draws, 2);
    }
    alike(&set.live.pixels().unwrap(), "ahead");
    for soft in [f32::NAN, f32::INFINITY, -1.0, 0.0, 9.0] {
        set.cast().soft = soft;
        let (size, unlike) = apart(&usual, &set.shot(&scene));
        let most = if soft > 1.0 && soft.is_finite() {
            size
        } else {
            size / 8
        };
        assert!(unlike <= most, "{soft}: {unlike} of {size}");
    }
    *set.cast() = Cast::default();
    drop(set.live.device.frame(&scene).unwrap());
    alike(&set.shot(&scene), "after a lost frame");
    set.live.render_scale(0.6);
    let (size, unlike) = apart(&usual, &set.shot(&scene));
    assert!(unlike * 5 < size, "drawn smaller: {unlike} of {size}");
    set.live.render_scale(1.0);
    for size in [(1, 1), (7, 300), SMALL] {
        set.live.resize(size);
        set.live.render(&scene).unwrap();
    }
    alike(&set.shot(&scene), "sized back");
    assert_eq!(set.live.rays.lost().1, 0);
}

#[test]
fn a_frame_draws_what_casts_and_lets_go_of_a_freed_mesh() {
    let mut set = Set::of(stage::recorded(SMALL));
    let scene = set.blocks(&[stage::at(Vec3::Y)]);
    let (block, ground) = (set.block, set.ground);
    for (scene, drawn) in [(scene, vec![ground, block]), (set.floor(), vec![ground])] {
        let Live { gpu, rays } = &mut set.live;
        rays.ready(&mut gpu.device);
        let [shade, instead] = rays.targets().unwrap();
        let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
        rays.record(&mut frame);
        assert!(frame.wrote(shade) && !frame.wrote(instead));
        drop(frame);
        let kept: Vec<_> = rays.world().meshes().collect();
        assert_eq!(kept.len(), drawn.len());
        assert!(drawn.iter().all(|mesh| kept.contains(mesh)));
        set.live.free(block);
    }
}

#[test]
fn a_live_frame_on_a_gpu_without_rays_has_every_draw() {
    let mut set = Set::of(Live::new(Device::recording(SMALL).unwrap()));
    assert!(!set.live.rays.able());
    let scene = set.blocks(&[stage::at(Vec3::Y)]);
    let drawn = [Live::render, Live::render_ahead].map(|draw| draw(&mut set.live, &scene));
    assert_eq!(drawn.map(|stats| stats.unwrap().draws), [2, 2]);
}

#[test]
fn without_rays_a_live_frame_is_that_of_a_gpu_to_the_last_bit() {
    let Some(off) = stage::opened(SMALL, Rays::Off) else {
        return;
    };
    assert!(!off.rays.able());
    let mut off = Set::of(off);
    let mut gpu = Gpu::offscreen(SMALL).unwrap();
    let exposure = &mut gpu.modules.exposure;
    (exposure.min, exposure.max) = (1.0, 1.0);
    let (ground, block) = (stage::ground(&mut gpu, 10.0), stage::block(&mut gpu));
    let grey = stage::plain(&mut gpu, [0.5; 3]);
    assert_eq!((ground, block, grey), (off.ground, off.block, off.grey));
    let scene = off.blocks(&[stage::at(Vec3::Y * 0.5)]);
    for _ in 0..3 {
        let usual = gpu.render(&scene).unwrap();
        let own = off.live.render(&scene).unwrap();
        assert_eq!((usual.draws, usual.triangles), (own.draws, own.triangles));
        assert_eq!(gpu.pixels().unwrap(), off.live.pixels().unwrap());
    }
}
