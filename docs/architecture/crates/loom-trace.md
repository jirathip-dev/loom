# loom-trace

The GPU's ray hardware, for the final frames of a film (`../../decisions/011-ray-tracing.md`). It opens the
GPU and follows light through a scene given as plain data, or through the scenes of a `loom-film` shot (`Reel`).
`examples/wool` is the proof it grew from.

May use: `wgpu` and `loom-render`. Nothing here may use it, and it does not compile for the web or for iOS (R11, `../crate-rules.md`): only a
film project names it. Never: files, a window, a clock. It holds the one `unsafe` block that turns on `wgpu`'s ray queries,
and no other (R5).

```rust
pub struct Tracer { pub adapter: wgpu::Adapter, pub device: wgpu::Device, pub queue: wgpu::Queue }
impl Tracer { pub fn open() -> Result<Tracer, TraceError>; }
pub enum TraceError { NoAdapter(String), NoRays(String), NoDevice(String) }
```

- **`Tracer::open`** looks at every GPU on every backend, keeps those with ray hardware, and takes the fastest of them: a
  discrete one before an integrated one, then the first found. It opens no window, asks for all of that GPU's limits, and
  waits for the answer.
- **`TraceError::NoRays`** names the GPUs found when none has ray hardware we know. Ray queries alone are not enough: some
  drivers answer them in software. `loom_render::has_ray_hardware` holds the sign we ask of each maker, and refuses an AMD GPU whose Mesa driver
  is told to emulate its ray hardware (decision 011). `src/pick.rs` takes the fastest of those that have it.
- **Shapes before their scene:** the caller submits the shapes, waits until the GPU has finished them, and only then builds the
  scene. Otherwise a shape can go missing on Metal without an error, also when one call builds both (decision 011).
  Making a shape smaller counts as building it: `Queue::compact_blas` only notes the work down, and a wait does not start it. Submit
  first, if only an empty batch, then wait.
- `wgpu` is exported again, so a caller builds its triangles, boxes and shaders with the version this crate has.

## The painter

```rust
impl Painter {
    pub fn new(tracer: Tracer, world: World) -> Result<Painter, PaintError>;
    pub fn paint(&self, ask: &Frame) -> Result<Painted, PaintError>;
}
pub struct World { pub meshes: Vec<Mesh>, pub strands: Vec<Strands>, pub surfaces: Vec<Surface>, pub pictures: Vec<Picture> }
pub struct Frame { pub size: [u32; 2], pub samples: u32, pub grain: f32, pub number: u32, pub moments: Vec<Moment> }
pub struct Moment { pub lens: Lens, pub studio: Studio, pub things: Vec<Thing> }
impl Painted { pub fn cleaned(self) -> Painted; }
impl World, Frame { pub fn into_bytes(self) -> Result<Vec<u8>, PaintError>; pub fn from_bytes(bytes: &[u8]) -> Result<Self, PaintError>; }
```

A `World` is what stays the same through a film: meshes, fibres, surfaces and pictures. A `Moment` says what of it stands where, in which
light and seen through which lens. `src/take.rs` has them all, as numbers and lists, and names no other crate. `Painted` has
`into_bytes` and `from_bytes` too, and the frame's `number`, so one machine can draw a frame and another finish it.

- **What it draws:** solid surfaces with a gloss, a metal's shine, a cloth's sheen, a glow and a picture; glass, water, smoke and sparks;
  fibres that scatter light within them; marks thrown on what lies under them; haze, with the sun in it, and sunlight seen in the air;
  wet ground, puddles, lying snow, rain and falling snow. **Its lights:** the sun, lamps, balls, a window, sun through a window, a dome
  and a sky.
- **A roof keeps things dry.** Whether the sky is open above a place is one ray straight up, so there is no map to be too coarse.
- **The eye sees through a face from its back,** as in `loom-render`, however many there are. Where the eye meets a back, one more search
  passes over every back and takes the nearest front, so a leaf with a face each way in one place is seen, and nothing past the far plane.
- **What is clear is no bounce.** A path may go through any number of layers and still has its 96 bounces. Past 4,096 of them it meets only
  what is solid, so clear things never hide the sky or a wall. What comes after a layer is found by the ray's own distances, and at one
  distance by its number, so a wall a hundredth of a millimetre behind a pane is seen, a kilometre from the middle of the world too. Only where
  nothing is that close does the ray start again behind the layer, so that a thousand layers do not each cost a search past all the others.
