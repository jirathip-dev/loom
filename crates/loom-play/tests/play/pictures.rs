use crate::grid::{self, Command, Room, Way};
use crate::toy::{In, Toy, Wrong};
use crate::walk::{self, Yard};
use crate::{at, log};
use loom_play::{Game, Log, Picture, look, play};
use loom_render::Gpu;

const SIZE: (u32, u32) = (96, 64);
const ROUNDED_BYTES: usize = 64;

fn gpu() -> Option<Gpu> {
    let gpu = Gpu::offscreen(SIZE);
    if let Err(why) = &gpu {
        let required = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
        assert!(!required, "LOOM_GPU=required, but: {why}");
        eprintln!("GPU test skipped: {why}; set LOOM_GPU=required to fail instead");
    }
    gpu.ok()
}

fn apart(one: &Picture, other: &Picture) -> usize {
    let bytes = one.pixels.iter().zip(&other.pixels);
    bytes.filter(|(a, b)| a.abs_diff(**b) > 1).count()
}

fn alike(one: &Picture, other: &Picture) -> bool {
    let differ = one.pixels.iter().zip(&other.pixels).filter(|(a, b)| a != b);
    apart(one, other) == 0 && differ.count() <= ROUNDED_BYTES
}

fn seen<G: Game>(on: (&mut Gpu, &mut G::Props), log: &Log<G>, ticks: &[u64]) -> Vec<Picture> {
    let mut pictures = Vec::new();
    let how = at(ticks);
    let played = look::<G>(log, &how, on, |picture| {
        pictures.push(picture);
        Ok(())
    });
    assert_eq!(played.unwrap().hash, play::<G>(log, &how).unwrap().hash);
    pictures
}

#[test]
fn the_grid_is_seen_at_each_tick_asked_for_as_it_is_then() {
    let Some(mut gpu) = gpu() else { return };
    let steps = [(0, Command::Go(Way::South)), (4, Command::Go(Way::South))];
    let log = log::<Room>(grid::Setup::default(), steps);
    let mut props = None;
    let pictures = seen::<Room>((&mut gpu, &mut props), &log, &[6, 0, 1, 4, 4]);
    let drawn: Vec<_> = pictures.iter().map(|it| it.tick).collect();
    assert_eq!(drawn, [0, 1, 4, 6]);
    for picture in &pictures {
        assert_eq!(picture.size, SIZE);
        assert_eq!(picture.pixels.len(), 96 * 64 * 4);
        assert!(picture.png().unwrap().starts_with(b"\x89PNG"));
    }
    let [start, one, same, two] = &pictures[..] else {
        panic!("four pictures");
    };
    assert!(alike(one, same), "nothing moved between ticks 1 and 4");
    assert!(apart(start, one) > 50 && apart(one, two) > 50);
    let alone = seen::<Room>((&mut gpu, &mut props), &log, &[6]);
    assert!(
        alike(&alone[0], two),
        "a picture does not hang on those before"
    );
}

#[test]
fn the_walker_is_seen_where_it_went() {
    let Some(mut gpu) = gpu() else { return };
    let way = walk::Command::Walk { x: 1.0, z: 0.0 };
    let log = log::<Yard>(walk::Setup::default(), [(0, way)]);
    let pictures = seen::<Yard>((&mut gpu, &mut None), &log, &[0, 60]);
    assert!(apart(&pictures[0], &pictures[1]) > 50);
}

#[test]
fn a_game_that_shows_nothing_or_panics_there_is_told_so() {
    let Some(mut gpu) = gpu() else { return };
    let blind = log::<Toy>(Wrong::Nothing, []);
    let why = look::<Toy>(&blind, &at(&[0, 1, 2]), (&mut gpu, &mut ()), |_| Ok(())).unwrap_err();
    assert!(why.to_string().contains("no Game::show"), "{why}");
    let bad = log::<Toy>(Wrong::Panics(In::Show), [(0, 3.0)]);
    let played = look::<Toy>(&bad, &at(&[1, 2]), (&mut gpu, &mut ()), |_| Ok(())).unwrap();
    assert_eq!((played.to, played.hash), (1, None));
    assert!(played.faults[0].says.ends_with("Show at three"));
}

#[test]
fn a_picture_that_cannot_be_kept_ends_the_run() {
    let Some(mut gpu) = gpu() else { return };
    let log = log::<Room>(grid::Setup::default(), []);
    let mut asked = 0;
    let why = look::<Room>(&log, &at(&[0, 1]), (&mut gpu, &mut None), |_| {
        asked += 1;
        Err("the disk is full".into())
    });
    assert_eq!(
        (why.unwrap_err().to_string(), asked),
        ("the disk is full".into(), 1)
    );
}

fn uploads_once<G: Game>(setup: G::Setup) {
    let Some(mut gpu) = gpu() else { return };
    let (log, mut props) = (log::<G>(setup, []), G::Props::default());
    let mut given = || {
        seen::<G>((&mut gpu, &mut props), &log, &[0, 1]);
        (gpu.mesh(&[], &[]), gpu.texture(&[0; 4], (1, 1)))
    };
    let first = format!("{:?}", given());
    let next = first.replace("(1)", "(2)");
    assert_ne!(first, next, "one of each was there, and now two are");
    assert_eq!(format!("{:?}", given()), next);
}

#[test]
fn runs_that_share_their_props_upload_them_once() {
    uploads_once::<Room>(grid::Setup::default());
    uploads_once::<Yard>(walk::Setup::default());
}
