use std::collections::{BTreeMap, BTreeSet};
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

/// Where an action's value comes from; `Slide`, `Pinch` and `Twist` are what two fingers do in the frame: pixels, the log of how much wider and radians clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Key(KeyCode),
    Mouse(MouseButton),
    Wheel,
    Drag(MouseButton, Axis),
    Look(Axis),
    Pad(PadButton),
    Stick(PadAxis),
    Slide(Axis),
    Pinch,
    Twist,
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
    Slide(f32, f32),
    Pinch(f32),
    Twist(f32),
}

/// Who presses a mouse button: the mouse, or a finger in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Mouse,
    Finger,
}

#[derive(Clone, Debug, Default)]
struct Hand {
    down: BTreeSet<MouseButton>,
    moved: (f32, f32),
    moved_before: BTreeMap<MouseButton, (f32, f32)>,
    dragged: BTreeMap<MouseButton, (f32, f32)>,
}

impl Hand {
    fn press(&mut self, button: MouseButton, down: bool) {
        if !down {
            let dragged = self.drag(button);
            self.down.remove(&button);
            self.dragged.insert(button, dragged);
        } else if self.down.insert(button) {
            self.moved_before.insert(button, self.moved);
        }
    }

    fn drag(&self, button: MouseButton) -> (f32, f32) {
        let (x, y) = self.dragged.get(&button).copied().unwrap_or_default();
        if !self.down.contains(&button) {
            return (x, y);
        }
        let from = self.moved_before.get(&button).copied().unwrap_or_default();
        (x + self.moved.0 - from.0, y + self.moved.1 - from.1)
    }

    fn release(&mut self) {
        self.down.clear();
        self.dragged.clear();
    }

    fn step(&mut self) {
        self.moved = (0.0, 0.0);
        self.moved_before.clear();
        self.dragged.clear();
    }
}

/// The caller's actions, folded from raw input once a frame.
#[derive(Clone, Debug)]
pub struct Actions<A> {
    binds: Vec<(A, Bind)>,
    levels: BTreeMap<Source, f32>,
    passed: BTreeMap<Source, f32>,
    mouse: Hand,
    finger: Hand,
    looked: (f32, f32),
    now: BTreeMap<A, f32>,
    by_pad: BTreeMap<A, f32>,
    before: BTreeMap<A, f32>,
}

fn or_rest(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value }
}

fn unit(value: f32) -> f32 {
    or_rest(value).clamp(-1.0, 1.0)
}

const fn of_pad(source: Source) -> bool {
    matches!(source, Source::Pad(_) | Source::Stick(_))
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
            passed: BTreeMap::new(),
            mouse: Hand::default(),
            finger: Hand::default(),
            looked: (0.0, 0.0),
            now: BTreeMap::new(),
            by_pad: BTreeMap::new(),
            before: BTreeMap::new(),
        }
    }

    /// Takes one raw event; its effect shows from the next `step`.
    pub fn feed(&mut self, input: Input) {
        self.feed_by(By::Mouse, input);
    }

    pub(crate) fn feed_by(&mut self, by: By, input: Input) {
        let hand = match by {
            By::Mouse => &mut self.mouse,
            By::Finger => &mut self.finger,
        };
        let (source, level) = match input {
            Input::Key(key, down) => (Source::Key(key), f32::from(u8::from(down))),
            Input::Mouse(button, down) => return hand.press(button, down),
            Input::Pad(button, value) => (Source::Pad(button), value),
            Input::Stick(axis, value) => (Source::Stick(axis), value),
            Input::Wheel(lines) => return self.pass(Source::Wheel, lines),
            Input::Pinch(wider) => return self.pass(Source::Pinch, wider),
            Input::Twist(by) => return self.pass(Source::Twist, by),
            Input::Slide(x, y) => {
                self.pass(Source::Slide(Axis::X), x);
                return self.pass(Source::Slide(Axis::Y), y);
            }
            Input::Moved(x, y) => return hand.moved = (hand.moved.0 + x, hand.moved.1 + y),
            Input::Looked(x, y) => return self.looked = (self.looked.0 + x, self.looked.1 + y),
        };
        self.levels.insert(source, level);
    }

    fn pass(&mut self, source: Source, by: f32) {
        *self.passed.entry(source).or_insert(0.0) += by;
    }

    /// Lets go of every key and mouse button, whose release goes elsewhere once the window has lost the focus, so that the next press is a new one; a pad stays as it was.
    pub fn release(&mut self) {
        self.levels.retain(|source, _| of_pad(*source));
        self.mouse.release();
        self.finger.release();
        self.now.clone_from(&self.by_pad);
    }

    /// Folds the input fed since the last step into this frame's actions.
    pub fn step(&mut self) {
        let mut now = std::mem::replace(&mut self.before, std::mem::take(&mut self.now));
        let mut by_pad = std::mem::take(&mut self.by_pad);
        for value in now.values_mut().chain(by_pad.values_mut()) {
            *value = 0.0;
        }
        for (action, bind) in &self.binds {
            let by = or_rest(self.source(bind.from) * bind.scale);
            *now.entry(*action).or_insert(0.0) += by;
            if of_pad(bind.from) {
                *by_pad.entry(*action).or_insert(0.0) += by;
            }
        }
        for value in now.values_mut().chain(by_pad.values_mut()) {
            *value = unit(*value);
        }
        (self.now, self.by_pad) = (now, by_pad);
        self.passed.clear();
        self.mouse.step();
        self.finger.step();
        self.looked = (0.0, 0.0);
    }

    fn level(&self, source: Source) -> f32 {
        self.levels.get(&source).copied().unwrap_or(0.0)
    }

    fn drag(&self, button: MouseButton) -> (f32, f32) {
        let (mouse, finger) = (self.mouse.drag(button), self.finger.drag(button));
        (mouse.0 + finger.0, mouse.1 + finger.1)
    }

    fn source(&self, source: Source) -> f32 {
        match source {
            Source::Wheel | Source::Slide(_) | Source::Pinch | Source::Twist => {
                self.passed.get(&source).copied().unwrap_or(0.0)
            }
            Source::Drag(button, Axis::X) => self.drag(button).0,
            Source::Drag(button, Axis::Y) => self.drag(button).1,
            Source::Look(Axis::X) => self.looked.0,
            Source::Look(Axis::Y) => self.looked.1,
            Source::Stick(_) => dead_zone(self.level(source)),
            Source::Mouse(button) => {
                let mut hands = [&self.mouse, &self.finger].into_iter();
                f32::from(u8::from(hands.any(|hand| hand.down.contains(&button))))
            }
            Source::Key(_) | Source::Pad(_) => self.level(source),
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
