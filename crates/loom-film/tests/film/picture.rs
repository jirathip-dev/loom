use crate::film::{self, Props};
use crate::{RATE, SIZE, gpu, made};
use loom_film::{Film, Still, Title};
use loom_render::Gpu;

const ROUNDED_BYTES: usize = 64;

pub fn alike(a: &[u8], b: &[u8]) -> bool {
    let apart: Vec<u8> = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).collect();
    let differ = apart.iter().filter(|by| **by > 0).count();
    a.len() == b.len() && differ <= ROUNDED_BYTES && apart.iter().all(|by| *by <= 1)
}

pub fn shapes() -> Film<Props> {
    film::film(SIZE, 5, &mut film::mixer()).unwrap()
}

pub fn drawn(film: &Film<Props>, gpu: &mut Gpu) -> Vec<Vec<u8>> {
    let mut props = Props::new(gpu);
    film.pictures(gpu, &mut props).map(Result::unwrap).collect()
}

#[test]
fn the_shapes_are_the_same_frames_each_time_and_on_a_new_gpu() {
    let (Some(mut one), Some(mut other)) = (gpu(), gpu()) else {
        return;
    };
    let first = drawn(&shapes(), &mut one);
    assert_eq!(u32::try_from(first.len()), Ok(shapes().frames()));
    let shots: Vec<_> = shapes().moments().map(|now| now.shot).collect();
    let moves = |n: usize| shots[n - 1] == shots[n] && !alike(&first[n - 1], &first[n]);
    assert!((1..first.len()).any(moves), "something moves");
    for again in [drawn(&shapes(), &mut one), drawn(&shapes(), &mut other)] {
        assert_eq!(again.len(), first.len());
        for (n, (a, b)) in first.iter().zip(&again).enumerate() {
            assert!(alike(a, b), "frame {n}");
        }
    }
}

#[test]
fn a_draft_and_the_stills_of_the_shapes_have_their_sizes() {
    let Some(mut gpu) = gpu() else { return };
    let film = shapes();
    let mut props = Props::new(&mut gpu);
    let stills: Vec<Still> = film
        .stills(&mut gpu, &mut props)
        .map(Result::unwrap)
        .collect();
    let ids = stills.iter().map(|still| still.id.as_str());
    assert!(ids.eq(film.shots().iter().map(|shot| shot.id.as_str())));
    assert!(stills.iter().all(|still| still.pixels.len() == 64 * 96 * 4));
    let draft = film.draft();
    let half = draft.pictures(&mut gpu, &mut props).next();
    assert_eq!(half.unwrap().unwrap().len(), 32 * 48 * 4);
}

#[test]
fn a_still_is_the_films_own_frame_with_its_title() {
    let Some(mut gpu) = gpu() else { return };
    let mut film = made(&[("one", 0.4), ("two", 0.5)]);
    let mut title = Title::new((1, 1), vec![255; 4]).unwrap();
    (title.from, title.fade) = (0.6, 0.0);
    film.titles.push(title);
    let frames: Vec<_> = film
        .pictures(&mut gpu, &mut ())
        .map(Result::unwrap)
        .collect();
    let stills: Vec<_> = film.stills(&mut gpu, &mut ()).map(Result::unwrap).collect();
    assert_eq!(
        stills.iter().map(|s| s.moment.frame).collect::<Vec<_>>(),
        [2, 7]
    );
    let middle = (48 * 64 + 32) * 4;
    for (still, titled) in stills.iter().zip([false, true]) {
        let frame = &frames[usize::try_from(still.moment.frame).unwrap()];
        assert!(alike(&still.pixels, frame), "{}", still.id);
        assert_eq!(frame[middle..middle + 3] == [255; 3], titled);
    }
}

#[test]
fn a_still_asked_for_past_the_end_is_the_last_frame() {
    let Some(mut gpu) = gpu() else { return };
    for (asked, frame) in [(9.0, 3), (-1.0, 0), (f32::NAN, 0), (0.2, 2)] {
        let mut late = crate::shot("one", 0.4);
        late.still = asked;
        let film = Film::new(SIZE, RATE, vec![late]).unwrap();
        let still = film.stills(&mut gpu, &mut ()).next().unwrap().unwrap();
        assert_eq!(still.moment.frame, frame, "{asked}");
    }
}

fn middle_row(pixels: &[u8], is: fn([u32; 3]) -> bool) -> f32 {
    let rows = pixels.chunks(64 * 4).zip(0_u8..).flat_map(|(row, y)| {
        let own = |rgba: &&[u8]| is([0, 1, 2].map(|n| u32::from(rgba[n])));
        row.chunks(4).filter(own).map(move |_| f32::from(y))
    });
    let (sum, count) = rows.fold((0.0, 0.0), |(sum, count), y| (sum + y, count + 1.0));
    assert!(count > 0.0, "the ball is in the picture");
    sum / count
}

#[test]
fn a_knock_is_heard_whenever_a_ball_is_seen_to_land() {
    let Some(mut gpu) = gpu() else { return };
    let mut film = film::film(SIZE, 20, &mut film::mixer()).unwrap();
    film.titles.clear();
    let mut props = Props::new(&mut gpu);
    let mut shots = film.shots().iter();
    let bounce = shots.position(|shot| shot.id == "bounce").unwrap();
    let (moments, frames): (Vec<_>, Vec<_>) = film
        .moments()
        .zip(film.pictures(&mut gpu, &mut props).map(Result::unwrap))
        .filter(|(now, _)| now.shot == bounce)
        .map(|(now, frame)| (f64::from(now.at), frame))
        .unzip();
    let balls: [fn([u32; 3]) -> bool; 3] = [
        |[r, g, b]| r > 2 * g && r > 2 * b,
        |[r, g, b]| r > 2 * b && g > 2 * b,
        |[r, g, b]| b > 3 * r && b > g,
    ];
    let mut landed: Vec<usize> = Vec::new();
    for is in balls {
        let rows: Vec<_> = frames.iter().map(|frame| middle_row(frame, is)).collect();
        let lowest = |n: &usize| {
            let above = |other: &f32| *other < rows[*n];
            let before = n.checked_sub(1).and_then(|n| rows.get(n));
            before.is_none_or(above) && rows.get(n + 1).is_some_and(above)
        };
        landed.extend((0..frames.len()).filter(lowest));
    }
    landed.sort_unstable();
    let seen: Vec<_> = landed.iter().map(|n| moments[*n]).collect();
    let mut heard: Vec<_> = film.shots()[bounce].cues.iter().map(|cue| cue.at).collect();
    heard.sort_by(f64::total_cmp);
    assert_eq!(seen, heard);
}
