# loom-audio

Sounds in, stereo samples out. A caller adds sounds to a `Mixer`, starts voices, and pulls interleaved `f32`
frames with `fill`. The `Mixer` knows no device, files, threads or clock. An `Output` takes its samples to the
default output device.

May use: `loom-streams` (`Seed`, `Stream`), and `cpal` in `src/output/device.rs` alone, on macOS, Windows, iOS and flagged Linux,
behind the `device` feature (`../../decisions/006-audio-output-dependency.md`). Never: files, a clock, or a thread but
the one on which a `Speaker` opens the device.

## What it promises

- The same calls between the same frames give the same samples, however the frames are cut into blocks. Fades,
  envelopes and random numbers advance by frame, and every random number comes from the mixer's `Seed`.
- Every sample is finite and within [-1, 1]. Volumes are held to 0 to 8, a non-finite number becomes the low end
  of its range, and a sum above 0.8 bends smoothly towards 1.
- It is bounded: 256 voices, 64 buses, 16 layers a recipe, 600 seconds a time. `fill` allocates nothing.

Kani proves the parts these rest on: the limiter, `Ramp`, a voice's `stop`, the clip cursor, falloff and panning, the
wave shapes, and what the device takes from the queue (a `proofs.rs` under each module). The nightly
`kani-ui-audio` gate runs them. The `Mixer` as a whole and the filter's output are held by tests alone.

It is not part of a simulation: nothing in it is saved or hashed, and a game may drop it without changing a run.

## Sounds

`add_clip` takes mono samples and their rate, and plays them with linear interpolation. `add_recipe` takes a
`Recipe` of `Layer`s: a `Source` (noise, random crackle, or a sine, triangle or saw tone that may slide) through a
`Filter`, a `Sway` and an `Envelope`. A looped layer rises once and then holds until its voice stops.
A tone or filter plays at its `hz` times the `pitch`, held only then to 0.45 of the mixer's rate. Starting points:

| Sound | Layers |
|---|---|
| wind | noise, band-passed near 400 Hz at a `q` of 2, a slow sway of level and cutoff; looped |
| running water | noise, high-passed near 1 kHz, with a faint faster sway; noise, low-passed near 300 Hz; looped |
| fire | crackle at 10 to 30 a second, high-passed; quiet noise, low-passed near 200 Hz; looped |
| impact | a sine sliding from 160 to 45 Hz over a tenth of a second; a few hundredths of a second of noise |
| footstep | two short bursts of low-passed noise, the second delayed; vary `pitch` a step |
| pad | two or three saws a few tenths of a hertz apart a note, low-passed near 800 Hz, a slow attack; looped |

## Voices, places and buses

`play` starts a voice and gives its `VoiceId`. A `Place` is a position, a `near` distance of full volume and a
`far` distance of silence; between them the level falls by the square of what is left. A `Listener` has a position
and the direction right of it. Panning keeps equal power and closes to the centre inside `near`. A voice without
a place is heard in the centre, and `clear_place` makes it one. Clips are mono, so a stereo recording is two
voices.

Every bus feeds `BusId::MASTER`. Volumes, places and the listener move over at least 10 ms, so no call clicks.
A fade or a glide is a straight line from where it starts to its target, however long. A second
`stop` can end a voice sooner, never later.

When all voices are in use, `play` gives up the voice with the lowest `priority`, then the quietest by its volume
and distance, then the oldest. A new voice weaker than all of them is refused. The voice given up fades out over
10 ms beside the new one, so for that time up to twice the limit is mixed. One not heard yet is dropped at once.
Past twice the limit the oldest fading voice is cut, and its last sample falls to zero over 10 ms in its place, so a
burst of plays never clicks.

## Songs, drones and the speaker

`rows` writes a sound as a table that can be a constant: `hiss`, `crackle`, `slide` and `ring` are its rows, with
`.through(..)` a filter, `.sways(..)` and `.again(..)` for one that repeats. `rows::layers` gives the `Layer`s of a
`Recipe` or a `Part`.