- **What is clear covers nothing before the sky,** however much of the sky it hides, as in the draft, whose depth buffer never holds it. All the
  light of a pane or a puff with nothing solid behind it is `front`, the light its own lamps throw on it too. Before a wall it is covered as the wall is.
- **A particle fades** before what its own ray meets next: for the eye nothing past the far plane and no face from its back. Through a
  parallel lens that room, and the edge of a pane, are seen from the eye's place, as in the draft.
- **Water** takes the marks on it and grows rough with the wind (`Studio::wind`), as in the draft.
- **Blur is sampled.** `Lens::opening` is a real opening: what is not at `focus` is blurred. The samples of a frame are shared among
  its moments, so what moves while the shutter is open is smeared. Fewer samples than moments are spread evenly about the middle of
  the shutter, so a quick test frame does not run ahead of a good one.
- **A lens may be `parallel`:** all its rays go one way, so a thing is as large however far off it is. Its near end may lie behind the eye.
- **The lens has two ends.** The eye sees nothing nearer than `Lens::near` or farther than `Lens::far`, two flat planes as the draft's
  camera has. Only the eye's own ray stops there: what lies beyond still throws shadows and shows in a gloss.
- **A lamp may cast no shadow** (`Lamp::casts`). Its light then goes through whatever stands before it.
- **What moves out of shape** is given a moment at a time: `Body::Posed` has the corners of a bent mesh, `Body::Grown` the fibres on it.
  Both are built for that moment and dropped after it, so fibres on a figure cost their memory once and not once a moment.
- **Any frame alone.** A frame's chances fall by its `number`, and nothing is kept from the frame before.
- **`PaintError::Lost`** names shapes that no ray finds. After it builds a scene, `Scene::lost` sends one ray at each shape in it, so a
  shape that goes missing on Metal stops the frame and does not leave a hole in it. A test takes each shape out by turns and sees it named.
  Posed copies of a mesh are one shape, and the ray goes to the widest triangle of any of them, so a copy bent flat hides no other.
- **`Painted`** has the light in linear numbers, how much of each pixel things cover, the rays and samples sent, the grain, and what leads its
  cleanup (`detail`). Two parts of that
  light are there apart too: the sky's (`open`), and what stands before the sky and covers nothing (`front`): panes, smoke, sparks
  and sunlight in the air. The tone curve needs both: it leaves the one alone and exposes the other.
- **A mark's picture ends at its edges,** and a surface's begins again there, as in the draft.
- **Marks lie on fibres too,** in place of the fibre's colour from root to tip, and fade by the way the skin faces at its root (`Strands::normals`).
  Fibres without normals take a mark from every side.
- A face starts its next ray from the place its ray hit and not from the corners: on a triangle a kilometre wide those are off by enough
  to shade itself. A ray that leaves a fibre first looks for the skin alone, nearer than a fibre may be.
- **Posed copies are counted first.** How many corners, triangles and bytes they come to is held to the GPU's limits before one of them is
  walked through, and their order goes straight into the GPU's memory, copy by copy.
- **So are meshes and fibres,** before a buffer is made: the triangles and corners of one shape, the bytes of its indices, which `wgpu` counts
  in 32 bits, and the bytes of all points and colours in one buffer, those that grow for a moment beside the world's own. No buffer passes
  the 4 GiB that a shader reaches, though Metal offers larger ones.
- What the world does not have, or a list too long for the GPU, is a `PaintError` that says so. So are bytes that are no film: a list
  is held to the bytes that are left, by the fewest that each of its parts can take, before there is any room made for it.

## Grain, its limit and its cleanup

- **A pixel takes samples until its grain is under `Frame::grain`, or it has `Frame::samples` of them.** Both are the caller's. No clock is
  asked, so a busy machine draws the same picture. At a level of 0 every pixel takes them all.
- **Grain** is the likely error of a pixel as a share of the light about it. The error is the largest of three: that of its colours; that of the sky's light, what
  stands before the sky and what things give, each apart; and that of how much things cover, times the pixel's light. The tone curve treats the parts
  differently, so an edge as bright as the sky behind it is grainy in the finished picture though its whole light never changes. In what is darker than the picture's mean it is a share of a light
  between the two, as the eye asks for less there. A pixel whose own samples agree by chance is held to the error of the 5x5 pixels about it, so one that has
  not met a thin fibre yet goes on while its neighbours do.
