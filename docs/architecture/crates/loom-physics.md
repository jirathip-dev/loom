# loom-physics

Rigid pieces that fall, stack, roll, slide and are pushed, joints that hold them together, stuffed things that give and spring back, bendy things that swing, thin cloth that hangs and folds, drops that burst, run and drip on all of these and leave them wet, a small body of water that splashes, pours and fills, thick matter such as snow, mud and dough that keeps a dent, and cars. A game that wants none of it leaves the crate out: nothing in
loom depends on it. It is simulation code, so every rule in `../determinism.md` holds.

May use: `glam`, `serde`. Never: another loom crate, a clock, a thread, randomness.

## Shapes

```rust
pub enum Shape { Ball { radius }, Capsule { half, radius }, Block { half }, Drum { half, radius } }
pub struct Part { pub shape: Shape, pub at: Vec3, pub turn: Quat, pub density: f32 }   // From<Shape>, 500 kg/m³
pub enum Kind { Fixed, Moved, Free }
pub struct Surface { pub friction: f32, pub bounce: f32, pub rolling: f32 }

pub struct Piece { pub kind, pub surface, pub velocity, pub spin, pub drag, pub spin_drag, .. }
impl Piece {
    pub fn new(kind: Kind, parts: impl IntoIterator<Item = impl Into<Part>>) -> Self;
    pub fn placed(self, at: Vec3, turn: Quat) -> Self;
    pub fn matrix(&self) -> Mat4;                        // what its mesh is drawn with
    pub fn asleep(&self) -> bool;
    pub fn outlines(&self) -> impl Iterator<Item = Outline>;
}
pub struct Outline { pub points: Vec<Vec3>, pub triangles: Vec<[u32; 3]>, pub round: f32 }   // From<Part>

pub struct World { pub gravity: Vec3, pub ground: Surface, pub substeps: u8, .. }     // Serialize, Deserialize
impl World {
    pub fn add(&mut self, piece: Piece) -> PieceId;
    pub fn remove(&mut self, id: PieceId) -> Option<Piece>;
    pub fn piece(&self, id: PieceId) -> Option<&Piece>;
    pub fn piece_mut(&mut self, id: PieceId) -> Option<&mut Piece>;                   // wakes it
    pub fn push(&mut self, id: PieceId, impulse: Vec3, at: Vec3);
    pub fn press(&mut self, id: PieceId, force: Vec3, at: Vec3);                      // for one step
    pub fn put(&mut self, id: PieceId, at: Vec3, turn: Quat);
    pub fn carry(&mut self, id: PieceId, at: Vec3, turn: Quat, dt: f32);
    pub fn wake_near(&mut self, at: Vec3, reach: f32);
    pub fn step(&mut self, dt: f32, ground: &dyn Fn(Vec2) -> f32);
    pub fn knocks(&self) -> &[Knock];
    pub fn ray(&self, from: Vec3, way: Vec3, reach: f32, but: Option<PieceId>) -> Option<Strike>;

    pub fn join(&mut self, pieces: [PieceId; 2], at: Vec3, along: Vec3, hold: Hold) -> Option<JointId>;
    pub fn tie(&mut self, pieces: [PieceId; 2], ends: [Vec3; 2], length: f32) -> Option<JointId>;
    pub fn joint(&self, id: JointId) -> Option<&Joint>;                               // none once it broke
    pub fn joint_mut(&mut self, id: JointId) -> Option<&mut Joint>;                   // wakes both pieces
    pub fn unjoin(&mut self, id: JointId) -> Option<Joint>;
}

pub enum Hold {
    Rope { length: f32 },
    Ball { swing: f32, twist: f32, stiffness: f32 },
    Hinge { limits: Option<[f32; 2]>, speed: f32, torque: f32 },
    Weld,
}
pub struct Joint { pub hold: Hold, pub strength: Option<f32>, pub touch: bool, .. }

pub struct Rope { pub length, pub links: u16, pub thick, pub density, pub bend, pub stiffness }
impl Rope { pub fn hang(&self, world: &mut World, pieces: (PieceId, Option<PieceId>), ends: [Vec3; 2]) -> Option<Vec<PieceId>>; }

pub struct Soft { pub surface: Surface, pub firmness: f32, pub damping: f32, pub drag: f32, pub rough: bool, .. }
pub struct Slice { pub at: Vec3, pub wide: f32, pub thick: f32 }                      // a cut across a bendy thing
pub enum Panel { Three([Vec3; 3]), Four([Vec3; 4]) }                                  // From the arrays
pub struct Cloth { pub thick: f32, pub weight: f32, pub bend: f32, pub grain: f32 }   // m, kg/m², N·m, m
impl Soft {
    pub fn stuffed(parts: impl IntoIterator<Item = impl Into<Part>>, grain: f32) -> Self;
    pub fn bendy(slices: impl IntoIterator<Item = Slice>, across: Vec3, density: f32, links: u8) -> Self;
    pub fn cloth(panels: impl IntoIterator<Item = impl Into<Panel>>, of: Cloth) -> Self;
    pub fn held(self, at: Vec3) -> Self;                                              // and hold, let_go; a bendy one or a cloth
    pub fn places(&self) -> &[Vec3];                                                  // of a cloth, and faces, its triangles
    pub fn placed(self, at: Vec3, turn: Quat) -> Self;
    pub fn put(&mut self, at: Vec3, turn: Quat);
    pub fn throw(&mut self, velocity: Vec3, spin: Vec3);
    pub fn bind(&self, at: Vec3) -> Bound;                                           // once for each corner of a mesh
    pub fn at(&self, bound: &Bound) -> Vec3;                                          // where it is now
    pub fn skin(&self) -> impl Iterator<Item = (Vec3, Vec3)>;                         // where it is met, and the way out
    pub fn volume(&self) -> f32;                                                      // 1 at rest
}
impl World {
    pub fn add_soft(&mut self, soft: Soft) -> SoftId;                                 // and remove_soft, soft, soft_mut, softs
    pub fn lead(&mut self, id: SoftId, pose: &dyn Fn(Vec3) -> Vec3, gives: f32);      // for one step
    pub fn blow(&mut self, id: SoftId, wind: &dyn Fn(Vec3) -> Vec3);                  // for one step
    pub fn sew(&mut self, one: impl Into<Thing>, other: impl Into<Thing>, at: Vec3) -> Option<SeamId>;
    pub fn unsew(&mut self, id: SeamId) -> bool;
    pub fn presses(&self) -> &[Press];
}
pub enum Thing { Piece(PieceId), Soft(SoftId) }
pub struct Press { pub soft: SoftId, pub other: Option<Thing>, pub at: Vec3, pub normal: Vec3, pub depth: f32,
                   pub speed: f32, pub slide: f32, pub impulse: f32, pub force: f32, pub new: bool }

pub struct Drops { pub liquid: Liquid, pub wind: Vec3, pub rain: Vec<Rain>, pub dries: f32, pub falls: f32, pub most: u32, pub rough: bool, .. }   // Serialize, Deserialize
impl Drops {
    pub fn default() -> Self;                                                         // for a film
    pub fn live() -> Self;                                                            // for a live frame
    pub fn add(&mut self, at: Vec3, radius: f32, velocity: Vec3) -> Option<u32>;       // one drop, and its number
    pub fn step(&mut self, dt: f32, world: &World, ground: &dyn Fn(Vec2) -> f32);      // after World::step
    pub fn beads(&self) -> impl Iterator<Item = Bead>;
    pub fn landings(&self) -> &[Landing];
    pub fn push(&mut self, world: &mut World);                                        // after step, if light things are to feel it
    pub fn frame(&self) -> Frame;                                                     // both, to save
    pub fn clear(&mut self);
}
pub struct Water { pub liquid: Liquid, pub taps: Vec<Tap>, pub most: f32, pub falls: f32, pub rough: bool, .. }   // Serialize, Deserialize
impl Water {
    pub fn default() -> Self;                                                         // for a film
    pub fn live() -> Self;                                                            // for a live frame
    pub fn new(grain: f32) -> Self;                                                   // as fine as that
    pub fn fill(&mut self, form: impl Into<Part>, velocity: Vec3, world: &World, ground: &dyn Fn(Vec2) -> f32) -> f32;
    pub fn step(&mut self, dt: f32, world: &mut World, ground: &dyn Fn(Vec2) -> f32);  // after World::step
    pub fn mix(&mut self, drops: &mut Drops);                                         // after Water::step, Drops::step and Wetness::step
    pub fn volume(&self) -> f32;                                                      // cubic metres
    pub fn touches(&self) -> &[Touch];
    pub fn splashes(&self) -> &[Splash];
    pub fn skin(&self) -> Skin;
    pub fn frame(&self) -> Flow;                                                      // skin and splashes, to save
    pub fn clear(&mut self);
}
pub struct Tap { pub at: Vec3, pub radius: f32, pub velocity: Vec3, .. }              // Tap::new(at, radius, velocity)
pub struct Skin { pub places: Vec<Vec3>, pub outs: Vec<Vec3>, pub faces: Vec<[u32; 3]> }
pub struct Touch { pub on: Option<Thing>, pub at: Vec3, pub area: f32 }
pub struct Splash { pub on: Option<Thing>, pub water: bool, pub at: Vec3, pub normal: Vec3, pub radius: f32,
                    pub speed: f32, pub slide: f32, pub impulse: f32, pub after: f32 }
pub struct Liquid { pub density: f32, pub tension: f32, pub viscosity: f32, pub cling: f32 }
pub struct Rain { pub at: Vec3, pub half: Vec2, pub rate: f32, pub radius: [f32; 2], pub velocity: Vec3, .. }                      // Rain::new
pub struct Bead { pub name: u32, pub at: Vec3, pub radius: f32, pub velocity: Vec3, pub normal: Option<Vec3>,
                  pub on: Option<Thing>, pub wide: f32, pub high: f32 }                // matrix, volume
pub struct Landing { pub drop: u32, pub on: Option<Thing>, pub at: Vec3, pub normal: Vec3, pub radius: f32, pub wide: f32,
                     pub speed: f32, pub slide: f32, pub impulse: f32, pub burst: f32, pub after: f32 }
pub struct Frame { pub beads: Vec<Bead>, pub landings: Vec<Landing> }

pub struct Wetness { pub other: Soak, pub most: u32, pub rough: bool, .. }              // Serialize, Deserialize
impl Wetness {
    pub fn default() -> Self;                                                         // for a film
    pub fn live() -> Self;                                                            // for a live frame
    pub fn make(&mut self, on: Option<Thing>, of: Soak);                              // none is the ground
    pub fn step(&mut self, dt: f32, drops: &mut Drops, world: &World, ground: &dyn Fn(Vec2) -> f32);   // after Drops::step
    pub fn dip(&mut self, water: &mut Water, world: &World, ground: &dyn Fn(Vec2) -> f32);   // after Water::step
    pub fn stains(&self) -> Stains;                                                   // to save, and to draw from
    pub fn volume(&self) -> f32;                                                      // and clear
}
pub struct Soak { pub grain: f32, pub holds: f32, pub soaks: f32, pub spreads: f32, pub runs: f32, pub dries: f32 }   // m, m, m/s, m²/s, m/s, m/s
pub struct Stain { pub on: Option<Thing>, pub at: Vec3, pub normal: Option<Vec3>, pub radius: f32, pub damp: Damp }   // at rest
pub struct Damp { pub soaked: f32, pub film: f32 }                                     // 0 to 1; shade, roughness
impl Stains {                                                                         // Serialize, Deserialize, FromIterator<Stain>
    pub fn each(&self) -> &[Stain];                                                   // and on, those of one thing
    pub fn at(&self, on: Option<Thing>, at: Vec3, out: Vec3) -> Damp;                 // at a corner of a mesh
    pub fn gathered(&self, on: Option<Thing>, most: usize) -> Vec<Stain>;             // as so many balls at most
}

pub struct Thick { pub matter: Matter, pub most: f32, .. }                             // Serialize, Deserialize
impl Thick {
    pub fn new(matter: Matter, grain: f32) -> Self;                                   // 0.01 for a film
    pub fn live(matter: Matter) -> Self;                                              // for a live frame
    pub fn fill(&mut self, form: impl Into<Part>, velocity: Vec3, world: &World, ground: &dyn Fn(Vec2) -> f32) -> f32;
    pub fn step(&mut self, dt: f32, world: &mut World, ground: &dyn Fn(Vec2) -> f32); // after World::step
    pub fn clear(&mut self, world: &mut World);                                       // and wake, asleep, volume, grain
    pub fn loads(&self) -> &[Load];                                                   // and skin
    pub fn frame(&self) -> Mould;                                                     // to save beside a film, and to draw from
}
pub struct Matter { pub density: f32, pub stiffness: f32, pub bears: f32, pub rubs: f32, pub packs: f32, pub crushes: f32,
                    pub holds: f32, pub clings: f32 }                                 // kg/m³, Pa, Pa, share, share, Pa, Pa, Pa
pub struct Load { pub on: Option<Thing>, pub at: Vec3, pub area: f32, pub push: Vec3 }   // at rest, m², N
pub struct Mould { pub skin: Skin, pub loads: Vec<Load> }

pub struct Wheel { pub at: Vec3, pub radius: f32, pub steers: bool, pub drives: bool, .. }
pub struct Drive { pub push: f32, pub steer: f32, pub brake: f32 }
pub struct Car { pub body: PieceId, pub wheels: Vec<Wheel>, pub travel: f32, pub spring: f32, pub grip: f32 }
impl Car { pub fn drive(&mut self, world: &mut World, ask: Drive, dt: f32, ground: &dyn Fn(Vec2) -> f32); }
```

