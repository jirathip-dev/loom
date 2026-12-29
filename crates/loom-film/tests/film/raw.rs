use crate::film::Props;
use crate::picture::shapes;
use crate::{RATE, SIZE, gpu};
use loom_film::{Camera, Film, Limit, Raw, Shot, Title};
use loom_render::{Gpu, GpuError, Light, Scene, Vec3};
use std::collections::BTreeSet;
use std::ops::Range;

pub fn linear() -> Option<Gpu> {
    gpu()?;
    Some(Gpu::offscreen_linear(SIZE).unwrap())
}

pub fn raw(gpu: &mut Gpu, which: Range<u32>) -> Vec<(u32, Raw)> {
    let mut props = Props::new(gpu);
    let film = shapes();
    film.raw(gpu, &mut props, which)
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_raw_frame_is_the_films_own_in_finer_steps() {
    let (Some(mut gpu), Some(mut linear)) = (gpu(), linear()) else {
        return;
    };
    let shown = crate::picture::drawn(&shapes(), &mut gpu);
    let raws = raw(&mut linear, 0..u32::MAX);
    assert_eq!(raws.len(), shown.len());
    let mut steps = BTreeSet::new();
    for ((n, raw), (at, shown)) in raws.iter().zip((0..).zip(&shown)) {
        assert_eq!(*n, at);
        let own = raw.pixels();
        let apart = own.chunks(4).zip(shown.chunks(4));
        let apart = apart.flat_map(|(a, b)| (0..3).map(move |c| a[c].abs_diff(b[c])));
        let apart: Vec<u8> = apart.collect();
        let far = apart.iter().filter(|by| **by > 2).count();
        assert!(far < 64, "frame {n}: {far} of {} values", apart.len());
        steps.extend(raw.light().iter().flatten().map(|light| light.to_bits()));
    }
    assert!(steps.len() > 1_000, "{} shades", steps.len());
}

#[test]
fn chosen_raw_frames_are_the_films_own() {
    let Some(mut gpu) = linear() else { return };
    let all = raw(&mut gpu, 0..u32::MAX);
    let frames = shapes().frames();
    assert_eq!(u32::try_from(all.len()), Ok(frames));
    for which in [
        0..1,
        7..9,
        9..18,
        frames - 1..frames + 5,
        frames..frames + 1,
    ] {
        let own: Vec<_> = all
            .iter()
            .filter(|(n, _)| which.contains(n))
            .cloned()
            .collect();
        let again = raw(&mut gpu, which.clone());
        assert_eq!(again.len(), own.len(), "{which:?}");
        for ((n, a), (at, b)) in again.iter().zip(&own) {
            let apart = a.apart(b, Limit::default()).unwrap();
            let rounded = apart.pixels <= 64 && apart.worst < 0.1;
            assert!(n == at && rounded, "{which:?}: {} pixels", apart.pixels);
        }
    }
}

#[test]
fn a_shot_that_ends_before_the_chosen_frames_is_not_drawn() {
    let Some(mut gpu) = linear() else { return };
    let shot = |id: &str| {
        Shot::new(id, 0.2, |_, asked: &mut Vec<u32>, now| {
            asked.push(now.frame);
            let sun = Light {
                towards: Vec3::Y,
                colour: [0.0; 3],
            };
            let eye = Camera::new(Vec3::Z, Vec3::ZERO).eye(now.aspect);
            Scene::new(eye, sun, [0.5; 3], [0.0; 3])
        })
    };
    let film = Film::new(SIZE, RATE, vec![shot("one"), shot("two")]).unwrap();
    for (which, wanted) in [(2..3, vec![2]), (3..4, vec![2, 3]), (1..2, vec![0, 1])] {
        let mut asked = Vec::new();
        let given = film.raw(&mut gpu, &mut asked, which.clone());
        assert_eq!(given.map(Result::unwrap).count(), 1);
        assert_eq!(asked, wanted, "{which:?}");
    }
}

#[test]
fn each_kind_of_gpu_reads_its_own_image_alone() {
    let (Some(mut gpu), Some(mut linear)) = (gpu(), linear()) else {
        return;
    };
    let mut film = shapes();
    film.titles = vec![Title::new((1, 1), vec![255; 4]).unwrap()];
    let mut props = Props::new(&mut gpu);
    let refused = |why| matches!(why, Some(Err(GpuError::Readback(_))));
    assert!(refused(film.raw(&mut gpu, &mut props, 0..1).next()));
    let mut props = Props::new(&mut linear);
    let mut shown = film.pictures(&mut linear, &mut props);
    assert!(matches!(shown.next(), Some(Err(GpuError::Readback(_)))));
}
