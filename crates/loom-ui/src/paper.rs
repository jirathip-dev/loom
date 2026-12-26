use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    Fonts, Laid, Look, Node, Placed, Pointer, Rgba, Screen, Shadow, Slice, Stitch, TextStyle,
    Theme, Ui, UiError, layout,
};
use taffy::prelude::{Position, Rect, Size, Style, auto, length};

const LINE: f32 = 1.28;
const PROSE_LINE: f32 = 1.42;

static NEXT_SPOT: AtomicU64 = AtomicU64::new(0);

/// The colours a [`Paper`] draws its boxes in, sRGB as `0x00RR_GGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tints {
    pub paper: u32,
    /// A key that is not lit.
    pub shade: u32,
    pub seam: u32,
    /// The rim of a lit key.
    pub lit: u32,
    pub shadow: u32,
}

/// The number of every `S` a [`Paper`] has drawn, which no other `S` of any `Spots` has and which is no [`WidgetId`](crate::WidgetId). A game keeps one from frame to frame, or a press is forgotten before its release.
#[derive(Debug)]
pub struct Spots<S> {
    ids: BTreeMap<S, u64>,
}

impl<S> Default for Spots<S> {
    fn default() -> Self {
        let ids = BTreeMap::new();
        Self { ids }
    }
}

