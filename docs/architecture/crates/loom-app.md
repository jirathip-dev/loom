# loom-app

The window and its event loop through `winit`, the pacer that turns real time into simulation ticks, and an
input layer that turns keys, mouse, touch and gamepad into the caller's own actions. It knows no game type; the tick
rate is handed in. It runs on macOS, Windows, Linux and iOS. Gamepads are read through `gilrs` on macOS and Windows, and
on Linux when built with `--cfg linux_devices`; without it the layer has no device there, so CI needs no system package
(`../../decisions/007-ios-and-linux-devices.md`). iOS has no gamepad yet. It carries a strategy camera rig steered by those actions.

May use: `winit`, `gilrs`, `glam`, `loom-render`, `web-time` in a browser, and on iOS `objc2` and `objc2-ui-kit` until `winit` handles scenes. Never: any type of a game; the tick length is handed in.

## Shapes

```rust
pub trait App {
    type Action: Copy + Ord;
    fn frame(&mut self, turn: &Turn<Self::Action>, gpu: &mut Gpu) -> Next;
    fn window_event(&mut self, window: &Window, event: &WindowEvent) -> Handled { Handled::No }
    fn pause(&mut self) {}                               // the player left: save now
    fn closing(&mut self) {}                             // the program ends: the last call, once
    fn pointer(&self) -> Pointer { Pointer::Free }
}
pub struct Turn<'a, A> { pub actions: &'a Actions<A>, pub dt: f32, pub size: (u32, u32), pub scale: f32, pub covered: Edges }
pub struct Edges { pub left: u32, pub top: u32, pub right: u32, pub bottom: u32 }
pub enum Next { Go, Quit }
pub fn run<G: App>(window: WindowSpec, binds: Binds<G::Action>, start: impl FnOnce(&mut Gpu) -> G) -> ExitCode;
// run, on a device that the caller opens for the window
pub fn run_on<G: App>(window: WindowSpec, binds: Binds<G::Action>, open: impl FnOnce(Arc<Window>, (u32, u32)) -> Result<Device, GpuError>, start: impl FnOnce(&mut Gpu) -> G) -> ExitCode;
// in a browser, in place of run
pub async fn run_on_canvas<G: App + 'static>(canvas: HtmlCanvasElement, binds: Binds<G::Action>, start: impl FnOnce(&mut Gpu) -> G) -> Result<(), Box<dyn Error>>;

pub enum Source {
    Key(KeyCode), Mouse(MouseButton), Wheel, Drag(MouseButton, Axis), Look(Axis),
    Pad(PadButton), Stick(PadAxis), Slide(Axis), Pinch, Twist,
}
pub struct Bind { pub from: Source, pub scale: f32 }
pub struct Binds<A>(pub Vec<(A, Bind)>);

impl<A: Copy + Ord> Actions<A> {
    pub fn value(&self, action: A) -> f32;
    pub fn held(&self, action: A) -> bool;
    pub fn pressed(&self, action: A) -> bool;
    pub fn release(&mut self);                           // every key and mouse button; a pad stays
}

pub struct CameraRig { pub focus: Vec2, pub yaw: f32, pub zoom: f32 }
pub struct RigActions<A> { pub pan_x: A, pub pan_y: A, pub turn: A, pub zoom: A }
impl CameraRig {
    pub fn pan(&mut self, by: Vec2, size: Vec2);
    pub fn pan_view(&mut self, drag: Vec2, keys: Vec2, pixels: f32, tilt: f32, bounds: [Vec2; 2]);
    pub fn turn(&mut self, by: f32);
    pub fn zoom(&mut self, by: f32);
    pub fn tilt(&self) -> f32;
    pub fn distance(&self) -> f32;
    pub fn eye(&self, height: f32, aspect: f32) -> Eye;
    pub fn eye_at_tilt(&self, height: f32, aspect: f32, tilt: f32) -> Eye;
    pub fn frame_sphere(&mut self, centre: Vec3, radius: f32, aspect: f32) -> Option<f32>;
    pub fn transition(self, end: Self, progress: f32) -> Self;
    pub fn drive<A: Copy + Ord>(&mut self, actions: &Actions<A>, steer: &RigActions<A>, dt: f32, size: Vec2);
}

impl FollowCamera {
    pub fn new(target: Vec3, yaw: f32, distance: f32) -> Self;
    pub fn turn(&mut self, yaw: f32, pitch: f32);
    pub fn steer(&self, stick: Vec2) -> Vec2;
    pub fn follow(&mut self, target: Vec3, dt: f32, clear: impl Fn(Vec3, Vec3, f32) -> f32);
    pub fn eye(&self, aspect: f32) -> Eye;
}

impl Pacer {
    pub fn new(ticks_per_second: u32) -> Self;
    pub fn add(&mut self, dt: f32, speed: u32) -> u32;
    pub fn alpha(&self) -> f32;
}
```

