use super::*;
use proptest::collection::vec;
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
enum Drawn {
    Key([f32; 4], Option<char>),
    Card([f32; 4]),
}

fn drawing() -> impl Strategy<Value = Vec<Drawn>> {
    let rect = [
        0.0..800.0_f32,
        0.0..400.0_f32,
        40.0..400.0_f32,
        40.0..300.0_f32,
    ];
    let spot = proptest::option::weighted(0.8, prop::sample::select(vec!['a', 'b', 'c']));
    let one = (rect, spot, prop::bool::weighted(0.2));
    let one = one.prop_map(|(rect, spot, is_card)| {
        if is_card {
            Drawn::Card(rect)
        } else {
            Drawn::Key(rect, spot)
        }
    });
    vec(one, 0..6)
}

fn under(drawing: &[Drawn], [x, y]: [f32; 2]) -> Result<Option<char>, &'static str> {
    let mut found = None;
    for one in drawing {
        let (Drawn::Key([left, top, wide, tall], _) | Drawn::Card([left, top, wide, tall])) = *one;
        let deep = [x - left, left + wide - x, y - top, top + tall - y];
        let least = deep.into_iter().fold(f32::MAX, f32::min);
        if (-0.5..17.0).contains(&least) {
            return Err("a round corner may be there");
        }
        if least > 0.0 {
            found = match *one {
                Drawn::Key(_, spot) => spot,
                Drawn::Card(_) => None,
            };
        }
    }
    Ok(found)
}

proptest! {
    #[test]
    fn prop_a_paper_clicks_what_was_pressed_and_released_on_whatever_is_drawn_between(
        frames in vec((drawing(), [0.0..1000.0_f32, 0.0..500.0_f32], any::<bool>()), 1..12),
        zoom in 1..4_u16,
    ) {
        let mut known = Spots::default();
        let mut pointer = Pointer::new();
        let (mut held, mut was_down) = (None, false);
        let size = (1000 * u32::from(zoom), 500 * u32::from(zoom));
        for (drawing, at, down) in frames {
            let Ok(wanted) = under(&drawing, at) else {
                continue;
            };
            let sheet = drawn_again(&mut known, size, |paper| {
                for one in &drawing {
                    match *one {
                        Drawn::Key(rect, spot) => paper.key(rect, false, spot),
                        Drawn::Card(rect) => paper.card(rect),
                    }
                }
            });
            let at = at.map(|own| own * f32::from(zoom));
            prop_assert_eq!(sheet.hit(at), wanted);
            let clicked = sheet.click(&mut pointer, Some(at), down);
            let is_release = was_down && !down;
            prop_assert_eq!(clicked, wanted.filter(|_| is_release && held == wanted));
            if down && !was_down {
                held = wanted;
            }
            was_down = down;
        }
    }
}