impl<S: Ord> Spots<S> {
    fn id(&mut self, spot: S) -> u64 {
        let id = self.ids.entry(spot);
        *id.or_insert_with(|| NEXT_SPOT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A laid out screen, and what is where on it. Its keys are no widgets of [`Sheet::laid`]: `hit` and `click` find them.
pub struct Sheet<S> {
    laid: Laid,
    spots: BTreeMap<u64, (u64, S)>,
}

impl<S: Copy> Sheet<S> {
    /// Its boxes and text, to draw. They stay with the keys they were drawn with.
    #[must_use]
    pub const fn laid(&self) -> &Laid {
        &self.laid
    }

    /// What a pointer at `at`, in physical pixels, would press.
    #[must_use]
    pub fn hit(&self, at: [f32; 2]) -> Option<S> {
        self.key(self.laid.topmost(at)?).map(|(_, spot)| spot)
    }

    /// Takes this frame's pointer, `at` in physical pixels, as [`Pointer::update`] does, and returns what was pressed and released on.
    pub fn click(&self, pointer: &mut Pointer, at: Option<[f32; 2]>, down: bool) -> Option<S> {
        let hit = at.and_then(|at| self.laid.topmost(at));
        let (id, spot) = hit.and_then(|placed| self.key(placed)).unzip();
        let clicked = pointer.step_key(hit, id, down);
        spot.filter(|_| clicked)
    }

    fn key(&self, placed: &Placed) -> Option<(u64, S)> {
        self.spots.get(&placed.node.at.into()).copied()
    }
}

/// Draws boxes, words and pictures at fixed places on a screen that is always about as large, whatever its pixels. `S` is what a pointer can press: equal ones are one widget, frame after frame.
pub struct Paper<'a, S> {
    ui: Ui,
    fonts: &'a mut Fonts,
    pictures: &'a BTreeMap<&'static str, [f32; 4]>,
    tints: Tints,
    known: &'a mut Spots<S>,
    spots: BTreeMap<u64, (u64, S)>,
    screen: Screen,
    pub wide: f32,
    pub tall: f32,
}

fn rgb(n: u32) -> Rgba {
    let [_, red, green, blue] = n.to_be_bytes();
    Rgba::rgb(red, green, blue)
}

fn style([x, y, w, h]: [f32; 4]) -> Style {
    Style {
        position: Position::Absolute,
        size: Size {
            width: length(w),
            height: length(h),
        },
        inset: Rect {
            left: length(x),
            top: length(y),
            bottom: auto(),
            right: auto(),
        },
        ..Style::default()
    }
}

fn text(size: f32, colour: u32) -> TextStyle {
    TextStyle {
        size,
        line: size * LINE,
        colour: rgb(colour),
    }
}

impl<'a, S: Copy + Ord> Paper<'a, S> {
    /// An empty paper over `size` pixels on which at least `least` units fit across and down. `pictures` are places in the HUD's skin, by name, and `known` is from the frame before.
    pub fn new(
        (fonts, pictures): (&'a mut Fonts, &'a BTreeMap<&'static str, [f32; 4]>),
        known: &'a mut Spots<S>,
        tints: Tints,
        size: (u32, u32),
        [across, down]: [f32; 2],
    ) -> Self {
        let scale = (crate::float(size.0) / across).min(crate::float(size.1) / down);
        let screen = Screen { size, scale };
        let [wide, tall] = screen.logical();
        let mut ui = Ui::new(Theme::cozy(), Style::default());
        ui.nodes.disable_rounding();
        Self {
            ui,
            fonts,
            pictures,
            tints,
            known,
            spots: BTreeMap::new(),
            screen,
            wide,
            tall,
        }
    }

    /// Lays out all that was drawn.
    pub fn finish(self) -> Result<Sheet<S>, UiError> {
        let laid = layout(self.ui, self.fonts, self.screen)?;
        let spots = self.spots;
        Ok(Sheet { laid, spots })
    }

    fn add(&mut self, rect: [f32; 4], look: Look, spot: Option<S>) {
        let node = Node::new(style(rect)).look(look);
        let node = self.ui.add(self.ui.root(), node);
        if let Some(spot) = spot {
            let id = self.known.id(spot);
            self.spots.insert(node.at.into(), (id, spot));
        }
    }

    fn soft(&self, alpha: u8) -> Shadow {
        Shadow {
            offset: [0.0, 4.0],
            blur: 12.0,
            colour: rgb(self.tints.shadow).alpha(alpha),
        }
    }

    /// A large sheet with a sewn rim. Boxes are `[x, y, wide, tall]` from the top left.
    pub fn card(&mut self, rect: [f32; 4]) {
        let look = Look {
            fill: rgb(self.tints.paper).alpha(244),
            radius: 16.0,
            shadow: self.soft(90),
            stitch: Some(Stitch {
                inset: 6.0,
                dash: 6.0,
                width: 1.6,
                colour: rgb(self.tints.seam),
            }),
            ..Look::default()
        };
        self.add(rect, look, None);
    }

    /// A box with round ends and a shadow.
    pub fn pill(&mut self, rect: [f32; 4], fill: u32, alpha: u8) {
        let look = Look {
            fill: rgb(fill).alpha(alpha),
            radius: rect[3] * 0.5,
            shadow: self.soft(60),
            ..Look::default()
        };
        self.add(rect, look, None);
    }

    /// A plain box.
    pub fn fill(&mut self, rect: [f32; 4], fill: u32, alpha: u8, radius: f32) {
        let look = Look {
            fill: rgb(fill).alpha(alpha),
            radius,
            ..Look::default()
        };
        self.add(rect, look, None);
    }

    /// Something to press; `lit` when it is chosen.
    pub fn key(&mut self, rect: [f32; 4], lit: bool, spot: Option<S>) {
        let Tints {
            paper,
            shade,
            seam,
            lit: rim,
            ..
        } = self.tints;
        let look = Look {
            fill: rgb(if lit { paper } else { shade }).alpha(if lit { 250 } else { 215 }),
            radius: 12.0,
            border: rgb(if lit { rim } else { seam }),
            border_width: if lit { 3.0 } else { 1.2 },
            shadow: self.soft(if lit { 90 } else { 45 }),
            ..Look::default()
        };
        self.add(rect, look, spot);
    }

    /// A square picture from the skin, or nothing where it has none of that name.
    pub fn picture(&mut self, [x, y, side]: [f32; 3], name: &str) {
        let Some(uv) = self.pictures.get(name) else {
            return;
        };
        let skin = Slice {
            uv: *uv,
            margin: [0.0; 2],
            inset: 0.0,
        };
        let look = Look {
            fill: rgb(0x00ff_ffff),
            skin: Some(skin),
            ..Look::default()
        };
        self.add([x, y, side, side], look, None);
    }

    /// How wide a line of words is.
    pub fn width(&mut self, size: f32, words: &str) -> f32 {
        self.measure(words, text(size, 0), None)[0]
    }

    fn measure(&mut self, words: &str, look: TextStyle, wide: Option<f32>) -> [f32; 2] {
        let scale = self.screen.scale();
        self.fonts.measure_at(scale, words, look, wide)
    }

    /// One line of words from the left.
    pub fn words(&mut self, [x, y]: [f32; 2], size: f32, colour: u32, words: &str) {
        let wide = self.width(size, words);
        let look = text(size, colour);
        let node = Node::new(style([x, y, wide, look.line + 2.0]));
        let node = self.ui.add(self.ui.root(), node.text(words, look));
        self.ui.wrap_at.insert(node.at.into(), None);
    }

    /// One line of words around `x`.
    pub fn middle(&mut self, [x, y]: [f32; 2], size: f32, colour: u32, words: &str) {
        let wide = self.width(size, words);
        self.words([x - wide * 0.5, y], size, colour, words);
    }

    /// One line of words that ends at `x`.
    pub fn right(&mut self, [x, y]: [f32; 2], size: f32, colour: u32, words: &str) {
        let wide = self.width(size, words);
        self.words([x - wide, y], size, colour, words);
    }

    /// Words that go on in the next line where `wide` ends.
    pub fn prose(&mut self, [x, y, wide]: [f32; 3], size: f32, colour: u32, words: &str) {
        let mut look = text(size, colour);
        look.line = size * PROSE_LINE;
        let tall = self.measure(words, look, Some(wide))[1];
        let node = Node::new(style([x, y, wide, tall + 2.0]));
        let node = self.ui.add(self.ui.root(), node.text(words, look));
        self.ui.wrap_at.insert(node.at.into(), Some(wide));
    }
}

#[cfg(test)]
mod tests;
