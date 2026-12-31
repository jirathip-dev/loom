use super::text::{SCALES, lines};
use super::{SCREEN, sized, start, test_fonts};
use crate::layout::ROUND_OFF;
use crate::taffy::prelude::{FlexDirection, Position, Size, Style, auto, length, percent};
use crate::taffy::{BoxSizing, Overflow, Point};
use crate::{Fonts, Laid, Node, NodeId, Screen, TextStyle, Theme, Ui, layout, pad};

fn wide(width: f32) -> Style {
    Style {
        size: Size {
            width: length(width),
            height: auto(),
        },
        flex_shrink: 0.0,
        ..Style::default()
    }
}

fn edged() -> [(Style, [f32; 2]); 7] {
    let uneven = taffy::Rect {
        left: length(3.0),
        right: length(8.0),
        top: length(1.0),
        bottom: length(6.0),
    };
    let part = taffy::Rect {
        left: percent(0.01),
        ..pad(0.0, 0.0)
    };
    let edge = |padding, border| Style {
        padding,
        border,
        ..Style::default()
    };
    let none = pad(0.0, 0.0);
    let scrolls = Style {
        overflow: Point {
            x: Overflow::Visible,
            y: Overflow::Scroll,
        },
        scrollbar_width: 12.0,
        ..edge(uneven, none)
    };
    let inner = Style {
        box_sizing: BoxSizing::ContentBox,
        ..edge(pad(6.0, 1.0), none)
    };
    [
        (edge(none, none), [0.0, 0.0]),
        (edge(pad(5.0, 0.0), none), [10.0, 0.0]),
        (edge(none, pad(4.0, 3.0)), [8.0, 6.0]),
        (edge(pad(5.0, 2.0), uneven), [21.0, 11.0]),
        (edge(part, none), [8.0, 0.0]),
        (scrolls, [23.0, 7.0]),
        (inner, [12.0, 2.0]),
    ]
}

fn homes(edge: Style, room: f32, across: f32) -> Vec<(Style, Style)> {
    let whole = room + across;
    let inner = edge.box_sizing == BoxSizing::ContentBox;
    let own = if inner { room } else { whole };
    let fixed = Style {
        size: wide(own).size,
        flex_shrink: 0.0,
        ..edge.clone()
    };
    let floating = Style {
        position: Position::Absolute,
        ..fixed.clone()
    };
    let at_most = Style {
        position: Position::Absolute,
        max_size: Size {
            width: length(own),
            height: auto(),
        },
        ..edge.clone()
    };
    let row = Style {
        position: Position::Absolute,
        align_items: start().align_items,
        ..sized(800.0, 9_000.0)
    };
    let list = Style {
        flex_direction: FlexDirection::Column,
        ..row.clone()
    };
    let filled = Style {
        position: Position::Absolute,
        flex_direction: FlexDirection::Column,
        ..wide(whole)
    };
    let mut homes = vec![
        (row.clone(), fixed.clone()),
        (list, fixed),
        (row.clone(), floating),
        (row, at_most),
    ];
    if edge.padding.left != percent(0.01) {
        homes.push((filled, edge));
    }
    homes
}

fn everywhere(
    (text, look): (&str, TextStyle),
    room: f32,
    scale: f32,
    fonts: &mut Fonts,
) -> (Laid, Vec<(NodeId, f32)>) {
    let mut ui = Ui::new(Theme::cozy(), start());
    let mut made = Vec::new();
    for (edge, [across, down]) in edged() {
        for (parent, style) in homes(edge, room, across) {
            let parent = ui.group(ui.root(), parent);
            made.push((ui.add(parent, Node::new(style).text(text, look)), down));
        }
    }
    let screen = Screen {
        size: (12_000, 30_000),
        scale,
    };
    let laid = layout(ui, fonts, screen).unwrap();
    made.sort_by_key(|(node, _)| laid.boxes.iter().position(|placed| placed.node == *node));
    (laid, made)
}

fn holds_its_lines(
    (text, look): (&str, TextStyle),
    room: f32,
    scale: f32,
    fonts: &mut Fonts,
) -> Vec<Vec<String>> {
    let (laid, made) = everywhere((text, look), room, scale, fonts);
    assert_eq!(laid.texts.len(), made.len());
    let mut found = Vec::new();
    for (nth, (node, down)) in made.into_iter().enumerate() {
        let at = format!("{text:?} {nth}, {look:?}, {room} wide at a scale of {scale}");
        let drawn = lines(&laid, nth);
        let high = f32::from(u16::try_from(drawn.len()).unwrap()) * look.line + down;
        assert_eq!(laid.rect(node).unwrap().h, high, "{at}: {drawn:?}");
        found.push(drawn);
    }
    found
}