- **What a pixel saw never stops it.** Its samples are two halves, every other one, and each half stops by what the other half saw, here and in the pixels about it. The pixel is
  the mean of both, each as heavy, so it is right on average whenever it stops. Judged by its own light, a pixel that missed a thin fibre would stop and one that met it would go on:
  strands a sixteenth of a pixel wide then lost a tenth of themselves, and no frame said so. A half waits for the other, and what it draws past its own end only judges. So on the two woolly
  balls a pixel takes 197 samples and not 181. A frame that stops no pixel early, at a level of 0 or with too few samples for two rounds, is drawn in one half.
- **Samples go out in rounds** of 32, then half as many again as there are, and pixels stop only between two rounds. In each round but the last both halves go through all
  moments evenly, so a pixel that stops has seen the whole shutter; the last does too, as evenly as what is left allows.
  A pixel that has stopped stays so, however the grain about it is judged later: only one that took every sample can have run out of them.
  A film whose things change shape from moment to moment builds them again for each round. `src/grain.rs` decides in plain Rust, without the GPU.
- **`Painted::over`** counts the pixels that still had too much grain when the samples ran out: those that took every sample, also where both halves have stopped by then. They are judged by the light they kept, so by both halves together. Whoever draws a film names every frame where it is not 0.
- **`Painted::cleaned`** takes the grain out. Each pixel is mixed with those of the 11x11 about it that only chance parts it from: by the light of the 3x3
  about each, held to its measured error, and by what the eye's own ray met there: how much is fibre, how that lies in the picture, the way it faces and
  its colour, each held to its own error too. The light is held apart by where it comes from as well: the sky, what stands before it, and things, with how much things cover.
  The tone curve treats these differently, so snow as bright as the sky behind it would else be gone from the finished picture. What stands out by more than its grain stays, and so does a fibre that does not, as the eye met one there.
  It is our own code: no trained model and no other program.
- **A strand far thinner than a pixel** is in so few samples of a pixel that its light alone does not tell it from chance, and all it has of fibre is less than two alike pixels may differ
  by. So pixels are also held apart by how much is fibre along 16 straight lines through each, 7 pixels to either side, without the pixel itself: a strand is there on both sides of its pixels, and on one side at the most
  of those beside it, so what lies about a strand is cleaned as before. Against the finished frame of all samples, strands of 1/10 and 1/16 of a pixel keep 0.89 or more of their contrast before the sky, upright and at 45 degrees;
  without this, dark upright ones of 1/16 kept 0.41. The least is 0.69, for dark ones of 1/16 that lean by 0.3 before a wall. The last pixels of such a strand's end, and one that curls
  within those 15 pixels, are held less, as a line shows them on one side only.
  A line leaves out pixels with far more or far less fibre than its own, as the wool that a wall ends at, so the wall beside it is cleaned as well as anywhere.
- **The last digits of a sum are chance too** (`ROUNDED`): two pixels of one light whose samples were summed in another order differ by them, and with no other error either would keep the other out of its mix.
- **How much more fibre one line must have** (`MORE` in `src/clean.rs`) was measured on the two woolly balls, against a second frame of other chances. Lower keeps more of the faintest strands and leaves grain in the hollows of
  the wool; higher does the reverse. Walls and the inside of the wool come out the same with these lines and without.
- **How far apart what two pixels met may be** (`MET` in `src/clean.rs`) was measured on the two woolly balls, against a second frame of other chances. Of the true
  contrast three pixels wide, 0.58 to 0.71 stays inside the wool and 0.78 to 0.81 at its edge, where the strays are. Tighter keeps more, and grain
  comes back as specks; wider only blurs.
- **The cleanup looks at one frame alone,** so any frame can still be drawn by itself. It runs on the processor, on all its threads, and gives the same bytes on any
  number of them. The light, its cover, `front` and `open` are mixed by the same shares, so they still add up.