| `Hold` | What it allows |
|---|---|
| `Rope` | anything, while the two ends are no further apart than `length` |
| `Ball` | turning about one shared point; the second piece leans at most `swing` from the joint's line and turns at most `twist` about it, and `stiffness` newton metres resist both |
| `Hinge` | turning about the joint's line, between `limits` if given; a motor of at most `torque` newton metres drives it at `speed` |
| `Weld` | nothing |

Angles are radians away from how the pieces stood when joined, at most half a turn either way, and a limit of half a turn
holds like any other. How far a limb twists means nothing once it points straight back, so its `twist` is held less and
less from a lean of 2.5 radians, and not at all from 2.9.

`Joint::touch` says whether the two pieces still push each other away. A `Rope` starts with it on, since what is tied is
apart: a crate on a tie stops at its post, and a sled does not run through the truck that tows it. The others start with it
off, since a limb and its body, or a door and its frame, overlap where they are joined. Change it through `joint_mut`.

## Using it

- The caller owns the loop: it calls `step` once a tick with the tick's length, as with loom-core's primitives. The length
  may change from step to step. More than a twentieth of a second counts as a twentieth, in `carry` too, and less than a
  millionth as nothing: such a step moves nothing and drops what was pressed since the last one, so a paused game may go
  on calling `press`, `drive` and `step(0.0)`.
- **The ground** is a height at each place, the same function a walking body takes. Where it is not finite there is no
  ground. When it changes, call `wake_near`: a sleeping piece does not look at the ground again by itself. A change of
  `World::gravity` or `World::ground` wakes all, and a change of a piece's `surface` wakes what touches it.
- **Where a piece meets what is no piece**, a bent mesh or a leaf, is for the caller to ask elsewhere: `Piece::outlines` gives each part as
  plain points and triangles with a radius around them, and `matrix` puts them in place. `loom-render`'s `touch` takes them. A drum's
  outline has 128 sides, within 0.04 % of its radius.
- **A character** is a `Kind::Moved` capsule. Move the character by its own rules, then `carry` the capsule there each
  tick: it pushes what is in the way and nothing pushes it. The step ends at the very place and turn it was given, up to
  half a turn away.
- **Walls and floors** are `Kind::Fixed` pieces. One that is added or `put` where something sleeps wakes it, so what it
  overlaps is pushed out. A piece may have many parts, so a table or a doorway is one piece.
- **`kind` may change** at any time: a crate picked up becomes `Moved`, one nailed down `Fixed`. Only a free piece has
  weight, and one made free again has the weight it had. A fixed piece has no speed, whatever it is given.
- **Sounds and damage** come from `knocks`: what met in the last step and had not touched before, how fast, and how hard.
  `loom_audio::Touch::knock` takes just those numbers (`loom-audio.md`, "Touches").
- `piece.surface` sets the feel: 0 friction is ice, `bounce` of 0.8 is a rubber ball, more `rolling` is longer grass.
- **A limp body** is one capsule a limb and a `Hold::Ball` at each joint, `along` the limb it holds. Give the pieces the
  pose and the speed the body had, step, and draw each bone where its piece is. Some `stiffness` keeps it from jittering
  like a chain.
