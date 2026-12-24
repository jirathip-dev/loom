# loom-audio

Sounds in, stereo samples out. A caller adds sounds to a `Mixer`, starts voices, and pulls interleaved `f32`
frames with `fill`. No device, no files, no threads, no clock: the caller, or a later device crate, takes the
samples to a speaker.

May use: `loom-core` (`Seed`, `Stream`). Never: a device, files, threads, a clock.

## What it promises

- The same calls between the same frames give the same samples, however the frames are cut into blocks. Fades,
  envelopes and random numbers advance by frame, and every random number comes from the mixer's `Seed`.
- Every sample is finite and within [-1, 1]. Volumes are held to 0 to 8, a non-finite number becomes the low end
  of its range, and a sum above 0.8 bends smoothly towards 1.
- It is bounded: 256 voices, 64 buses, 16 layers a recipe, 600 seconds a time. `fill` allocates nothing.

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
a place is heard in the centre. Clips are mono, so a stereo recording is two voices.

Every bus feeds `BusId::MASTER`. Volumes, places and the listener move over at least 10 ms, so no call clicks.
A fade or a glide is a straight line from where it starts to its target, however long. A second
`stop` can end a voice sooner, never later.

When all voices are in use, `play` gives up the voice with the lowest `priority`, then the quietest by its volume
and distance, then the oldest. A new voice weaker than all of them is refused. The voice given up fades out over
10 ms beside the new one, so for that time up to twice the limit is mixed. One not heard yet is dropped at once.
Past twice the limit the oldest fading voice is cut, and its last sample falls to zero over 10 ms in its place, so a
burst of plays never clicks.
