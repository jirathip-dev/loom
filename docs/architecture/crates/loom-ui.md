# loom-ui

A game's HUD, drawn in loom-render's frame: cards, buttons, badges, tooltips and text, laid out by `taffy`,
each box one SDF rounded quad, the text shaped by `cosmic-text` and drawn by `glyphon`. Behind the `dev`
feature, an `egui` overlay for the developer. Game-blind: a game builds its HUD from these parts each frame.

May use: `loom-render`, `taffy`, `glyphon`, `bytemuck`; `egui` and `egui-wgpu` behind `dev` only. Never:
`winit`, `loom-procgen`, any type of a game (`../crate-rules.md`). Decision 005 pins the dependencies.

## Shapes

```rust
pub struct Ui { pub theme: Theme, /* the nodes, in taffy's own tree */ }
impl Ui {
    pub fn new(theme: Theme, root: taffy::Style) -> Self;     // the root fills the screen
    pub fn pointer(self, pointer: &Pointer) -> Self;          // last frame's hot and held widgets
    pub fn root(&self) -> NodeId;
    pub fn add(&mut self, parent: NodeId, node: Node) -> NodeId;
    pub fn group / card(&mut self, parent: NodeId, style: taffy::Style) -> NodeId;
    pub fn text(&mut self, parent: NodeId, text) -> NodeId;
    pub fn button(&mut self, parent: NodeId, id: WidgetId, label) -> NodeId;
    pub fn badge(&mut self, parent: NodeId, text) -> NodeId;
    pub fn tooltip(&mut self, at: [f32; 2], text) -> NodeId;  // over everything, on a layer of its own
}
pub struct Node { pub style: taffy::Style, pub data: NodeData }  // Node::new(style).look(..).text(..).id(..)
pub struct NodeData { pub look: Option<Look>, pub text: Option<(String, TextStyle)>, pub id: Option<WidgetId> }

pub struct Look { pub fill: Rgba, pub border: Rgba, pub border_width: f32, pub radius: f32, pub shadow: Shadow, pub stitch: Option<Stitch>, pub skin: Option<Slice> }
pub struct Theme { pub card, button, button_hot, button_down, badge, tooltip: Look, pub text, badge_text, tooltip_text: TextStyle }
impl Theme { pub fn cozy() -> Self; }

pub struct Fonts { /* cosmic-text's font system and glyph cache */ }
impl Fonts {
    pub fn new(fonts: impl IntoIterator<Item = Vec<u8>>) -> Self;  // a game's own font files' bytes
    pub fn from_db(db: fontdb::Database) -> Self;                  // a caller-built fontdb database
    pub fn measure(&mut self, text: &str, style: TextStyle, width: Option<f32>) -> [f32; 2];
}

pub struct Screen { pub size: (u32, u32), pub scale: f32 }      // physical pixels, and a logical pixel's
pub fn layout(ui: Ui, fonts: &mut Fonts, screen: Screen) -> Result<Laid, UiError>;
impl Laid {
    pub fn covers(&self, at: [f32; 2]) -> bool;                // at in physical pixels
    pub fn hit(&self, at: [f32; 2]) -> Option<WidgetId>;       // at in physical pixels
    pub fn rect(&self, node: NodeId) -> Option<Rect>;
    pub fn find(&self, id: WidgetId) -> Option<Rect>;
}
impl Pointer { pub fn update(&mut self, laid: &Laid, at: Option<[f32; 2]>, down: bool) -> Option<WidgetId>; }

pub struct Hud { /* the quad pipeline, glyphon's atlas */ }
impl Hud {
    pub fn new(device: &Device) -> Self;
    pub fn render_error(&self) -> Option<&UiError>;
    pub fn skin(&mut self, device: &Device, pixels: &[u8], size: (u32, u32)) -> Result<(), UiError>;
    pub fn prepare(&mut self, device: &Device, fonts: &mut Fonts, laid: &Laid) -> Result<(), UiError>;
}
impl Module for Hud { /* one pass, `hud`, into the output */ }

// with the `dev` feature
pub struct Dev { pub ctx: egui::Context, pub times: FrameTimes, /* egui-wgpu's renderer */ }
impl Dev {
    pub fn new(device: &Device, font: Option<Vec<u8>>) -> Self;
    pub fn toggle / show / shown / wants_pointer;
    pub fn run(&mut self, input: egui::RawInput, screen: Screen, panels: impl FnMut(&egui::Context));
}
impl Module for Dev { /* its own pass after the HUD's, into the output */ }
```

