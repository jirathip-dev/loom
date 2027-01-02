use crate::{Actions, Input, PadAxis, PadButton};
use gilrs::EventType;
#[cfg(windows)]
use gilrs_windows as gilrs;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Button(PadButton),
    Stick(PadAxis),
}

#[derive(Debug, Default)]
struct Held(BTreeMap<(Part, usize), f32>);

impl Held {
    fn hear(&mut self, pad: usize, event: &EventType) -> Vec<Input> {
        let turned = match *event {
            EventType::ButtonChanged(button, value, _) => {
                pad_button(button).map(|button| (Part::Button(button), value))
            }
            EventType::AxisChanged(axis, value, _) => {
                pad_axis(axis).map(|axis| (Part::Stick(axis), value))
            }
            EventType::ButtonPressed(button, _) => {
                let told = pad_button(button).and_then(|own| self.press(pad, Part::Button(own)));
                return told.into_iter().collect();
            }
            EventType::Disconnected => return self.unplug(pad),
            _ => None,
        };
        let told = turned.map(|(part, value)| self.turn(pad, part, value));
        told.into_iter().collect()
    }

    fn press(&mut self, pad: usize, part: Part) -> Option<Input> {
        let new = !self.0.contains_key(&(part, pad));
        new.then(|| self.turn(pad, part, 1.0))
    }

    fn turn(&mut self, pad: usize, part: Part, value: f32) -> Input {
        self.0.insert((part, pad), value);
        self.told(part)
    }

    fn unplug(&mut self, pad: usize) -> Vec<Input> {
        let all = std::mem::take(&mut self.0).into_iter();
        let (gone, left): (BTreeMap<_, _>, _) = all.partition(|((_, own), _)| *own == pad);
        self.0 = left;
        gone.into_keys().map(|(part, _)| self.told(part)).collect()
    }

    fn told(&self, part: Part) -> Input {
        let pads = self.0.iter().filter(|((own, _), _)| *own == part);
        let value = pads.fold(
            0.0_f32,
            |far, (_, value)| {
                if value.abs() > far.abs() { *value } else { far }
            },
        );
        match part {
            Part::Button(button) => Input::Pad(button, value),
            Part::Stick(axis) => Input::Stick(axis, value),
        }
    }
}

pub struct Pads {
    devices: Option<gilrs::Gilrs>,
    held: Held,
}

impl Pads {
    pub fn new() -> Self {
        Self {
            devices: gilrs::Gilrs::new().ok(),
            held: Held::default(),
        }
    }

