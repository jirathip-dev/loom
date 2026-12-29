use crate::film::Props;
use crate::picture::{alike, drawn, shapes};
use crate::raw::linear;
use crate::{RATE, SIZE, gpu, made};
use loom_film::{Camera, Film, Moment, Shot, Shutter, Title};
use loom_render::{
    Exposed, Gpu, GpuError, Instance, Light, Mat4, MeshId, Scene, Settings, Vec3, Vertex, Water,
};
use std::ops::Range;

const PIXELS: usize = 64 * 96;

fn opened(gpu: &mut Gpu, which: Range<u32>, shutter: Shutter) -> Vec<(u32, usize, f32)> {
    let mut props = Props::new(gpu);
    let mut seen = Vec::new();
    let film = shapes();
    let done = film.open((gpu, &mut props), which, shutter, |gpu, mut frame| {
        let scenes = frame.scenes(gpu, |_, _| Ok::<(), GpuError>(()))?;
        seen.push((frame.moment.frame, scenes.len(), frame.stops));
        let light = vec![[0.5, 0.5, 0.5, 1.0]; PIXELS];
        let picture = Exposed {
            size: SIZE,
            light: &light,
            front: &vec![[0.0; 3]; PIXELS],
            sky: &vec![[0.0; 3]; PIXELS],
        };
        let own = (frame.moment, frame.stops, &frame.settings);
        film.finished(gpu, own, picture).map(drop)
    });
    done.unwrap();
    seen
}

#[test]
fn a_frame_is_opened_the_same_alone_and_among_others() {
    let Some(mut gpu) = gpu() else { return };
    let shutter = Shutter {
        scenes: 3,
        ..Shutter::default()
    };
    let frames = shapes().frames();
    let all = opened(&mut gpu, 0..frames + 9, shutter);
    let numbers: Vec<_> = all.iter().map(|(frame, ..)| *frame).collect();
    assert_eq!(numbers, (0..frames).collect::<Vec<_>>());
    assert!(all.iter().all(|(_, scenes, _)| *scenes == 3));
    assert!(all.iter().any(|(.., stops)| *stops != 0.0));
    for frame in [0, frames / 2, frames - 1] {
        let alone = opened(&mut gpu, frame..frame + 1, shutter);
        assert_eq!(alone[..], [all[usize::try_from(frame).unwrap()]]);
    }
}

#[test]
fn opening_a_film_leaves_its_draft_as_it_was() {
    let Some(mut gpu) = gpu() else { return };
    let before = drawn(&shapes(), &mut gpu);
    opened(&mut gpu, 3..4, Shutter::default());
    let after = drawn(&shapes(), &mut gpu);
    assert!(before.iter().zip(&after).all(|(a, b)| alike(a, b)));
}

#[test]
fn a_finished_frame_has_the_films_titles_and_an_error_stops_the_film() {
    let Some(mut gpu) = gpu() else { return };
    let mut film = made(&[("one", 0.4), ("two", 0.5)]);
    let mut title = Title::new((1, 1), vec![255; 4]).unwrap();
    (title.from, title.fade) = (0.6, 0.0);
    film.titles.push(title);
    let (light, none) = (vec![[0.0; 4]; PIXELS], vec![[0.0; 3]; PIXELS]);
    let picture = Exposed {
        size: SIZE,
        light: &light,
        front: &none,
        sky: &none,
    };
    let by = gpu.settings();
    for (moment, titled) in film.moments().zip([[false; 6], [true; 6]].concat()) {
        let frame = film
            .finished(&mut gpu, (moment, 0.0, &by), picture)
            .unwrap();
        let middle = (48 * 64 + 32) * 4;
        assert_eq!(frame[middle] == 255, titled, "frame {}", moment.frame);
    }
    let mut asked = 0;
    let shutter = Shutter::default();
    let done = film.open((&mut gpu, &mut ()), 0..RATE, shutter, |_, _| {
        asked += 1;
        Err(GpuError::Readback("no more".into()))
    });
    assert!(done.is_err() && asked == 1);
}

#[test]
fn a_frame_is_finished_at_the_films_size_on_a_gpu_of_another() {
    let (Some(mut gpu), Some(mut linear)) = (gpu(), linear()) else {
        return;
    };
    let film = made(&[("one", 0.1)]);
    let (light, none) = (vec![[0.5, 0.2, 0.1, 1.0]; PIXELS], vec![[0.0; 3]; PIXELS]);
    let picture = Exposed {
        size: SIZE,
        light: &light,
        front: &none,
        sky: &none,
    };
    let now = film.moments().next().unwrap();
    let mut both = || {
        let own = gpu.settings();
        let shown = film.finished(&mut gpu, (now, 0.0, &own), picture);
        let own = linear.settings();
        let raw = film.finished_raw(&mut linear, (now, 0.0, &own), picture);
        for gpu in [&mut gpu, &mut linear] {
            assert_eq!(gpu.shown(), SIZE);
            gpu.resize((32, 32));
        }
        (shown.unwrap(), raw.unwrap())
    };
    let (shown, raw) = both();
    assert_eq!((shown.len(), raw.size()), (PIXELS * 4, SIZE));
    let apart = shown.iter().zip(raw.pixels()).map(|(a, b)| a.abs_diff(b));
    assert!(apart.max().unwrap() <= 2 && shown[0] > shown[2]);
    assert_eq!(both(), (shown, raw), "the last size leaves no trace");
}