- An action's `value` is the sum of its sources, each times its `scale`, clamped to -1 to 1. A key or a button
  is 0 or 1; a stick has a dead zone. `pressed` is true on the frame the value leaves 0. The caller asks for
  actions, never for a key or a button. A source that reads NaN counts as 0, so a value is always a number;
  Kani proves the range for every `f32`.
- `Actions::feed` takes one raw `Input` (a key, a mouse button, the wheel, the cursor's move, a pad button
  or a stick) and `Actions::step` folds the frame's input into the values; the loop calls both, and a test can.
- `Source::Wheel` counts lines and turns pixels into them, so it does not tell a mouse wheel from a trackpad. A game that
  zooms differently with each reads `WindowEvent::MouseWheel` in `window_event` and returns `Handled::Yes`; `loom_app`
  exports the `MouseScrollDelta` and the `TouchPhase` in it. On macOS a notched wheel is a `LineDelta` and a trackpad a
  `PixelDelta`, whose phase says when a gesture starts and ends. Windows and X11 give lines for both and only ever
  `TouchPhase::Moved`; a browser also gives only `Moved`, and may give pixels for a wheel too.
- `run_on` is for a crate that asks a GPU for more than `Device::on_window` does, as [`loom-rays`](loom-rays.md) does for ray queries. The game hands
  in the call that opens the device, so this crate names none that does. An error from it ends the program as one from `run` does.
