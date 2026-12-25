# loom-procgen

Recipes in, plain data out: seeded terrain and chunk meshes, soft-part meshes, meshes baked from a caller's
signed distance field, a fibre texture, a sky. No GPU,
no threads, no files, no clock. A game's simulation calls it, so it runs under the determinism lints (D1 to D6,
`../determinism.md`). Names below are decided; exact bounds and private fields are the implementer's. A world
unit is one metre; y is up.

May use: `loom-streams` (`Seed`), `glam`, `libm`, `serde`. Never: threads, a clock, files, `wgpu`.

## Terrain

```rust
pub struct Terrain { /* the seed, the recipe, the biomes; nothing that changes */ }

impl Terrain {
    pub fn new(seed: Seed, map: &Map, biomes: &BTreeMap<BiomeId, Biome>) -> Result<Self, RecipeError>;
    pub fn flat(size: (u32, u32)) -> Self;
    pub fn size(&self) -> Vec2;
    pub fn inside(&self, at: Vec2) -> bool;
    pub fn height(&self, at: Vec2) -> f32;
    pub fn water(&self, at: Vec2) -> Option<f32>;
    pub fn dry(&self, at: Vec2) -> bool;
    pub fn dry_line(&self, from: Vec2, to: Vec2) -> bool;
    pub fn biome(&self, at: Vec2) -> BiomeMix;
    pub fn chunk(&self, key: ChunkKey) -> ChunkData;
}

pub struct BiomeMix { pub main: BiomeId, pub other: BiomeId, pub blend: f32 }

pub const CHUNK_METRES: u32 = 64;
pub struct ChunkKey { pub x: i16, pub z: i16, pub lod: Lod }
pub enum Lod { Near, Mid, Far }
pub struct ChunkData { pub key: ChunkKey, pub ground: MeshData, pub water: Option<MeshData> }

pub struct MeshData {
    pub at: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    pub uv: Vec<Vec2>,
    pub colour: Vec<[u8; 4]>,
    pub index: Vec<u32>,
}
pub struct Pixels { pub size: (u32, u32), pub rgba: Vec<u8> }
```

- `height` is layered noise from the seed, shaped by the recipe: relief, a carved river channel, and a rim
  that rises at every edge so the horizon is land, not void.
- `water` is the water's surface height where `at` is in the channel. `dry` is inside and not water.
- `biome` is the nearest two biomes in (height, moisture) space, so a new biome is new data and no code.
- `Lod`: samples 1 m, 2 m and 4 m apart. Each chunk mesh carries a skirt, so levels meet without a crack.
- `Terrain::flat` is height 0, one biome, no water.
- A `Terrain` is made once from the seed and the recipe and never saved: a load makes it again.

## Ground that can be raised: `Steps`

```rust
pub struct Steps { pub tile: f32, pub soft: f32 }
impl Steps {
    pub fn tile_at(self, at: Vec2) -> [i32; 2];
    pub fn centre(self, tile: [i32; 2]) -> Vec2;
    pub fn height(self, level: impl Fn([i32; 2]) -> f32, at: Vec2) -> f32;
    pub fn normal(self, level: impl Fn([i32; 2]) -> f32, at: Vec2) -> Vec3;
    pub fn mesh(self, low: [i32; 2], count: [u16; 2], level: .., paint: ..) -> MeshData;
}
```

- Square tiles, each flat at its own height, that meet in soft slopes `soft` of a tile wide on each side of an edge.
  It holds no heights: the caller keeps them, hands them in as `level`, and may change one at any time.
