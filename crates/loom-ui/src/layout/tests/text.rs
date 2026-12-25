use super::{SCREEN, row, sized, test_fonts};
use crate::taffy::prelude::{FlexDirection, Position, Size, Style, auto, length};
use crate::{Fonts, Node, Rect, Screen, Theme, Ui, WidgetId, layout, pad};

#[test]
fn text_lies_inside_its_boxs_padding_and_border_on_as_many_lines_as_measured() {
    let mut fonts = test_fonts();
    let words = "one two three four five six seven eight nine ten";
    let mut wrapped = 0;
    for (n, scale) in (1_u16..40).flat_map(|n| [1.0, 2.0, 1.5].map(|scale| (n, scale))) {
        let text = &words[..usize::from(n)];
        let wide = f32::from(n % 7) * 30.0;
        let style = Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(30.0),
                top: length(40.0),
                ..taffy::Rect::auto()
            },
            max_size: Size {
                width: length(60.0 + wide),
                height: auto(),
            },
            padding: pad(7.0, 5.0),
            border: pad(2.0, 3.0),
            ..Style::default()
        };
        let mut ui = Ui::new(Theme::cozy(), Style::default());
        let root = ui.root();
        let look = Theme::cozy().text;
        let node = ui.add(root, Node::new(style).text(text, look));
        let screen = Screen {
            size: (800, 600),
            scale,
        };
        let laid = layout(ui, &mut fonts, screen).unwrap();
        let rect = laid.rect(node).unwrap();
        assert_eq!((rect.x, rect.y), (30.0, 40.0));
        let [shaped] = &laid.texts[..] else {
            panic!("one text for {text}")
        };
        assert_eq!((shaped.rect.x, shaped.rect.y), (39.0, 48.0));
        assert_eq!((shaped.layer, shaped.colour), (1, look.colour));
        let lines = shaped.buffer.layout_runs().count();
        let high = f32::from(u16::try_from(lines).unwrap()) * look.line;
        assert!(
            (rect.h - high - 16.0).abs() < 1.0,
            "{text}: {rect:?} for {lines} lines"
        );
        wrapped += usize::from(lines > 1);
    }
    assert!(wrapped > 20, "{wrapped}");
}

#[test]
fn an_absolute_root_is_still_the_lowest_layer() {
    let root = Style {
        position: Position::Absolute,
        ..row()
    };
    let mut ui = Ui::new(Theme::cozy(), root);
    let card = ui.card(ui.root(), sized(20.0, 20.0));
    let laid = layout(ui, &mut Fonts::new([]), SCREEN).unwrap();
    let layers: Vec<_> = laid
        .boxes
        .iter()
        .map(|b| (b.node == card, b.layer))
        .collect();
    assert_eq!(layers, [(false, 0), (true, 0)]);
}

#[test]
fn a_logical_pixel_is_as_many_physical_ones_as_the_scale() {
    let logical = |scale| {
        Screen {
            size: (640, 360),
            scale,
        }
        .logical()
    };
    assert_eq!(logical(2.0), [320.0, 180.0]);
    assert_eq!(logical(0.5), [1_280.0, 720.0]);
}

#[test]
fn a_label_sits_in_the_middle_of_its_button_and_a_badge_of_its_row() {
    let mut fonts = test_fonts();
    let mut ui = Ui::new(Theme::cozy(), row());
    let root = ui.root();
    let tall = ui.group(root, sized(200.0, 90.0));
    let button = ui.button(tall, WidgetId(1), "Sow");
    let badge = ui.badge(root, "3");
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let [on_button, on_badge] = &laid.texts[..] else {
        panic!("two texts")
    };
    let [own, pill] = [button, badge].map(|node| laid.rect(node).unwrap());
    assert_eq!(own.h, 90.0, "stretched");
    let middle = |rect: Rect| rect.y + rect.h / 2.0;
    assert!(on_button.rect.h < 60.0, "its label is not");
    assert!((middle(on_button.rect) - middle(own)).abs() <= 1.0);
    assert!((middle(on_badge.rect) - middle(pill)).abs() <= 1.0);
    assert!(pill.h < 40.0, "{pill:?} is not stretched");
    assert!((middle(pill) - 300.0).abs() <= 1.0, "{pill:?}");
}

#[test]
fn a_label_is_centred_across_a_wide_button() {
    let mut fonts = test_fonts();
    let mut ui = Ui::new(
        Theme::cozy(),
        Style {
            flex_direction: FlexDirection::Column,
            ..Style::default()
        },
    );
    let root = ui.root();
    let button = ui.button(root, WidgetId(1), "Sow");
    let laid = layout(ui, &mut fonts, SCREEN).unwrap();
    let (own, text) = (laid.rect(button).unwrap(), laid.texts[0].rect);
    assert_eq!(own.w, 800.0, "stretched");
    assert!((text.x + text.w / 2.0 - 400.0).abs() <= 1.0, "{text:?}");
}

#[test]
fn a_tooltip_breaks_its_text_where_the_screen_is_too_narrow() {
    let mut fonts = test_fonts();
    let mut ui = Ui::new(Theme::cozy(), Style::default());
    let tip = ui.tooltip([0.0, 0.0], "on");
    let narrow = Screen {
        size: (20, 90),
        scale: 1.0,
    };
    let laid = layout(ui, &mut fonts, narrow).unwrap();
    assert_eq!(laid.texts[0].buffer.layout_runs().count(), 2);
    let lines = 2.0 * Theme::cozy().tooltip_text.line;
    assert_eq!(laid.rect(tip).unwrap().h, lines + 12.0);
}
