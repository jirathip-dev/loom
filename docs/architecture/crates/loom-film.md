# loom-film

A list of shots in, a video out: the frames to draw, the sound they come with, a storyboard, and the arguments for the
`ffmpeg` that puts them together. Films, characters and stories stay with the caller
(`../../decisions/010-film.md`).

May use: `loom-render`, `loom-audio` without its `device` feature, and `glam` for the camera's matrices. Nothing here may use it. Never: files, a
process, a clock. The binary that makes a film starts `ffmpeg` and writes what this crate gives it (R10,
`../crate-rules.md`); `examples/shapes/main.rs` shows how.

```console
$ cargo run --release -p loom-film --example shapes                             # target/film/shapes.mp4, 1080x1920 with sound, its master and its record
$ cargo run --release -p loom-film --example shapes draft                       # the same at half the size
$ cargo run --release -p loom-film --example shapes video                       # the MP4 again, from the master
$ cargo run --release -p loom-film --example shapes check target/film 40 60     # frames 40 to 60 again, held to the master
$ cargo run --release -p loom-film --example shapes storyboard                  # a still a shot and a page that shows them
```

## A film

`Film::new(size, rate, shots)` takes shots in the order they are seen, or says as a `FilmError` why they are no film. Each
side is an even number up to 8192, as H.264 needs, the rate is 1 to 120, and a shot lasts from a frame to an hour.

A `Shot` has an id, its seconds, the second its still is taken at, what the storyboard says about the picture and the
sound, its cues, and a closure that gives the `Scene` at a `Moment`. The closure is handed the `Gpu`, to upload what only
this moment needs, and the caller's own world `W`: its meshes, its materials, a finished run of `loom-physics`. It must give
the same scene for the same moment; the storyboard asks for one moment of a shot and no other.

**One kind of shot is one file.** A function that gives a `Shot` is a kind, and what it takes is how two takes of it differ. In
the example each file in `film/shots/` has one, `ci/gen` writes the list of them in the order of their names, and so two
people who add a shot each touch no file of the other's. Names count in tens, so one more fits between.

**Time.** The crate decides which frames there are. A shot has the whole number of frames nearest its length, and every
`Moment` is a frame's number over the rate, so a film never drifts and its draft has the same moments. A second of the
film, of a `Cue` or of a `Title` is an `f64`, as an `f32` gives two frames one time after a day and a half; a second of a
shot is an `f32`, which an hour fits. `Moment::clock` is the film's second as `Scene::with_time` takes it.

**A cut** is where one shot ends and the next begins. `Device::cut` makes the renderer forget the frames before, so nothing
of one shot smears into the next, and the same film gives the same frames on a new GPU or a used one. As the first frame of a
shot has no history to smooth its edges with, it is drawn `settle` times, 16 unless told otherwise, and kept once. A still
is drawn the same way, so on edges that move it may differ a little from the film's own frame.

**The camera.** A `Camera` is a place, a target and how tall its view is. A `Move` goes from one to another and starts and
stops softly; `soft` is that same ease for anything else, a way round a target for one. It never leaves 0 to 1 and never
turns back, to the last bit.

## Sound

`Film::sound(&mixer)` gives left and right samples at the mixer's rate, as many as the picture is long, to the nearest sample. The
caller's `Mixer` holds the sounds, and is copied and not changed, so asking twice gives the same samples. A `Cue` is a sound or a
`Song` at a second of its shot, or of the film for one in `Film::cues`. One before the start of its shot is heard under the
shot before. A cue that is given `secs` is told to stop after them. Its time is rounded to a sample once, from the start of
the film. A song is asked for one tick at a time and no more once it is over, so a short one costs a long film nothing.
The film's `ending` fades all of it out, to silence at the last sample however short the film.

What `loom_audio::Touches` gives for a tick is a `Cue::sound` each at that tick's second, and is then heard as it is live.

The mixer's limiter holds every sample within 1, however many sounds play at once.

A film goes to a file and needs no loudspeaker, so this crate brings no `cpal`. A film maker that names `loom-audio` too, for
its `Mixer`, writes `default-features = false` there as well, or the default brings it back. `ci/no-device` holds this
crate to it, built alone.

## Titles

A `Title` is a picture the caller supplies, laid over any stretch of the film with a fade at both ends. Its place and
width are shares of the film's, so it lies the same in a draft. What lies outside the film is left out, however far. It
is blended here and not by `ffmpeg`, so it is on the stills too. This crate shapes no text.

## Storyboard and export

`Film::stills` draws one picture a shot, and `Film::page` is a web page that shows each, as `<id>.png` beside it, with
its times and what it says. A browser lays out the captions, so no font is needed here. An id is letters, digits, `-` and
`_`, so it is a safe file name.