- **A door, a wheel of a mill, a lever** is a `Hold::Hinge`: `limits` stop it, `speed` and `torque` turn it, and `torque`
  at speed 0 is friction. Change `hold` through `joint_mut` to open or stop it. A motor keeps its pieces awake, however
  slow, until a limit stops it.
- **A rope** is `Rope::hang`, which makes links and, between two pieces, a tie that takes the load, so a heavy thing
  does not stretch it. The two pieces still meet, as with `World::tie`; a link does not meet what it is joined to. Both ends may be on one piece. If it gives none, it added nothing. Something dragged or towed
  that needs no rope to be seen is one `tie`. Shorten its `length` for a winch.
- **What breaks** has a `strength`: past it the joint is gone, its pieces are awake, and `joint` gives none. A jolt counts
  as its push spread over the step it comes in: 10 newton seconds in a step of 1/60 s are 600 newtons.
- **A copy** of a piece that `add` is given is awake and its own, whatever the first was doing.
- **A car** is a free piece and a `Car` the caller keeps beside the world and saves with it. Call `drive` each tick
  before `step`, asleep or not: it wakes when what it stands on moves or is taken away, and when what `drive` is
  asked, `grip`, `spring` or `travel` changes, or something moves or is put under a wheel. Its wheels are springs, not
  pieces, so they roll over rough ground without catching; draw them with `Wheel::matrix`. A cart is a car nothing drives, joined to what pulls it.

## Stuffed things

- **A `Soft`** is made of the same `Part`s as a piece, taken together as one form. It gives where it is pressed, keeps its volume and springs
  back. Stuffing is light: give the parts a `density` of 40 to 100, not the 500 that a bare `Shape` has. `firmness` is what resists,
  in newtons a square metre: 5,000 is a pillow and 50,000 a tight ball of cloth. More `damping` stops its wobble sooner.
- **`grain`** is how wide a cube of its lattice is. A dent narrower than that is not seen, and parts nearer each other than that are one. Two
  cubes across the thinnest part that has to give is a good start. It is made coarser where it would take more than 240 corners.
- **To draw it**, `bind` each corner of a mesh once, in the space the parts are in, and ask `at` each frame. What lies a little outside the
  parts, as fur or a button, is bound to what is nearest.
- **To lead it along a pose**, call `lead` each tick before `step` with where the pose puts each place, such as the skinning of the mesh. With
  nothing against it, it is where the pose has it. What presses it dents it, never deeper than `gives`, and it pushes back. The pose itself
  is not pushed aside, gravity does not pull on it, and it does not see what is `Fixed` or `Moved`. Led no more, it falls
  from where it is and takes its own form again. A first pose further off than `gives` puts it there at once, and what sleeps there wakes. A
  pose that stops short of a thing does not push it, however fast it came. One that goes through a thing in a single step presses it on the
  way; it may leave it behind, since what is pushed goes no faster than 200 m/s and a pose has no such limit.
- **`sew`** holds a place of it to a piece or to another soft one: a thing hung by its ear, or bones inside. One seam turns freely, two are a
  hinge, three hold fast. What is sewn together does not push each other away, so pieces with joints may be the bones; of a cloth
  that holds only next to the seam (see "Cloth"). A point further out
  than a piece may be from the middle of the world sews nothing.
- **What is `put` somewhere else**, soft or hard, has no memory of the side of a wall it was on, nor of what pressed it there: what presses it
  next is `new`. So is a second hit once the two were more than 2 cm apart at the end of a step.
- **`presses`** tells each step what pressed each soft piece that is awake: the `depth` of the dent and `at` and `normal` for the picture. For the
  sound, when it is `new`, `loom_audio::Touch::knock` takes `at`, `speed` and `impulse`; for what rubs on, `Touch::new` takes `slide` and
  `force`. `knocks` tells of hard pieces alone.
- **Two of them** meet, dent each other and sleep on each other as hard pieces do. `bounce` and `rolling` count for nothing here: what a soft thing
  gives back is its own spring.
- `cargo run -p loom-physics --example stuffed -- <folder>` presses a pillow under a crate and throws a figure with limbs over an edge into a
  swinging board, says how both were pressed, and draws them in the folder.

## Bendy things

- **An ear, a tail, a leaf, a stem or a blade of grass** is `Soft::bendy`: `Slice`s along its middle, each as wide and as thick as it is there, and `across`,
  the way its width lies. All that is said of a `Soft` above holds for it, but for what is said of parts, `grain` and volume.
- **Its feel** is `firmness`, `density` and `damping`. It bends as a beam of that size does, so thickness counts most: twice as thick bends an eighth as
  far under the same push. An ear 1 cm thick does with a `firmness` of 100,000 to 500,000 and a `density` of 100, a blade of grass half a
  millimetre thick with 1,000,000,000 to 5,000,000,000 and 700. A higher `damping` brings it to rest sooner.
- **`links`** is at how many places it bends: 12 for what is looked at closely, 2 or 3 for grass. How far it leans hardly depends on it; how fast it swings
  does below 4 (see "What it promises"). It is met as wide and as thick as its `Slice`s say, and evenly from each to the next, however few they are.
- **To fix it**, `held` holds the place nearest to a point; call it with one end, both, or any place between. That place stays where the thing was `put`, or goes just
  where it is led. To let a piece or a stuffed thing carry it, `sew` it on there: three seams hold it as fast as a root.
- **To lead it along a pose**, `lead` it as a stuffed one. The places it is held by go just where the pose has them; if it is held by none, its first does.
  The rest lags and swings by its own weight and stiffness, no edge of it by more than `gives`. The first pose goes there from where the thing is, and at once if that is further off than `gives` for any of its outside. Gravity does not pull on what is led, so draw the pose as it hangs.
- **Wind** is `blow`, each tick before `step`, with how fast the air goes at each place of the world. It catches the broad side most. One that is
  given none is in still air, which slows it as it slows a leaf that falls. In a steady wind it leans and falls asleep; a change of more than 0.1 m/s wakes it. A stuffed thing goes along with a
  wind by its `drag`.
- **Two of them meet each other** as the thin sheets they are: ears that lean together, straps that cross, blades that slide along each other. Each stays on its side, also where they are led.
  They rub half as much as other things do, so that they slide and do not snap.
- **For many at once in a live frame** set `rough`, and few `links`. Two rough ones do not meet each other, but all else is met. Its swing dies down a little
  sooner; where it comes to rest is the same.
- `cargo run -p loom-physics --example bendy -- <folder>` shakes a head with two ears that are led, rolls a ball through a meadow in gusts, says how far each went,
  and draws them in the folder.

## Cloth

- **A cape, a blanket, a flag or a tent** is `Soft::cloth`: flat `Panel`s of three or four corners, sewn together wherever two share a side, and what they
  are made of. Corners are one if each of their three numbers is the same but for rounding; close layers stay two. Far from the middle of
  the world rounding is coarser, a tenth of a millimetre from 400 metres out, so make it nearer and put it there after. Which way round each panel is told does not matter. One of four corners may
  have a corner bent inward, at any angle; one whose sides cross is left out. It keeps the form its panels have as far as `bend` lets it, so four that meet at a top are a tent. All that is said of a `Soft` above holds for it, but for
  what is said of parts and volume.
- **Its feel** is the `Cloth`: `weight` in kilograms a square metre (0.05 silk, 0.15 a shirt, 0.5 a blanket) and `bend` in newton metres (0.000001 silk, 0.00005 a shirt, 0.01
  felt). `firmness` is what resists a stretch, 1,000,000 at first. More `damping` stops its wobble sooner, which a sheet that something bounces on needs.
- **`grain`** is how far apart the places are that it is followed by. A fold narrower than two of them is not seen. It is made coarser where it would take more than 4096.
- **To pin it**, `held` or `hold` the place nearest to a point, as often as needed. A pin bears its share of the load alone, so pin an edge at every `grain`.
  `sew` hangs it on a piece or on another soft one. Unlike other soft things it still meets what it is sewn to: only its triangles that have a corner in the seam do not, so a cape
  lies on the back it is sewn to. Two seams or three do not change that.
- **To lead it along a pose**, `lead` it: what is held goes just where the pose has it. The rest is free, falls, blows and rests on things, `Fixed` and `Moved` ones as well, but goes no further than
  `gives` from the pose, whatever falls on it; only the ground, `Fixed` and `Moved` pieces and pinned cloth hold it off that.
  What is sewn to it goes no further from there either, however heavy it is, and a pose takes it along however fast that goes. `f32::INFINITY` leaves it all its freedom, as for a cape that hangs from two shoulders.