- `height` is what the mesh is made from, so what a body stands on (`loom-core`'s `Body`) is what is drawn. A changed
  tile moves the ground up to half a tile beyond its own edges: mesh the pieces that hold it and its neighbours again.
- `mesh` puts its rows where the slopes are and only one across the flat. Two pieces side by side share their edge
  and its normals exactly. `paint` gives each vertex its colour from its place and normal.

## Recipes

`Map`, `Biome`, `Model`, `Sky` and `fibre_map` are built.

Plain `serde` types; the caller reads them from wherever it keeps its data.

```rust
pub struct Map {
    pub size: (u32, u32),
    pub relief: Relief,               // height, span, octaves
    pub river: River,                 // width, depth, bend
    pub hem: Hem,                     // width, rise
    pub moisture_span: f32,
    pub biomes: Vec<BiomeId>,
}
pub struct Biome { pub at: Climate, pub felt: Felt }   // Climate: height and moisture, each 0 to 1
pub struct Felt { pub colour: [f32; 3], pub sheen: [f32; 3], pub roughness: f32, pub fuzz: f32 }

pub struct Model { pub parts: Vec<SoftPart> }
pub struct SoftPart { pub name: String, pub shape: Shape, pub at: Vec3, pub felt: Felt, pub moves: Moves }
pub enum Shape { Ball { radius: Vec3 }, Roll { radius: f32, length: f32 }, Patch { size: Vec2 } }
pub struct Moves { pub hop: f32, pub squash: f32, pub wobble: f32 }

pub struct Sky { pub keys: Vec<SkyKey> }
pub struct SkyKey { pub at: f32, pub light: [f32; 3], pub sky: [f32; 3], pub ambient: [f32; 3] }
pub struct SkyNow { pub towards: Vec3, pub light: [f32; 3], pub sky: [f32; 3], pub ambient: [f32; 3] }
pub struct Day { pub keys: Vec<DayKey>, pub rises: f32, pub sets: f32 }
pub struct DayKey { pub at: f32, pub light: [f32; 3], pub sky: [f32; 3], pub ambient: [f32; 3], pub horizon: [f32; 3], pub fog: f32, pub glow: f32, pub night: f32 }
pub struct DayNow { pub towards: Vec3, pub light: [f32; 3], pub sky: [f32; 3], pub ambient: [f32; 3], pub horizon: [f32; 3], pub fog: f32, pub glow: f32, pub night: f32, pub moon: bool }

impl Model { pub fn meshes(&self) -> Vec<(MeshData, Felt)>; }
impl Sky { pub fn at(&self, time: f32) -> SkyNow; }
impl Day { pub fn storybook() -> Day; pub fn at(&self, time: f32) -> DayNow; }
pub fn fibre_map(seed: Seed, size: u32) -> Pixels;
pub fn height_normal_map(size: u32, relief: f32, shade_floor: f32, height: impl Fn(f32, f32) -> f32) -> Pixels;
```

- A model is a handful of soft parts joined together: balls, rolls and flat patches. No skeleton, no
  skinning. `Moves` says how much each procedural motion (hop, squash, wobble) moves that part.
- `Model::meshes` gives one closed mesh a part, in the parts' order, centred at the part's `at`, so a caller
  moves a part as a whole. A ball spans its three radii; a roll lies along x, `length` between the centres
  of its two half-ball ends; a patch is a 1 cm thick oval of felt `size` across in x and y, facing z.
- `Felt` is the cloth material's parameters, handed to the renderer as they are.
- `Day` is a `Sky` for a game whose clock runs through dusk and night. The sun goes from east to west between
  `rises` and `sets` and the moon does the same over the night. The light fades out and in over three quarters of
  an hour on each side of a change, so shadows never jump. `DayNow` also has the horizon's colour, how
  thick the fog is and how strongly the air glows around the sun, for `Atmosphere`'s `horizon`, `fog_density` and
  `sun_glow`, how far it is night, for `Scene::with_night`, and whether the light is the moon, for `Scene::with_moon`: dusk
  begins while the sun is still up. Where the fog starts and how it thins with height are
  the game's. `Day::storybook()` is a day ready to use.
- `Sky::at` gives the one light's direction and colour, the sky and the ambient light for a time of day,
  blended between the keys. Time is in hours, 0 to 24, and wraps; a key's `at` is its hour. The light is
  highest at noon and never below the horizon: at night it is the moon. `Sky::default()` is a plain day of
  four keys, with a dim blue night.
- `fibre_map` is one tileable texture: fibre density and a normal map. Every material uses it at its own scale.
  `height_normal_map` bakes any caller-supplied tileable `[0, 1]^2` height function into the same RGBA8 normal-and-shade format, clamping `size` to `4..=2048` pixels.

## SDF meshes

```rust
pub trait Sdf {
    fn distance(&self, p: Vec3) -> f32;
    fn colour(&self, p: Vec3) -> [f32; 4] { [1.0; 4] }
}
impl<F: Fn(Vec3) -> f32> Sdf for F {}

pub struct Bake { pub low: Vec3, pub high: Vec3, pub cell: f32, pub crevice: f32 }
pub struct Lattice { pub origin: Vec3, pub cell: f32, pub size: [u16; 3] }
pub struct Samples { /* a lattice and a distance a point */ }
pub enum BakeError { Bad(&'static str), TooFine, Open, Samples { expected: usize, got: usize } }

impl Bake {
    pub fn lattice(&self) -> Result<Lattice, BakeError>;
    pub fn mesh(&self, field: &impl Sdf) -> Result<MeshData, BakeError>;
}
impl Samples { pub fn new(lattice: Lattice, d: Vec<f32>) -> Result<Self, BakeError>; }
impl Sdf for Samples {}
```

- A caller gives any signed distance field, a closure or its own `Sdf` with a colour a point, and the box it
  lies in. `Bake::mesh` meshes it once at load by Surface Nets on a lattice `cell` apart, the box grown by two
  cells: a vertex a crossed cell, moved onto the surface, its normal the field's gradient. About 4k triangles
  at a 5 cm cell for a shape the size of a small character.
- Crevice AO is baked into the vertex colours: five taps along the normal up to `crevice` metres darken the
  field's colour to at most one half; `crevice: 0` leaves it as is. The colour's alpha is how still the vertex
  stays on an instance's blink (`loom-render`), 1 unless the field says otherwise.
- The same field and bake twice on one machine give the same bytes. Across GPUs and OSes they may differ.
- A field sampled elsewhere, as `loom-render`'s `SdfModule` does on the GPU, is a `Samples` on `lattice()`'s
  points, read between them trilinearly, and bakes through the same `mesh`.
- loom has no rig and no skinning: a caller who wants several poses bakes each as its own field.

## Usage

```rust
let terrain = Terrain::new(seed, &map, &biomes)?;
if terrain.dry_line(from, to) { /* a step the simulation may take */ }

let chunk: ChunkData = terrain.chunk(ChunkKey { x: 7, z: 8, lod: Lod::Near });   // on a worker thread
```

The same object answers the simulation's questions and builds the view's meshes, so what is walked on is what
is drawn.

## Laws under test

`tests/procgen/ground_laws.rs` holds a terrain to a second account of it: four octaves of a lattice summed in `f64`, its
hills, hem and river added up, the two nearest climates of a point, and a dry line asked at every half metre.
`bake_laws.rs` holds a shape's distance to the nearest of its surface points, and a mesh to one vertex a crossed cell and
one quad a crossed edge. `steps/mod.rs` holds stepped ground to its tiles mixed across each soft edge. `model.rs` and
`light.rs` do the same for the stand-in models and the time of day.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/engine-mutants` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test").
