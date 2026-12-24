use crate::taffy::TraversePartialTree;
use crate::taffy::prelude::{AlignItems, FlexDirection, Size, Style, length};
use crate::{Fonts, Laid, Node, Pointer, Rect, Screen, Theme, Ui, WidgetId, layout, pad};

const TEST_FONT: &[u8] = include_bytes!("../../tests/fixtures/block.ttf");

const SCREEN: Screen = Screen {
    size: (800, 600),
    scale: 1.0,
};

fn test_fonts() -> Fonts {
    Fonts::new([TEST_FONT.to_vec()])
}

fn sized(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Style::default()
    }
}

fn row() -> Style {
    Style {
        flex_direction: FlexDirection::Row,
        padding: pad(10.0, 20.0),
        gap: Size {
            width: length(5.0),
            height: length(0.0),
        },
        ..Style::default()
    }
}

fn hotbar(screen: Screen) -> Laid {
    let mut ui = Ui::new(Theme::cozy(), row());
    let root = ui.root();
    for id in [1, 2] {
        let card = Node::new(sized(100.0, 50.0)).look(Theme::cozy().card);
        ui.add(root, card.id(WidgetId(id)));
    }
    layout(ui, &mut Fonts::new([]), screen).unwrap()
}

#[test]
fn a_row_places_its_children_after_the_padding_and_between_the_gap() {
    let laid = hotbar(SCREEN);
    let rects: Vec<Rect> = laid.boxes.iter().map(|b| b.rect).collect();
    let at = |x, y, w, h| Rect { x, y, w, h };
    assert_eq!(
        rects,
        vec![
            at(0.0, 0.0, 800.0, 600.0),
            at(10.0, 20.0, 100.0, 50.0),
            at(115.0, 20.0, 100.0, 50.0),
        ]
    );
    assert_eq!(laid.find(WidgetId(2)), Some(at(115.0, 20.0, 100.0, 50.0)));
}

#[test]
fn a_hit_finds_the_widget_under_the_point_and_none_in_the_gap() {
    let laid = hotbar(SCREEN);
    assert_eq!(laid.hit([60.0, 45.0]), Some(WidgetId(1)));
    assert_eq!(laid.hit([160.0, 45.0]), Some(WidgetId(2)));
    assert_eq!(laid.hit([112.0, 45.0]), None, "the gap");
    assert_eq!(laid.hit([5.0, 5.0]), None, "the root has no id");
}

#[test]
fn rect_with_a_negative_side_holds_nothing() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        w: -1.0,
        h: 1.0,
    };
    assert!(!rect.contains([0.0, 0.0], 0.0));
}

#[test]
fn rect_with_a_side_that_is_not_positive_holds_nothing() {
    for side in [-1.0, -0.0, 0.0, f32::NEG_INFINITY, f32::NAN] {
        for (w, h) in [(side, 1.0), (1.0, side), (side, side)] {
            let rect = Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
            };
            assert!(!rect.contains([0.0, 0.0], 0.0), "{w} by {h}");
        }
    }
}

#[test]
fn rect_holds_nothing_when_it_or_the_point_is_not_finite() {
    let unit = Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    assert!(unit.contains([0.5, 0.5], 0.0));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(!unit.contains([bad, 0.5], 0.0), "x {bad}");
        assert!(!unit.contains([0.5, bad], 0.0), "y {bad}");
        for rect in [
            Rect { x: bad, ..unit },
            Rect { y: bad, ..unit },
            Rect { w: bad, ..unit },
            Rect { h: bad, ..unit },
        ] {
            assert!(!rect.contains([0.5, 0.5], 0.0), "{rect:?}");
        }
    }
}

fn in_rounded_box(rect: Rect, at: [f32; 2], radius: f32) -> bool {
    let sides = [rect.w, rect.h].map(f64::from);
    let curve = f64::from(radius).clamp(0.0, sides[0].min(sides[1]) / 2.0);
    let past = |axis: usize, from: f32| {
        let along = f64::from(at[axis]) - f64::from(from);
        (curve - along).max(along - (sides[axis] - curve)).max(0.0)
    };
    past(0, rect.x).powi(2) + past(1, rect.y).powi(2) <= curve.powi(2)
}