## A frame

```rust
let mut ui = Ui::new(theme, root).pointer(&pointer);
let bar = ui.card(ui.root(), row);
ui.badge(bar, "3");
ui.button(bar, PLANT, "Plant");
let laid = layout(ui, &mut fonts, Screen { size, scale })?;
if pointer.update(&laid, cursor, button_down) == Some(PLANT) { /* the game's action */ }
hud.prepare(&gpu.device, &mut fonts, &laid)?;

let Some(mut frame) = gpu.device.frame(&scene)? else { return Ok(()) };
// the default modules, then:
hud.record(&mut frame);
dev.record(&mut frame);
frame.submit()?;
```

A `Ui` is built anew each frame, as an immediate-mode UI is, and `layout` consumes it; `Pointer` carries the hot and held widget from
one frame to the next, and a click is a press and a release on one widget. `Pointer::over_hud` (and
`Dev::wants_pointer`) tell the game a click is the HUD's and not the world's.

## Layout, DPI and hits

Layout is in logical pixels; `Screen::scale` (the window's scale factor) turns them into physical ones. Text
is shaped at the physical size, so it is crisp at any scale, and belongs on leaf nodes (nodes with children
ignore their own text; put text in a child node next to other children). `Laid::hit` takes a pointer in
physical pixels, as the window reports it, and returns the topmost widget whose box, its corners rounded, holds
the point. Any drawn box (such as a card or tooltip) blocks clicks to what is under it and sets
`Pointer::over_hud`; undrawn layout groups and text let the point through to the box under them.

A box placed with `Position::Absolute`, as `tooltip` is, starts a layer above its parent's: each layer draws
its boxes, then its text, so a popup's box covers the text under it. Hits honour layers alike.

## Papers and lists

`Paper<S>` is for a screen drawn at fixed places instead of laid out: `card`, `pill`, `fill`, `key`, `picture`, `words` and
`prose` each take where they go. It is always at least as many units wide and tall as asked, whatever the window, so
the same numbers fit every screen. `Tints` colours its boxes. A `key` may carry an `S`, the caller's own word for what it
does. `Sheet::hit` gives back the one under the pointer, and `Sheet::click` steps a `Pointer` as `Pointer::update` does and gives
back the one pressed and released on. A game keeps one `Spots<S>` a kind of `S` next to its `Fonts` and hands it to
`Paper::new` each frame: it numbers every `S`, by comparing and never by a hash, so a `Pointer` knows a key from frame to
frame whatever else is drawn. No two `Spots` give out the same number, so a press on one screen is never a click on the next.
A key has no `WidgetId`: every id is the caller's own, none can meet a key, and `Pointer::update` on `Sheet::laid` clicks
nothing. Keys that do different things need different `S`. A `Sheet` lends its `Laid` to draw and never lets it be replaced,
so its keys and its boxes stay one drawing's. A `Paper` does not round to whole units, as a `Ui` does: a unit may be many
pixels, and a key of 0.4 of one is there to press. `prose` wraps at exactly the width it is given. A `Paper` measures all its
text at the screen's scale, where it is drawn: at another scale the last bit of a float can move a word to the next line.

`List<R>` keeps rows of which only some show, and one that is chosen. `step`, `scroll` and `choose` are the keys, the
wheel and a click, and each keeps the chosen row in sight. Parts of a line add up in `f64`, and 1/1024 short of a line is one:
0.9 and 0.1 of an `f32` are a little less than 1. After a change of the rows, `replace` takes the new ones, while `settle` moves no row that is
there: one that is gone stays as its `Row::gone`, and new ones come last, so a second click never meets another row.
Kani proves for lists of up to four rows, and any step, turn of the wheel, click or new rows, that the chosen row stays in sight
(`src/list/proofs.rs`, `law-ui-list`). `settle` is held by tests alone.

Two properties hold what a pointer meets, over trees and drawings that `proptest` makes up: a hit is the last box painted at that
place, and a `Paper` clicks only what was pressed and released on, whatever is drawn in the frames between.

## Drawing

`Hud` records one render pass, `hud`, into the device's output after `Tone`, so it is in `recorded()` with one
draw call a layer of boxes, reusing its quad vertex buffer across frames. Each box is one instance of
`src/quad.wgsl`: a rounded rectangle as a signed distance, its edge antialiased over one pixel, with a soft
shadow, a border, a dashed seam (`Stitch`) and, when given a `Slice`, a nine-slice of the straight-alpha skin
texture (premultiplied in linear light on upload and clamped inside its atlas region so filtering across clear
or neighbouring edges does not bleed) multiplied by the fill. Colours are sRGB in, linear and premultiplied in
the shader; on an sRGB output the hardware encodes, else the shader does. An empty HUD (never prepared, prepared
with no boxes or text, or whose `prepare` failed) records no pass. If glyphon fails to draw one layer's text,
`Hud::record` records the first error for `Hud::render_error` and continues drawing higher layers.

`Fonts::new` takes the game's own font files (and `Fonts::from_db` takes a caller-built `fontdb::Database`);
with no font loaded, or a non-positive/non-finite text size or line height, text takes no space and draws
nothing. loom ships no font.

Text is drawn with the default family: that of the first font given to `new`, or the database's sans-serif one. Its
weight nearest to normal is taken, a variable font counting as near as its axis reaches, and the heavier of two as
near. The other fonts are used only for letters it lacks. `cosmic-text` takes a default family only at exactly the
weight asked for, and picks the fonts for other scripts by that weight too. So text is always asked for at normal
weight, and a default family without one has its nearest face registered as normal in the database `Fonts` keeps.

## The dev overlay

`--features dev` adds `Dev`: an `egui` context and `egui-wgpu`'s renderer, drawn in its own pass into the
output after the HUD's. Shown, `run` draws the frame-time window (fps, mean, worst, a graph against 60 and 120
fps) and the caller's panels: camera and light sliders, pose inspectors, biome debuggers are a game's, written
against `egui`. Hidden, `run` and `record` do nothing, so a release build without the feature, or a hidden
overlay, costs the frame nothing. loom knows no keys: a game binds one, F3 say, to `toggle` through its action
layer. egui ships no font here either: `Dev::new` takes one.

## Tests

`src/layout/tests.rs` needs no GPU: where a row puts its children, which widget a point hits (gaps, rounded corners, any
floats, any scale), what covers the HUD and what lets a click through, and a click and a button's looks from press to
release. `src/layout/tests/text.rs` checks that text lies in the box it was measured for, with the synthetic font
`tests/fixtures/block.ttf`. `src/look/tests/fonts.rs` checks which font draws a text, with fonts it makes from that one:
other names, weights, letters and a weight axis. `src/hud/tests.rs` checks that a `prepare` that fails midway leaves `record` safe, that the
vertex buffer only grows, and the glyph colour mode of each target format.

`tests/hud.rs` records the HUD after `Tone` on the recording device (decision 004), then on a GPU reads back a card, a skin's
blending and its slices, and text. With `dev`, a hidden overlay draws nothing, a shown one does, and `FrameTimes` keeps
its last frames; the `local/test-ui-dev` gate runs them.

Every mutant of this crate that `.cargo/mutants.toml` does not leave out fails a test, and `local/mutants-ui` keeps it so
(`docs/architecture/crates/loom-core.md`, "Laws under test").