`Film::export` gives the arguments for an `ffmpeg` that reads the frames on its standard input and the sound from a wave
file (`loom_audio::wav`, an RF64 file past 4 GiB, so a long film loses no sound). `Film::image` gives those for one
still. `ffmpeg` is a program the caller has installed; it needs `libx264` and to be version `FFMPEG` (see the record).

- H.264 in `yuv420p`, converted with the BT.709 matrix and tagged BT.709 throughout, so a player that reads the tags
  shows the colours that were drawn.
- AAC at 48 kHz, evened by `loudnorm` to -14 LUFS with peaks under -1.5 dB, then held to as many samples as
  `Film::sound` gives at that rate.
- `Export` sets the quality, the loudness and the peak.

## The master and the record

What is needed to make a film again later, and to tell that it is the same (`../../decisions/015-film-record.md`).

- **A raw frame** is a `Raw`: red, green and blue in linear light with the colours of BT.709, after the tone curve, the grade and the titles, so 0 to 1.
  `Film::raw` draws those of the numbers it is given on a `Gpu::offscreen_linear`, each as the whole film has it, and
  `Film::finished_raw` makes one of the light of another renderer. Its steps are 16-bit floats, far finer than a video's.
- **The master** is a folder of EXR images, `frame-000010.exr`, one a frame, in 32-bit floats, so it has every bit and opens in other
  programs. `Film::master` and `Film::from_master` give the arguments for the `ffmpeg` that writes and reads it, `Raw::bytes` what goes through
  the pipe. Every MP4 is made from it: `Raw::pixels` is what `Film::export` reads. 270 frames of the example at 1080x1920 take 500 MB.
- **The record** is a `Record`, and `Record::text` a page of plain lines beside the film: its name, size, rate and frames, the sample limit and the grain level, the seeds, the
  commits of the scene and of each engine, `ffmpeg`, who made the frames, and a fingerprint of the sound and of each raw frame. The
  caller fills in what only it knows; the example does so in `machine.rs`, which it shares with that of `loom-trace` and which lies there, as R5 lets that crate take no code from outside. An engine is every project whose code moves a pixel, as a project that names loom finds them in its `Cargo.lock`.
- **The source is the one that was built.** `SOURCE` is loom's commit, and a fingerprint of what was in no commit, at the moment `loom-film` was built (`build/`). So a program that was built before the checkout moved on
  still names what it runs. Cargo builds the crate again after a commit, a checkout or a change of any file that lies in the checkout. Built anywhere else, as in a vendored copy, `SOURCE` is empty, and the examples then record and check nothing. A film project takes the commit of its own scene at build time too.
- **A `Maker`** is the machine's model, its OS, its GPU and the driver, for each step that a frame went through: `drawn`, and `finished` if that was another. `MACHINE`
  and `OS` are the programs that name the first two. On Metal the driver is the OS's. Elsewhere Vulkan has to tell the driver's name and its version, DX12 the version and GL its version line; `wgpu`'s `?` and `0.0.0.0` tell nothing and leave the part blank.
- **A fingerprint** is SHA-256, so other programs give the same: `shasum -a 256` of the wave file, or of a frame as
  `ffmpeg -i frame-000010.exr -f rawvideo -pix_fmt gbrpf32le -` writes it.
- **One film, one GPU.** `Record::join` puts the records of parts together, and refuses parts of two films, GPU models, drivers or OSes: a shot
  whose frames round differently may flicker. Several machines of one kind are fine, and all are named.
- **A record says who drew it.** `Record::made_in` refuses one that lacks the maker of a step, or has a step too many; `join` and `compare` refuse
  parts and records without makers. A maker's machine, OS, GPU and driver are each something, with one space between words: a blank, unknown (`?`, `0.0.0.0`) or padded one is refused by `read`, `text`, `made_in`, `join` and `compare`, also in a record made in Rust. So a frame of unknown origin is an error, and never gets the wider limit of another GPU.
- **A finished film's record leaves nothing out.** `Record::finished` holds it to its `Needs`: the steps, `ffmpeg` at `FFMPEG`, the commits of the scene and of each engine, and the seeds,
  sample limit, grain level and sound that this kind of film has. The examples ask it before they draw, check or export. A commit that is there but another than the program's own is only told by `check`.
- **An image has the film's size.** The bytes of a frame do not say its shape, so `exr_size` reads it from the image's own header, and the examples hold each image to the film before `ffmpeg` reads it.
- **A damaged image is an error.** Left to itself `ffmpeg` skips an image it cannot decode and gives the next one in its place, so all arguments have `-xerror`, which ends it there.
- **A video is made aside.** The example's `video` writes into a new folder of its own, `shapes.begun-<process>-<number>`, moves the MP4 out when it is whole, and takes away that folder and nothing else.
- **A record is of one film.** `Record::fits` holds its name, size, rate and number of frames to the film that is about to use it, and `Record::read` refuses a size, rate
  or number of frames that no `Film` has. The example's `video` and `check` ask both, and that each frame they want is in the record, before they start `ffmpeg` or a GPU.
