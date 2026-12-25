use std::collections::{BTreeMap, BTreeSet};
use std::thread;

use glam::{Vec2, Vec3};

use super::{Bands, Streamer, Tile, near};
use crate::cases::Cases;

type Spot = (i16, i16);

fn scanned(origin: Spot, bands: &Bands<u8>, eye: Vec3) -> BTreeMap<Spot, (f64, u8)> {
    let (tile, mut near) = (f64::from(bands.tile), BTreeMap::new());
    if !(tile.is_finite() && tile > 0.0) {
        return near;
    }
    let mut levels = bands.bands.clone();
    levels.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (dx, dz) in (0..bands.tiles.1).flat_map(|z| (0..bands.tiles.0).map(move |x| (x, z))) {
        let (Some(x), Some(z)) = (origin.0.checked_add(dx), origin.1.checked_add(dz)) else {
            continue;
        };
        let middle = |n: i16| (f64::from(n) + 0.5) * tile;
        let away = (middle(x) - f64::from(eye.x)).hypot(middle(z) - f64::from(eye.z));
        if let Some((_, lod)) = levels.iter().find(|band| away <= f64::from(band.0)) {
            near.insert((x, z), (away, *lod));
        }
    }
    near
}

fn any_bands(cases: &mut Cases) -> Bands<u8> {
    let mut bands = vec![(cases.pick(&[0.0, 9.0, 21.0]), 2), (30.0, 5), (47.0, 9)];
    bands.rotate_left(cases.below(3).into());
    bands.truncate(usize::from(cases.below(3)) + 1);
    Bands {
        tile: cases.pick(&[4.0, 10.0, 16.0]),
        tiles: (cases.pick(&[0, 3, 7]), cases.pick(&[1, 4, 9])),
        bands,
    }
}

#[test]
fn settled_tiles_are_a_scan_of_the_whole_grid_and_none_is_made_or_lost_twice() {
    let mut cases = Cases::new(198);
    for case in 0..60 {
        let (origin, bands) = (
            cases.pick(&[(0, 0), (-3, 2), (-9, -9)]),
            any_bands(&mut cases),
        );
        let coarsest = bands
            .bands
            .iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
            .1;
        let mut streamer = Streamer::new_with_origin(origin, bands.clone(), |tile: Tile<u8>| tile);
        let mut held = BTreeSet::new();
        for step in 0..8 {
            let mut across = || f32::from(cases.below(160)) - 80.3;
            let eye = Vec3::new(across(), 5.0, across());
            let name = format!("case {case}, step {step}: {bands:?} from {origin:?} at {eye}");
            let mut gone = Vec::new();
            streamer.update(eye, |_| panic!("all were taken"), |tile| gone.push(tile));
            let near = scanned(origin, &bands, eye);
            let mut wanted = BTreeSet::new();
            for (&(x, z), &(_, own)) in &near {
                wanted.extend([own, coarsest].map(|lod| Tile { x, z, lod }));
            }
            for tile in gone {
                assert!(held.remove(&tile), "{name}: {tile:?} was not held");
                assert!(!wanted.contains(&tile), "{name}: {tile:?} is in reach");
            }
            assert_eq!(
                streamer.pending(),
                wanted.difference(&held).count(),
                "{name}"
            );
            streamer.settle(|tile| {
                assert!(held.insert(tile), "{name}: {tile:?} twice");
                tile
            });
            assert_eq!(streamer.pending(), 0, "{name}");
            assert_eq!(held, wanted, "{name}");
            let drawn: BTreeMap<_, _> = streamer
                .drawn()
                .map(|(tile, made)| {
                    assert_eq!(tile, *made, "{name}");
                    ((tile.x, tile.z), tile.lod)
                })
                .collect();
            let own: BTreeMap<_, _> = near.iter().map(|(at, (_, lod))| (*at, *lod)).collect();
            assert_eq!(drawn, own, "{name}");
        }
    }
}

#[test]
fn the_coarsest_level_is_asked_for_first_and_the_nearest_of_each_before_the_rest() {
    let bands = Bands {
        tile: 10.0,
        tiles: (5, 1),
        bands: vec![(12.0, 1), (100.0, 7)],
    };
    let mut streamer = Streamer::new(bands.clone(), |tile: Tile<u8>| tile);
    let around = |x: f32| near((0, 0), &bands, Vec2::new(x, 5.0));
    let order = |streamer: &Streamer<u8, Tile<u8>, Tile<u8>>, x| -> Vec<(u8, i16)> {
        let asks = streamer.asks(around(x));
        asks.iter().map(|tile| (tile.lod, tile.x)).collect()
    };
    let coarse = [2, 1, 3, 0, 4].map(|x| (7, x));
    let fine = [2, 1, 3].map(|x| (1, x));
    assert_eq!(order(&streamer, 24.0), [&coarse[..], &fine[..]].concat());
    assert_eq!(
        order(&streamer, 25.0),
        [&coarse[..], &fine[..]].concat(),
        "ties go by tile"
    );
    streamer.update(Vec3::new(24.0, 0.0, 5.0), |tile| tile, |_| ());
    assert_eq!(
        order(&streamer, 24.0),
        [],
        "what is pending is not asked for again"
    );
    streamer.settle(|tile| tile);
    assert_eq!(order(&streamer, 24.0), [], "nor what is ready");
    assert_eq!(order(&streamer, 45.0), [(1, 4)]);
}

#[test]
fn a_grid_without_a_usable_tile_or_band_holds_nothing() {
    let fair = Bands {
        tile: 10.0,
        tiles: (3, 3),
        bands: vec![(50.0, 1)],
    };
    let held = |bands: &Bands<u8>| near((0, 0), bands, Vec2::splat(15.0)).len();
    assert_eq!(held(&fair), 9);
    for wrong in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
        let tile = Bands {
            tile: wrong,
            ..fair.clone()
        };
        assert_eq!(held(&tile), 0, "a tile {wrong} wide");
        let reach = Bands {
            bands: vec![(wrong, 1)],
            ..fair.clone()
        };
        let own = usize::from(wrong == 0.0);
        assert_eq!(held(&reach), own, "a reach of {wrong}");
    }
    let none = Bands {
        bands: Vec::new(),
        ..fair
    };
    assert_eq!(held(&none), 0);
}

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