#[test]
fn bug_179_a_rect_of_any_floats_answers_and_holds_only_the_points_of_its_rounded_box() {
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let sides = [-f32::MAX, -1.0, -0.0, 0.0, f32::EPSILON, 0.5, 4.0, 6.0];
    let places = [-1.0, 0.0, 0.25, 0.5, 1.0, 2.0, 3.75, 4.0, 6.5];
    let radii = [f32::NEG_INFINITY, -1.0, 0.0, 0.5, 2.0, f32::INFINITY];
    let (mut held, mut missed) = (0, 0);
    for (w, h) in sides.iter().chain(&bad).flat_map(|&w| {
        let sides = sides.iter().chain(&bad);
        sides.map(move |&h| (w, h))
    }) {
        for corner in places.iter().chain(&bad).copied() {
            let rect = Rect {
                x: corner,
                y: 0.5,
                w,
                h,
            };
            let real = corner.is_finite() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0;
            for (px, py) in places.iter().chain(&bad).flat_map(|&px| {
                let places = places.iter().chain(&bad);
                places.map(move |&py| (px, py))
            }) {
                assert!(!rect.contains([px, py], f32::NAN));
                for radius in radii {
                    let expected = real
                        && px.is_finite()
                        && py.is_finite()
                        && in_rounded_box(rect, [px, py], radius);
                    let got = rect.contains([px, py], radius);
                    assert_eq!(got, expected, "{rect:?} at {px}, {py} with {radius}");
                    held += u32::from(got);
                    missed += u32::from(real && !got);
                }
            }
        }
    }
    assert!(held > 1_000 && missed > 1_000, "{held} and {missed}");
}

#[test]
fn a_hit_misses_a_rounded_corner() {
    let laid = hotbar(SCREEN);
    let radius = Theme::cozy().card.radius;
    assert_eq!(
        laid.hit([11.0, 21.0]),
        None,
        "inside the box, outside its {radius} px corner"
    );
    assert_eq!(
        laid.hit([11.0, 45.0]),
        Some(WidgetId(1)),
        "the straight edge"
    );
}

#[test]
fn a_scale_of_two_lays_out_in_logical_pixels_and_hits_in_physical_ones() {
    let screen = Screen {
        size: (1600, 1200),
        scale: 2.0,
    };
    let laid = hotbar(screen);
    assert_eq!(laid.boxes.first().map(|b| b.rect.w), Some(800.0));
    assert_eq!(laid.find(WidgetId(1)).map(|r| r.x), Some(10.0));
    assert_eq!(laid.hit([120.0, 90.0]), Some(WidgetId(1)), "60, 45 logical");
    assert_eq!(
        laid.hit([24.0, 44.0]),
        None,
        "12, 22 logical: a rounded corner"
    );
}

#[test]
fn a_bad_scale_counts_as_one() {
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let laid = hotbar(Screen { scale, ..SCREEN });
        assert_eq!(laid.hit([60.0, 45.0]), Some(WidgetId(1)), "scale {scale}");
    }
}

#[test]
fn a_tooltip_is_on_a_layer_above_and_blocks_clicks_under_it() {
    let mut ui = Ui::new(Theme::cozy(), row());
    let root = ui.root();
    let under = ui.button(root, WidgetId(1), "Plant");
    let tip = ui.tooltip([20.0, 22.0], "Seeds");
    let laid = layout(ui, &mut Fonts::new([]), SCREEN).unwrap();
    let layer = |node| laid.boxes.iter().find(|b| b.node == node).map(|b| b.layer);
    assert_eq!((layer(under), layer(tip)), (Some(0), Some(1)));
    assert_eq!(laid.layers(), 2);
    assert_eq!(laid.rect(tip).map(|r| (r.x, r.y)), Some((20.0, 22.0)));
    let inside_tip = laid
        .rect(tip)
        .map(|r| [r.x + r.w / 2.0, r.y + r.h / 2.0])
        .unwrap();
    assert!(
        laid.rect(under)
            .unwrap()
            .contains(inside_tip, Theme::cozy().button.radius),
        "tooltip overlaps the button underneath"
    );
    assert_eq!(laid.hit(inside_tip), None, "tooltip blocks button under it");
    assert!(laid.covers(inside_tip));
    let mut pointer = Pointer::new();
    assert_eq!(pointer.update(&laid, Some(inside_tip), true), None);
    assert!(pointer.over_hud());
    assert_eq!(pointer.update(&laid, Some(inside_tip), false), None);
    assert!(pointer.over_hud());
}

