use crate::modules::ran;
use crate::stage::{self, eye, pane, plush};
use loom_render::{
    DefaultModules, Figure, Gpu, Instance, Look, Mat4, MaterialId, MeshId, Scene, Vec2, Vec3, Wind,
};
use plush::Plush;
use std::f32::consts::FRAC_PI_2;

const SIZE: (u32, u32) = (320, 180);
const WIDE: usize = 320;
const PIXEL: f32 = 0.025;
const LAST: f32 = 5.3;
const LEAN: f32 = 1.4;
const FOOT: f32 = 1.2;
const MARGIN_PIXELS_A_ROW: f32 = 0.05;

struct Walk {
    gpu: Gpu,
    post: MeshId,
    dark: MaterialId,
    plush: Plush,
    time: f32,
}

type Pose = fn(&Walk, &mut Scene, f32);

fn walk(gpu: Option<Gpu>) -> Option<Walk> {
    let mut gpu = gpu?;
    gpu.modules.bloom.intensity = 0.0;
    let (mut at, _, order) = plush::tube();
    let raised = Mat4::from_translation(Vec3::Y * FOOT) * Mat4::from_rotation_z(LEAN);
    for corner in &mut at {
        corner.at = raised.transform_point3(corner.at.into()).to_array();
    }
    Some(Walk {
        post: gpu.mesh(&at, &order),
        dark: stage::surface(&mut gpu, [0.0; 3], [0.02; 3], [1.0, 0.0]),
        plush: plush::plush(&mut gpu),
        gpu,
        time: 0.0,
    })
}

fn at(across: f32, up: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(across * PIXEL, up, 0.0))
}

fn slides(walk: &Walk, scene: &mut Scene, across: f32) {
    let post = Instance::new(at(across, -FOOT), [1.0; 4]);
    scene.draw(walk.post, walk.dark, &[post]);
}

fn sways(walk: &Walk, scene: &mut Scene, across: f32) {
    let post = Instance {
        wobble: across * 0.1,
        sway: 0.15,
        ..Instance::new(at(0.0, -FOOT), [1.0; 4])
    };
    scene.draw(walk.post, walk.dark, &[post]);
}

fn walks(walk: &Walk, scene: &mut Scene, across: f32) {
    let mut figure = coated(walk, across);
    (figure.material, figure.coat) = (walk.dark, None);
    scene.figure(figure);
}

fn bends(walk: &Walk, scene: &mut Scene, across: f32) {
    let mut figure = coated(walk, 0.0);
    (figure.material, figure.coat) = (walk.dark, None);
    figure.palette = vec![Mat4::from_translation(Vec3::Y * -across * PIXEL); 2];
    scene.figure(figure);
}

fn wears(walk: &Walk, scene: &mut Scene, across: f32) {
    scene.figure(coated(walk, across));
}

fn coated(walk: &Walk, across: f32) -> Figure {
    let mut figure = walk.plush.tube(Vec3::ZERO, across * 0.02, true);
    figure.at.place = at(across, 0.0) * Mat4::from_rotation_z(LEAN);
    figure
}

impl Walk {
    fn scene(&self, pose: Pose, across: f32) -> Scene {
        let from = Vec3::Z * 90.0 * PIXEL / (FRAC_PI_2 / 4.0).tan();
        let sun = stage::light(Vec3::new(-0.5, 0.5, 1.0), [2.0; 3]);
        let mut scene = Scene::new(eye(from, Vec3::ZERO, SIZE), sun, [0.6; 3], [0.2; 3]);
        scene.look(stage::smooth());
        pose(self, &mut scene, across);
        scene.with_time(self.time)
    }

    fn seen(&mut self, pose: Pose, speed: f32) -> Vec<Vec<u8>> {
        let frame = |back: u8| {
            let scene = self.scene(pose, LAST - speed * f32::from(back));
            stage::shot(&mut self.gpu, &scene)
        };
        (0..32).rev().map(frame).skip(24).collect()
    }

    fn steps(&mut self, pose: Pose, speed: f32) -> f32 {
        self.seen(pose, speed)
            .iter()
            .map(|image| steps(image))
            .sum::<f32>()
            / 8.0
    }

    fn passes(&mut self, scene: &Scene) -> Option<u32> {
        self.gpu.render(scene).unwrap();
        let motion = ran(&self.gpu).into_iter().find(|line| line.0 == "motion");
        motion.map(|line| line.3)
    }
}

fn unaware(gpu: &mut Gpu) {
    let fresh = DefaultModules::new(&mut gpu.device);
    let modules = std::mem::replace(&mut gpu.modules, fresh);
    let none = gpu.device.blank();
    gpu.modules = DefaultModules {
        settle: modules.settle.with_motion(none),
        ..modules
    };
}

