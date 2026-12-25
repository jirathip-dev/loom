use std::collections::BTreeMap;
use std::io::Write;
use std::process::Command;

use glam::Vec2;
use loom_core::StateHash;
use loom_procgen::{
    Biome, BiomeId, Climate, Felt, Field, Hem, Map, RecipeError, Relief, River, Terrain,
};
use loom_streams::Seed;

const SEED: Seed = Seed(0x5EED);
const CHILD: &str = "LOOM_PROCGEN_GRID_CHILD";

fn biome(height: f32, moisture: f32) -> Biome {
    Biome {
        at: Climate { height, moisture },
        felt: Felt {
            colour: [height, moisture, 0.5],
            ..Felt::default()
        },
    }
}

fn recipe() -> (Map, BTreeMap<BiomeId, Biome>) {
    let biomes = BTreeMap::from([
        (BiomeId(1), biome(0.3, 0.3)),
        (BiomeId(2), biome(0.3, 0.7)),
        (BiomeId(3), biome(0.7, 0.3)),
        (BiomeId(4), biome(0.7, 0.7)),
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
    (map, biomes)
}

fn terrain() -> Result<Terrain, RecipeError> {
    let (map, biomes) = recipe();
    Terrain::new(SEED, &map, &biomes)
}

fn grid(every: u16) -> impl Iterator<Item = Vec2> {
    let steps = 1024 / every;
    (0..=steps).flat_map(move |j| {
        (0..=steps).map(move |i| Vec2::new(f32::from(i * every), f32::from(j * every)))
    })
}

fn grid_hash(terrain: &Terrain) -> StateHash {
    let bytes: Vec<u8> = grid(4)
        .flat_map(|at| terrain.height(at).to_bits().to_le_bytes())
        .collect();
    StateHash::of(&bytes)
}

#[test]
fn grid_hash_child() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os(CHILD).is_some() {
        writeln!(std::io::stdout(), "grid {}", grid_hash(&terrain()?).0)?;
    }
    Ok(())
}

#[test]
fn the_same_seed_and_recipe_give_the_same_heights_in_two_processes()
-> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "terrain::grid_hash_child",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(CHILD, "1")
        .output()?;
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout)?;
    let theirs = text
        .split_whitespace()
        .skip_while(|word| *word != "grid")
        .nth(1)
        .ok_or("the child printed no grid hash")?;
    assert_eq!(theirs, grid_hash(&terrain()?).0.to_string());

    let (map, biomes) = recipe();
    let other = Terrain::new(Seed(SEED.0 + 1), &map, &biomes)?;
    assert_ne!(grid_hash(&other), grid_hash(&terrain()?));
    Ok(())
}

#[test]
fn every_listed_biome_covers_at_least_a_twentieth_of_the_land() -> Result<(), RecipeError> {
    let terrain = terrain()?;
    let mut count: BTreeMap<BiomeId, u32> = BTreeMap::new();
    let mut land = 0;
    for at in grid(8).filter(|at| terrain.dry(*at)) {
        *count.entry(terrain.biome(at).main).or_default() += 1;
        land += 1;
    }
    for id in recipe().0.biomes {
        let share = count.get(&id).copied().unwrap_or(0);
        assert!(share * 20 >= land, "{id:?} covers {share} of {land}");
    }
    Ok(())
}

#[test]
fn a_flat_terrain_is_level_dry_and_one_biome() {
    let flat = Terrain::flat((256, 128));
    assert_eq!(flat.size(), Vec2::new(256.0, 128.0));
    for at in [Vec2::ZERO, Vec2::new(100.0, 64.0), Vec2::new(256.0, 128.0)] {
        assert!(flat.height(at).abs() < f32::EPSILON);
        assert_eq!(flat.water(at), None);
        assert!(flat.dry(at));
        assert_eq!(flat.biome(at).main, BiomeId::default());
    }
    assert!(!flat.inside(Vec2::new(257.0, 0.0)));
    assert!(flat.dry_line(Vec2::ZERO, Vec2::new(256.0, 128.0)));
}

#[test]
fn a_recipe_that_lists_an_unknown_biome_is_refused() {
    let (mut map, biomes) = recipe();
    map.biomes.push(BiomeId(9));
    assert_eq!(
        Terrain::new(SEED, &map, &biomes).err(),
        Some(RecipeError::UnknownBiome(BiomeId(9)))
    );
}

#[test]
fn invalid_field_inputs_return_neutral_grey() {
    let field = Field::new(Seed(27), 1);
    let neutral = 0.5_f32.to_bits();
    for wavelength in [0.0, -0.0, -7.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(field.sample(Vec2::ONE, wavelength).to_bits(), neutral);
    }
    for bad in [
        Vec2::new(f32::NAN, 0.0),
        Vec2::new(0.0, f32::NAN),
        Vec2::new(f32::INFINITY, 1.0),
        Vec2::new(1.0, f32::NEG_INFINITY),
        Vec2::splat(f32::MAX),
    ] {
        assert_eq!(field.sample(bad, 1.0).to_bits(), neutral);
    }
    assert_eq!(
        field.sample(Vec2::ONE, f32::MIN_POSITIVE).to_bits(),
        neutral
    );
}