fn remeshed() -> Film<Option<MeshId>> {
    let shot = Shot::new("remeshed", 0.5, |gpu, last: &mut Option<MeshId>, now| {
        if let Some(last) = last.take() {
            gpu.free(last);
        }
        let corner = |x, y| Vertex {
            at: [x, y + now.at, 0.0],
            normal: [0.0, 0.0, 1.0],
            uv: [0.0; 2],
            colour: [255; 4],
        };
        let mesh = gpu.mesh(
            &[corner(-1.0, -1.0), corner(1.0, -1.0), corner(0.0, 1.0)],
            &[0, 1, 2],
        );
        *last = Some(mesh);
        let sun = Light {
            towards: Vec3::Y,
            colour: [1.0; 3],
        };
        let eye = Camera::new(Vec3::Z * 4.0, Vec3::ZERO).eye(now.aspect);
        let water = gpu.water(&Water::default());
        let mut scene = Scene::new(eye, sun, [0.5; 3], [0.5; 3]);
        scene.draw(mesh, water, &[Instance::new(Mat4::IDENTITY, [1.0; 4])]);
        scene
    });
    Film::new(SIZE, RATE, vec![shot]).unwrap()
}

#[test]
fn a_shot_that_replaces_its_mesh_is_taken_scene_by_scene() {
    let Some(mut gpu) = gpu() else { return };
    let film = remeshed();
    let mut last = None;
    assert!(film.pictures(&mut gpu, &mut last).all(|own| own.is_ok()));
    let mut heights = Vec::new();
    let shutter = Shutter::default();
    let done = film.open((&mut gpu, &mut last), 1..3, shutter, |gpu, mut frame| {
        heights.extend(frame.scenes(gpu, |gpu, scene| {
            let out = gpu.hand_out(scene)?;
            let (corners, _) = gpu.mesh_back(out.draws[0].mesh)?;
            Ok::<f32, GpuError>(corners[0].at[1])
        })?);
        Ok::<(), GpuError>(())
    });
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(heights.len(), 2 * usize::from(shutter.scenes));
    assert!(heights.is_sorted_by(|a, b| a < b), "{heights:?}");
}

fn flat(shot: &str, secs: f32, set: fn(&mut Gpu, Moment)) -> Shot<()> {
    Shot::new(shot, secs, move |gpu, (), now| {
        set(gpu, now);
        let eye = Camera::new(Vec3::Z, Vec3::ZERO).eye(now.aspect);
        let sun = Light {
            towards: Vec3::Y,
            colour: [0.0; 3],
        };
        Scene::new(eye, sun, [0.5; 3], [0.0; 3])
    })
}

fn moody() -> Film<()> {
    let by_turns = flat("turns", 0.4, |gpu, now| {
        let red = now.at < 0.09;
        gpu.modules
            .grade
            .mood(move |[r, g, _]| if red { [r, 0.0, 0.0] } else { [0.0, g, 0.0] });
        gpu.modules.bloom.intensity = now.at;
    });
    Film::new(SIZE, RATE, vec![by_turns, flat("plain", 0.3, |_, _| ())]).unwrap()
}

fn finished(gpu: &mut Gpu, which: Range<u32>) -> Vec<(Settings, Vec<u8>)> {
    let film = moody();
    let (light, none) = (vec![[0.5, 0.5, 0.5, 1.0]; PIXELS], vec![[0.0; 3]; PIXELS]);
    let picture = Exposed {
        size: SIZE,
        light: &light,
        front: &none,
        sky: &none,
    };
    let mut frames = Vec::new();
    let shutter = Shutter::default();
    let done = film.open((gpu, &mut ()), which, shutter, |gpu, mut frame| {
        let own = (frame.moment, frame.stops, &frame.settings);
        let pixels = film.finished(gpu, own, picture)?;
        frame.scenes(gpu, |_, _| Ok::<(), GpuError>(()))?;
        let own = (frame.moment, frame.stops, &frame.settings);
        assert!(pixels == film.finished(gpu, own, picture)?);
        frames.push((frame.settings, pixels));
        Ok::<(), GpuError>(())
    });
    done.unwrap();
    frames
}

#[test]
fn a_frame_is_finished_by_its_own_drafts_grade_alone_and_among_others() {
    let Some(mut gpu) = gpu() else { return };
    let before = gpu.settings();
    let range = finished(&mut gpu, 0..7);
    assert_eq!(gpu.settings(), before, "the GPU is left as it was");
    let seen = |n: usize| [0, 1, 2].map(|c| range[n].1[c]);
    let [red, green, plain] = [0, 1, 4].map(seen);
    assert!(red[0] > 90 && red[1..] == [0, 0], "{red:?}");
    assert!(green[1] > 90 && green[0] == 0 && green[2] == 0, "{green:?}");
    assert!(plain.iter().all(|c| *c > 90), "{plain:?}");
    for frame in 0..7 {
        let alone = finished(&mut gpu, frame..frame + 1);
        let own = &range[usize::try_from(frame).unwrap()];
        assert!(alone[..] == std::slice::from_ref(own)[..], "frame {frame}");
    }
    let drafts = moody();
    let drafts: Vec<_> = drafts.pictures(&mut gpu, &mut ()).collect();
    let [red, plain] = [0, 4].map(|n: usize| drafts[n].clone().unwrap());
    assert!(red[0] > 0 && red[1] == 0, "the draft has the grade too");
    assert!(plain[1] > 0, "and it ends with its shot");
}