- `window_event` hands the app its `Window`, and `loom_app` exports the `Fullscreen` and the `Icon` that two of its calls take.
  - `window.set_fullscreen(Some(Fullscreen::Borderless(None)))` fills the screen the window is on and `None` goes back. The
    player can leave it too, so ask `window.fullscreen()` and keep no flag. A browser takes it only right after a click or a
    key (see [In a browser](#in-a-browser)); on iOS the app always has the whole screen.
  - `window.set_window_icon(Icon::from_rgba(rgba, width, height).ok())` takes four bytes a pixel, 32 by 32 or so, and shows on
    Windows and X11. It does nothing on macOS and iOS, whose icon comes from the app's bundle, nor in a browser, whose icon
    is the page's.
- A window that loses the focus hears no key-up, so the loop calls `Actions::release` then: every key, mouse button and
  finger is let go, and its next press is a new one, `pressed` also on the very next frame. A pad is polled all the
  same and keeps its values.
- All pads are one to the actions: of each button and each axis the pad furthest from rest counts. A pad that is unplugged
  lets go of all it held, and what another pad holds stays.
- The first press of a pad's button counts as fully down, and each later one as far as its value says. On Windows `gilrs` tells no
  value at the first.
- On Windows `gilrs` comes from its authors' repository at one commit until their next release, on macOS and Linux from
  crates.io (`../../decisions/003-app-dependencies.md`). A game whose own `deny.toml` refuses git sources adds
  `https://gitlab.com/gilrs-project/gilrs` to `allow-git` there, and one that refuses two copies of a crate adds
  `gilrs@0.11.2` and `gilrs-core@0.6.8` to `skip`.
- `Pacer::add` returns the whole ticks now due, at most 8 a frame; time beyond that is dropped, so a slow
  frame slows the simulation and never freezes it. `alpha` is how far the clock is into the next tick, 0 to 1,
  for drawing between two ticks.
- One finger is the mouse and two are gestures: see [Touch](#touch). X11, and nothing else, moves the cursor to a finger right
  before its `Touch`: to the first one down, as it lands and moves, not as it lifts. So a move waits for the event after
  it: one that X11 made for a finger drags nothing, and the mouse's next one counts from there. Any other move is the
  mouse's own and counts, also one that ends where a finger is. A drag runs from its press to its release: a move before or after is no part of
  it, and the last move counts though the release comes in the same frame. A move that `window_event` handled is no
  part of a drag either: the next one counts from where it went.
- `CameraRig` looks down at `focus` on the ground from `yaw`. `zoom` runs 0 (close up) to 1 (the overview):
  distance runs from 6 to 360 m with it, and `yaw` is free.
  - **Automatic mode** (`tilt`, `eye`, `drive`): tilt stays on the zoom curve from 35 to 70 degrees (exact
    endpoints at zoom 0 and 1). `pan` is relative to the screen and keeps `focus` inside `[0, size]`.
  - **Manual orbit mode** (`eye_at_tilt`, `pan_view`): `eye_at_tilt` is an explicit opt-in path that takes a
    caller-supplied pitch angle in radians and clamps it to 0 to 89.9 degrees (strictly below 90 so overhead
    views stay finite and non-singular), independently of zoom while preserving `distance` and the projection
    matrix. `pan_view` pans by screen drag in pixels and directional displacement in view distances, keeping
    `focus` inside signed world bounds `[min, max]`.
  - **Framing and yaw seam easing** (`frame_sphere`, `transition`): `frame_sphere` fits a bounding sphere at
    the current yaw and leaves the rig untouched on invalid or unfit inputs; `transition` eases focus, zoom
    and the shortest arc of yaw across the `±π` seam.
  - The rig names no terrain: the caller hands in the map's bounds and the ground's height at the focus
    (`Terrain::size`, `Terrain::height`). `drive` steers it from the caller's own actions, so keys, the mouse
    and a pad steer it alike; Kani proves both the automatic 35–70 degree and manual 0–89.9 degree tilt laws
    and both unsigned and signed pan bounds (`law-camera-bounds`, `law-camera-pan`). It also proves that
    `transition` never turns more than half a circle, that `distance` stays from 6 to 360 m and that a framed sphere
    leaves a zoom from 0 to 1, over contracts for the platform's `sin`, `cos`, `atan`, `atan2`, `ln` and `powf`
    (`src/curves.rs`); a test holds the real functions to them.
- An app that returns `Pointer::Held` from `pointer` has the mouse to itself: the cursor is hidden and stays put, and
  `Source::Look` reads the mouse's own motion. The loop asks each frame, lets go while the window has no focus, and
  takes hold again after. An action is still clamped to -1 to 1 a frame, so pick a scale small enough for a fast flick.
- `FollowCamera` stays behind one moving target, for a game played through a character. `turn` adds to its yaw and
  pitch; `steer` turns a stick into a direction over the ground as the screen shows it. `follow` moves it after the
  target, softer up and down so that steps do not jolt. The caller's `clear` tells how far the eye may go back before
  it meets something: the eye comes in at once and goes back slowly. It names no terrain and no collision.

## The loop

One thread runs input, the caller's ticks and the draw.

```mermaid
stateDiagram-v2
    [*] --> Boot: run(window, binds, start)
    Boot --> Live: window open, GPU ready, start(gpu) made the app
    state Live {
        [*] --> Input
        Input --> Frame: raw events folded into Actions
        Frame --> [*]: app.frame(turn, gpu) [the app paces its ticks and draws]
    }
    Live --> Live: next display refresh
    Live --> Live: resized or surface lost [configure again, skip this frame]
    Live --> Resting: a second frame in a row without a picture [the screen is locked or asleep]
    Resting --> Live: a tenth of a second is over, or the window is resized, shown or gets the focus
    Live --> Hidden: minimised or covered
    Hidden --> Live: shown [time owed is dropped, no burst of ticks]
    Live --> Away: the player leaves the app [keys let go, app.pause(), no frame until resumed]
    Away --> Live: resumed, not only visible again [time owed is dropped]
    Live --> [*]: close asked, frame returned Quit, or the desktop ends the program [app.closing()]
```

A system may not tell that a screen is locked, so the window then counts as shown but has no picture. From the second
frame in a row without one (`Device::missed`) the loop rests a tenth of a second before each next, and goes on at full
pace with the first picture. One alone is tried again at once: a resize often costs one. The rest is a time `winit`
waits until, never a sleep, so every event is still answered at once, but for a redraw: one that the app or the system
asks for while it rests reaches `App::window_event` and starts its frame when the rest is over. `App::frame` is called
on each try, with the time since the last in `dt`, so a game's simulation goes on as it decides; `Pacer::add` still
gives at most 8 ticks a call. An app that does not draw while it rests stays at that pace until it draws again.

A game that asks the GPU to hold 30 or 60 frames a second (`Gpu::keep_pace`, `loom-render.md`) needs nothing more here: the
loop tells it how long each `App::frame` worked and how often the window's screen shows a picture, again when the window
moves or changes its size. At 30 on a 60 Hz screen `App::frame` is then called every second refresh.

`App::closing` is the one place to save at the end: Cmd-Q on a Mac ends the program with no `CloseRequested`. An app that
never came up does not hear it. Nor does one that is killed, by a signal, by the loss of its X server, by a phone while it
is suspended or by Windows when the user signs out, since `winit` reports none of these: what must outlive them is saved in
`pause` or as it changes.

## Touch

One finger is the left mouse button, so what a game does with clicks and drags works on a phone unchanged. The app's
`window_event` hears it as `CursorMoved` and `MouseInput`, after the `Touch` it comes from.

| The fingers | What the game gets |
|---|---|
| a tap | the cursor goes there, then the left button for one frame |
| taps faster than the frames | a click each, one after another, each where it landed |
| one, moved by more than 8 points | the left button held from where it landed; the drag counts from there |
| one, no further than that for a tenth of a second | the left button held from where it landed, then the cursor where the finger is by now |
| a second, before any of these | no click at all |
| a second, during a drag | the left button let go |
| two, moving | `Slide` in pixels, `Pinch` (the log of how much wider they are, so bind it to a zoom with one scale) and `Twist` in radians clockwise |

A finger and a real mouse each hold the button for themselves: it is down while either holds it, and each drags by its
own moves alone. The tenth of a second is over when it is over, also when no frame came before the finger lifts or a
second one lands. A finger's button changes at most once a frame, so no click is lost between two frames; what follows
waits for the next frame. Where a finger lifts is its last move: a drag ends there. A finger that holds the button when
the window loses the focus or the app is suspended lets it go, and `window_event` hears that too.

A game that wants the fingers themselves takes `WindowEvent::Touch` and returns `Handled::Yes`: that finger then drives
nothing else. `Handled::Yes` keeps a press from the actions, never a release: one that they hold always ends.

Kani proves from every state of up to two fingers that a press and its release take turns, whatever a finger does next,
and that letting go releases just what was down (`src/touch/proofs.rs`). What two fingers mean is held by tests alone.

## iOS

`run` works as on a desktop. The surface covers the whole screen; `Turn::covered` says how much of each edge a notch or
the home bar may hide, and `Turn::scale` how many pixels make a point, for the size of a HUD's text and buttons. The
window's asked size is not used, and `Next::Quit` does nothing, since an app may not quit itself.

A game builds with `cargo build --release --target aarch64-apple-ios` and puts the binary in a signed bundle. Its
`Info.plist` needs `UILaunchScreen` (an empty dictionary will do; without it the app runs letterboxed),
`UISupportedInterfaceOrientations`, `UIRequiresFullScreen`, `LSRequiresIPhoneOS` and `MinimumOSVersion`, and
`CADisableMinimumFrameDurationOnPhone` for more than 60 frames a second. A phone gives a program no font by path, so the
game carries its own, and it may write only under `$HOME/Documents`.

iOS 27 and later require the scene life cycle for any app linked with the iOS 27 SDK. Include `UIApplicationSceneManifest`
in the app's `Info.plist`; `loom-app` joins `winit`'s window to the connected `UIWindowScene` automatically, and does nothing
if `winit` or an older SDK already attached it:

```xml
<key>UIApplicationSceneManifest</key>
<dict>
    <key>UIApplicationSupportsMultipleScenes</key>
    <false/>
    <key>UISceneConfigurations</key>
    <dict>
        <key>UIWindowSceneSessionRoleApplication</key>
        <array>
            <dict>
                <key>UISceneConfigurationName</key>
                <string>Default Configuration</string>
            </dict>
        </array>
    </dict>
</dict>
```

A game whose own `deny.toml` refuses two copies of a crate adds `objc2-ui-kit@0.2.2` to `skip` until `winit` handles scenes
itself (`../../decisions/003-app-dependencies.md`).

## In a browser

The same `App` runs on a page's canvas through WebGPU, on `wasm32-unknown-unknown`. `examples/web/` is a whole one: a
figure and its coat, on a static page and, with `cargo run -p loom-app --example web`, in a window.

```rust
use loom_render::wgpu::web_sys;  // the browser's types come with wgpu: a host names no crate more

spawn_local(async move {
    if let Err(why) = loom_app::run_on_canvas(canvas, binds, Demo::new).await {
        // no WebGPU, or no adapter: nothing runs and the canvas is untouched, so show pictures and `why`
    }
});
```

```sh
ci/web target/page                       # builds the example, its glue and its page into target/page
python3 -m http.server -d target/page    # any static server; WebGPU needs https or localhost
```

- `ci/web` alone builds every library crate and the example for the browser and checks that loom-app's tests compile there,
  as `local/web` does on each change. With a
  folder it also needs `wasm-bindgen` of the version in `Cargo.lock`, and says how to install it. A host builds with
  `--release`.
- Give the canvas its size in CSS; the loop follows it, in the screen's own pixels. Without one the canvas has the size
  of its image and the two chase each other. `touch-action: none` keeps the page from scrolling under a finger.
- `run_on_canvas` returns once the loop runs. The loop lives until `Next::Quit`, or as long as the page. One runs at a
  time: a second is an error, told before it touches its canvas. A call that failed is not tried again on the same page
  load: `winit` makes its loop once, so reload the page.
- The canvas hears keys from the first click or touch on it: it takes no focus at the start, which would scroll the page
  to it. Keys, touches and the wheel on it do not scroll the page.
- A browser gives the mouse away only on a click and takes it back on Escape, so under `Pointer::Held` each click asks
  again, unless the app has let go by then. Until the browser has given it, and again after an Escape, the cursor shows
  and `Source::Look` stays at rest.
- `set_fullscreen` gives the canvas the whole screen, and only from a click or a key a moment ago; a refusal is not told.
  Escape leaves it. `set_window_icon` does nothing: the page names its icon with `<link rel="icon">`.
- A hidden tab draws nothing. There are no gamepads, and `loom-audio` opens no device.

## Usage

```rust
struct Demo { pacer: Pacer, /* the caller's world */ }

impl App for Demo {
    type Action = Action;
    fn frame(&mut self, turn: &Turn<Action>, gpu: &mut Gpu) -> Next {
        for _ in 0..self.pacer.add(turn.dt, 1) { /* one tick of the caller's simulation */ }
        let alpha = self.pacer.alpha();
        /* build a Scene between the last two ticks at alpha, then gpu.render(&scene) */
        if turn.actions.pressed(Action::Quit) { Next::Quit } else { Next::Go }
    }
}
```

## Laws under test

`tests/app/camera.rs` holds the rig to its plain geometry over seeded cases: the ground point under the pointer stays
under it, the eye stands off by its distance at its tilt and yaw, a framed sphere touches the view's edge and never
crosses it, and a transition is one smooth step in every part. `tests/app/camera/follow.rs` holds the follow camera to a
plain account of its lift, its distance and its wrapped yaw. `src/pads.rs` and `src/run/tests.rs` check the tables
from a key, a pad's button, a wheel and a drag to an input, and that an unplugged pad lets go; `src/touch.rs` checks the
table of fingers. Over histories that `proptest` makes up, the eye of a `FollowCamera` never goes past what is clear, a `Pacer`
gives each tick once however the time is cut, a drag is all the moves the app left to it, and a part of a pad is where the pad
that turned it furthest has it. What only a window system or a real pad can call is left out of the mutants.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/mutants-app` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test"). That gate runs on Linux, where `src/pads.rs`
is not compiled, so it skips its mutants without a word: only `ci/mutants loom-app` on macOS or Windows judges them.