- **Wind** is `blow`, as for a bendy thing. One that is given none is in still air. A flat cloth that is held upright by one side
  stands like a board until something moves it, so give it a breath of wind.
- **To draw it**, take `places` and `faces`, or `bind` the corners of a finer mesh.
- **Two cloths** meet wherever they cross, however narrow they are. One does not meet itself where a strip of it that is narrower than its `grain` crosses another such strip: give it a finer `grain`.
- **For a live frame** set `rough` and a `grain` twice as wide. A rough one does not look for itself nor for other rough ones, and is solved in fewer strides, so it stretches more.
- `cargo run --release -p loom-physics --example cloth -- <folder>` hangs a cape on a figure that walks, turns and stands in a gust, drops a blanket over a crate, a ball and a pillow, says how far each was
  stretched, and draws them in the folder.

## Tearing

Give a soft thing a `Tearing` rule to let a strong pull open it. Its strength is in newtons per metre
for cloth, per square metre for a filled shape or stem. Pulls are averaged over time and over what hangs
together nearby. Once started, the tip runs at up to the chosen metres per second at half strength. It
follows existing edges, so coarse meshes can leave a jagged edge.

A line lowers the strength within one `grain` of it and no further. A cushion several cubes thick keeps
its full strength on the far side of a line along its surface, so give it a line on each side and one
between.

- **Where it goes:** along the edges nearest to a plane through the pull, from the tip until the surface
  there ends. Another limb that the same plane passes is left alone. A corner belongs to both sides until
  the tip reaches it. Then each side takes the mass of its own triangles or cubes and keeps the same speed.
- **What comes off:** in the step in which a part no longer hangs together with the rest, it becomes a
  piece. A ring cut once is still one. Parts that never hung together become pieces at the first opening.
- **How fast:** a step opens no more than `speed * dt` and one edge. A tear that cannot go on saves up
  nothing for later.
- **One at a time:** in each thing one tear runs at a time. Once it stops, another may begin wherever the
  pull passes the full strength, and the slit stays. If the hardest pulled place would leave too little,
  the next one is tried.

The least piece comes from the original size, even after a second split, and holds for every part that a
tear makes. Round a quarter up and cap it at twelve triangles, eight cells or eight points. A panel that
was made apart from the rest comes away whole at the first opening elsewhere, however small it is, and is
not torn itself if that would leave less. A stem
also needs at least two points, and breaks in the middle of a link. A cut too close to a pin to leave that
much is not made. See [decision 023](../../decisions/023-tearing.md).

Read `World::tears` each step. The heaviest part keeps its name. A slit still has a single part.
`World::presses` tells of the hit that tore it, by the piece it was on.
Use `Tear::bind` with the original centre of a triangle or root of a fibre to attach it again.
The two lips of a tear do not press each other as long as they lie in each other; everything else meets
as before. Once a place of a lip is clear of the other side, it meets it from then on like any other
cloth: a half that falls on the other lands on it, and so does one side of a slit.
No cloth is known by its form. What is added or put anywhere counts as another, torn here or in another
world, unless its lips lie in those of a part that is there. So halves taken out and put back where they
were lie still, and halves put back a little beside that press each other apart like any two cloths.
The saved world includes the slits, rule and average pull. The fixture `before_tear.json` was made
with the physics crate at 576f830e and opens with tearing off.

Run `cargo run -p loom-physics --release --locked --example tear_timing` to measure the falling
weight and the cushion. The figures separate ticks with an opening from ordinary ticks. They
include simulation only. Keep the finest sheet for film.

## Drops

- **`Drops`** is kept by the caller beside its `World` and saved with it. Call `step` each tick after `World::step`, with the same `dt` and the same ground. `step` changes nothing in the world.
- **One drop or many.** `add` lets one go, as large as a ball of `radius`: 0.0005 is drizzle, 0.001 to 0.002 rain and 0.0025 the most that hangs from a tap. For more, push a `Rain`: a wide one is a cloud, a narrow one a tap, and its
  `rate` is how many come a second. Give rain that starts near a `velocity` of 5 to 9 m/s, and step for a while before the first frame, so that the air is full of it.
- **What it does** follows from the `Liquid`. It bursts if it lands hard, sticks if it is small, runs if it is large or the surface steep, joins what it touches, hangs under an edge and drips once it is too heavy. More `viscosity` runs slower and bursts later.
  Less `cling` lets smaller drops run. For drops that are to look larger than life, raise `tension` with the square of their size, and they behave as small ones do.
- **What it lands on**: the ground and all there is in the world, hard, stuffed, bendy and cloth, whether it stands or moves. It bursts there, runs down, gathers and drips off the edge as anywhere. One that lies goes along with what it lies on: it is thrown on where that stops short, off where that shakes, and let go where that is gone or `put` elsewhere.
  Move a thing by `carry`, `lead` or its own weight and the drops see its way; what is `put` or swapped for another jumps, and meets nothing on the way. Call `step` while there are no drops too: that is how a new one knows where all came from. What comes at a drop that lies, or that it is carried against, takes it along from there, if it is as high as the middle of the drop. It runs down the outside that a mesh bound to the thing has.
- **To have drops push**, call `push` after each `step`, once. A leaf nods, a corner of a cloth gives and a feather is knocked away; what would set off at less than 1 cm/s feels nothing and sleeps on. Every drop that lies on what was pushed goes on with it: no hit of a drop throws others off, but the swing or the spring back that follows may.
  Ground that changes needs no word: a drop feels its new height and slope within 1/60 s. Ground or a hole narrower than 2 cm may be missed by a drop that goes over or past it sideways. One that falls straight down beside it misses only a spike narrower than itself or a corner sharper than a right angle.
- **Where there is nothing under them**, as past the end of the ground, set `falls` to how many seconds a drop may fall. One that runs down a cliff with nothing at its foot runs on until it dries. At 0, as it starts, each falls until it lands, and counts against `most` until then.
- **To draw them**, take `beads`: `matrix` puts a ball of radius 1 where each is, and half of one that has landed is in what it lies on. The same drop has the same `name` in each frame.
- **For sounds and for what gets wet**, take `landings` each tick. `loom_audio::Touch::knock` takes `at`, `speed` and `impulse`, and `after` is how many seconds into the tick it sounds. What gets wet, and how wet it is by now, is what `Wetness` is for (below). Every smaller drop that burst away lands by itself, and is told then.
- **For a film**, start with `Drops::default`. Step once a frame and save `frame` beside it, once: it is plain values, and the film is then drawn from those, in any order and as often as needed, with no step made again.
- **For a live frame**, start with `Drops::live`: no more than 2000 at once (`most`), a quarter as many steps (`rough`), three smaller drops from one that bursts and not up to twelve, and dry after some seconds (`dries`). At the limit the drop that has lain longest gives way to a new one. One that runs or has let go does not.
- `cargo run --release -p loom-physics --example drops -- <folder>` lets one drop and then a slow tap fall on a small nose, and rain on a roof, a crate and a drum, on a stuffed head with two ears that shakes itself, and on a cloth, a row of leaves and a board that swings, saves each frame in the folder, says what they do and draws them from what it saved.

## Wetness

- **`Wetness`** is kept by the caller beside its `Drops` and saved with them. Call `step` after `Drops::step`, with the same `dt`, world and ground. It takes its water out of the drops: on cloth a small one soaks away, on glass it loses a thin film.
- **What a thing is made of** is a `Soak`, told by `make`; what it was not told of is `other`, a plain woven cloth to begin with. `Soak::hard` is glass, glaze or paint, which takes nothing in and shines until it dries. More `holds` is a thicker material, less `soaks` a tighter one, as leather is. `grain` is how fine it is wet: less than the thing is wide, and about as wide as a drop lies if one drop is to be seen.
- **To draw it**, take `stains`. All is in the thing's own space at rest, in which its mesh and its fibres are made, so it needs no moving:
  for a mesh, ask `Stains::at` for each corner and multiply its colour by `Damp::shade`, and take `Damp::roughness` for how rough it is; for fibres, make each stain of `gathered(on, 256)` a `loom_render::Worn` with the same `at` and `radius`, and `soaked` as `wet`.
