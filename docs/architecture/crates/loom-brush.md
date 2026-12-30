# loom-brush

Small props drawn from stock parts. A caller puts down scaled shapes made of some surface, and the brushes hand them
to the scene in one draw a kind. Every shape and texture is made by code: no file is read.

May use: `loom-render`, `loom-procgen` (`height_normal_map`, `fibre_map`), `loom-core` (`Seed`), `glam`. It is the
one crate that names both `loom-render` and `loom-procgen`, and no loom crate depends on it (`../crate-rules.md`).
Never: `winit`, files, threads, a clock, any type of a game.

## Shapes

```rust
pub enum Shape { Block, Ball, Post, Cone, /* .. */ Boulder, Trunk, /* .. */ Pine, Grass, Fern /* .. */ }
pub enum Surface { Soil, Stone, Wood, Bark, Leaf, Cloth, Fur, Metal, Glow, Mark, Water /* .. */ }

impl Brushes {
    pub fn new(gpu: &mut Gpu) -> Self;                 // uploads every shape and surface
    pub const fn dry() -> Self;                        // for a test: gathers, and draws nothing
    pub fn begin(&mut self, blown: f32, breeze: f32);  // once a frame: the wind so far, and its strength
    pub const fn wind(&mut self, wind: Wind);          // once a frame: what `Scene::wind` is given, if it is
    pub const fn shade(&mut self, throws: bool);       // whether what comes next throws a shadow
    pub const fn shallow(&mut self, share: f32);       // how shallow the water that comes next is
    pub fn put(&mut self, surface: Surface, shape: Shape, at: Mat4, size: [f32; 3], rgb: u32);
    pub fn grow(&mut self, shape: Shape, at: Mat4, size: [f32; 3], rgb: u32, sway: f32);
    pub fn stencil(&mut self, draw: impl FnOnce(&mut Self)) -> Stencil;
    pub fn stamp(&mut self, stencil: &Stencil, (from, shade): (Vec3, f32), keep: impl Fn(Vec3, f32) -> bool);
    pub fn material(&self, surface: Surface) -> Option<MaterialId>;
    pub fn flush(&mut self, scene: &mut Scene);        // once a frame, last
}
```

- A shape fits in about one unit, so `size` is its size in metres. Colours are sRGB, `0x00RR_GGBB`, and are multiplied
  by the shades the shape's own vertices carry.
- `Surface::Water` has its own colours and takes no other. `shallow` says how shallow what comes next is: 0, as it is
  from the start, is open water, and from about 0.8 to 1 it is the foam of a shore.
- `grow` is for what bends: how far it leans follows from its place and from `begin`.
- What is drawn the same way every frame is made once inside `stencil`, in still air. `stamp` bends it in the wind of
  the frame, leaves out what `keep` refuses, and drops the shadow of what lies further off than `shade`. Grass, litter
  and flowers never throw one from a stencil, nor does what was put down in it after `shade(false)`.
- `keep` is told a place and how far from it the shape's own vertices may come, with its swing and the scene's wind, so
  `Eye::sees` never loses one that shows. A scene with a wind gives the same one to `Brushes::wind`.
- `mesh` turns `loom-procgen`'s `MeshData` into a `Mesh`. `mesh_to_bytes` and `mesh_from_bytes` are for a caller that keeps
  one that takes long to make. The bytes begin with how many vertices and corners follow. Any other length is no mesh.
- `cut_out` takes the same picture drawn before black and before white, and gives it with nothing behind it. A grey
  ground will do for white when nothing in the picture is brighter.
- `parts` writes a look as a table of rows, which can be a constant: `block`, `ball`, `post`, `cone`, `put` and `grow` each
  say surface, place, size and colour. `.both()`, `.four()` and `.ring(..)` repeat a row, `.turn(..)` tilts it, `on(..)`
  moves the rows after it and `all(..)` makes one of several. `b.at(at).lay(&rows)` puts them down.
- `sheet` adds a bent grid to a caller's own `Mesh`, and `material` gives it a surface.

`Sight` says whether something shows or throws a shadow into view. `Eye::sees` answers the first alone. `Sight` also
leaves out what is too small for its distance, by the longer of its width and its height, and what is over 300 metres
off. Both look at all six sides of the view, near and far too. `Sight` follows a shadow the way the renderer throws it,
down to the ground the caller names: the lowest height at which anything in the scene takes a shadow, a pit or a river
bed too. A caller that does not know it gives `f32::NEG_INFINITY`, which keeps more and loses nothing. When the sun is
level or lower the shadow is followed for 100 km, further than any view. A shadow is kept when some place in it is
inside all six sides at once, so one that only passes a corner of the view is not.

`grain` is the hash and the smooth noise the shapes are made with, and `units` turns whole numbers into those the
renderer takes. They are for pictures: they use `std`'s sines and powers, so a simulation takes its numbers from
`loom-core`'s streams.

## Tests

The textures tile without a seam, and no two are the same. No shape but the ring and the moss has a gap, the hull and
the tent face outwards, and so do both ends of a round shape. A texture goes once around a ball, and no face draws it
out to a line. Bytes cut short anywhere are no mesh. A stencil bends the same whatever wind it was made in, keeps what
throws no shadow, and tells a reach that every vertex stays in. Water is open until it is said to be
shallow. `Sight` keeps what throws a shadow into view, under a low sun and one that hardly leans into view too, down to
the lowest ground. It keeps a thin post, and leaves out a shadow that passes a corner of the view.

Every shape, texture and bend is also worked out a second, plainer way in the `mutants` folders of the unit tests, point by point,
and compared with what the crate makes.

Kani proves the parts below them (a `proofs.rs` under each module, the nightly `kani-brush` gate): colours, scattered numbers and
noise stay in range, a cut-out has no colour where it cannot be seen, and no mesh read from bytes names a vertex it has not.
Properties hold the rest over shapes, looks and winds that `proptest` makes up: a shape of any size or form has no gap, a
vertex stays within the reach told for its shape, a texture goes on without a seam, a stencil lays what drawing it again would,
and whatever shows or shades a place in view is kept.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/mutants-brush` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test"). That gate names each part
of the crate, so a new source file is added to it: `cargo xtask mutant-gates` tells which one it misses.
