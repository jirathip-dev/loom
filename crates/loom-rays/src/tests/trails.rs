use super::seen::{Set, placed};
use super::stage::{self, SMALL};
use crate::Quality;
use loom_render::{Mat4, Scene, Vec3};

const WIDE: usize = 320;
const REACH: usize = 3;

struct Way {
    what: &'static str,
    step: fn(f32) -> (Vec3, f32, f32),
    frames: [f32; 2],
}

const WAYS: [Way; 7] = [
    Way {
        what: "slow",
        step: |t| (Vec3::X * t * 0.02, 0.0, 0.0),
        frames: [-12.0, 0.0],
    },
    Way {
        what: "fast",
        step: |t| (Vec3::X * t * 0.5, 0.0, 0.0),
        frames: [-6.0, 0.0],
    },
    Way {
        what: "from rest",
        step: |t| (Vec3::X * (t + 1.0).max(0.0) * 0.4, 0.0, 0.0),
        frames: [-12.0, 0.0],
    },
    Way {
        what: "stopped",
        step: |t| (Vec3::X * (t + 1.0).min(0.0) * 0.4, 0.0, 0.0),
        frames: [-8.0, 0.0],
    },
    Way {
        what: "rising",
        step: |t| (Vec3::new(0.0, t * 0.1, t * 0.2), 0.0, 0.0),
        frames: [-5.0, 0.0],
    },
    Way {
        what: "turning",
        step: |t| (Vec3::ZERO, t * 0.3, 0.0),
        frames: [-9.0, 0.0],
    },
    Way {
        what: "passed by the eye",
        step: |t| (Vec3::X * t * 0.2, 0.0, t * 0.15),
        frames: [-9.0, 0.0],
    },
];

fn scene(set: &Set, (at, turn, pan): (Vec3, f32, f32)) -> Scene {
    let aside = Vec3::X * pan;
    let eye = stage::eye(Vec3::new(0.0, 5.0, 6.0) + aside, aside, SMALL);
    let mut scene = stage::sunny(eye, Vec3::new(-1.0, 1.0, 0.0));
    scene.draw(set.ground, set.grey, &[stage::at(Vec3::ZERO)]);
    let block = placed(at + Vec3::Y, Mat4::from_rotation_y(turn));
    scene.draw(set.block, set.grey, &[block]);
    scene
}

fn stray(image: &[u8], truth: &[u8], most: u8) -> (usize, u8) {
    let lit = |image: &[u8]| image.chunks(4).map(|own| own[1]).collect::<Vec<_>>();
    let (image, truth) = (lit(image), lit(truth));
    let off = image.iter().enumerate().map(|(at, own)| {
        let (x, y) = (at % WIDE, at / WIDE);
        let rows = y.saturating_sub(REACH)..(y + REACH + 1).min(truth.len() / WIDE);
        let near = rows.flat_map(|row| {
            let sides = x.saturating_sub(REACH)..(x + REACH + 1).min(WIDE);
            sides.map(move |side| row * WIDE + side)
        });
        let (least, top) = near.fold((u8::MAX, 0), |(least, top), by| {
            (least.min(truth[by]), top.max(truth[by]))
        });
        least.saturating_sub(*own).max(own.saturating_sub(top))
    });
    let off: Vec<u8> = off.filter(|off| *off > most).collect();
    (off.len(), off.into_iter().max().unwrap_or(0))
}

#[test]
fn nothing_that_moves_leaves_a_trail_of_its_shadow() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    for soft in [0.0047, 0.06] {
        set.cast().soft = soft;
        for Way { what, step, frames } in WAYS {
            let end = scene(&set, step(frames[1]));
            set.live.cut();
            set.live.rays.set_quality(Quality::High);
            let truth = set.shot(&end);
            for quality in [Quality::Low, Quality::Medium, Quality::High] {
                set.live.rays.set_quality(quality);
                let mut t = frames[0];
                while t < frames[1] {
                    let on_its_way = scene(&set, step(t));
                    set.live.render(&on_its_way).unwrap();
                    t += 1.0;
                }
                set.live.render(&end).unwrap();
                let image = set.live.pixels().unwrap();
                let (many, worst) = stray(&image, &truth, 6);
                assert!(
                    many == 0,
                    "{what}, soft {soft}, {quality:?}: {many} pixels by up to {worst}"
                );
            }
        }
    }
}