- **For a film**, start with `Wetness::default`, step once a frame and save `stains` beside it, once. The film is then drawn from those, in any order.
- **For a live frame**, start with `Wetness::live`: no more than 4000 places (`most`, which may be changed at any time), 1 cm apart, a quarter as many steps (`rough`), and dry after half a minute.
- `cargo run --release -p loom-physics --example wet -- <folder>` rains on a head with fibres and a glazed nose, and on a cloth, a stone and the ground, until they dry. It saves each frame in the folder and draws them from what it saved.

## Water

- **`Water`** is a small body of water: a cup, a puddle or a pan. It is kept by the caller beside its `World` and saved with it. Call `step` after `World::step`, with the same `dt` and ground. It moves the world too: it carries what floats, slows what sinks, bends a leaf and weighs in a cloth, and wakes what sleeps when it comes.
- **To have some**, `fill` a form: it is filled wherever nothing stands, up to `most`, and gives how much came. For a cup, give a form as wide as the room in it. For more, push a `Tap`: an opening of a `radius` and a `velocity`, both of which may be changed as it runs, or set to none to shut it.
- **What it meets** is all there is in the world: hard, stuffed, bendy and cloth. Tilt a jug by `carry` and it pours; stop it short and it slops over. No form is named anywhere: a cup is a floor and four walls to it.
- **To draw it**, take `skin`: the outside as triangles, with the way out at each corner. It is made when asked for.
- **For sounds**, take `splashes` each tick: where, how fast straight on and along, how much, how hard and when, on a thing, on the ground or in the water itself. It is what `Landing` is for a drop.
- **For what gets wet**, and to have drops fall in and splash off, call these in order, once a tick: `World::step`, `Water::step`, `Drops::step`, `Wetness::step`, `Water::mix(drops)`, `Wetness::dip(water)`. `touches` tells the same to anything else: which places of a thing the water is at, in the thing's own space at rest.
- **For a film**, start with `Water::default`, 3 mm fine, step once a frame and save `frame` beside it, once. The film is then drawn from those, in any order. **For a live frame**, start with `Water::live`: a cup, 6 mm fine, half as many steps (`rough`), and gone after falling for 3 seconds. `Water::new` takes any other fineness: half of that is eight times as many parts and twice as many steps.
- Other liquids are told by `liquid`, as for `Drops`.
- `cargo run --release -p loom-physics --example water -- <folder>` pours a jug into a cup with a ball in it, and lets a tap run over a leaf into a hollow with a block of wood and a cloth. It saves each frame in the folder and draws them from what it saved.

## Thick matter

- **`Thick`** is matter that bears a little, gives way under more and stays as it was left: a lump, or a bed under the feet. It is kept by the caller beside its `World` and saved with it. Call `step` after `World::step`, with the same `dt` and ground. It moves the world too: it slows and holds up what comes into it, sticks to it a little, weighs in a cloth, and wakes what sleeps when it comes.
- **To have some**, `fill` a form: it is filled wherever nothing stands and over the ground, however steep that is, up to `most`, and gives how much came. A bed needs walls, or a hollow in the ground, to keep its edges.
- **Snow, mud and dough** are three sets of numbers in `Matter`; `examples/thick.rs` and `examples/thick_timing.rs` have them. It is soft or firm by `bears`: a broad foot sinks in where it presses about five times as hard. `rubs` is how much more it bears for how hard it is pressed, 0 for clay and about 0.5 for sand. `packs` and `crushes` let it take less room for good, as snow does. `holds` is what pulls it apart, and `clings` what it takes to get something off it. `stiffness` hardly shows, but the stiffer and the lighter it is, the more steps it takes.
- **What it meets** is all there is in the world: hard, stuffed, bendy and cloth, each both ways. A hand or a foot that follows an animation is `carry` for a hard one and `lead` for a soft one: that goes as far as its pose, but for what it `gives`, however firm the matter is.
- **To draw it**, take `skin`: the outside as triangles, with the way out at each corner. It is made when asked for.
- **For what gets dirty, and for sounds**, take `loads`: each place it touched in the last step, in the thing's own space at rest, and how hard it pushed there.
- **It sleeps** once nothing in it or beside it moves, and costs next to nothing then. Something that comes near wakes it, and so does a thing beside or under it, hard or soft, that is taken away, put elsewhere, swapped for another through `piece_mut` or `soft_mut`, changed, or has crept or given way by more than 0.1 mm in all since, however slowly. When the ground changes, call `wake`. What is to lift it is `Kind::Moved` and goes by `carry`: a fixed thing that is put a little higher each step has no speed, and gets into the matter.
- **For a film**, take `Thick::new(matter, 0.01)`, step once a frame and save `frame` beside it, once. The film is then drawn from those, in any order. **For a live frame**, take `Thick::live`: up to 2 litres, 16 mm fine.
- `cargo run --release -p loom-physics --example thick -- <folder>` sets a foot in a bed of snow and leads a soft hand into a lump of dough. It saves each frame in the folder and draws them from what it saved.

## What it promises

- The same calls give the same bits, and a saved world goes on as if it had not stopped. So does one that was saved before
  there was `Thick`, with its `Water` and `Drops`, whatever is put, swapped or taken out first.
- Every `f64` that is saved is saved by its bits, as a whole number, so it comes back exactly from any reader. The rest are `f32`.
- What stands elsewhere than where `piece_mut` or `soft_mut` gave it out was put there, however that came about: also a copy
  from earlier, from another world or from a save, and also if the world is saved before its next step. It sets off
  from there, however fast it goes or spins: nothing is met on the way.
- What is `put` elsewhere or swapped goes on as if the old one had been taken out and the new one added there, as fast as it is
  then: it is awake, what lay on it or beside it wakes, and nothing that bore it, lay on it or pressed it before does so now, a `press`
  of that step among it. Press it after that and it counts. What is not so: its joints and seams go on, and so does what `Wet`
  has on it, and what tells of it has the same name. A drop that lay on it is let go, and lies there again if it finds it under itself.
- What lies still for half a second falls asleep with all it touches, and costs almost nothing until something wakes it.
  Something has to hold it up, a piece, a joint or the ground, unless `gravity` is zero: what is thrown up does not stop at
  the top.
- A piece does not pass a thin wall: contacts are found ahead along its way, and along the way it takes once it has
  glanced off something, and every part is held back that a knock on another part may swing there. The tests hold every
  shape, and pieces of two to five parts, to this at up to 150 m/s. From 70 m/s, one with some `bounce` that is thrown
  about in a small room may still get out, about once in five hundred throws.
- What a piece would miss does not slow it, however near it goes by.
- A floor of flush pieces feels like one piece: nothing catches on the side of a tile it slides over. An edge that stands
  up less than 5 mm is slid over in the same way.
- Nor does it pass the ground, be it a cliff: the ground is looked at every 0.1 m along the way of its corners, face
  middles and round ends. The tests hold a ball to this at up to 200 m/s, the most a piece can have, and every other
  shape at up to 70 m/s. Faster than that, a block or drum may sink into a cliff for some ticks before it is pushed out.
- A number that is not finite never gets into a world that has stepped, so it can be loaded again, and none stops the
  game: `ray` finds nothing with a bad `reach`. Finite numbers past all use are held to a limit, and do no harm that lasts:

  | What | Held to |
  |---|---|
  | density | 0.001 to a million kg/m³ |
  | a part from its piece's origin, a piece from the world's | a million metres each way |
  | speed and spin of a free piece | 200 m/s and 10,000 rad/s, and 0.6 rad in a sub-step; a soft one has the 200 m/s, whatever pushes it, and the 0.6 rad; a cloth in a pose has the 200 m/s beside that of its pose |
  | a force or impulse, a joint's `torque` or `stiffness` | 10¹⁸ |
  | `friction` and `rolling`, `bounce`, of a piece and of `World::ground` | 0 to 1000, 0 to 1 |
  | `gravity` | a million m/s² |

- A ray meets a round piece it is aimed at from a kilometre away, and `normal` is one long. One that starts inside a shape
  does not meet that shape.
- A joint holds the same steady load whatever `dt` and `substeps` are, and breaks at the same jolt whatever `substeps`
  is, also in a step that a pose elsewhere has made in parts. The same jolt in a shorter step is a harder pull.
