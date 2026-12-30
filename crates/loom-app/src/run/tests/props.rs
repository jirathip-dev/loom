use super::{Handled, Mouse, WindowEvent, cursor, hand, left};
use proptest::collection::vec;
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
enum Told {
    Moved(i8, bool),
    Button(bool, bool),
    Frame,
}

fn told() -> impl Strategy<Value = Told> {
    let taken = || prop::bool::weighted(0.2);
    prop_oneof![
        4 => (-20..=20_i8, taken()).prop_map(|(by, taken)| Told::Moved(by, taken)),
        2 => (any::<bool>(), taken()).prop_map(|(down, taken)| Told::Button(down, taken)),
        2 => Just(Told::Frame),
    ]
}

proptest! {
    #[test]
    fn prop_a_drag_is_all_the_moves_the_app_left_while_the_button_was_down(
        x11 in any::<bool>(),
        history in vec(told(), 1..60),
    ) {
        let mut actions = hand();
        let mut mouse = Mouse { x11, ..Mouse::default() };
        let (mut at, mut is_seen, mut is_down, mut dragged) = (0_i16, false, false, 0_i16);
        for told in history.into_iter().chain([Told::Frame]) {
            let (event, taken) = match told {
                Told::Moved(by, taken) => {
                    at += i16::from(by);
                    if is_seen && is_down && !taken {
                        dragged += i16::from(by);
                    }
                    is_seen = true;
                    (cursor(at.into(), 0.0), taken)
                }
                Told::Button(down, taken) => {
                    is_down = if down { is_down || !taken } else { false };
                    (left(down), taken)
                }
                Told::Frame => (WindowEvent::RedrawRequested, false),
            };
            let handled = if taken { Handled::Yes } else { Handled::No };
            mouse.hear(&mut actions, handled, &event);
            if matches!(told, Told::Frame) {
                actions.step();
                let most = dragged.clamp(-100, 100);
                prop_assert!((actions.value(2) * 100.0 - f32::from(most)).abs() < 0.5);
                dragged = 0;
            }
        }
    }
}