#[test]
fn a_drawn_card_without_an_id_covers_the_hud_while_groups_and_text_pass_through() {
    let mut ui = Ui::new(Theme::cozy(), row());
    let root = ui.root();
    let group = ui.group(root, sized(200.0, 120.0));
    let card = ui.card(
        group,
        Style {
            padding: pad(20.0, 20.0),
            ..sized(160.0, 80.0)
        },
    );
    let button = ui.button(card, WidgetId(7), "Sow");
    let laid = layout(ui, &mut Fonts::new([]), SCREEN).unwrap();
    let card_rect = laid.rect(card).unwrap();
    let btn_rect = laid.rect(button).unwrap();

    let on_button = [btn_rect.x + btn_rect.w / 2.0, btn_rect.y + btn_rect.h / 2.0];
    let on_card_padding = [card_rect.x + 12.0, card_rect.y + card_rect.h / 2.0];
    let on_group_empty = [card_rect.x + card_rect.w + 10.0, card_rect.y + 10.0];

    assert_eq!(laid.hit(on_button), Some(WidgetId(7)));
    assert_eq!(laid.hit(on_card_padding), None);
    assert!(laid.covers(on_card_padding));
    assert!(!laid.covers(on_group_empty));

    let mut pointer = Pointer::new();
    pointer.update(&laid, Some(on_card_padding), false);
    assert!(pointer.over_hud());
    assert_eq!(pointer.hot(), None);
    pointer.update(&laid, Some(on_group_empty), false);
    assert!(!pointer.over_hud());
}

#[test]
fn a_click_is_a_press_and_a_release_on_one_widget() {
    let laid = hotbar(SCREEN);
    let (on_one, on_two, off) = (Some([60.0, 45.0]), Some([160.0, 45.0]), None);
    let mut pointer = Pointer::new();
    assert_eq!(pointer.update(&laid, on_one, false), None);
    assert_eq!(pointer.hot(), Some(WidgetId(1)));
    assert!(pointer.over_hud());
    assert_eq!(pointer.update(&laid, on_one, true), None);
    assert_eq!(pointer.held(), Some(WidgetId(1)));
    assert_eq!(pointer.update(&laid, on_one, false), Some(WidgetId(1)));
    assert_eq!(pointer.held(), None);

    assert_eq!(pointer.update(&laid, on_one, true), None);
    assert_eq!(
        pointer.update(&laid, on_two, false),
        None,
        "released on another"
    );
    assert_eq!(pointer.update(&laid, off, true), None);
    assert_eq!(
        pointer.update(&laid, on_one, false),
        None,
        "pressed off the HUD"
    );
    assert!(pointer.update(&laid, off, false).is_none() && !pointer.over_hud());
}

#[test]
fn a_button_takes_its_hot_and_held_looks_from_the_pointer() {
    let theme = Theme::cozy();
    let laid = hotbar(SCREEN);
    let looks = |pointer: &Pointer| {
        let mut ui = Ui::new(theme, row()).pointer(pointer);
        let root = ui.root();
        let one = ui.button(root, WidgetId(1), "Plant");
        let two = ui.button(root, WidgetId(2), "Water");
        (
            ui.node(one).and_then(|n| n.look),
            ui.node(two).and_then(|n| n.look),
        )
    };
    let mut pointer = Pointer::new();
    assert_eq!(looks(&pointer), (Some(theme.button), Some(theme.button)));
    pointer.update(&laid, Some([60.0, 45.0]), false);
    assert_eq!(
        looks(&pointer),
        (Some(theme.button_hot), Some(theme.button))
    );
    pointer.update(&laid, Some([60.0, 45.0]), true);
    assert_eq!(
        looks(&pointer),
        (Some(theme.button_down), Some(theme.button))
    );
    pointer.update(&laid, Some([112.0, 45.0]), true);
    assert_eq!(
        looks(&pointer),
        (Some(theme.button), Some(theme.button)),
        "dragged off onto empty space drops pressed look"
    );
    pointer.update(&laid, Some([160.0, 45.0]), true);
    assert_eq!(
        looks(&pointer),
        (Some(theme.button), Some(theme.button)),
        "dragged onto another button neither looks pressed or hot"
    );
    pointer.update(&laid, Some([60.0, 45.0]), true);
    assert_eq!(
        looks(&pointer),
        (Some(theme.button_down), Some(theme.button)),
        "dragged back onto the held button regains pressed look"
    );
}

