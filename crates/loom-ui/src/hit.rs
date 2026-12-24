use crate::{Laid, Placed, WidgetId};

/// A pointer over the HUD, frame to frame: the widget under it, the one held, and a click on release.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    hot: Option<WidgetId>,
    held: Option<WidgetId>,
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
        self.down = down;
        clicked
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
