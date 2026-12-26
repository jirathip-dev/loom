# 010: films

Status: accepted by the owner, 2026-12-26 (#266).

Three projects that draw with loom had each written their own way to list shots, draw them without a window, mix their
sound and hand it all to `ffmpeg`. Decision 001 asks for a use before a feature, and that is three.

## The choice

A public crate here, `loom-film`, over `loom-render` and `loom-audio`. Nothing in loom uses it, so a game that does not
name it does not build it. Characters, places and stories stay in the project that owns them.

- **`ffmpeg` is a program and not a dependency.** The crate gives its arguments and the bytes to feed it; the caller's binary
  starts it. So R10 holds, and no encoder or its licence is linked.
- **No file format and no editor.** A film is Rust. Look at a format again once two projects use the crate.
- **No physics.** A caller runs `loom-physics` and gives the result as the scene.
- **`loom-render` learns to cut.** Smoothed edges, the exposure and reflections carry over from frame to frame, which is
  wrong across a cut and made a film depend on what the GPU drew before. `Device::cut` forgets them.
