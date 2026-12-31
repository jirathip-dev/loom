use crate::{Fonts, Look, NodeId, Rgba, TextStyle, Ui, UiError, WidgetId, float};
use glyphon::Buffer;
use taffy::TraversePartialTree;
use taffy::prelude::{AvailableSpace, Position, Size};

/// The screen a HUD is laid out on: its size in physical pixels and how many of them a logical pixel is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub size: (u32, u32),
    pub scale: f32,
}

impl Screen {
    /// The screen's size in logical pixels.
    #[must_use]
    pub fn logical(self) -> [f32; 2] {
        let scale = self.scale();
        [float(self.size.0) / scale, float(self.size.1) / scale]
    }

    /// The scale, 1 when it is not a positive finite number.
    #[must_use]
    pub fn scale(self) -> f32 {
        if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }
}

/// A box in logical pixels from the screen's top left.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// Whether `at` is in the box, its corners rounded by `radius`; an empty or non-finite box holds nothing.
    #[must_use]
    pub fn contains(self, at: [f32; 2], radius: f32) -> bool {
        let finite = [at[0], at[1], self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite());
        if !finite || self.w <= 0.0 || self.h <= 0.0 {
            return false;
        }
        let half = [self.w / 2.0, self.h / 2.0];
        let r = radius.clamp(0.0, half[0].min(half[1]));
        let q = [
            (at[0] - self.x - half[0]).abs() - half[0] + r,
            (at[1] - self.y - half[1]).abs() - half[1] + r,
        ];
        let [dx, dy, r] = [q[0].max(0.0), q[1].max(0.0), r].map(f64::from);
        dx * dx + dy * dy <= r * r
    }
}

/// One drawn or hit box of a laid out `Ui`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub node: NodeId,
    pub rect: Rect,
    pub look: Option<Look>,
    pub id: Option<WidgetId>,
    /// 0, and one more than its parent's for an absolutely placed box: a popup's text covers what is under it.
    pub layer: u32,
}

pub(crate) struct Shaped {
    pub(crate) buffer: Buffer,
    pub(crate) rect: Rect,
    pub(crate) colour: Rgba,
    pub(crate) layer: u32,
}

/// A `Ui` laid out on one screen: every box where it falls, and its text shaped, ready to hit or draw.
pub struct Laid {
    pub screen: Screen,
    /// In paint order: layer by layer, a parent before its children.
    pub boxes: Vec<Placed>,
    pub(crate) texts: Vec<Shaped>,
}

impl Laid {
    /// How many layers the boxes fall in: their highest `layer` and one.
    #[must_use]
    pub fn layers(&self) -> u32 {
        self.boxes.last().map_or(0, |b| b.layer + 1)
    }

    /// The box of `node`.
    #[must_use]
    pub fn rect(&self, node: NodeId) -> Option<Rect> {
        self.boxes.iter().find(|b| b.node == node).map(|b| b.rect)
    }

    /// The box of the widget `id`.
    #[must_use]
    pub fn find(&self, id: WidgetId) -> Option<Rect> {
        self.boxes.iter().find(|b| b.id == Some(id)).map(|b| b.rect)
    }

    pub(crate) fn topmost(&self, at: [f32; 2]) -> Option<&Placed> {
        let scale = self.screen.scale();
        let at = [at[0] / scale, at[1] / scale];
        self.boxes.iter().rev().find(|placed| {
            let radius = placed.look.map_or(0.0, |look| look.radius);
            (placed.look.is_some() || placed.id.is_some()) && placed.rect.contains(at, radius)
        })
    }

    /// Whether a drawn box or widget covers `at`, in physical pixels, its corners rounded.
    #[must_use]
    pub fn covers(&self, at: [f32; 2]) -> bool {
        self.topmost(at).is_some()
    }

    /// The topmost widget under `at`, in physical pixels, its corners rounded; any drawn box above blocks it.
    #[must_use]
    pub fn hit(&self, at: [f32; 2]) -> Option<WidgetId> {
        self.topmost(at).and_then(|placed| placed.id)
    }
}

const ROUND_OFF: f32 = 0.01;

fn measured(
    fonts: &mut Fonts,
    (text, look): &(String, TextStyle),
    scale: f32,
    available: AvailableSpace,
) -> Size<f32> {
    let room = match available {
        AvailableSpace::Definite(wide) => Some(wide),
        AvailableSpace::MinContent => Some(0.0),
        AvailableSpace::MaxContent => None,
    };
    let wrap = room.map(|wide| wide + ROUND_OFF);
    let [wide, height] = fonts.measure_at(scale, text, *look, wrap);
    let fits = wrap.is_some_and(|wrap| wide <= wrap);
    let width = room.filter(|_| fits).map_or(wide, |room| wide.min(room));
    Size { width, height }
}

fn room(layout: &taffy::Layout) -> f32 {
    let edge = layout.padding + layout.border;
    layout.size.width - (edge.left + (edge.right + layout.scrollbar_size.width))
}

