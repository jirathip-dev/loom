use super::{SCREEN, row, sized, start, test_fonts};
use crate::taffy::prelude::{FlexDirection, JustifyContent, Position, Size, Style, auto, length};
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

pub(super) const SCALES: [f32; 6] = [1.0, 1.25, 1.5, 1.75, 2.0, 3.0];

pub(super) fn lines(laid: &crate::Laid, nth: usize) -> Vec<String> {
    let runs = laid.texts[nth].buffer.layout_runs();
    runs.map(|run| {
        let ends = run.glyphs.first().zip(run.glyphs.last());
        ends.map_or("", |(a, b)| &run.text[a.start..b.end])
            .trim_end()
            .to_owned()
    })
    .collect()
}

#[test]
fn bug_252_a_one_word_label_stays_on_one_line_wherever_its_box_lands() {
    let mut fonts = test_fonts();
    let words = ["w", "Go", "Snow", "Clear", "Uncharacteristically"];
    let centred = Style {
        justify_content: JustifyContent::CENTER,
        ..row()
    };
    for (step, scale) in (0_u16..48).flat_map(|n| SCALES.map(|scale| (n, scale))) {
        let part = f32::from(step);
        let offset = part / 16.0;
        for root in [row(), centred.clone()] {
            let mut theme = Theme::cozy();
            theme.text.size = 11.0 + part * 0.37;
            theme.badge_text.size = 9.0 + part * 0.21;
            theme.tooltip_text.size = 10.0 + part * 0.29;
            let mut ui = Ui::new(theme, root);
            let spot = Style {
                flex_shrink: 0.0,
                ..sized(offset, 10.0)
            };
            ui.group(ui.root(), spot);
            for (word, id) in words.iter().zip(0..) {
                ui.button(ui.root(), WidgetId(id), *word);
                ui.badge(ui.root(), *word);
                ui.text(ui.root(), *word);
                ui.tooltip([offset, offset * 2.0], *word);
            }
            let screen = Screen {
                size: (12_000, 2_160),
                scale,
            };
            let laid = layout(ui, &mut fonts, screen).unwrap();
            assert_eq!(laid.texts.len(), words.len() * 4);
            for nth in 0..laid.texts.len() {
                let found = lines(&laid, nth);
                assert!(
                    found.len() == 1 && words.contains(&&*found[0]),
                    "{found:?} at a scale of {scale}, step {step}"
                );
            }
        }
    }
}

#[test]
fn a_text_wraps_at_the_words_it_was_measured_to_wrap_at_wherever_its_box_lands() {
    let mut fonts = test_fonts();
    let text = "one two three four five six seven eight nine ten";
    let look = Theme::cozy().text;
    let mut wrapped = 0;
    for (step, scale) in (0_u16..400).flat_map(|n| SCALES.map(|scale| (n, scale))) {
        let wide = 90.0 + f32::from(step) * 0.83;
        let offset = f32::from(step % 16) / 16.0;
        let mut ui = Ui::new(Theme::cozy(), start());
        ui.group(ui.root(), sized(offset, 10.0));
        let fixed = Style {
            flex_shrink: 0.0,
            size: Size {
                width: length(wide),
                height: auto(),
            },
            ..Style::default()
        };
        let fitted = Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(offset),
                ..taffy::Rect::auto()
            },
            max_size: Size {
                width: length(wide),
                height: auto(),
            },
            ..Style::default()
        };
        let made = [fixed, fitted].map(|style| {
            let node = Node::new(style).text(text, look);
            ui.add(ui.root(), node)
        });
        let screen = Screen {
            size: (3_000, 2_000),
            scale,
        };
        let laid = layout(ui, &mut fonts, screen).unwrap();
        let mut want: Vec<String> = Vec::new();
        for word in text.split(' ') {
            let longer = want.last().map(|line| format!("{line} {word}"));
            match longer.filter(|line| fonts.measure(line, look, None)[0] <= wide) {
                Some(line) => *want.last_mut().unwrap() = line,
                None => want.push(word.to_owned()),
            }
        }
        let high = f32::from(u16::try_from(want.len()).unwrap()) * look.line;
        for (nth, node) in made.into_iter().enumerate() {
            let at = format!("text {nth}, {wide} wide at a scale of {scale}");
            assert_eq!(lines(&laid, nth), want, "{at}");
            assert_eq!(laid.rect(node).unwrap().h, high, "{at}");
        }
        wrapped += usize::from(want.len() > 1);
    }
    assert!(wrapped > 800, "{wrapped}");
}
