use crate::{Look, Pointer, TextStyle, Theme};
use std::sync::atomic::{AtomicU64, Ordering};
use taffy::prelude::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    Position, Rect, Size, Style, length,
};

static NEXT_UI: AtomicU64 = AtomicU64::new(1);

/// A widget a pointer can hit, named by the caller: the same id frame after frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WidgetId(pub u64);

/// A node of one `Ui`, the handle its children are added under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub(crate) tree: u64,
    pub(crate) index: usize,
}

/// One box of the tree: its layout style, how it is drawn, its text (leaf nodes only), and its id if a pointer may hit it.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub style: Style,
    pub look: Option<Look>,
    pub text: Option<(String, TextStyle)>,
    pub id: Option<WidgetId>,
    pub(crate) children: Vec<usize>,
}

impl Node {
    #[must_use]
    pub fn new(style: Style) -> Self {
        Self {
            style,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn look(self, look: Look) -> Self {
        Self {
            look: Some(look),
            ..self
        }
    }

    /// Sets text on a leaf node; nodes with children ignore their own text, so place text in a child node.
    #[must_use]
    pub fn text(self, text: impl Into<String>, style: TextStyle) -> Self {
        Self {
            text: Some((text.into(), style)),
            ..self
        }
    }

    #[must_use]
    pub fn id(self, id: WidgetId) -> Self {
        Self {
            id: Some(id),
            ..self
        }
    }
}

/// One frame's HUD, built anew each frame: a tree of boxes under a root that fills the screen.
pub struct Ui {
    pub(crate) tree: u64,
    pub(crate) nodes: Vec<Node>,
    pub theme: Theme,
    hot: Option<WidgetId>,
    held: Option<WidgetId>,
}

/// Padding of `x` on the left and right and `y` on the top and bottom, in logical pixels.
#[must_use]
pub fn pad(x: f32, y: f32) -> Rect<LengthPercentage> {
    Rect {
        left: length(x),
        right: length(x),
        top: length(y),
        bottom: length(y),
    }
}

fn centred(padding: Rect<LengthPercentage>) -> Style {
    Style {
        padding,
        align_items: AlignItems::CENTER,
        justify_content: JustifyContent::CENTER,
        ..Style::default()
    }
}

impl Ui {
    /// A tree whose root fills the screen and lays out its children by `root`'s rules.
    #[must_use]
    pub fn new(theme: Theme, root: Style) -> Self {
        let root = Style {
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::percent(1.0),
            },
            ..root
        };
        Self {
            tree: NEXT_UI.fetch_add(1, Ordering::Relaxed),
            nodes: vec![Node::new(root)],
            theme,
            hot: None,
            held: None,
        }
    }

    /// Takes the widget under the pointer and the one held down from last frame's `pointer`.
    #[must_use]
    pub fn pointer(self, pointer: &Pointer) -> Self {
        Self {
            hot: pointer.hot(),
            held: pointer.held(),
            ..self
        }
    }

    #[must_use]
    pub fn root(&self) -> NodeId {
        NodeId {
            tree: self.tree,
            index: 0,
        }
    }

    #[must_use]
    pub fn node(&self, node: NodeId) -> Option<&Node> {
        if node.tree == self.tree {
            self.nodes.get(node.index)
        } else {
            None
        }
    }

    /// Adds `node` as the last child of `parent`; a parent from another `Ui` adds it under the root.
    pub fn add(&mut self, parent: NodeId, node: Node) -> NodeId {
        let at = self.nodes.len();
        self.nodes.push(node);
        let parent = if parent.tree == self.tree && parent.index < at {
            parent.index
        } else {
            0
        };
        if let Some(parent) = self.nodes.get_mut(parent) {
            parent.children.push(at);
        }
        NodeId {
            tree: self.tree,
            index: at,
        }
    }

    /// A box that lays out its children and is not drawn.
    pub fn group(&mut self, parent: NodeId, style: Style) -> NodeId {
        self.add(parent, Node::new(style))
    }

    /// A card: the theme's felt box around its children.
    pub fn card(&mut self, parent: NodeId, style: Style) -> NodeId {
        let look = self.theme.card;
        self.add(parent, Node::new(style).look(look))
    }

    /// A line of text in the theme's style, wrapped to its box.
    pub fn text(&mut self, parent: NodeId, text: impl Into<String>) -> NodeId {
        let style = self.theme.text;
        self.styled_text(parent, text, style)
    }

    /// A line of text in `style`.
    pub fn styled_text(
        &mut self,
        parent: NodeId,
        text: impl Into<String>,
        style: TextStyle,
    ) -> NodeId {
        self.add(parent, Node::new(Style::default()).text(text, style))
    }

    /// A button labelled `label`: plain, hot under the pointer, or pressed while held over it.
    pub fn button(&mut self, parent: NodeId, id: WidgetId, label: impl Into<String>) -> NodeId {
        let look = if self.held == Some(id) && self.hot == Some(id) {
            self.theme.button_down
        } else if self.hot == Some(id) && self.held.is_none() {
            self.theme.button_hot
        } else {
            self.theme.button
        };
        let button = self.add(
            parent,
            Node::new(centred(pad(18.0, 10.0))).look(look).id(id),
        );
        self.text(button, label);
        button
    }

    /// A badge: a small pill with a count or a word on it.
    pub fn badge(&mut self, parent: NodeId, text: impl Into<String>) -> NodeId {
        let (look, style) = (self.theme.badge, self.theme.badge_text);
        let pill = Style {
            align_self: Some(AlignItems::CENTER),
            ..centred(pad(8.0, 3.0))
        };
        let badge = self.add(parent, Node::new(pill).look(look));
        self.styled_text(badge, text, style);
        badge
    }

    /// A tooltip or popup over everything at `at` (logical pixels from the screen's top left), with `text`.
    pub fn tooltip(&mut self, at: [f32; 2], text: impl Into<String>) -> NodeId {
        let (look, style) = (self.theme.tooltip, self.theme.tooltip_text);
        let style_box = Style {
            position: Position::Absolute,
            inset: Rect {
                left: LengthPercentageAuto::length(at[0]),
                top: LengthPercentageAuto::length(at[1]),
                right: LengthPercentageAuto::auto(),
                bottom: LengthPercentageAuto::auto(),
            },
            flex_direction: FlexDirection::Column,
            ..centred(pad(10.0, 6.0))
        };
        let tip = self.add(self.root(), Node::new(style_box).look(look));
        self.styled_text(tip, text, style);
        tip
    }
}
