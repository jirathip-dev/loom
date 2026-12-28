# loom-film

A list of shots in, a video out: the frames to draw, the sound they come with, a storyboard, and the arguments for the
`ffmpeg` that puts them together. Films, characters and stories stay with the caller
(`../../decisions/010-film.md`).

May use: `loom-render`, `loom-audio` without its `device` feature, and `glam` for the camera's matrices. Nothing here may use it. Never: files, a
process, a clock. The binary that makes a film starts `ffmpeg` and writes what this crate gives it (R10,
`../crate-rules.md`); `examples/shapes/main.rs` shows how, in about a hundred lines.

```console
$ cargo run --release -p loom-film --example shapes               # target/film/shapes.mp4, 1080x1920 with sound
$ cargo run --release -p loom-film --example shapes draft         # the same at half the size
$ cargo run --release -p loom-film --example shapes storyboard    # a still a shot and a page that shows them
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
still. `ffmpeg` is a program the caller has installed; it needs `libx264`.

- H.264 in `yuv420p`, converted with the BT.709 matrix and tagged BT.709 throughout, so a player that reads the tags
  shows the colours that were drawn.
- AAC at 48 kHz, evened by `loudnorm` to -14 LUFS with peaks under -1.5 dB, then held to as many samples as
  `Film::sound` gives at that rate.
- `Export` sets the quality, the loudness and the peak.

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
  (`Gpu::develop`), and lays the titles over it.

## Tests

`tests/film/` draws the example's own film small: twice on one GPU and once on another give the same frames, but for the
rounding `loom-render`'s tests allow, and its sound is the same samples, as long as the picture and below 1. Clips of a few
samples hold each cue to its exact frame. A frame is opened with the same exposure alone and among others, and
finished as the same bytes when its shot changes the grade and the bloom from frame to frame. A
shot that replaces its mesh for each scene is taken whole. The arguments for `ffmpeg` are held as text; no test starts it.
