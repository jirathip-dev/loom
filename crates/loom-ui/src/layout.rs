use crate::{Fonts, Look, NodeId, Rgba, Ui, UiError, WidgetId, float};
use glyphon::Buffer;
use taffy::prelude::{AvailableSpace, Position, Size, TaffyTree};

#[cfg(test)]
mod tests;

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
    /// Whether `at` is inside the box with its corners rounded by `radius`.
    #[must_use]
    pub fn contains(self, at: [f32; 2], radius: f32) -> bool {
        let half = [self.w / 2.0, self.h / 2.0];
        let r = radius.clamp(0.0, half[0].min(half[1]));
        let q = [
            (at[0] - self.x - half[0]).abs() - half[0] + r,
            (at[1] - self.y - half[1]).abs() - half[1] + r,
        ];
        let outside = q[0].max(0.0).hypot(q[1].max(0.0));
        outside + q[0].max(q[1]).min(0.0) - r <= 0.0
    }
}

/// One drawn or hit box of a laid out `Ui`, in paint order.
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
    pub boxes: Vec<Placed>,
    pub(crate) texts: Vec<Shaped>,
}

impl Laid {
    /// How many layers the boxes fall in: their highest `layer` and one.
    #[must_use]
    pub fn layers(&self) -> u32 {
        self.boxes.iter().map(|b| b.layer + 1).max().unwrap_or(0)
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
        let mut boxes: Vec<&Placed> = self
            .boxes
            .iter()
            .filter(|placed| placed.look.is_some() || placed.id.is_some())
            .collect();
        boxes.sort_by_key(|placed| placed.layer);
        boxes.into_iter().rev().find(|placed| {
            let radius = placed.look.map_or(0.0, |look| look.radius);
            placed.rect.contains(at, radius)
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

fn space(n: Option<f32>, available: AvailableSpace) -> Option<f32> {
    n.or(match available {
        AvailableSpace::Definite(w) => Some(w),
        AvailableSpace::MinContent => Some(0.0),
        AvailableSpace::MaxContent => None,
    })
}

/// Lays `ui` out on `screen` with `taffy`, measuring and shaping its text with `fonts`.
pub fn layout(ui: &Ui, fonts: &mut Fonts, screen: Screen) -> Result<Laid, UiError> {
    let fail = |e: taffy::TaffyError| UiError::Layout(e.to_string());
    let mut tree: TaffyTree<usize> = TaffyTree::with_capacity(ui.nodes.len());
    let mut ids = Vec::with_capacity(ui.nodes.len());
    for (at, node) in ui.nodes.iter().enumerate() {
        let id = if node.text.is_some() && node.children.is_empty() {
            tree.new_leaf_with_context(node.style.clone(), at)
        } else {
            tree.new_leaf(node.style.clone())
        };
        ids.push(id.map_err(fail)?);
    }
    for (node, &id) in ui.nodes.iter().zip(&ids) {
        let children: Vec<_> = node
            .children
            .iter()
            .filter_map(|c| ids.get(*c).copied())
            .collect();
        tree.set_children(id, &children).map_err(fail)?;
    }
    let logical = screen.logical();
    let root = *ids
        .first()
        .ok_or_else(|| UiError::Layout("no root".to_owned()))?;
    tree.compute_layout_with_measure(
        root,
        Size {
            width: AvailableSpace::Definite(logical[0]),
            height: AvailableSpace::Definite(logical[1]),
        },
        |input, _, at, style| {
            taffy::compute_leaf_layout(
                input,
                style,
                |_, _| 0.0,
                |known, available| {
                    let text = at
                        .and_then(|at| ui.nodes.get(*at))
                        .and_then(|n| n.text.as_ref());
                    let Some((text, look)) = text else {
                        return Size::ZERO;
                    };
                    let [width, height] =
                        fonts.measure(text, *look, space(known.width, available.width));
                    Size {
                        width: known.width.unwrap_or(width),
                        height: known.height.unwrap_or(height),
                    }
                },
            )
        },
    )
    .map_err(fail)?;
    let mut laid = Laid {
        screen,
        boxes: Vec::new(),
        texts: Vec::new(),
    };
    place(ui, &tree, &ids, fonts, &mut laid, 0, ([0.0, 0.0], 0))?;
    Ok(laid)
}

fn place(
    ui: &Ui,
    tree: &TaffyTree<usize>,
    ids: &[taffy::NodeId],
    fonts: &mut Fonts,
    laid: &mut Laid,
    at: usize,
    (origin, layer): ([f32; 2], u32),
) -> Result<(), UiError> {
    let (Some(node), Some(id)) = (ui.nodes.get(at), ids.get(at)) else {
        return Ok(());
    };
    let layout = tree
        .layout(*id)
        .map_err(|e| UiError::Layout(e.to_string()))?;
    let rect = Rect {
        x: origin[0] + layout.location.x,
        y: origin[1] + layout.location.y,
        w: layout.size.width,
        h: layout.size.height,
    };
    let layer = match node.style.position {
        Position::Absolute if at > 0 => layer + 1,
        _ => layer,
    };
    laid.boxes.push(Placed {
        node: NodeId {
            tree: ui.tree,
            index: at,
        },
        rect,
        look: node.look,
        id: node.id,
        layer,
    });
    if node.children.is_empty()
        && let Some((text, style)) = &node.text
    {
        let inner = Rect {
            x: rect.x + layout.padding.left + layout.border.left,
            y: rect.y + layout.padding.top + layout.border.top,
            ..rect
        };
        let width = layout.content_box_width();
        if let Some((buffer, _)) = fonts.shape(text, *style, laid.screen.scale(), Some(width + 0.5))
        {
            laid.texts.push(Shaped {
                buffer,
                rect: inner,
                colour: style.colour,
                layer,
            });
        }
    }
    for &child in &node.children {
        place(ui, tree, ids, fonts, laid, child, ([rect.x, rect.y], layer))?;
    }
    Ok(())
}