A `Song` keeps a tune's notes. Each `Part` has its `Layer`s, tuned to 440 Hz, and its notes as words, one a step: `.`
rests, and `F3+A3` strikes both. `chord` reads one word, so a test can check that every word names a note. The notes are
A0 to A8, the pitches the mixer can play; any other is no note, and a `Song` leaves its word out.
`Song::strike(tick, ..)` plays what is due at a tick and says whether more is to come. The caller counts the ticks, so a
song stops when the game does.

A `Drone` is one looped sound that is there for as long as it is called for. Each frame the caller gives it the `Play`
it wants, or `None`: it fades in, follows the volume and the place, and fades out. With no place it is heard everywhere
again. Another sound or bus fades in while the one before fades out. The pitch and the priority are those it started
with.

A `Speaker` owns an `Output` and opens it on a thread, because a device can take a second to answer. When there is none,
or it is unsupported, refused or lost, or the thread fails, it looks again every three seconds, so a new default device
is found whatever was wrong with the one before. The mixer goes on unheard until then.
`play` never waits for that thread, and takes up a device that has opened before it mixes, so a sound started on that
frame is heard whole.

`wav` gives samples as the bytes of a 32-bit float stereo file, with the format extension size and the `fact` chunk that
RIFF asks of any format but PCM. Past the 4 GiB that such a file can state it is an RF64 file, which states its sizes in 64
bits and which `ffmpeg` reads the same way, so nothing is cut. Half a frame at the end is left out. A rate
the format cannot state, zero or past 536,870,911, becomes the nearest it can. Writing them is the caller's.

## The output

A game owns both the `Mixer` and the `Output`, calls the mixer as it likes, and once a frame calls
`Output::pump(&mut mixer, dt)`. That mixes just enough to fill a queue; the device's callback empties it. The two
ends share only atomics, so neither waits for the other, and the callback allocates nothing.

- **Latency.** The queue holds the `cushion` given to `open` plus the largest block the device has asked for. A new
  sound waits behind what is queued, at most that and 64 mixer frames, then the device's own buffer. A cushion of
  0.04 with blocks of 512 at 48 kHz is at most 52 ms before the device's buffer, and near 35 ms at 60 pumps a second.
- **A late pump.** After a gap longer than the cushion the sound fades out over 10 ms, stays silent, and fades back
  in where the mixer left off. `missed` counts the silent frames. A game that loads for longer should pump
  meanwhile, or fade its music out first.
- **An early pump.** A full queue takes nothing and the mixer does not move, so no sound is skipped.
- **Conversion.** A mixer made at `Output::rate` is not resampled. Any other rate is interpolated linearly, and going
  down is not filtered, so highs can fold. Mono gets the mean of both sides; past two channels the rest are silent.
  Samples go out as `f32`, `i16` or `i32`, and a device with any other format is asked to take `f32`.
- **No device.** `open` never fails: `status` says `Silent`, `NoDevice`, `Unsupported`, `Refused` or `Lost`. `pump`
  then moves the mixer on by `dt` unheard, so sounds still end. On Linux it is always `Silent`.
- **No `device` feature.** It is on by default. A caller that only writes its sound to a file names this crate with
  `default-features = false`: `cpal` is then neither built nor linked, every type is still there, and `open` gives `Silent`. Cargo
  adds features up, so one crate in the build that leaves it on brings it back for all. `ci/no-device` checks it off.
- **A lost device.** The next `pump` reports `Lost` and closes it. The game calls `open` again when it likes; the
  mixer keeps playing across it, resampled if the rate changed. On macOS a stream follows a new default device by
  itself; on Windows that is a `Lost`.
- **Closing.** Dropping the `Output` stops the device at once. Fade the master bus out first to end without a click.

`cargo run -p loom-audio --example tone` plays a quiet half-second tone and prints the status.

## Laws under test

`tests/laws/` plays seeded calls to a mixer and to a plain list of its voices, summed one sample at a time in `f64`, and
compares the two after every call. `src/synth/tests.rs` holds each wave, filter, sway and envelope to its closed form,
and `src/output/tests.rs` each resampled frame to the line between the two mixed ones around it.

`tests/props/` plays histories of calls that `proptest` makes up, broken numbers among them. Every sample is from -1 to
1, the voices in use stay within the limit, an ended voice never plays again, and the same calls give the same samples
however many `fill` calls they are pulled in.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/engine-mutants` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test").
