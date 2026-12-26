# 007: iOS, and sound and gamepads on Linux

Status: accepted, 2026-12-26 (#211).

iOS is a target beside macOS, Windows and Linux. No package is added; two are built in more places.

| Crate | Was built on | Now also on |
|---|---|---|
| `cpal` (decision 006) | macOS, Windows | iOS, through the same CoreAudio backend; Linux under `linux_devices` |
| `gilrs` (decision 003) | macOS, Windows | Linux under `linux_devices` |

- `linux_devices` is a `cfg`, not a feature. `cpal` needs ALSA's headers on Linux and `gilrs` needs libudev's, and the gates
  build with every feature on: a feature would make each Linux run install both. A game that ships for Linux installs
  `libasound2-dev` and `libudev-dev` where it builds and sets, in its `.cargo/config.toml`:

  ```toml
  [target.'cfg(target_os = "linux")']
  rustflags = ["--cfg", "linux_devices"]
  ```

  Without the flag a Linux build is as before: silent, no gamepad, no system package.
- iOS has no gamepad yet. `gilrs` does not read one there, and every call of the GameController binding
  (`objc2-game-controller`) is `unsafe`, which rule R5 forbids in `loom-app`. Lifting that is a decision of its own.
- `loom-app` turns touches into the mouse a game already handles rather than handing every game a second input model.