- **A new master replaces the old one whole.** The example takes the frames of the master before away first, so none is left that the new record does not have. It takes only files that are named
  as `Film::master` names them, and leaves any other image. `shapes check` without numbers wants every frame of the film; a part of it has to be asked for.
- **One `ffmpeg`.** `video_tool` reads what `ffmpeg -version` says and refuses any version but `FFMPEG`. To take a new one, change that word and
  make a film with it.

`Record::compare` holds a frame that was drawn again to the one in the master, which has to be the record's own:

| Drawn again by | Has to have | Else |
|---|---|---|
| the same GPU, driver and OS | every byte | `Repeat::Other` |
| any other | blocks of eight pixels within `Limit`: 8 of 255 for the farthest, 1 for the mean of all | `Repeat::Other` |

A sample that is no number counts as black, as `Raw::pixels` shows it. Both `Repeat::Near` and `Repeat::Other` have a picture of what differs. Blocks and not pixels, as grain falls in another pattern on another GPU.
The limit comes from the approved close view of wool, which is grainy: at 1920x1080 and 320 samples, two builds of the shader were 1.7
apart in the farthest block and 0.1 on average, and 320 samples beside 512 were 4.5 and 0.7. It has not been tried on a second GPU yet.

A busy GPU rounds a pixel of `loom-render`'s light another way about once in 250 runs. So the example's `check` draws a frame that is another once more
before it says so: a fingerprint does not come right by chance.

## Final frames

A renderer that takes minutes for a frame asks for frames one by one. `Film::open` gives it those with the numbers it names, each
as an `Opened`: the exposure of its draft, what its shot had set on the GPU for it (`Settings`: the exposure's limits, the bloom and the grade), and by `Opened::scenes` the scenes that its shutter sees. Those come one at a time, and the
renderer takes what it needs of one before the shot is asked for the next, so a shot may free a mesh and upload another each time. A shot is written once, and neither it nor this
crate knows which renderer that is.

- **The shutter.** `Shutter::open` is the share of a frame's time that it is open, a half by default, about the frame's own moment, so
  what moves is smeared about the place the draft shows it at. `Shutter::scenes` is how many scenes stand for that time. It never
  leaves the shot. The closure of a shot is then asked for moments between two frames, and a world that only knows whole frames
  must give the nearest.
- **Any frame alone.** Exposure carries over from frame to frame, so `open` draws the shot's draft from its start up to the last
  frame it was asked for, and gives each frame the exposure its draft had. A frame is so the same alone and in the whole film.
  Each shot begins with the GPU set as the film was given it, in the draft, the stills and the final frames, so a grade that a shot sets
  ends with it. `open` leaves the GPU set as it found it.
- **One look.** `Film::finished` takes the light back, finishes it with the bloom and the grade that this frame's draft had, and the same tone curve
  (`Gpu::develop`), and lays the titles over it. `Film::finished_raw` does the same for a master.

## Tests

`tests/film/` draws the example's own film small: twice on one GPU and once on another give the same frames, but for the
rounding `loom-render`'s tests allow, and its sound is the same samples, as long as the picture and below 1. Clips of a few
samples hold each cue to its exact frame. A frame is opened with the same exposure alone and among others, and
finished as the same bytes when its shot changes the grade and the bloom from frame to frame. A
shot that replaces its mesh for each scene is taken whole. A short film is made again from its record's text, on a second device, and
its chosen frames have every byte. A record with a line that is broken, unknown, missing or there twice is refused; so are parts of two films, a record without a maker, one with a blank, unknown or padded part of a maker, and a finished one that leaves out what it needs.
The example tests that a record of another film or of half of one makes no video, that a range without a frame to compare is refused, that a check of the whole film wants every frame, that a new master leaves images of other names, and that a video that fails takes away only its own files. A small program is built with this crate's build script in a checkout of its own, and still says its first commit
after the checkout has moved on, and the new one once it is built again; what either example writes is no change of the source. The arguments for `ffmpeg` are held as text; no test of this crate starts it.

Kani proves the numbers a film rests on (a `proofs.rs` under each module, the nightly `kani-film` gate): which sides, rates and
lengths are a film, that an open shutter never sees out of its shot, that a camera is still before and after its move,
that the end of the sound only gets softer, when a title shows, and which bytes are a raw frame or the window of an EXR.
`tests/film/props.rs` holds what is written and read over cases that `proptest` makes up: a record comes back as it was, a
damaged one is refused or is another that is whole, the parts of a film join to the same frames in any order, a frame drawn
again is the same only with every bit, and no word of a shot becomes a tag of the page.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/mutants-film` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test").