- Energy does not grow: a heap comes to rest, and so do a stack of ten crates and a loaded rope when every step is of
  another length. So does a roped load driven into its post at up to 40 m/s, with the links caught between, and a thin stick that
  tumbles over a block. A `bounce` gives back no more than its share of what the pieces lost where they met, and a limb gains
  nothing from its limits. Only a `bounce` near 1 between several walls at once may add some, up to a quarter.
- A world with no soft piece takes the same time and gives the same bits as before there were any.
- A stuffed piece keeps its volume within 2 % under what it can bear, and within 8 % for the few steps of a hard landing. What is pressed flat, even by
  two hundred times its weight, comes back once it is let go. The tests hold two very different ones to this, a pillow and a figure with thin limbs.
- From 1,000 to 10,000,000 of `firmness` a stuffed one does not pass a wall 4 cm thick at up to 60 m/s, whichever way it is turned, and gains no energy,
  whatever the length of the steps. It falls asleep with all it touches.
- A bendy thing hangs within 3 % as far as a beam of its size does, from 2 `links` to 64 and in steps of 4 to 50 ms. It swings within 5 % as fast from 4 `links`
  to 64 in steps of 4 to 17 ms, and within 8 % in steps of up to 50 ms. With 3 `links` it swings up to 6 % slower and with 2 up to 12 %, in steps of up to
  17 ms, as its weight is in few places. The tests hold a bar to this that swings seven times a second.
- From 1,000 to 10,000,000,000 of `firmness` a bendy thing gains no energy where it falls and comes to rest. At up to 60 m/s it does not pass a wall 4 cm thick.
  The tests hold two very different ones to this, a floppy ear and a blade of grass. What is heavy goes over it and is not thrown about.
- A ball of any size does not go through a broad bendy thing between its edges, wherever it comes, held or led, from 1 `links` to 64, be it
  as broad all along or only between two links. Nor does it if a pose turns that by up to
  half a circle in one step, if it `gives` up to 10 cm. On the way from one pose to the next it keeps its length and goes round the point that it is turned about, be that its root or a
  point beside it, so its tip strikes what it would in smaller steps. At just half a circle either way round is as short, and it takes one. Such a step costs more if anything is beside it, as all of it is made in parts, up to 64.
- A bendy thing is met as its `Slice`s say, and alike from 1 `links` to 64: tapered, bowed, broad one way and then the other, or a hair-thin strip on a base 2 m thick. Between two slices it is what a ball
  leaves behind that grows evenly as it goes, or a row of such balls side by side where it is broad. So it is round beyond its ends, and a little wider than told where its thickness
  changes fast: by 1 % where its radius grows by 15 cm a metre, by 5 % at 30 cm a metre. Two slices at one place count as one, as wide and as thick as the greater of them.
- A rod or strip 2 to 4 mm thick does not go through a broad one either, at up to 1 m/s, and lies still on it wherever it is laid.
- Two bendy things that cross, lean, slide along each other and part again stay each on its side, at 24, 60, 96 and 144 steps a second, alike or not: a strap, a blade, a tapered ear, a stem, one of a single link and one of 32.
  So they do if one is led at up to 4 m/s, or at 1 m/s and turned, `rough` or not. The held end of one that is moved into another wakes that. Two alike that are held against each other come to rest within seconds and move by less than 0.2 mm a second from then on, and any two by less than 2 mm in half a second.
  Dropped across each other they fall asleep. Water, thick matter and drops that push two that lean on each other do not press them through each other, and a copy or a save made while they touch goes on to the same bit.
  What is far off, and what touches one that is only near another, goes to the same bit as if that were not there.
- A soft piece let go from a pose that only turned it, by however much, stays at rest. A ball thrown at a wall at up to 60 m/s keeps its volume within 20 %
  from 10,000 of `firmness` up, in steps of up to a twentieth of a second; tried with a radius of 5 cm to 1 m, a `grain` of a quarter of that to all of it and a
  `density` of 40 to 500. What is softer may be squashed flat for a moment. The harder it hits, the less it bounces.
- A cloth of a metre with a `grain` of 5 or 10 cm that hangs by two corners is stretched by less than 5 % and hangs within 4 cm of the same place in steps of 1/120 to 1/30 s and from 1 to 8 `substeps`. It bends half to 2.2 times as
  far as a strip of its stiffness does, by how its triangles lie, and falls asleep.
- One that nothing pulls on stays where it is made, be it narrow, pointed or with a corner bent inward: within 0.1 mm for 2 s, `rough` or not. The tests try pieces down to 1 mm across at a `grain` of 10 cm.
- It lies on every hard shape, on a pillow and on the ground without either showing through by more than 4 mm, or by a centimetre as it lands on something soft. At up to 60 m/s it does not go through a wall 4 cm thick.
  A ball of 10 or 24 cm thrown at one that is pinned all round does not go through it at up to 20 m/s.
- A post or a rod 1 cm thick, hard or bendy, a sharp edge and a broad bendy thing hold it up wherever they stand under it, between its places as well, `rough` or not. What is carried or led into it at up to 10 m/s, and turns as it goes, takes it along.
- A gust of up to 200 m/s, a pull of up to 1000 m/s² and a pose, a pin or a seam that sets off all at once do not take it through a wall 4 cm thick, though it lay still before.
- A place that is pinned bears what is not `Fixed` or `Moved` as a wall does, `rough` or not. The tests drop things from rest and throw them on, a hair to either side of every line, corner and middle of its triangles: a ball
  6 mm across or wider at up to 20 m/s; a box of 1 cm, a plate of 2 mm, a rod of 4 mm, a small drum, a stick, a patch and a stuffed ball at up to 5 m/s; and what lies across a strip narrower than itself at 1 m/s.
- A pinned ridge holds a ball as a flat one does at up to 5 m/s, and a pinned valley at up to 1 m/s, or 5 where it is gentle. The tests try sides that go up or down by up to three times as far as they go along.
- What is sewn to a cloth in a pose stays within 1 cm of where that lets it go, and within 3 cm in the first steps of a pose that sets off at 2 m/s from rest. The tests hang balls of 20 g to 40 kg, a crate, a stuffed ball, a stick and a
  cloth from one that gives 0 to 30 cm, still and carried about.