- **What it cannot know:** things seen in a mirror or through a pane lead it by their light alone.
- **Open (#287):** the most samples a frame may take and the machine for final frames. The owner chooses both once the proof has been timed on
  the RTX 4090; the numbers in `examples/wool/limit.rs` are where a film begins until then.

## A shot of `loom-film`

```rust
#[derive(Default)]
pub struct Reel { pub world: World, pub missing: BTreeSet<Missing>, .. }
impl Reel {
    pub fn moment(&mut self, device: &mut Device, scene: &Scene) -> Result<Moment, GpuError>;
    pub fn frame(&mut self, device: &Device, moments: Vec<Moment>, (number, samples): (u32, u32)) -> Frame;
}
pub enum Missing { Cutaway, Visibility, WrappedLight, TintedAmbient, Rim, WeatherOnFibres, PatternOnFibres, GlowOnFibres, ShineOnFibres, StretchedView, SkewedView, MirrorStrength, LightInSkin, ShineAlongHair, DrawnShade }
```

A shot is written once. `Film::open` (`loom-film.md`) gives the scenes that a frame's shutter sees, one at a time; `Reel::moment` takes all
that is drawn of one before the shot is asked for the next, which may free it, and puts each mesh, material and texture it meets into
`world` once; `Reel::frame` makes a `Frame` of the moments; `Painter` draws it; `Film::finished` gives the light the
draft's exposure, tone curve and titles.

- **What is missing is told.** `missing` has what the scenes had and the frames lack, in words that can be printed. The code takes a
  scene, its look, its weather and its materials apart field by field, so a new field does not compile until somebody has said what
  becomes of it.
- **One GPU.** The ids of two devices collide, so a `Reel` keeps to the device of its first moment and gives `GpuError::OtherGpu` for another.
- **The camera** may be a perspective or a parallel one. Its lens comes from the eye's own view and projection (`Handout::eye`), in `f64` and
  measured from the eye. Taken from the two multiplied, in `f32`, it lost its far plane 14 km from the middle of the world. One that is mirrored, or whose
  middle or ends are not straight before the eye, is told (`SkewedView`).
- **Lamps cast shadows as in the draft:** the first `LampShadows::count` of them, and none where the scene asks for none.
- **Fibres that move stay with their frame,** also when it has one scene. Those that hold still from one moment to the next go to `world`,
  once. A coat that changes after that has to hold still twice as long to go there again, so one that is held for a few frames at a time
  does not fill it. A mesh always goes to `world`: a shot that uploads a new one for each scene has them all there.
- **A picture from three sides stays on its mesh.** It lies by the mesh at rest, as the draft lays it (`vs_skinned` reads the unbent
  corners), so it does not swim when bones bend the mesh.
- **Mirrors have one strength.** A gloss mirrors what is there, so `EnvironmentLight::specular` has nothing to turn up or down. A scene
  that sets it to anything but 1 is told so (`MirrorStrength`).
- **A material is what the draft draws.** `Device::finish` gives its numbers as the draft's shader gets them, so a broken one looks the
  same in both.
- **What the draft fakes is gone:** ambient occlusion, contact shadows, bounced colour, water reflections, the sparkle of ripples too small to see and
  smoothed edges are not taken over. The light and the samples give them.
- **Softness the scene does not say:** the sun is 0.01 radians from middle to rim and a lamp a ball of 5 cm, so shadows are a little soft.
- **The lens** opens as wide as gives, at twice the range from the focus, the largest blur the draft has there.
- **Fibres** keep the colour of their coat. Among fibres light takes on a fibre's colour more than once, and wool came out up to a
  quarter darker than its draft. So the colour `c` of a coat's fibre becomes `c + 0.45 c (1 - c)`. Measured on a ball of wool in six
  greys, under the sky's light and under the sun: from a grey of 0.2 up within 10 % of the draft, below that within a quarter.
- **Pressed, wet, drooping and tipped fibres** (`loom_render::Fibres`, `Worn`) are taken as the draft draws them, the colour of the tips by `StrandLook::tip`.
- **A decal on a coat** colours it as in the draft, made brighter as the coat's own colour is (`StrandLook::lift`). It fades by the way the skin faces. The
  draft's ribbons are rounded, so there a little more of a decal is left where the skin turns from it.
- **A coat's material** gives its fibres its colour and the mean shade of its texture. A texture whose shade or bends are not even, a glow, and a metal's shine or water's waves
  are told (`PatternOnFibres`, `GlowOnFibres`, `ShineOnFibres`). Its gloss and its sheen are the fibres' own here, as they scatter light within them.
- **What stays different on purpose:** gold and wet ground mirror what is there, and water is lit by `EnvironmentLight`, which the draft
  does not give it, so it is brighter then.

A frame is the same bytes alone and in a range, though a range's `world` holds more: `tests/rays/shots.rs`.

## The frames example

```console
$ cargo run --release -p loom-trace --example frames shot <film> 10 20          # frames 10 to 20 of a loom-film shot, as a film's folder
$ cargo run --release -p loom-trace --example frames balls <fibres> <film>     # a frame of two woolly balls, as a film's folder
$ cargo run --release -p loom-trace --example frames draw <film> <out> 10 20    # frames 10 to 20 of a film's folder
$ cargo run --release -p loom-trace --example frames draw <film> <out> 10 20 320 0.2    # the same, with the most samples and the grain level
$ cargo run --release -p loom-trace --example frames limit 600 720 1920 1080 125.417    # the most samples for 720 frames in 600 minutes
$ cargo run --release -p loom-trace --example frames finish <out> <pictures>    # the shot's frames as its film finishes them, with a master and a record
$ cargo run --release -p loom-trace --example frames check <film> <pictures> 10  # frames from 10 on again, held to that master
```

A film's folder holds all that its frames need: `world.bin` and a `frame-000010.bin` for each. `draw` opens no window and reads nothing
else, so the folder can go to another machine. A folder takes one film: `shot` and `balls` refuse one that has frames or a world in it,
whose frames would be read against the wrong world, and one that has a master or a record, which they would write over. A frame whose name is not as they write it, as `frame-1.bin`, is refused by name. It draws all frames, or those from the first number to the last; two more numbers set the most
samples and the grain level. If one frame of that range is not in the folder, or its file holds a frame of another number, `draw` names it and draws none; `finish`
holds the drawn light to its name in the same way, and refuses a frame that its film does not have before it opens the GPU. Each frame is cleaned; `frame-000010-grain.png` shows it before that. `draw` ends with the frames
that ran out of samples and how many of their pixels have too much grain left. The grain of a frame of one sample is unknown, and is printed so. Beside each picture it writes the frame's clean light, which `finish` takes: it gives
that the draft's exposure and tone, and writes draft and final frame side by side. `examples/wool/shelf.rs` is the shot, written as any
film project writes one.

**The record** (`loom-film.md`). `shot` and `balls` put a `record.txt` into the film's folder: the film, its sample limit, its grain level and the commit. `draw` puts one beside
each clean light, `frame-000010.txt`, with the GPU, driver and OS that drew it and the light's fingerprint, so frames of several machines can be
copied into one folder. `finish` joins them: light that is not the one that was drawn, a part that does not say what drew it, or a set from two GPU models, drivers or OSes, is an error. It
holds the very bytes it finishes to the fingerprint once more, so light that is replaced meanwhile is refused too. A folder takes one master: `finish`
refuses one that holds a master or a record, `draw` puts no pictures into one that holds a master, and no command writes over a `record.txt`. `draw` and
`finish` refuse a film whose loom or scene is at another commit than the one the program was built from (`loom_film::SOURCE`); `check` only tells it, but refuses a record that leaves out a commit, `ffmpeg`, the sample limit or the grain level. A change in no commit has a fingerprint of its own, of each changed or new file, so two of them are two sources; what the
examples write is left out of it by name (`WRITTEN` in `loom-film`'s `build/source.rs`), so a film may lie in a folder of the checkout. `check` draws frames again by the record's own limit and level, cleans and finishes them, and holds them to the master, to the last byte or by the look.
An image of another size than the film's is refused, and without numbers so is a record that does not have the same frames as the master.

`draw` prints what a sample of a pixel took, in nanoseconds with three digits after the point and rounded up, the cleanup and the files with it, over all samples that were truly taken. `limit` takes the
number as it is printed, so the film fits its time at the price measured. It makes the most samples of that: from the
minutes a film may take, its frames, their size and the dearest sample of the shots measured. The number is then given to every frame
of the film and stands in its record; no frame asks how long it took. A film is drawn by one GPU model, driver and OS from start to end, as only those repeat every byte.

On an Apple M6 the two balls, 800,000 fibres at 1920x1080 and 320 samples, took 5.9 s to build and 82.6 s to draw, with 9.6 GB of
memory at the most. It has not been run on Vulkan yet.

## The proof scene

One scene that uses the whole toolbox at once, `examples/wool/proof`. Two soft toys built in code stand on moss. A hard thing rolls up to
one, they lean on each other and squash, one holds a bendy leaf, a cloth rests on the other, and drops and a small splash wet
their fibres. Their eyes, lids and mouths move.

```console
$ cargo run --release -p loom-trace --example frames proof stills round target/stills 1.2 4.8     # pictures of the draft at those seconds, on any GPU
$ cargo run --release -p loom-trace --example frames proof draw round-moving target/drawn         # its final frames, before and after the cleanup
$ cargo run --release -p loom-trace --example frames proof draw round target/drawn 0 47 160 0.2   # frames 0 to 47, with the most samples and the grain level; a size such as 960x540 may stand anywhere after the folder
$ cargo run --release -p loom-trace --example frames proof finish target/drawn target/finished    # master, record, sound, a pair of cleaned and uncleaned, the film
$ cargo run --release -p loom-trace --example frames proof check target/finished 10 20            # plays the scene again, draws frames 10 to 20 again and holds them to the master
$ cargo run --release -p loom-trace --example frames proof live round                             # the same scene played in a window
```

**Four films.** `round` and `long` are the whole scene, 8 s, with two very different casts: two round woolly ones with a ball and a
broad leaf, and two long-limbed ones of short fur with long bendy ears, a drum and a narrow leaf. `round-moving` and `long-moving` are 5 s to judge the grain
by: a slow camera past still toys, then a toy that moves before a still camera. A cast is plain data (`cast.rs`): lumps, strips, coats, colours. No other file knows which cast it plays.

**What does what.** `script.rs` says where the toys wish to be and what their faces do; `stage.rs` lets `loom-physics` answer. A
toy is a stuffed body led to its pose, so it still gives where it is pressed. The leaf, the ears and the cloth are held at one end or edge and
free at the other. Every touch between them is looked for by `loom_render::touch` on the bent skins, not told by the script. It presses the
fibres there, and `loom_audio::Touches` makes it heard. `dress.rs` gives a `Scene` of one step, and that same scene goes to the draft, the tracer and the window.

**How a soft thing is drawn.** One mesh at rest is bent by joints that stand at the corners of a grid through the toy (`bones.rs`). A place goes with four
corners of its cell, whose weights always make 1, so none starts or stops with a jump. What is worn on a face or held in a hand is moved
and turned with the skin and keeps its own form; the three parts of an eye go as one, so no pupil comes through its lid. An open mouth is a row of small dark pieces from lip to lip.
A leaf and an ear are a smooth curve through their cuts, and each corner has the normal of the curled face there: with one normal for a whole row the sun stops face by face, in steps. A cloth is met 7 mm thick, so that it lies on the fibres and not on the skin.
`Wardrobe::scene` frees the water of the scene before it, so each scene is taken before the next is asked for.

**It repeats.** The whole scene is played before the first frame, in steps of 1/96 s, by nothing but the script and one seed. A
frame takes its bones and drops between two steps by its time. A `World` is made for each final frame alone, so a frame
does not know which others were drawn. `finish` writes a `Record` with the seed, the limits and the prints of each frame and the sound.
`check` needs nothing but that folder: `sound.wav` must be the one of the record, and the scene played again must give every sample of it. It
gives no frame a second try.

**The window** plays the same script and casts with rougher settings (`Detail::LIVE`, `Finery::LIVE`): 60 steps a second, `Level::LIVE`,
larger cells, fewer joints and three tenths of the fibres, each thicker. It is close to the film and not the same to the bit. It prints what a frame and a step took.

**`beside.mp4`** has the frames before their cleanup on the left and after it on the right. `draw` notes the prints of both pictures and of their light in
`frame-000010.pair`. `finish` holds every picture to that before it starts, hands them to `ffmpeg` one by one itself (`pair.rs`), and counts the frames of the
film, so a picture that is missing, cut short or another is an error and never a side that stands still. The most samples and the grain level of a real
film are chosen by it and by the time a frame takes, so neither is settled until both were seen on the GPU that draws the film.

**The ears** of the long toys meet each other too. They are drawn as flat as they are met, cupped by 0.035 of their width (`cup`), and in as many slices as their curve needs, or else
two that only touch would be drawn one in the other.

**Limits.** The fibres of two ears that touch may still go into each other, and so may their skins by about half a millimetre in the film. A frame draws at most 1,024 clear things, water first and then the largest drops, and a toy at most 256 wet and pressed spots, the wettest first.

`proof/tests.rs` plays each cast twice on the live settings and holds both runs to every value and every sample. It looks for all that is promised above:
each touch that should be, the sound of each and of the splash among all others (`heard.rs`; a toy that only sits on the moss makes none), the squash, the lean, the leaf in the hand, the cloth at rest and off the eyes (that also as finely as a film is played), the roll, the wet fibres, the lids over the pupils, and how far one thing goes into another. `bones.rs` holds every soft thing of both casts at rest to the form it was made in, `stage.rs` a splash
without rain to wetting fibres, `form.rs` each strip to normals that follow its faces, and `face.rs` an open mouth to being dark between its lips and nowhere else.
A drawn frame needs ray hardware, so that test is skipped without it; that `Reel` lacks nothing of these scenes is held on any GPU.

## The wool example

```console
$ cargo run --release -p loom-trace --example wool                          # target/wool/wool-512.png and .pfm, 1920x1080
$ cargo run --release -p loom-trace --example wool samples=320 out=target/b # fewer samples, another folder
```

`from=folder` draws `left.fibres` and `right.fibres` from there instead of its own wool: for each fibre 63 `f32`, low byte first,
which are 15 points of x, y, z and half the thickness, then a linear colour. `loom-render`'s `fibres` example writes such files.
The fibres are counted by the files' lengths, and too many for the GPU are refused before any is read.

One frame of two woolly balls, 800,000 curled fibres in all, traced without a window on whichever backend `Tracer::open` picks. It prints
the time, the rays a second and the grain (from two samples on). Where `wgpu` can tell (Vulkan and DX12, not Metal) it also prints the GPU
memory in use and the memory reserved, once every buffer a sample needs is there; reading a picture back takes more for a moment. The `.png` is
to look at; the `.pfm` is the linear light. A word it does not know makes it list those it does, and so does a camera that can draw nothing: a
zoom of 0 or less, a number that is not finite, or one so large or small that a ray to the picture's corner has no direction left.

A picture or a coat of wool too big for the GPU is refused before a fibre grows, with the most it takes (`room.rs`). On an Apple M6 that is
524,280 pixels a side, 268,435,455 in all, and 3,195,660 fibres a ball. No storage buffer may pass 4 GiB: on Metal a shader reaches no further.
Nor may one ball's triangle indices, as `wgpu` counts their bytes in 32 bits: 4,260,880 fibres a ball, on a GPU that takes more triangles than the M6.

It takes 65,536 samples at most (`MOST_SAMPLES` in `film.rs`), and refuses more before it opens the GPU. Light is summed in an `f32`, and up to
there rounding can take at most 1 part in 256 from a pixel; the rays of a pixel are counted in a `u32`, which holds 170 times as many samples.

A ray here is one search of the tree: `settle`'s second look counts, and a search with no room between its ends is not made and not counted.

On an Apple M6 busy with other builds: 83 s at 320 samples, 155 million rays a second, 19.4 a sample. It has not been run on Vulkan yet.

What a renderer built on it keeps:

- **Triangles.** A fibre is a three-sided tube, shaded as if round, and 1.209 times wider so that it looks as wide on average. Boxes with our own curve test were 4 to 10 times slower.
- **One owner for a tie.** Two fibres can be hit at exactly the same distance, and which one the GPU names changes when the tree is
  built again. `settle` in `film.wgsl` looks once more and takes the lowest.
- **Light goes to memory at each bounce** (`kept` in `film.wgsl`). With a path's sum left in a variable until its neighbours ended too,
  about one sample in 40 million came back at exactly zero on an Apple M6. Why is not known. With
  `kept`, none did in 300 samples of the whole frame, each drawn twice.
- **96 bounces.** Bright wool passes light on for long: 24 took 12 % of the red out of the shaded side of the orange ball.
- **The brightness cap spares the first bounce.** A cap on the whole sample took 13 % off the lit side.

One build on one machine gives the same bytes each time. An edit to the shader, even one that means the same, rounds differently and
gives another pattern of grain; so may another GPU or driver.

## Tests

`src/pick.rs` tests the choice on made-up GPUs: ray queries without the hardware, hardware told to emulate, and a mix where the fastest cannot trace.

`tests/rays` sends six rays at one triangle and at one box that holds a ball of the test's own maths, and checks what each
meets and how far away. It builds each shape in a submission of its own and waits for it. Without a GPU it is skipped, or fails under `LOOM_GPU=required`. On a GPU without ray hardware, such
as a hosted runner's, it is always skipped and says so.
What a `Reel` makes of a scene needs no rays, so the tests in `shots.rs` that look at that alone run on any GPU.

`tests/rays/shots.rs` writes shots with `loom-film` and draws both the draft and the final frame of each. In blocks of eight pixels the
two agree: moving things, plants, glass, a lamp, smoke and a mark; wool; a pond; misty air with sunlight in it; wet ground, lying snow, and
rain and snow under and beside a roof; sparks, a glow and sunlight in the air before a black sky; a material of broken numbers; a mark
on a pond in a gale; bands on a mesh that its bone bends; a parallel camera; a mesh replaced for each scene; a pane that shows at its edges alone, beside
a parallel camera; half a pane and smoke before a black sky; wool under a dim texture; fur with another colour at its tips, pressed and wet on one side; a decal that meets nothing but wool or fur, and one from above on a ball of wool; a camera 17 km from the middle of the world; lamps of which none, one or all cast shadows. What is
nearer or farther than the camera sees is in neither. A frame of another time does not agree. A frame has the same bytes alone and in a range, and a
scene with all that cannot be drawn has it told. A second GPU with the same ids is refused.

`tests/rays/through.rs` looks through things: thousands of clear layers before the sky, a glow and a wall; a wall micrometres behind one pane and eight; thousands of backs; haze
before particles of several densities, by sums on paper; particles before a wall, its back and one past the far plane; a mark on water; wind; a
parallel lens, its edges and soft spots by sums on paper; and a pane, a puff and a flake cover nothing before the sky and all of a wall.

`tests/rays/frames.rs` draws small frames: one drawn twice, alone and among others has the same bytes; one kept in a file and read back too; fibres that
grow for a moment look as the world's own; a fibre goes over to the colour of its tip, also within one step; a mark gives fibres its colour where their skin faces it, on a turned copy too; a leaf of two faces in one place is seen; matte faces, the sun, a ball, a window, a lamp, haze, a mark and glass give as much light as
sums on paper say; an open shutter and an open lens blur what they should; the eye sees from its near plane to its far one; a lamp that casts no shadow shines through what stands before it; a posed copy with no room hides
no other; a mark ends at its picture's edges; none of many shapes is lost; and what cannot be drawn is refused.

`tests/rays/grain.rs` draws a tuft and one stray fibre before a wall: a pixel stops under the level, is no darker for it and has seen the whole shutter; a
frame that ran out of samples says so, also when both halves of a pixel stopped at the last round; a clean frame is nearer to one of many samples and keeps the stray fibre; and a slow move of the camera flickers less than uncleaned.
Finished with the tone curve, snow as bright as the sky stands out as much after the cleanup as before it, and fibres before the sky are nearer to a frame of many samples.

`tests/rays/thin.rs` draws strands of 1/10 and 1/16 of a pixel, dark and bright, upright and leaning, before the sky and a wall, at the grain level and the most samples that a film begins with: over many frame numbers they cover as much as
with all samples, and once cleaned and finished most of their contrast there is left.

`tests/rays/repeat.rs` makes a short traced film again from its record's text, with a new painter, cleans them, and holds chosen frames to every byte. Another pattern
of grain is within the limit for another GPU and not for the same one; another moment is past it.

`src/` tests without a GPU how a frame's samples are split into rounds and halves, that a pixel which stopped takes no more, that each half is stopped by the other alone and strands drawn so are all there on average, what grain is in light and dark, and the cleanup on made pictures: grain goes and the light
stays, a stray fibre as faint as the grain stays, a strand that few samples met does too, a wall is as clean beside wool and strands, so do edges of colour and of facing, a bright speck leaves no blot, a broken pixel spoils no other, light of one brightness is kept apart by where it comes from, and a slow move does not flicker. They test how samples are spread over a shutter, that a list too long for its bytes is refused before there is room for
it, that fibres of a broken number of steps are, that posed copies, fibres and all points together are held to each limit of a GPU, that a lens far from the middle of the world keeps its ends, and which coats are kept for the whole
film. The frames example tests that a range with a gap, a second film in one folder, a frame of another name, a file that holds another frame, light of a frame past the film's end, frames of two drivers or of none, light replaced after it was looked at, a second master in one folder, a shot or a drawing into the folder of a master, a damaged image with a good one after it, an image of another shape with as many pixels, and a finished record that leaves something out are refused.

Kani proves that numbers, kinds of surface and ways to lay a picture come back from a saved frame bit for bit, that a list is never longer than its
bytes, that the rounds of a frame take each sample once, and that no GPU without ray queries is chosen
(a `proofs.rs` under `keep`, `grain`, `words` and `pick`, the nightly `kani-film` gate).

The wool example tests itself: a hundred scenes of shapes just made smaller each draw what a scene that waited draws; the window's light is
right with its edges in order; a ray along a fibre still gets three square axes; each search of the tree is counted once; a path that chance may cut short keeps its light
on average, the window's gleam too; a camera that draws nothing is refused; so are a picture and a number of fibres one past each limit of a GPU; so is one sample past the most, and that many still add up; memory in use is told apart from memory reserved; and grain is told
only where it can be measured. The first five need ray hardware and are skipped or fail as above.

Every mutant of `grain`, `keep`, `paint/pixel`, `pick`, `reel/coats`, `reel/missing`, `take` and `words` fails a test, and `local/mutants-trace` keeps it
so (`docs/architecture/crates/loom-core.md`, "Laws under test"). No gate judges the rest yet: `JUDGED_BY_NONE_YET`
in `xtask/src/gates.rs` names it. `gpu`, `lib`, `paint`, `scene` and `shapes` do their work on ray hardware, which a hosted
runner has not.
