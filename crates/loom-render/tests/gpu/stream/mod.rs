use std::collections::BTreeMap;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;

use loom_core::Seed;
use loom_procgen::{
    Biome, BiomeId, ChunkData, ChunkKey, Climate, Hem, Lod, Map, MeshData, Relief, River, Terrain,
};
use loom_render::{Bands, Streamer, Tile, Vec3};

fn terrain() -> Terrain {
    let biomes = BTreeMap::from([
        (
            BiomeId(1),
            Biome {
                at: Climate {
                    height: 0.3,
                    moisture: 0.3,
                },
                ..Biome::default()
            },
        ),
        (
            BiomeId(2),
            Biome {
                at: Climate {
                    height: 0.7,
                    moisture: 0.7,
                },
                ..Biome::default()
            },
        ),
    ]);
    let map = Map {
        size: (1024, 1024),
        relief: Relief {
            height: 60.0,
            span: 256.0,
            octaves: 4,
        },
        river: River {
            width: 16.0,
            depth: 3.0,
            bend: 120.0,
        },
        hem: Hem {
            width: 48.0,
            rise: 40.0,
        },
        moisture_span: 300.0,
        biomes: biomes.keys().copied().collect(),
    };
    Terrain::new(Seed(0x5EED), &map, &biomes).unwrap()
}

fn key(tile: Tile<Lod>) -> ChunkKey {
    ChunkKey {
        x: tile.x,
        z: tile.z,
        lod: tile.lod,
    }
}

fn mesh_bytes(mesh: &MeshData) -> Vec<u8> {
    [
        bytemuck::cast_slice(&mesh.at),
        bytemuck::cast_slice(&mesh.normal),
        bytemuck::cast_slice(&mesh.uv),
        bytemuck::cast_slice(&mesh.colour),
        bytemuck::cast_slice(&mesh.index),
    ]
    .concat()
}

fn bytes(chunk: &ChunkData) -> Vec<u8> {
    let mut out = mesh_bytes(&chunk.ground);
    if let Some(water) = &chunk.water {
        out.extend(mesh_bytes(water));
    }
    out
}

fn drawn<T: Send + 'static>(streamer: &Streamer<Lod, T, T>) -> BTreeMap<(i16, i16), Lod> {
    streamer
        .drawn()
        .map(|(tile, _)| ((tile.x, tile.z), tile.lod))
        .collect()
}

#[test]
fn moving_the_eye_loads_near_chunks_and_drops_far_ones_with_the_same_bytes_as_this_thread() {
    let land = terrain();
    let built = land.clone();
    let mut streamer = Streamer::new(
        Bands {
            tile: 64.0,
            tiles: (16, 16),
            bands: vec![(200.0, Lod::Far), (64.0, Lod::Near), (128.0, Lod::Mid)],
        },
        move |tile| built.chunk(key(tile)),
    );
    let mut dropped = Vec::new();

    streamer.update(Vec3::new(96.0, 0.0, 96.0), |c| c, |c| dropped.push(c));
    streamer.settle(|c| c);
    let near = drawn(&streamer);
    assert_eq!(near.get(&(1, 1)), Some(&Lod::Near));
    assert_eq!(near.get(&(2, 2)), Some(&Lod::Mid));
    assert_eq!(near.get(&(3, 0)), Some(&Lod::Far));
    assert!(!near.contains_key(&(5, 5)) && !near.contains_key(&(14, 14)));
    assert_eq!(dropped.len(), 0);

    streamer.update(Vec3::new(928.0, 0.0, 928.0), |c| c, |c| dropped.push(c));
    streamer.settle(|c| c);
    let far = drawn(&streamer);
    assert_eq!(far.get(&(14, 14)), Some(&Lod::Near));
    assert!(!far.contains_key(&(1, 1)));
    assert!(dropped.iter().any(|c| (c.key.x, c.key.z) == (1, 1)));

    for (tile, chunk) in streamer.drawn() {
        assert_eq!(chunk.key, key(tile));
        assert_eq!(bytes(chunk), bytes(&land.chunk(key(tile))), "{tile:?}");
    }
}

#[test]
fn a_frame_never_waits_and_draws_the_coarsest_level_until_its_own_is_built() {
    let (open, gate) = channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    let mut streamer = Streamer::new(
        Bands {
            tile: 1.0,
            tiles: (4, 4),
            bands: vec![(1.0, Lod::Near), (10.0, Lod::Far)],
        },
        move |tile: Tile<Lod>| {
            if tile.lod == Lod::Near {
                let _closed = gate.lock().unwrap().recv();
            }
            tile
        },
    );
    let eye = Vec3::new(0.5, 0.0, 0.5);

    while streamer.drawn().count() < 16 {
        streamer.update(eye, |t| t, drop);
        thread::yield_now();
    }
    assert!(streamer.drawn().all(|(tile, _)| tile.lod == Lod::Far));
    assert!(streamer.pending() > 0);

    drop(open);
    streamer.settle(|t| t);
    let lods = drawn(&streamer);
    assert_eq!(lods.get(&(0, 0)), Some(&Lod::Near));
    assert_eq!(lods.get(&(3, 3)), Some(&Lod::Far));
}

#[test]
fn signed_origin_streams_negative_cells_and_drops_out_of_range_tiles() {
    let mut streamer = Streamer::new_with_origin(
        (-4, -4),
        Bands {
            tile: 16.0,
            tiles: (8, 8),
            bands: vec![(16.0, Lod::Near), (32.0, Lod::Far)],
        },
        |tile: Tile<Lod>| tile,
    );
    let mut dropped = Vec::new();

    streamer.update(Vec3::new(-40.0, 0.0, -40.0), |t| t, |t| dropped.push(t));
    streamer.settle(|t| t);
    let neg = drawn(&streamer);
    assert_eq!(neg.get(&(-3, -3)), Some(&Lod::Near));
    assert!(
        neg.keys()
            .all(|&(x, z)| (-4..4).contains(&x) && (-4..4).contains(&z))
    );
    assert!(!neg.contains_key(&(2, 2)));
    assert_eq!(dropped, []);

    streamer.update(Vec3::new(40.0, 0.0, 40.0), |t| t, |t| dropped.push(t));
    streamer.settle(|t| t);
    let pos = drawn(&streamer);
    assert_eq!(pos.get(&(2, 2)), Some(&Lod::Near));
    assert!(!pos.contains_key(&(-3, -3)));
    assert!(dropped.iter().any(|t| (t.x, t.z) == (-3, -3)));
}

#[test]
fn invalid_band_dimensions_yield_no_tiles() {
    let mut streamer = Streamer::new_with_origin(
        (-2, -2),
        Bands {
            tile: 0.0,
            tiles: (4, 4),
            bands: vec![(10.0, Lod::Near)],
        },
        |tile: Tile<Lod>| tile,
    );
    streamer.update(Vec3::ZERO, |t| t, drop);
    streamer.settle(|t| t);
    assert_eq!(streamer.drawn().count(), 0);
}
