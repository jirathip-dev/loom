use crate::{Look, Pointer, TextStyle, Theme};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use taffy::prelude::{
    AlignItems, FlexDirection, JustifyContent, LengthPercentage, Position, Rect, Size, Style,
    TaffyTree, auto, length, percent,
};

static NEXT_UI: AtomicU64 = AtomicU64::new(1);

/// A widget a pointer can hit, named by the caller: the same id frame after frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WidgetId(pub u64);

/// A node of one `Ui`, the handle its children are added under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub(crate) ui: u64,
    pub(crate) at: taffy::NodeId,
}

/// One box to add: its layout style, how it is drawn, its text (leaf nodes only), and its id if a pointer may hit it.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub style: Style,
    pub data: NodeData,
}

/// What a box of the tree is besides its layout: how it is drawn, its text and its id.
#[derive(Clone, Debug, Default)]
pub struct NodeData {
    pub look: Option<Look>,
    pub text: Option<(String, TextStyle)>,
    pub id: Option<WidgetId>,
}

impl Node {
    #[must_use]
    pub fn new(style: Style) -> Self {
        let data = NodeData::default();
        Self { style, data }
    }

    #[must_use]
    pub fn look(mut self, look: Look) -> Self {
        self.data.look = Some(look);
        self
    }

    /// Sets text on a leaf node; nodes with children ignore their own text, so place text in a child node.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>, style: TextStyle) -> Self {
        self.data.text = Some((text.into(), style));
        self
    }

    #[must_use]
    pub fn id(mut self, id: WidgetId) -> Self {
        self.data.id = Some(id);
        self
    }
}

/// One frame's HUD, built anew each frame: a tree of boxes under a root that fills the screen.
pub struct Ui {
    pub(crate) nodes: TaffyTree<NodeData>,
    pub(crate) root: NodeId,
    pub(crate) wrap_at: BTreeMap<u64, Option<f32>>,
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
        let size = Size {
            width: percent(1.0),
            height: percent(1.0),
        };
        let mut nodes = TaffyTree::new();
        let made = nodes.new_leaf_with_context(Style { size, ..root }, NodeData::default());
        let root = NodeId {
            ui: NEXT_UI.fetch_add(1, Ordering::Relaxed),
            at: made.unwrap_or(taffy::NodeId::new(0)),
        };
        Self {
            nodes,
            root,
            wrap_at: BTreeMap::new(),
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
        self.root
    }

    #[must_use]
    pub fn node(&self, node: NodeId) -> Option<&NodeData> {
        let own = node.ui == self.root.ui;
        own.then(|| self.nodes.get_node_context(node.at))?
    }

    /// Adds `node` as the last child of `parent`; a parent from another `Ui` adds it under the root.
    pub fn add(&mut self, parent: NodeId, node: Node) -> NodeId {
        let own = parent.ui == self.root.ui;
        let parent = if own { parent } else { self.root };
        let made = self.nodes.new_leaf_with_context(node.style, node.data);
        let added = made.and_then(|at| self.nodes.add_child(parent.at, at).map(|()| at));
        added.map_or(parent, |at| NodeId { at, ..parent })
    }

    /// A box that lays out its children and is not drawn.
    pub fn group(&mut self, parent: NodeId, style: Style) -> NodeId {
        self.add(parent, Node::new(style))
    }

    /// A card: the theme's felt box around its children.
    pub fn card(&mut self, parent: NodeId, style: Style) -> NodeId {
        self.add(parent, Node::new(style).look(self.theme.card))
    }

    /// A line of text in the theme's style, wrapped to its box.
    pub fn text(&mut self, parent: NodeId, text: impl Into<String>) -> NodeId {
        self.styled_text(parent, text, self.theme.text)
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
        let node = Node::new(centred(pad(18.0, 10.0))).look(look).id(id);
        self.labelled(parent, node, label, self.theme.text)
    }

    /// A badge: a small pill with a count or a word on it.
    pub fn badge(&mut self, parent: NodeId, text: impl Into<String>) -> NodeId {
        let pill = Style {
            align_self: Some(AlignItems::CENTER),
            ..centred(pad(8.0, 3.0))
        };
        let node = Node::new(pill).look(self.theme.badge);
        self.labelled(parent, node, text, self.theme.badge_text)
    }

    /// A tooltip or popup over everything at `at` (logical pixels from the screen's top left), with `text`.
    pub fn tooltip(&mut self, at: [f32; 2], text: impl Into<String>) -> NodeId {
        let over = Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(at[0]),
                top: length(at[1]),
                right: auto(),
                bottom: auto(),
            },
            flex_direction: FlexDirection::Column,
            ..centred(pad(10.0, 6.0))
        };
        let node = Node::new(over).look(self.theme.tooltip);
        self.labelled(self.root, node, text, self.theme.tooltip_text)
    }

    fn labelled(
        &mut self,
        parent: NodeId,
        node: Node,
        text: impl Into<String>,
        style: TextStyle,
    ) -> NodeId {
        let made = self.add(parent, node);
        self.styled_text(made, text, style);
        made
    }
}