/// Lays `ui` out on `screen` with `taffy`, measuring and shaping its text with `fonts`.
pub fn layout(mut ui: Ui, fonts: &mut Fonts, screen: Screen) -> Result<Laid, UiError> {
    let [width, height] = screen.logical().map(AvailableSpace::Definite);
    let root = ui.root.at;
    ui.nodes
        .compute_layout_with_measure(root, Size { width, height }, |input, _, node, style| {
            let measure = |_, available: Size<AvailableSpace>| {
                let text = node.and_then(|node| node.text.as_ref());
                text.map_or(Size::ZERO, |text| {
                    measured(fonts, text, screen.scale(), available.width)
                })
            };
            taffy::compute_leaf_layout(input, style, |_, _| 0.0, measure)
        })
        .map_err(failed)?;
    let mut laid = Laid {
        screen,
        boxes: Vec::with_capacity(ui.nodes.total_node_count()),
        texts: Vec::new(),
    };
    place(&ui, fonts, &mut laid, root, ([0.0, 0.0], 0))?;
    laid.boxes.sort_by_key(|placed| placed.layer);
    laid.texts.sort_by_key(|text| text.layer);
    Ok(laid)
}

fn failed(why: impl std::fmt::Display) -> UiError {
    UiError::Layout(why.to_string())
}

fn place(
    ui: &Ui,
    fonts: &mut Fonts,
    laid: &mut Laid,
    at: taffy::NodeId,
    (origin, layer): ([f32; 2], u32),
) -> Result<(), UiError> {
    let Some(node) = ui.nodes.get_node_context(at) else {
        return Ok(());
    };
    let layout = ui.nodes.layout(at).map_err(failed)?;
    let rect = Rect {
        x: origin[0] + layout.location.x,
        y: origin[1] + layout.location.y,
        w: layout.size.width,
        h: layout.size.height,
    };
    let layer = match ui.nodes.style(at).map_err(failed)?.position {
        Position::Absolute if at != ui.root.at => layer + 1,
        _ => layer,
    };
    laid.boxes.push(Placed {
        node: NodeId { at, ..ui.root },
        rect,
        look: node.look,
        id: node.id,
        layer,
    });
    if ui.nodes.child_count(at) == 0
        && let Some((text, style)) = &node.text
    {
        let own = ui.wrap_at.get(&at.into()).copied();
        let width = own.unwrap_or_else(|| Some(room(ui.nodes.unrounded_layout(at)) + ROUND_OFF));
        let shaped = fonts.shape(text, *style, laid.screen.scale(), width);
        laid.texts.extend(shaped.map(|(buffer, _)| Shaped {
            buffer,
            rect: Rect {
                x: rect.x + layout.padding.left + layout.border.left,
                y: rect.y + layout.padding.top + layout.border.top,
                ..rect
            },
            colour: style.colour,
            layer,
        }));
    }
    for child in ui.nodes.child_ids(at) {
        place(ui, fonts, laid, child, ([rect.x, rect.y], layer))?;
    }
    Ok(())
}

/// A pointer over the HUD, frame to frame: the widget under it, the one held, and a click on release.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    hot: Option<WidgetId>,
    held: Option<WidgetId>,
    key: Option<u64>,
    over: bool,
    down: bool,
}

impl Pointer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes this frame's pointer, `at` in physical pixels, and returns a widget pressed and released on.
    pub fn update(&mut self, laid: &Laid, at: Option<[f32; 2]>, down: bool) -> Option<WidgetId> {
        self.step(at.and_then(|at| laid.topmost(at)), down)
    }

    pub(crate) fn step(&mut self, hit: Option<&Placed>, down: bool) -> Option<WidgetId> {
        self.over = hit.is_some();
        self.hot = hit.and_then(|placed| placed.id);
        let clicked = match (self.down, down) {
            (false, true) => {
                self.held = self.hot;
                None
            }
            (true, false) => self.held.take().filter(|held| self.hot == Some(*held)),
            _ => None,
        };
        self.key = self.key.filter(|_| down);
        self.down = down;
        clicked
    }

    pub(crate) fn step_key(&mut self, hit: Option<&Placed>, key: Option<u64>, down: bool) -> bool {
        let (was_down, held) = (self.down, self.key);
        self.step(hit, down);
        if down && !was_down {
            self.key = key;
        }
        !down && held.is_some() && held == key
    }

    /// The widget under the pointer.
    #[must_use]
    pub fn hot(&self) -> Option<WidgetId> {
        self.hot
    }

    /// The widget the button went down on, while it is held.
    #[must_use]
    pub fn held(&self) -> Option<WidgetId> {
        self.held
    }

    /// Whether the pointer is over a drawn box or widget of the HUD: the game should not take this click for the world.
    #[must_use]
    pub fn over_hud(&self) -> bool {
        self.over
    }
}

#[cfg(test)]
mod tests;
