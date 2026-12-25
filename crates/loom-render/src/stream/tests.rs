use super::{Bands, Streamer, Tile};
use glam::{Vec2, Vec3};
use std::collections::BTreeSet;
use std::thread;

fn streamer(workers: usize) -> Streamer<u8, Tile<u8>, Tile<u8>> {
    let bands = Bands {
        tile: 1.0,
        tiles: (6, 6),
        bands: vec![(1.0, 0), (3.0, 1)],
    };
    Streamer::with_workers(workers, (0, 0), bands, |tile| tile)
}

#[test]
fn a_target_without_threads_draws_the_same_tiles() {
    let eyes = [Vec3::new(0.5, 0.0, 0.5), Vec3::new(4.5, 0.0, 3.5)];
    let drawn = |workers| {
        let mut streamer = streamer(workers);
        eyes.map(|eye| {
            streamer.update(eye, |tile| tile, drop);
            streamer.settle(|tile| tile);
            assert_eq!(streamer.pending(), 0);
            streamer.drawn().map(|(tile, _)| tile).collect::<Vec<_>>()
        })
    };
    assert_eq!(drawn(0), drawn(2));
}

#[test]
fn without_threads_each_update_builds_one_tile_on_the_callers() {
    let caller = thread::current().id();
    let bands = Bands {
        tile: 1.0,
        tiles: (2, 2),
        bands: vec![(9.0, 0)],
    };
    let mut streamer = Streamer::with_workers(0, (0, 0), bands, move |_: Tile<u8>| {
        assert_eq!(thread::current().id(), caller);
    });
    let left = [(); 6].map(|()| {
        streamer.update(Vec3::ZERO, |tile| tile, drop);
        streamer.pending()
    });
    assert_eq!(left, [3, 2, 1, 0, 0, 0]);
}

#[test]
fn without_threads_a_moving_eye_is_not_left_behind_by_old_tiles() {
    let bands = Bands {
        tile: 1.0,
        tiles: (100, 20),
        bands: vec![(3.0, 0), (6.0, 1)],
    };
    let mut streamer = Streamer::with_workers(0, (0, 0), bands, |tile: Tile<u8>| tile);
    let mut eye = Vec3::new(10.0, 0.0, 10.0);
    for _ in 0..300 {
        eye.x += 0.2;
        streamer.update(eye, |tile| tile, drop);
    }
    let from_eye = |(x, z): (i16, i16)| {
        let centre = Vec2::new(f32::from(x), f32::from(z)) + 0.5;
        centre.distance(Vec2::new(eye.x, eye.z))
    };
    let drawn: BTreeSet<_> = streamer.drawn().map(|(tile, _)| (tile.x, tile.z)).collect();
    let mut close = streamer.cells.keys().filter(|&&at| from_eye(at) <= 2.0);
    assert!(close.all(|at| drawn.contains(at)), "{drawn:?}");
    let left = streamer.pending();
    assert!(left <= 2 * streamer.cells.len(), "{left} pending");
    for _ in 0..left {
        streamer.update(eye, |tile| tile, drop);
    }
    assert_eq!(streamer.pending(), 0);
    assert_eq!(streamer.drawn().count(), streamer.cells.len());
}
