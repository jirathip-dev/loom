use std::time::Duration;
use winit::event::WindowEvent;

/// How long the loop rests between two tries while there is no picture.
pub const REST: Duration = Duration::from_millis(100);

/// When the next frame is due, in time since the loop began: at once after one with a picture, and after the first without, whose surface may only have had to be fitted again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rest {
    until: Option<Duration>,
}

impl Rest {
    /// After a frame that ended at `now`, when the last `missed` in a row had no picture.
    pub fn after(missed: u32, now: Duration) -> Self {
        Self {
            until: (missed > 1).then(|| now.saturating_add(REST)),
        }
    }

    /// How much of the rest is left at `now`, or none when the next frame is due.
    pub fn left(self, now: Duration) -> Option<Duration> {
        let left = self.until?.saturating_sub(now);
        (!left.is_zero()).then_some(left)
    }

    /// Takes in `event`, heard at `now`, and tells whether to answer it: a redraw waits for the end of the rest, whoever asked for it, and anything else is answered at once. What may bring the picture back, or changes it, ends the rest.
    pub fn hear(&mut self, event: &WindowEvent, now: Duration) -> bool {
        if matches!(
            event,
            WindowEvent::Resized(_) | WindowEvent::Focused(true) | WindowEvent::Occluded(false)
        ) {
            *self = Self::default();
        }
        !matches!(event, WindowEvent::RedrawRequested) || self.left(now).is_none()
    }
}

#[cfg(test)]
mod tests;
