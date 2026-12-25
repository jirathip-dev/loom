use std::collections::BTreeMap;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

const DEAD_ZONE: f32 = 0.15;

/// One direction of the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Axis {
    X,
    Y,
}

/// A gamepad button, by its place on the pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    LeftBumper,
    RightBumper,
    LeftTrigger,
    RightTrigger,
    Select,
    Start,
    LeftStick,
    RightStick,
    Up,
    Down,
    Left,
    Right,
}

/// One axis of a gamepad stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
}

/// Where an action's value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Key(KeyCode),
    Mouse(MouseButton),
    Wheel,
    Drag(MouseButton, Axis),
    Look(Axis),
    Pad(PadButton),
    Stick(PadAxis),
}

/// A source and the factor its value is multiplied by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bind {
    pub from: Source,
    pub scale: f32,
}

/// The caller's actions, each with the sources that drive it.
#[derive(Clone, Debug, PartialEq)]
pub struct Binds<A>(pub Vec<(A, Bind)>);

/// One raw input event, as a device reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key(KeyCode, bool),
    Mouse(MouseButton, bool),
    Wheel(f32),
    Moved(f32, f32),
    Looked(f32, f32),
    Pad(PadButton, f32),
    Stick(PadAxis, f32),
}

/// The caller's actions, folded from raw input once a frame.
#[derive(Clone, Debug)]
pub struct Actions<A> {
    binds: Vec<(A, Bind)>,
    levels: BTreeMap<Source, f32>,
    wheel: f32,
    moved: (f32, f32),
    moved_before: BTreeMap<MouseButton, (f32, f32)>,
    looked: (f32, f32),
    now: BTreeMap<A, f32>,
    before: BTreeMap<A, f32>,
}

fn or_rest(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value }
}

fn unit(value: f32) -> f32 {
    or_rest(value).clamp(-1.0, 1.0)
}

fn dead_zone(value: f32) -> f32 {
    if value.abs() <= DEAD_ZONE {
        0.0
    } else {
        unit(value.signum() * (value.abs() - DEAD_ZONE) / (1.0 - DEAD_ZONE))
    }
}

impl<A: Copy + Ord> Actions<A> {
    #[must_use]
    pub fn new(binds: Binds<A>) -> Self {
        Self {
            binds: binds.0,
            levels: BTreeMap::new(),
            wheel: 0.0,
            moved: (0.0, 0.0),
            moved_before: BTreeMap::new(),
            looked: (0.0, 0.0),
            now: BTreeMap::new(),
            before: BTreeMap::new(),
        }
    }

    /// Takes one raw event; its effect shows from the next `step`.
    pub fn feed(&mut self, input: Input) {
        if let Input::Mouse(button, true) = input
            && self.level(Source::Mouse(button)) == 0.0
        {
            self.moved_before.insert(button, self.moved);
        }
        let (source, level) = match input {
            Input::Key(key, down) => (Source::Key(key), f32::from(u8::from(down))),
            Input::Mouse(button, down) => (Source::Mouse(button), f32::from(u8::from(down))),
            Input::Pad(button, value) => (Source::Pad(button), value),
            Input::Stick(axis, value) => (Source::Stick(axis), value),
            Input::Wheel(lines) => return self.wheel += lines,
            Input::Moved(x, y) => return self.moved = (self.moved.0 + x, self.moved.1 + y),
            Input::Looked(x, y) => return self.looked = (self.looked.0 + x, self.looked.1 + y),
        };
        self.levels.insert(source, level);
    }

    /// Lets go of every key and mouse button, whose release goes elsewhere once the window has lost the focus; a pad stays as it was.
    pub fn release(&mut self) {
        self.levels
            .retain(|source, _| matches!(source, Source::Pad(_) | Source::Stick(_)));
    }

    /// Folds the input fed since the last step into this frame's actions.
    pub fn step(&mut self) {
        let mut now = std::mem::replace(&mut self.before, std::mem::take(&mut self.now));
        for value in now.values_mut() {
            *value = 0.0;
        }
        for (action, bind) in &self.binds {
            *now.entry(*action).or_insert(0.0) += or_rest(self.source(bind.from) * bind.scale);
        }
        for value in now.values_mut() {
            *value = unit(*value);
        }
        self.now = now;
        self.wheel = 0.0;
        self.moved = (0.0, 0.0);
        self.moved_before.clear();
        self.looked = (0.0, 0.0);
    }

    fn level(&self, source: Source) -> f32 {
        self.levels.get(&source).copied().unwrap_or(0.0)
    }

    fn source(&self, source: Source) -> f32 {
        match source {
            Source::Wheel => self.wheel,
            Source::Drag(button, axis) if self.level(Source::Mouse(button)) > 0.0 => {
                let before = self.moved_before.get(&button).copied().unwrap_or_default();
                match axis {
                    Axis::X => self.moved.0 - before.0,
                    Axis::Y => self.moved.1 - before.1,
                }
            }
            Source::Drag(..) => 0.0,
            Source::Look(Axis::X) => self.looked.0,
            Source::Look(Axis::Y) => self.looked.1,
            Source::Stick(_) => dead_zone(self.level(source)),
            Source::Key(_) | Source::Mouse(_) | Source::Pad(_) => self.level(source),
        }
    }

    /// The sum of the action's sources, each times its scale, clamped to -1 to 1; never NaN.
    pub fn value(&self, action: A) -> f32 {
        self.now.get(&action).copied().unwrap_or(0.0)
    }

    pub fn held(&self, action: A) -> bool {
        self.value(action) != 0.0
    }

