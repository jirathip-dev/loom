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

## The dev overlay

`--features dev` adds `Dev`: an `egui` context and `egui-wgpu`'s renderer, drawn in its own pass into the
output after the HUD's. Shown, `run` draws the frame-time window (fps, mean, worst, a graph against 60 and 120
fps) and the caller's panels: camera and light sliders, pose inspectors, biome debuggers are a game's, written
against `egui`. Hidden, `run` and `record` do nothing, so a release build without the feature, or a hidden
overlay, costs the frame nothing. loom knows no keys: a game binds one, F3 say, to `toggle` through its action
layer. egui ships no font here either: `Dev::new` takes one.

## Tests

The unit tests in `src/layout/tests.rs` need no GPU: a padded row with a gap, hits in and between boxes and
off a rounded corner, a box with a side that is not positive or not finite, a scale of 2 and a bad scale, a tooltip blocking clicks on a layer above, a drawn card
covering the HUD while groups and text pass through, a click and a dragged-off press, a button's hot and held
looks (including dragging off and back on), text measured and wrapped using the checked-in synthetic font
fixture (`tests/fixtures/block.ttf`), non-positive/non-finite text styles laying out as nothing, foreign
`NodeId` isolation across `Ui` instances, and non-leaf nodes ignoring their own text. `src/hud/tests.rs` tests
that a failed `prepare` midway through layers leaves `record` safe, that the quad vertex buffer is reused
across frames, that sRGB vs non-sRGB targets choose the matching glyphon colour mode, and on a GPU reads back
glyph pixels rendered to a non-sRGB target. `tests/hud.rs` records the HUD after `Tone` on the recording device
(decision 004) and checks its pass and draws (including `Fonts::from_db` and that an unprepared or prepared
empty HUD records no pass), validates `Hud::skin` inputs, then on a GPU reads back a card's fill, border,
rounded corner, outside screen, semi-transparent / transparent skin blending, filtered opaque/clear skin edges,
nine-slice atlas region isolation, and sRGB text glyph rendering. With `dev`, the overlay runs nothing hidden,
records over a frame shown, reads back rendered pixels on a GPU (and confirms hiding stops drawing), and
`FrameTimes` keeps its last frames; the `local/test-ui-dev` gate runs them.