#[test]
fn text_sizes_its_box_and_wraps_to_a_narrow_one() {
    let mut fonts = test_fonts();
    assert_eq!(fonts.faces(), 1);
    let style = Theme::cozy().text;
    let [wide, high] = fonts.measure("A cosy little hotbar", style, None);
    assert!(
        wide > 50.0 && (high - style.line).abs() < 1e-3,
        "{wide} x {high}"
    );
    let [narrow, tall] = fonts.measure("A cosy little hotbar", style, Some(wide / 2.0));
    assert!(
        narrow <= wide / 2.0 + 0.5 && tall >= 2.0 * style.line,
        "{narrow} x {tall}"
    );

    let start = Style {
        align_items: AlignItems::START,
        ..Style::default()
    };
    let mut ui = Ui::new(Theme::cozy(), start);
    let root = ui.root();
    let button = ui.button(root, WidgetId(1), "A cosy little hotbar");
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let rect = laid.rect(button).unwrap();
    assert!(
        (rect.w - (wide + 36.0)).abs() < 1.0 && (rect.h - (high + 20.0)).abs() < 1.0,
        "{rect:?}"
    );
    assert_eq!(laid.texts.len(), 1);
}

#[test]
fn no_font_lays_text_out_as_nothing() {
    let start = Style {
        align_items: AlignItems::START,
        ..Style::default()
    };
    let mut ui = Ui::new(Theme::cozy(), start);
    let root = ui.root();
    let badge = ui.badge(root, "3");
    let laid = layout(ui, &mut Fonts::new([]), SCREEN).unwrap();
    assert_eq!(
        laid.rect(badge).map(|r| (r.w, r.h)),
        Some((16.0, 6.0)),
        "the padding alone"
    );
}

#[test]
fn a_non_positive_or_non_finite_text_style_lays_out_as_nothing() {
    let base = Theme::cozy().text;
    let bad_values = [0.0, -1.0, f32::NAN, f32::INFINITY];
    let mut bad_styles = Vec::new();
    for bad in bad_values {
        bad_styles.push(crate::TextStyle { size: bad, ..base });
        bad_styles.push(crate::TextStyle { line: bad, ..base });
    }
    for mut fonts in [Fonts::new([]), test_fonts()] {
        for style in &bad_styles {
            assert_eq!(fonts.measure("hi", *style, None), [0.0, 0.0]);
            let mut ui = Ui::new(
                Theme::cozy(),
                Style {
                    align_items: AlignItems::START,
                    ..Style::default()
                },
            );
            let root = ui.root();
            let node = ui.styled_text(root, "hi", *style);
            let laid = layout(ui, &mut fonts, SCREEN).unwrap();
            assert_eq!(laid.rect(node).map(|r| (r.w, r.h)), Some((0.0, 0.0)));
            assert!(laid.texts.is_empty());
        }
    }
}

#[test]
fn a_node_id_from_another_ui_falls_back_to_root_and_does_not_alias() {
    let mut first = Ui::new(Theme::cozy(), row());
    let first_root = first.root();
    let foreign = first.card(first_root, sized(50.0, 50.0));

    let mut second = Ui::new(Theme::cozy(), row());
    let second_root = second.root();
    let card = second.card(second_root, sized(100.0, 50.0));
    assert_eq!(foreign.at, card.at);
    assert!(second.node(foreign).is_none());

    let added = second.add(foreign, Node::new(sized(30.0, 20.0)));
    assert_eq!(
        second.nodes.children(second_root.at).unwrap(),
        [card.at, added.at],
        "foreign parent attaches under root, not the unrelated node at the same index"
    );
    assert_eq!(second.nodes.child_count(card.at), 0);

    let laid = layout(second, &mut Fonts::new([]), SCREEN).unwrap();
    assert!(laid.rect(foreign).is_none());
    assert!(laid.rect(added).is_some());
}

#[test]
fn a_node_with_children_ignores_its_own_text() {
    let mut fonts = test_fonts();
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            align_items: AlignItems::START,
            ..Style::default()
        },
    );
    let root = ui.root();
    let parent = ui.add(
        root,
        Node::new(Style::default()).text("ignored", Theme::cozy().text),
    );
    let child = ui.card(parent, sized(40.0, 20.0));
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    assert!(laid.texts.is_empty());
    assert_eq!(laid.rect(child).map(|r| (r.w, r.h)), Some((40.0, 20.0)));
    assert_eq!(laid.rect(parent).map(|r| (r.w, r.h)), Some((40.0, 20.0)));
}