    /// True on the frame the action's value leaves 0.
    pub fn pressed(&self, action: A) -> bool {
        self.held(action) && self.before.get(&action).copied().unwrap_or(0.0) == 0.0
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub struct Pads(Option<gilrs::Gilrs>);

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Pads {
    pub fn new() -> Self {
        Self(gilrs::Gilrs::new().ok())
    }

    pub fn poll<A: Copy + Ord>(&mut self, actions: &mut Actions<A>) {
        use gilrs::EventType;
        let Some(pads) = &mut self.0 else { return };
        while let Some(event) = pads.next_event() {
            let input = match event.event {
                EventType::ButtonChanged(button, value, _) => {
                    pad_button(button).map(|button| Input::Pad(button, value))
                }
                EventType::AxisChanged(axis, value, _) => {
                    pad_axis(axis).map(|axis| Input::Stick(axis, value))
                }
                _ => None,
            };
            if let Some(input) = input {
                actions.feed(input);
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
const fn pad_button(button: gilrs::Button) -> Option<PadButton> {
    use gilrs::Button;
    Some(match button {
        Button::South => PadButton::South,
        Button::East => PadButton::East,
        Button::West => PadButton::West,
        Button::North => PadButton::North,
        Button::LeftTrigger => PadButton::LeftBumper,
        Button::RightTrigger => PadButton::RightBumper,
        Button::LeftTrigger2 => PadButton::LeftTrigger,
        Button::RightTrigger2 => PadButton::RightTrigger,
        Button::Select => PadButton::Select,
        Button::Start => PadButton::Start,
        Button::LeftThumb => PadButton::LeftStick,
        Button::RightThumb => PadButton::RightStick,
        Button::DPadUp => PadButton::Up,
        Button::DPadDown => PadButton::Down,
        Button::DPadLeft => PadButton::Left,
        Button::DPadRight => PadButton::Right,
        _ => return None,
    })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
const fn pad_axis(axis: gilrs::Axis) -> Option<PadAxis> {
    use gilrs::Axis;
    Some(match axis {
        Axis::LeftStickX => PadAxis::LeftX,
        Axis::LeftStickY => PadAxis::LeftY,
        Axis::RightStickX => PadAxis::RightX,
        Axis::RightStickY => PadAxis::RightY,
        _ => return None,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub struct Pads;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Pads {
    pub fn new() -> Self {
        Self
    }

    #[expect(clippy::unused_self, reason = "one signature on every platform")]
    pub fn poll<A: Copy + Ord>(&mut self, _: &mut Actions<A>) {}
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use super::{PadAxis, PadButton, pad_axis, pad_button};
    use gilrs::{Axis, Button};

    #[test]
    fn every_pad_button_has_one_place_and_an_unknown_one_has_none() {
        let places = [
            (Button::South, PadButton::South),
            (Button::East, PadButton::East),
            (Button::West, PadButton::West),
            (Button::North, PadButton::North),
            (Button::LeftTrigger, PadButton::LeftBumper),
            (Button::RightTrigger, PadButton::RightBumper),
            (Button::LeftTrigger2, PadButton::LeftTrigger),
            (Button::RightTrigger2, PadButton::RightTrigger),
            (Button::Select, PadButton::Select),
            (Button::Start, PadButton::Start),
            (Button::LeftThumb, PadButton::LeftStick),
            (Button::RightThumb, PadButton::RightStick),
            (Button::DPadUp, PadButton::Up),
            (Button::DPadDown, PadButton::Down),
            (Button::DPadLeft, PadButton::Left),
            (Button::DPadRight, PadButton::Right),
        ];
        for (button, place) in places {
            assert_eq!(pad_button(button), Some(place));
        }
        for button in [Button::C, Button::Z, Button::Mode, Button::Unknown] {
            assert_eq!(pad_button(button), None);
        }
    }

    #[test]
    fn a_stick_has_two_axes_and_a_trigger_is_no_stick() {
        let axes = [
            (Axis::LeftStickX, PadAxis::LeftX),
            (Axis::LeftStickY, PadAxis::LeftY),
            (Axis::RightStickX, PadAxis::RightX),
            (Axis::RightStickY, PadAxis::RightY),
        ];
        for (axis, place) in axes {
            assert_eq!(pad_axis(axis), Some(place));
        }
        for axis in [Axis::LeftZ, Axis::RightZ, Axis::DPadX, Axis::Unknown] {
            assert_eq!(pad_axis(axis), None);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::{DEAD_ZONE, dead_zone, or_rest, unit};

    #[kani::proof]
    fn dead_zone_stays_from_minus_one_to_one() {
        let value: f32 = kani::any();
        let out = dead_zone(value);
        assert!((-1.0..=1.0).contains(&out));
        if value.is_nan() || value.abs() <= DEAD_ZONE {
            assert!(out == 0.0);
        }
    }

    #[kani::proof]
    fn a_folded_value_stays_from_minus_one_to_one() {
        let sum: f32 = kani::any();
        let folded = unit(sum);
        assert!((-1.0..=1.0).contains(&folded));
        if sum.is_nan() {
            assert!(folded == 0.0);
        } else if sum.abs() <= 1.0 {
            assert!(folded == sum);
        }
    }

    #[kani::proof]
    fn a_nan_term_adds_nothing_and_any_other_is_kept() {
        let term: f32 = kani::any();
        let kept = or_rest(term);
        assert!(if term.is_nan() {
            kept == 0.0
        } else {
            kept == term
        });
    }
}