fn steps(image: &[u8]) -> f32 {
    let light = |pixel: &[u8]| (f32::from(pixel[1]) / 255.0).powf(2.2);
    let (sky, dark) = (light(image), image.chunks(4).map(light).fold(1.0, f32::min));
    let covered = |pixel: &[u8]| (sky - light(pixel)) / (sky - dark);
    let row = |y: usize| image.chunks(WIDE * 4).skip(y);
    let across: Vec<f32> = row(90)
        .take(1)
        .flat_map(|row| row.chunks(4).map(covered))
        .collect();
    let on = || (0..WIDE).filter(|x| across[*x] > 0.5);
    let middle = on().sum::<usize>() / on().count();
    let sides = row(65).take(50).map(|row| {
        let (left, right) = row.split_at(middle * 4);
        [left, right].map(|side| side.chunks(4).map(covered).sum::<f32>())
    });
    let sides: Vec<[f32; 2]> = sides.collect();
    let bend = |side: usize| {
        let threes = sides.windows(3);
        threes.map(move |w| (w[0][side] - 2.0 * w[1][side] + w[2][side]).abs())
    };
    bend(0).chain(bend(1)).sum::<f32>() / 96.0
}

#[test]
fn bug_226_what_moves_has_an_outline_as_smooth_as_when_it_stands_still() {
    let Some(mut walk) = walk(stage::gpu(SIZE)) else {
        return;
    };
    let poses: [(&str, Pose); 4] = [
        ("a post slides", slides),
        ("a post sways", sways),
        ("a figure walks", walks),
        ("a figure's bones move", bends),
    ];
    for (what, pose) in poses {
        let still = walk.steps(pose, 0.0);
        for speed in [0.3, 1.0, 2.83] {
            let moving = walk.steps(pose, speed);
            assert!(
                moving <= still + MARGIN_PIXELS_A_ROW,
                "{what} {speed} pixels a frame: {moving} pixels a row, {still} still"
            );
        }
    }
}

#[test]
fn a_coat_that_moves_is_nearer_to_a_still_one_than_without_its_motion() {
    let Some(mut walk) = walk(stage::gpu(SIZE)) else {
        return;
    };
    let mut apart = || {
        let still = walk.seen(wears, 0.0);
        let moving = walk.seen(wears, 2.83);
        let apart = stage::total_apart(&moving[7], &still[7]);
        unaware(&mut walk.gpu);
        apart
    };
    let [aware, unaware] = [apart(), apart()];
    assert!(aware * 2 < unaware, "{aware} aware, {unaware} not");
}

#[test]
fn motion_is_drawn_only_under_smooth_edges_and_only_for_what_moved() {
    let mut walk = walk(Gpu::recording(SIZE).ok()).unwrap();
    let many = |walk: &Walk, across: f32| {
        let mut scene = walk.scene(wears, across);
        slides(walk, &mut scene, across);
        let ground = pane(Vec3::Z * -3.0, FRAC_PI_2, Vec3::ONE);
        scene.draw(walk.plush.ground, walk.dark, &[ground]);
        scene
    };
    let [here, there] = [0.0, 1.0].map(|across| many(&walk, across));
    assert_eq!(walk.passes(&here), None, "nothing was before");
    assert_eq!(walk.passes(&here), None, "still");
    assert_eq!(walk.passes(&there), Some(3), "a post, a body and its coat");
    assert_eq!(walk.passes(&there), None, "still again");
    drop(walk.gpu.device.frame(&here).unwrap());
    assert_eq!(walk.passes(&there), None, "a frame that was dropped");
    let slightly = many(&walk, 1.0 + 1.0 / 256.0);
    assert_eq!(walk.passes(&slightly), None, "less than shows");
    let post = walk.scene(slides, 3.0);
    assert_eq!(walk.passes(&post), Some(1), "no coat");
    let mut plain = many(&walk, 5.0);
    plain.look(Look::default());
    assert_eq!(walk.passes(&plain), None, "without smooth edges");
    assert_eq!(walk.passes(&here), None, "after a frame without them");
    walk.gpu.resize((640, 360));
    assert_eq!(walk.passes(&there), None, "after a resize");
    assert_eq!(walk.passes(&here), Some(3));
}

#[test]
fn the_wind_moves_only_what_it_bends() {
    let mut walk = walk(Gpu::recording(SIZE).ok()).unwrap();
    let mut blown = |sway: f32| {
        let mut runs = None;
        for time in [1.0, 1.1] {
            walk.time = time;
            let mut scene = walk.scene(|_, _, _| {}, 0.0);
            let still = Instance::new(at(0.0, -FOOT), [1.0; 4]);
            scene.draw(walk.post, walk.dark, &[Instance { sway, ..still }]);
            scene.wind(Wind {
                along: Vec2::X,
                speed: 8.0,
                gusts: 1.0,
            });
            runs = walk.passes(&scene);
        }
        runs
    };
    assert_eq!(blown(0.1), Some(1));
    assert_eq!(blown(0.0), None);
}