    pub fn poll<A: Copy + Ord>(&mut self, actions: &mut Actions<A>) {
        let Some(devices) = &mut self.devices else {
            return;
        };
        while let Some(event) = devices.next_event() {
            for input in self.held.hear(event.id.into(), &event.event) {
                actions.feed(input);
            }
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::{Held, Part, pad_axis, pad_button};
    use crate::{Actions, Bind, Binds, Input, PadAxis, PadButton, Source};
    use gilrs::{Axis, Button, EventType};
    #[cfg(windows)]
    use gilrs_windows as gilrs;
    use proptest::collection::vec;
    use proptest::prelude::*;

    const SOUTH: Part = Part::Button(PadButton::South);
    const STICK: Part = Part::Stick(PadAxis::LeftX);

    #[test]
    fn an_unplugged_pad_lets_go_of_its_button_and_its_stick() {
        let sources = [Source::Pad(PadButton::South), Source::Stick(PadAxis::LeftX)];
        let binds = sources.map(|from| Bind { from, scale: 1.0 });
        let mut actions = Actions::new(Binds((0_u8..).zip(binds).collect()));
        let mut held = Held::default();
        let mut values = |inputs: Vec<Input>| {
            for input in inputs {
                actions.feed(input);
            }
            actions.step();
            [0, 1].map(|action| actions.value(action))
        };
        let down = vec![held.turn(3, SOUTH, 1.0), held.turn(3, STICK, -1.0)];
        assert_eq!(values(down), [1.0, -1.0]);
        assert_eq!(values(held.hear(3, &EventType::Connected)), [1.0, -1.0]);
        assert_eq!(values(held.hear(4, &EventType::Disconnected)), [1.0, -1.0]);
        assert_eq!(values(held.hear(3, &EventType::Disconnected)), [0.0, 0.0]);
        assert_eq!(held.hear(3, &EventType::Disconnected), []);
        assert_eq!(values(vec![held.turn(3, SOUTH, 1.0)]), [1.0, 0.0]);
    }

    #[test]
    fn of_two_pads_the_one_furthest_from_rest_counts_and_unplugging_one_leaves_the_other() {
        let mut held = Held::default();
        let stick = |value| Input::Stick(PadAxis::LeftX, value);
        let south = |value| Input::Pad(PadButton::South, value);
        assert_eq!(held.turn(0, STICK, 0.5), stick(0.5));
        assert_eq!(held.turn(1, STICK, -0.75), stick(-0.75));
        assert_eq!(
            held.turn(0, STICK, 0.75),
            stick(0.75),
            "a tie is the first's"
        );
        assert_eq!(held.turn(0, STICK, 0.25), stick(-0.75));
        assert_eq!(held.turn(0, SOUTH, 1.0), south(1.0));
        assert_eq!(held.turn(1, SOUTH, 0.0), south(1.0), "the other's is up");
        assert_eq!(
            held.hear(1, &EventType::Disconnected),
            [south(1.0), stick(0.25)]
        );
        assert_eq!(
            held.hear(0, &EventType::Disconnected),
            [south(0.0), stick(0.0)]
        );
    }

    #[test]
    fn the_first_press_of_a_button_counts_and_later_ones_are_left_to_their_value() {
        let trigger = Part::Button(PadButton::LeftTrigger);
        let pulled = |value| Input::Pad(PadButton::LeftTrigger, value);
        let mut held = Held::default();
        assert_eq!(held.press(3, trigger), Some(pulled(1.0)));
        assert_eq!(held.turn(3, trigger, 0.0), pulled(0.0));
        assert_eq!(held.press(3, trigger), None, "its value comes next");
        assert_eq!(held.turn(3, trigger, 0.75), pulled(0.75));
        assert_eq!(
            held.press(4, trigger),
            Some(pulled(1.0)),
            "another pad's first"
        );
        assert_eq!(held.hear(4, &EventType::Disconnected), [pulled(0.75)]);
        assert_eq!(held.hear(3, &EventType::Disconnected), [pulled(0.0)]);
        assert_eq!(held.press(3, trigger), Some(pulled(1.0)), "it is back");
    }

    #[derive(Clone, Copy, Debug)]
    enum Told {
        Turned(Part, f32),
        Unplugged,
    }

    fn told() -> impl Strategy<Value = Told> {
        let part = prop::sample::select(vec![SOUTH, STICK, Part::Stick(PadAxis::LeftY)]);
        let value = (-4..=4_i8).prop_map(|fourths| f32::from(fourths) / 4.0);
        prop_oneof![
            5 => (part, value).prop_map(|(part, value)| Told::Turned(part, value)),
            1 => Just(Told::Unplugged),
        ]
    }

    proptest! {
        #[test]
        fn prop_a_part_is_where_the_pad_that_turned_it_furthest_has_it(
            history in vec((0..3_usize, told()), 1..60),
        ) {
            let mut held = Held::default();
            let mut pads = [[(SOUTH, 0.0_f32), (STICK, 0.0), (Part::Stick(PadAxis::LeftY), 0.0)]; 3];
            let mut shown = pads[0];
            for (pad, told) in history {
                let inputs = match told {
                    Told::Turned(part, value) => {
                        for own in pads[pad].iter_mut().filter(|own| own.0 == part) {
                            own.1 = value;
                        }
                        vec![held.turn(pad, part, value)]
                    }
                    Told::Unplugged => {
                        pads[pad] = pads[pad].map(|(part, _)| (part, 0.0));
                        held.hear(pad, &EventType::Disconnected)
                    }
                };
                for input in inputs {
                    let (part, value) = match input {
                        Input::Pad(button, value) => (Part::Button(button), value),
                        Input::Stick(axis, value) => (Part::Stick(axis), value),
                        _ => unreachable!("a pad has buttons and sticks"),
                    };
                    for own in shown.iter_mut().filter(|own| own.0 == part) {
                        own.1 = value;
                    }
                }
                for (nth, (part, value)) in shown.into_iter().enumerate() {
                    let all = pads.map(|pad| pad[nth].1);
                    let furthest = all.into_iter().rev().max_by(|a, b| a.abs().total_cmp(&b.abs()));
                    prop_assert_eq!(Some(value), furthest, "{:?} of {:?}", part, all);
                }
            }
        }
    }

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
