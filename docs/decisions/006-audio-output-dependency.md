# 006: the audio output's dependency

Status: accepted, 2026-12-24 (#185).

`loom-audio` mixes sound; this record pins what takes it to a speaker, and says why that lives in the same crate.

| Crate | Used by | Why | Pinned |
|---|---|---|---|
| `cpal` | loom-audio, macOS and Windows only | the default output device through CoreAudio and WASAPI | 0.18.2 |

- `cpal` is the latest stable release, built with default features off.
- It is a dependency on macOS and Windows only, as `gilrs` is (decision 003): on Linux it needs ALSA's headers, a
  system package. There `Output` opens no device and reports `Silent`.
- It adds 11 packages to `Cargo.lock`, 331 to 342. `alsa` and `alsa-sys` are listed there and never built.
  `deny.toml` needs no new licence and no new skip.
- The new lock moves `swash` from `skrifa` 0.40 (decision 005) to the 0.49 `egui` already brings, so there are
  still two versions.
- `Output` lives in `loom-audio`. `loom-app` would need an arrow to `loom-audio` that `../architecture/crate-rules.md`
  does not have, and a window has no part in sound. A crate of its own would hold one small module and split the
  mixer from its only consumer.
- The game's thread mixes and the device's callback only copies from a bounded queue of atomics. A mixer inside the
  callback would have to allocate there when a recipe starts, and one behind a lock would make the callback wait.
- Since 2026-12-28 (#280) it is behind the feature `device`, which is on by default, so a game changes nothing. `loom-film`
  turns it off, as a film writes its sound to a file. Without it `Output` opens no device and reports `Silent`, as on Linux.
