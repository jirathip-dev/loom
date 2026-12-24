use std::collections::BTreeMap;

use loom_render::{Bands, Streamer, Tile, Vec2, Vec3};
use proptest::collection::vec;
use proptest::prelude::*;

const TILES: i16 = 6;

fn expected(origin: (i16, i16), bands: &Bands<u8>, eye: Vec2) -> BTreeMap<(i16, i16), u8> {
    let mut sorted = bands.bands.clone();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut tiles = BTreeMap::new();
    for x in origin.0..origin.0 + TILES {
        for z in origin.1..origin.1 + TILES {
            let centre = (Vec2::new(f32::from(x), f32::from(z)) + 0.5) * bands.tile;
            let distance = centre.distance(eye);
            if let Some((_, lod)) = sorted.iter().find(|band| distance <= band.0) {
                tiles.insert((x, z), *lod);
            }
        }
    }
    tiles
}

proptest! {
    #[test]
    fn prop_a_streamer_draws_what_is_near_and_gives_back_all_it_made(
        origin in (-9..9_i16, -9..9_i16),
        reaches in vec(0.0..90.0_f32, 1..4),
        eyes in vec((-200.0..200.0_f32, -200.0..200.0_f32, any::<bool>()), 1..8),
    ) {
        let bands = Bands {
            tile: 16.0,
            tiles: (TILES, TILES),
            bands: reaches.into_iter().zip(0_u8..).collect(),
        };
        let mut streamer = Streamer::new_with_origin(origin, bands.clone(), |tile: Tile<u8>| tile);
        let mut held: BTreeMap<Tile<u8>, u32> = BTreeMap::new();
        let count = |held: &mut BTreeMap<_, _>, tile| *held.entry(tile).or_insert(0) += 1;
        for (x, z, settled) in eyes {
            let mut gone = Vec::new();
            let made = |tile| {
                count(&mut held, tile);
                tile
            };
            streamer.update(Vec3::new(x, 0.0, z), made, |tile| gone.push(tile));
            for tile in gone {
                prop_assert_eq!(held.remove(&tile), Some(1), "{:?} dropped, not held", tile);
            }
            let near = expected(origin, &bands, Vec2::new(x, z));
            if settled {
                streamer.settle(|tile| {
                    count(&mut held, tile);
                    tile
                });
                prop_assert_eq!(streamer.pending(), 0);
                let drawn = streamer.drawn().map(|(tile, _)| ((tile.x, tile.z), tile.lod));
                prop_assert_eq!(drawn.collect::<BTreeMap<_, _>>(), near);
            } else {
                prop_assert!(streamer.drawn().all(|(tile, _)| near.contains_key(&(tile.x, tile.z))));
            }
            prop_assert!(held.values().all(|&times| times == 1), "a tile was made twice");
        }
        let far = Vec3::splat(1e6);
        streamer.update(far, |tile| tile, |tile| {
            held.remove(&tile);
        });
        prop_assert!(held.is_empty(), "never given back: {:?}", held);
        prop_assert_eq!(streamer.drawn().count(), 0);
    }
}
