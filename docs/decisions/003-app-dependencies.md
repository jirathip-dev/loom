# 003: the app's dependencies

Status: accepted, 2026-11-25.

`loom-app` is the window, the pacer and the action layer that `docs/architecture/crates/loom-app.md` plans. This record
pins what it links.

| Crate | Used by | Why | Pinned |
|---|---|---|---|
| `winit` | loom-app | the window and its event loop, keys, mouse buttons, the wheel and the cursor | 0.30.13 |
| `gilrs` | loom-app, macOS and Windows only | gamepad buttons and sticks | 0.11.2; on Windows the repair below, commit `6d8c47cc` |
| `objc2` | loom-app, iOS only | `MainThreadMarker` for the UIKit scene calls | 0.6.5 |
| `objc2-ui-kit` | loom-app, iOS only | join winit's window to its `UIWindowScene` on iOS 27+ | 0.3.2 |

- `winit` is the latest stable release, built with default features off and `rwh_06` and `x11` on. On Linux
  it opens X11 only, and loads Xlib and xkbcommon at run time, so the Linux leg builds with no system package;
  a Wayland desktop runs it through XWayland. `0.31` was in beta.
- `gilrs` is a dependency on macOS and Windows only: on Linux it needs `libudev`, a system package. There the
  action layer builds with no gamepad behind it.
- On Windows alone `gilrs` comes from its authors' repository, https://gitlab.com/gilrs-project/gilrs, at commit
  `6d8c47cc69d9e0faa51b0ab76a89e00aff089bbc`, and not from crates.io (2027-01-02, #402). There 0.11.2 stops the program
  when a controller that was added while it runs sends a button before its `Connected`; Steam adds such a controller to
  every game. The authors repaired it with that commit, and no release has it yet. The owner approved this one address
  and this one commit. `deny.toml` allows no other address, and refuses a git source that names no commit.
- macOS and Linux stay on 0.11.2 from crates.io. At that commit the Linux part reads on without end, even when told not to
  wait, while a controller that is gone stays on its list: one unplugged between the first look for controllers and the
  start of the watch for changes would freeze the game. 0.11.2 looks once and returns.
- Cargo takes one name from one source only, so the Windows copy is named `gilrs-windows` in `crates/loom-app/Cargo.toml`.
  `Cargo.lock` holds both copies of `gilrs` and `gilrs-core`, no build links both, and `deny.toml` skips these two.
  **With the first release that has the repair, and whose Linux part does not freeze, `gilrs` is one line from crates.io
  again, and these go: `gilrs-windows`, its two lines in `pads.rs`, its line in `.gatekeeper/deps.toml`, and the two
  skips and the address in `deny.toml`.**
- The owner approved the 103 packages they add to `Cargo.lock` (#7), 173 to 276.
- `deny.toml` skips 13 duplicate versions `winit` 0.30 brings: its `objc2` 0.5 family next to `wgpu`'s 0.6 on
  macOS, `windows-sys`, `rustix` and `linux-raw-sys` under `calloop`, `bitflags` 1, `thiserror` 1, and the
  Android-only `jni-sys` and Redox-only `redox_syscall` copies. Moving to `winit` 0.31 drops most of them.
- On iOS alone `loom-app` names `objc2` 0.6.5 and `objc2-ui-kit` 0.3.2 directly, with default features off and only
  the scene and window classes enabled (2027-01-02, #424, q7350). iOS 27 refuses an app linked with the iOS 27 SDK
  that does not use the scene life cycle, and `winit` 0.30.13 creates its window without attaching it to a
  `UIWindowScene`. `objc2-ui-kit` 0.3.2 makes the UIKit calls safe, leaving a single `unsafe` block to read the
  `UIView` from winit's window handle (rule R5). `objc2` 0.6.5 is already in `Cargo.lock` through `wgpu`;
  `objc2-ui-kit` 0.3.2 adds one crate beside `winit` 0.30's 0.2.2, which `deny.toml` skips. **Once a `winit` release
  attaches its window to the scene itself, `src/scene.rs`, both iOS dependencies, the `objc2-ui-kit@0.2.2` skip in
  `deny.toml`, their lines in `.gatekeeper/deps.toml`, and `loom-app`'s R5 exception all go.**
- `loom-render` gains `Gpu::on_window` and `resize`: a surface from `wgpu`, its frames presented in display
  refresh order (FIFO). `loom-render` still links no window library; `loom-app` hands it the window.