- Far out in the world a cloth goes as it does at the middle: 500 m out, one that drifts at 1 mm/s gets as far as it should, though that is less in a stride than its place there can tell.
- Doubled over it stays in order, also under a crate, and so do two of them on each other. Two layers that are made less than its thickness apart keep off each other too, all but where they are joined.
- What rests on it is `new` once, and again only after it has been more than 2 cm away, another cloth as well as all else. The `depth` of a `Press` on a cloth is told from its pose; one that hangs by its pins, or whose pose lets it go anywhere, is told from where those would hold it if it had kept its form, and a free one, or one whose pose holds nothing of it, from how it lies.
- The `impulse` of a `Press` on a cloth goes by what can move there: none of it where it is pinned or its pose lets it go no further, and all that is not pinned elsewhere, whether or not a pose is told.
- `Drops` go in steps of 1/240 s, or 1/60 if `rough`, whatever `dt` is. So ticks of 1/24, 1/30, 1/60, 1/120 and 1/240 s reach the same bits after the same time, over things that stand still. Over what moves the same calls give the same bits, but other ticks are another way of the thing. At a rate that does not fit, such as 25 or 144 a second, all is told where it is at just that time, what runs as well as what falls, and no time is lost.
- Any number and the `rain` may be changed between two steps, and pieces and ground too. That counts from then on: nothing that was still to come happens as it would have before. A lower `most` holds from the next step.
- A drop does not pass what stands still: every shape, however it is turned, at up to 200 m/s and in steps of up to a twentieth, nor the ground, be it a cliff. That holds while it falls, while it runs and as it lets go. It lands where a ball of its size would first touch, within a hundredth of a millimetre on a piece, and on ground that slopes evenly within a fiftieth. One that starts in something lands on the outside of that.
- Nor does it pass what moves, turns, bends or folds: a hard thing at up to 100 m/s that spins 12 radians a second, a cloth or a leaf that is swung at it at 25 m/s, and either of these at rest when the drop comes at 150 m/s, from either side. On what is stuffed and round it lies within half a millimetre of the true round, up to a radius of 2.5 m, on flat and thin things within a hundredth, down to a cloth of a hundredth itself. A bendy thing as thick as a tail is met as nearly, and within two millimetres if it is `rough`.
- A drop on what goes evenly lies as on what stands: carried at 3 m/s and turned, it creeps by less than a fifth of a millimetre in half a second. The `velocity` of its `Bead` is what that place has at the end of the step, also on what turns, and it keeps that if it lets go.
- Nothing hard or soft gets past a drop that lies without taking it along, slow or at 30 m/s, and what misses it by a tenth of a millimetre leaves it where it is. Two that what they lie on brings together are one.
- What is pushed gets no more than the drops had that hit it, where each met it, however far it has gone or turned since. Any number may hit it in one tick, from either side: a light thing and all its drops go on together, and none makes the place it hit faster than it came itself.
- Ground that ends, where its height is no number, holds a drop up to its very end. A drop that falls beside an edge, of a cliff or of that end, lands on it if its ball meets it: on the last ground there, with the way out of that.
- What has landed lies within a tenth of a millimetre of a surface and in nothing, also where shapes meet. What it lies on and the way out of that are looked at 60 times a second: if a piece is changed for another that is just like it, `on` names the new one.
- Nothing is lost: what falls, lies and burst away is as much as came, but for what dries, gives way at the limit, falls for longer than `falls` or gets a thousand kilometres out. With `dries` at 0 the smallest drop stays. A burst gains no energy, and starts on the near side of what is beside it, a cliff too. Drops join and push each other only where water gets from one to the other: not through a wall or a ridge.
- Each landing is told once, in the tick it happens in. Until then its drop falls, and nothing has burst from it. Rain is not seen before it has come. A drop that runs over a seam, round an edge or from a wall onto the floor does not land again.
- After the rain all comes to lie, in a groove and in a bowl too. A drop that lies costs one look at what is under it each step.
- `Wetness` makes and loses no water but by drying: what is in and on things and in the drops is as much as came, to a thousandth, also where a place is full, at the limit and when a `grain` changes. Nothing is wet that no water reached. It goes in steps of 1/60 s, or 1/15 if `rough`, the same calls give the same bits, and one that was saved goes on as if it had not stopped.
- What is wet stays where it is on a thing that moves, turns, bends or folds, and is gone with the thing. A stain on a level face comes to a halt; on a slope it reaches further down than up. Water goes round an edge, over a fold and into a crease, and not through a board or over a gap of a millimetre or more, however the grid lies. A drop wets where it struck and all its way from there, also if it is gone by the end of the step, also if there were no places left when it came, and nothing soaks in before the drop came, however the time is cut into frames.
- `Water` loses and makes none: as much is there as came, but for what falls for longer than `falls`, gets 200 m from the rest or is given to `Wetness` and `Drops`, and those have it then. None gets through a wall, a leaf or a cloth, slow or fast, or out of a cup that is carried and turned upright.
- Water comes to rest, and so does what floats in it. It has no more energy than it had, fell for and was given by what moved it, so nothing is flung out by it, also not what is light, soft or thin. What floats lies as deep as it is heavy, to about 6 mm in a live frame, and what stands level is right to a twentieth of its depth.
- The same calls of `Water` give the same bits, and one that was saved goes on as if it had not stopped. Copies that are kept of it, of its `World` or its `Drops` change nothing, also when it is cleared. How the time is cut into frames changes where a splash goes, not where the water comes to lie.
- How hard a piece is to turn is found in `f64` and kept about its own three axes, so a drum of 5 mm by a kilometre is
  right to a thousandth however it lies in its piece.
- `Thick` loses and makes none, but what gets 200 m from the rest is gone. A print stays as it was left to a tenth of a millimetre, also one that was pressed in ever so slowly. All of it comes to rest, and so does what lies on it: most within two seconds, and in six at the most of what was tried.
- None of it gets through a wall, a thing or a cloth, however thin that is and however fast either goes, at 24, 60 and 144 steps a second, also with matter on both sides. What is driven against a second wall is stopped by that too, at up to 28 m/s from 40 cm off. A blade takes along what it sweeps over at up to 150 radians a second, though it goes round more than once in a step: set its `spin` for that, since `carry` turns by no more than half a turn. A place that is found just across a cloth goes back to its side: matter gets from one side to the other only round an edge.
- It gives nothing more energy than that had: what falls into it is not thrown out. What is filled in round a thing does not push that away.
- The same calls of `Thick` give the same bits, and one that was saved goes on as if it had not stopped. Copies that are kept of it, and looking at it, change nothing. One that was cleared is as good as new, and what lay on it falls.

## What it does not do yet

- A long beam of pieces welded end to end and held at one end sways for seconds, and may not stop while steps are of random
  length.
- Drops on a flat floor lie beside each other and make no pool, and where many run into a hollow they lie on top of each other: what is to fill something is `Water`. A cloth does not tear, and does not stay creased.
- Drops that lie weigh nothing on a leaf, and those that slide do not drag it: only a landing pushes. A stuffed thing that was saved before drops could land on it has no outside for them until it is made anew. Drops do not meet each other in the air. A drop that runs leaves none of itself behind but for what `Wetness` takes.
- `Water` has no air in it: no bubbles and no foam. It gets under nothing that lies flat on a dry floor, and into no gap narrower than its parts. A flat thing that sinks may stay up to two parts above the floor. It is no sea and no river: over about 5 l a frame of a film takes many seconds. What is much thicker than oil goes faster than it should.
- `Thick` is no field: 2 litres may move in a live frame, and the rest of a field of snow stays drawn ground. The finer it is, the deeper a thing sinks in, so a live print and that of a film are not equally deep, and how deep something goes in that comes at 40 m/s depends on the length of the step too. Nothing narrower than two grains is seen: a palm shows live, and fingers need about 5 mm. Two bodies of it do not meet each other, nor `Water` and `Drops`. So fill two lumps that something is to lie across in one `Thick`: what lies across two of them may tremble by a tenth of a millimetre and keep both awake. It does not dry, melt or get wet, and tears only in lumps.
- What is much lighter than the matter on it, thirty times or more, may go on trembling a little under that, and keeps it awake. So may a very light board that lies only partly on it. What is pressed to next to nothing between two hard things goes up to a centimetre into them, and comes back once it has room. Over a cloth that is thinner than a grain its `skin` closes from both sides.
- What is soaked does not drip, weighs nothing and does not wet what it touches. The face of a cliff in the ground gets no place, so what lies there stays as it is. What is wet of the ground follows it once a second, so for that long water may run by the shape the ground had.
- Each frame of `Stains` takes about 150 bytes a place as JSON, so a long film of a large wet thing is better saved in a tighter form, or with a coarser `grain`.
- On the ground a drop goes by how that slopes over 10 cm, so a ripple narrower than that does not steer it, and one that runs over the brink of a step may hop there and be told to land again.
- What is lower than half of a drop does not stop one that runs fast: it goes over it. A slow one stops there. Ground that rises by a millimetre or less at once counts as a slope, not an edge.
- A cloth keeps off itself in simple folds. Its places are kept off its triangles, not its sides off each other, so where it is crumpled in folds as narrow as its `grain`, some of it may
  go through itself. There it is held where it is, not pushed out. A long strip that falls into a heap may go on trembling by a few centimetres a second.
- What is thrown at a cloth pinned by its edge at 30 m/s or more may go through: it would have to stretch to three times its length. A ball 6 cm across or less may at 20 m/s, and a stuffed thing at 5 m/s or if it is narrower than the `grain` of the cloth.
- Two narrow cloths may go through each other if one comes nearly edge on, mostly at 10 to 20 m/s, or if one of them is `rough` and comes fast.
- A pinned cloth that is folded at a right angle or sharper may let something small through at the fold: a ball or a stick that is thrown into it at 5 m/s, or a box or a plate that spins or stands on its very edge.
- A cloth may slip down over a tip thinner than 1 cm, and a `rough` one over one of 1 cm if it is thrown at it and not only falls.
- Two layers that are made in one and the same place do not keep off each other: neither is the upper one.
- How far a cloth bends depends on how its triangles lie; a finer `grain` brings it nearer to a strip of its stiffness.
- Two bendy things go through each other if poses lead them further into each other than they can give, and may if one is led more than 16 cm in a single step,
  or is hit hard by what weighs several times as much: a ball at 2 m/s or more with the other close behind, or a lump of mud.
- A bendy thing does not break or stay bent, does not meet itself, and is not pushed within half a link of where it is held by what does not give way. A `rough` one is
  pushed there by nothing, hard or soft.
