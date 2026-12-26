#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

mod blocks;
mod day;
mod fibre;
#[cfg(kani)]
mod invariant_proofs;
mod mesh;
mod model;
mod noise;
mod recipe;
mod sdf;
mod sky;
mod steps;
mod terrain;

pub use blocks::{BlockHit, Blocks, Spot};
pub use day::{Day, DayKey, DayNow};
pub use fibre::{Pixels, fibre_map, height_normal_map};
pub use mesh::{CHUNK_METRES, ChunkData, ChunkKey, Lod, MeshData};
pub use model::{Model, Moves, Shape, SoftPart};
pub use noise::Field;
pub use recipe::{Biome, BiomeId, Climate, Felt, Hem, Map, RecipeError, Relief, River};
pub use sdf::{
    Bake, BakeError, Lattice, Samples, Sdf, sdf_box, sdf_capsule, sdf_intersect, sdf_smooth_min,
    sdf_sphere, sdf_subtract, sdf_union,
};
pub use sky::{Sky, SkyKey, SkyNow};
pub use steps::Steps;
pub use terrain::{BiomeMix, Terrain};