#[test]
fn a_padded_or_bordered_text_is_as_tall_as_the_lines_drawn_in_it() {
    let mut fonts = test_fonts();
    let look = Theme::cozy().text;
    for scale in SCALES {
        for (room, want) in [
            (95.0, vec!["one", "two"]),
            (96.0, vec!["one two"]),
            (105.0, vec!["one two"]),
            (30.0, vec!["on", "e", "tw", "o"]),
        ] {
            let found = holds_its_lines(("one two", look), room, scale, &mut fonts);
            for drawn in found {
                assert_eq!(drawn, want, "{room} wide at a scale of {scale}");
            }
        }
    }
}

#[test]
fn a_text_at_the_edge_of_a_letter_or_a_word_is_drawn_on_the_lines_it_was_measured_for() {
    let mut fonts = test_fonts();
    let look = |size| TextStyle {
        size,
        ..Theme::cozy().text
    };
    holds_its_lines(("Snow", look(10.2)), 32.63, 1.75, &mut fonts);
    let offs = [
        -0.02, -0.011, -0.010_01, -0.01, -0.009_99, -0.005, 0.0, 0.01,
    ];
    let mut seen = std::collections::BTreeSet::new();
    for (size, scale) in [10.2, 13.0, 18.0, 21.7]
        .into_iter()
        .flat_map(|size| SCALES.map(|scale| (size, scale)))
    {
        for (text, end) in [("Snow", 3), ("Snow", 4), ("a bc def", 4), ("a bc def", 8)] {
            let natural = fonts.measure(&text[..end], look(size), None)[0];
            for off in offs {
                for ulps in [-2, -1, 0, 1, 2] {
                    let room = f32::from_bits((natural + off).to_bits().wrapping_add_signed(ulps));
                    for drawn in holds_its_lines((text, look(size)), room, scale, &mut fonts) {
                        let fits = drawn[0].len() >= end;
                        let at = format!("{drawn:?} in {room} at a scale of {scale}");
                        assert!(fits || off < -0.009, "{at}");
                        assert!(!fits || off > -0.0105, "{at}");
                        seen.insert(drawn.len());
                    }
                }
            }
        }
    }
    assert!(seen.len() > 2, "{seen:?}");
}

#[test]
fn a_text_let_past_its_room_by_a_hair_makes_no_wider_box() {
    let mut fonts = test_fonts();
    let mut exact = 0;
    for step in 0_u16..100 {
        let look = TextStyle {
            size: 10.0 + f32::from(step) * 0.13,
            ..Theme::cozy().text
        };
        let natural = fonts.measure("Snow", look, None)[0];
        for less in [ROUND_OFF, ROUND_OFF / 2.0] {
            let room = natural - less;
            if room + ROUND_OFF < natural {
                continue;
            }
            exact += usize::from((room + ROUND_OFF).to_bits() == natural.to_bits());
            let mut ui = Ui::new(Theme::cozy(), start());
            ui.nodes.disable_rounding();
            let narrow = ui.group(
                ui.root(),
                Style {
                    flex_direction: FlexDirection::Column,
                    align_items: start().align_items,
                    ..wide(room)
                },
            );
            let node = ui.add(narrow, Node::new(Style::default()).text("Snow", look));
            let laid = layout(ui, &mut fonts, SCREEN).unwrap();
            assert_eq!(laid.rect(node).unwrap().w, room, "{look:?}");
            assert_eq!(lines(&laid, 0), ["Snow"]);
        }
    }
    assert!(exact > 10, "{exact}");
}

#[test]
fn a_box_with_less_room_than_a_letter_is_as_wide_as_the_letter() {
    let mut fonts = test_fonts();
    let look = Theme::cozy().text;
    let letter = fonts.measure("S", look, None)[0];
    let mut ui = Ui::new(Theme::cozy(), start());
    ui.nodes.disable_rounding();
    let narrow = ui.group(
        ui.root(),
        Style {
            flex_direction: FlexDirection::Column,
            align_items: start().align_items,
            ..wide(letter / 2.0)
        },
    );
    let node = ui.add(narrow, Node::new(Style::default()).text("Snow", look));
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    assert_eq!(laid.rect(node).unwrap().w, letter);
    assert_eq!(lines(&laid, 0), ["S", "n", "o", "w"]);
}