- A box, a rod or a stuffed thing that is fast and comes aslant may still get past a leaf that weighs next to nothing beside it.
- The air goes by the wind it is given: nothing is in the lee of anything else, and a leaf does not lift as a wing does.
- A soft piece does not meet itself: a long limb may be folded into the body it is part of.
- A ray and a car's wheel do not see a soft piece; a car's body does.
- What is narrower than a `grain` may sink in between the places where a soft piece is met.
- What is too heavy for a soft piece goes down through it to what is under it, and the soft piece is not at rest until that is gone.
- Under about thirty times its weight a soft piece may shake a little for many seconds before it sleeps.
- A chain of joints with a load far heavier than it stretches; `Rope::hang` ties its ends for that reason. Raise
  `World::substeps` for a long chain of other joints.
- A car's wheel meets what is under its hub, not what is ahead of it: it climbs a slope or a plank, and its body stops at
  a step.
- No hull or mesh of the caller's own; build from parts. A capsule or ball meets a drum as a twelve-sided one.
- The ground is met at a piece's corners, face middles and round ends, so a spike thinner than that can poke in, and a
  ridge under 0.1 m thick can be missed by what is fast. Make a thin wall a `Fixed` piece.
- Two pieces moved by the caller do not see each other.
- A drum that slides askew over tiles at 12 m/s or more may, at some angles, hop a few centimetres at a seam.
- Two small loose pieces that meet corner to corner at 18 m/s or more may go through each other, since a step finds where
  they meet once. A fixed post is not passed so, but a load on a rope of links thrown at one at 56 m/s or more may get deep
  into it.
- A light piece that is struck does not look ahead at its new speed until the next step, so it may be knocked through a
  thin wall it all but touches.

## Cost

500 crates in one heap, all awake, took 5.5 to 6.5 ms a step on an M4 that other work was using. What sleeps costs its
place in the search for pairs and no more. Every check limits how often 500 crates and one fast piece ask for the ground
(`tests/physics/cost.rs`), and the nightly `bench` gate limits the 500 crates to 8 ms a step awake and 1 ms asleep
(`examples/heap_timing.rs`). What goes further than 0.02 m in a step asks for the ground along its way as well as under it.

A pillow of 162 lattice corners and 145 places on its skin, awake with a crate on it, took about 1 ms a step on a shared 4-core cloud machine where
the 500 crates took 12. What sleeps is held only against what may wake it: 1000 soft cubes asleep on one floor took 0.08 to 0.16 ms a step on a
busy M4. Every check holds that sleepers make no pairs (`src/soft/near.rs`), and the nightly `bench` gate limits the 1000 to 1 ms and to 20 times
what 125 take (`examples/heap_timing.rs`). One pillow awake among 400, of which the others sleep, takes as long as one alone; the gate limits it to 0.5 ms more.

1000 `rough` blades of grass of 3 `links` each, all awake in a wind that changes, took 2.5 to 5.9 ms a step on a busy M4, and 0.03 to 0.05 ms once they slept. All
in one tuft, each in the way of each, they took no longer. The nightly `bench` gate limits both to 6 ms and 1 ms, and every check holds that they make no pairs.

A pose that turns something broad looks for what is beside it in the same way. 800 sheets of 3 `links`, 2 m apart and each turned by a quarter in one step,
took 9 to 11 ms a step on a busy M4. The gate limits them to 50 ms and to 10 times what 200 take, and every check counts what they look at (`src/soft/sweep.rs`).

A cloth of a metre each way with 441 places, coming down over a box, took 9 to 11 ms a step on a busy M4, and one of 121 places that is `rough` 0.4 to 0.5 ms. Asleep they cost next to nothing.
The nightly `bench` gate limits them to 20 ms and 3 ms. While a cloth whips together fast the whole step is made in parts, up to 8, so that it does not get through itself in between; that costs as many times more to look for what meets.
Which cloths come together so fast is asked only of those that are near each other: 1000 small `rough` ones asleep took 0.06 ms a step on a busy M4 and 4000 took 0.26. Every check counts the pairs (`src/soft/sweep.rs`), and
the gate limits the 4000 to 2 ms and to 10 times what 1000 take.

2000 `live` drops in steady rain over 500 crates, 1500 a second and most of them bursting, took 0.9 to 1.2 ms a step on a shared 4-core cloud machine, and 0.4 to 0.5 over 50 crates. 47,000 of a film took 36 to 39 ms. The nightly `bench` gate limits them to 3 ms and 60 ms, and the 500 crates
to three times what 50 take (`examples/drop_timing.rs`). Every check limits how often drops ask for the ground (`tests/physics/drops_kept.rs`): once in 1/60 s for one that lies, up to 40 times for one that falls in a film and 10 times in a live frame. A tick that ends within a step makes that step again: at 144 a second 2000 `live` drops over 500 crates took 3.6 ms a tick on a busy M6, where 60 a second took 1.5 to 2.4.
Over 25 boards that swing, 8 pillows that shake, a cloth and 200 `rough` blades in the same rain, 2000 `live` drops took 4.5 to 6.5 ms a step of a very busy M6 and 50,000 of a film 130 to 200 ms, where 500 crates that stand still took 2.2 and 36 there. The same gate limits them to 8 ms and 250 ms.
So a live frame has room for that many drops over a few things that move, and over many only with a lower `most`.

4000 `live` places of `Wetness` under those 2000 drops took 0.9 to 1.4 ms a step over the 500 crates and over what moves, on a busy M6. For a film, one frame of 1/24 s with 58,000 places under 30,000 drops took 70 to 80 ms, and with 47,000 over what moves, which goes by 1/24 s a step as well, 75 to 90. The same gate limits them to 3 ms and 250 ms.
It goes by how many places there are, dry ones left out.

A `live` cup of `Water`, 190 ml in 860 parts, took 6 to 10 ms a tick with two balls in it and 18 to 25 with a cloth and a stuffed ball, on a shared 4-core cloud machine, and `skin` 7 to 12 ms more. There that is all of a live frame or more, so set `rough` or make it coarser where the rest of a frame needs its time. A pan for a film, 1.6 l in 58,000 parts, took 2.6 to 3.4 s for a frame of 1/24 s, and its `skin` 0.3 to 0.5 s: a film of ten seconds takes 12 to 16 minutes to make, once.
It goes by how much water there is and by how fine it is, moving or not. The same gate limits them to 12 ms, 30 ms and 5 s (`examples/water_timing.rs`).

A `live` lump of `Thick`, 2 l in 512 parts, took 2 to 3 ms in its worst tick with a hard ball thrown at it, 2 to 5 with a cloth or a stuffed ball and 5 to 9 with a soft hand of a palm and three fingers, let fall or led into it, on a busy M6. Snow is the dearest. `skin` took 2 to 3 ms more, and at rest it costs next to nothing.
A block for a film, 30 l in 30,000 parts, took 0.25 to 0.5 s for a frame of 1/24 s, with a hard ball or a led soft hand, and its `skin` 0.1 s: a film of ten seconds takes 1 to 3 minutes to make, once. It goes by how much of it there is while any of it moves, and by how stiff, light and fine it is: half the `grain` is sixteen times the work.
The same gate limits the worst tick to 16 ms and a frame of a film to 5 s (`examples/thick_timing.rs`).

Making the pillow took 3 ms. When the length of a step changes, what a soft piece looks ahead with is made again, which costs about as much, so
keep `dt` the same where soft pieces are many. A hit harder than its spring can stop makes it again too, a few times until it is over: for a
`firmness` of 10,000 and a `density` of 60 that is from about 6 m/s.

## Mutants

Every mutant of `drops/before`, `drops/clock`, `drops/facet`, `drops/form`, `drops/liquid`, `drops/motion`, `drops/one`, `drops/path`, `drops/push`, `drops/rain`, `drops/room`, `drops/shell`, `drops/swept`, `drops/trail`, `drops/tree`, `drops/view`, `joint`, `lib`, `outline`, `piece`, `ray`, `rod`, `rope`, `sleep`, `soft/bind`, `soft/blow`, `soft/cover`, `soft/give`, `soft/lead`, `soft/near`, `soft/poise`, `soft/press`,
`soft/sew`, `soft/tap`, `solve/bent/goal`, `solve/ends`, `solve/pace`, `solve/six`, `thick` and `wet` fails a test, and `local/mutants-physics` keeps it so (`docs/architecture/crates/loom-core.md`, "Laws under test"). No gate judges
the rest yet: `JUDGED_BY_NONE_YET` in `xtask/src/gates.rs` names each file. A file whose last survivor is gone is added to the gate and taken off that list.
