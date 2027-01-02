use super::{Fonts, Look, Rgba, TextStyle, Theme, srgb_byte};

mod fonts;

const TEST_FONT: &[u8] = include_bytes!("../../tests/fixtures/block.ttf");

fn light(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if channel <= 10 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[test]
fn a_colour_is_its_light_times_its_alpha() {
    for n in 0..=255 {
        for a in [0, 1, 128, 255] {
            let colour = Rgba::rgb(n, 255 - n, 7).alpha(a);
            assert_eq!(colour, Rgba([n, 255 - n, 7, a]));
            let share = f64::from(a) / 255.0;
            let want = [n, 255 - n, 7].map(|channel| light(channel) * share);
            let [r, g, b, alpha] = colour.linear().map(f64::from);
            for (got, want) in [r, g, b, alpha]
                .into_iter()
                .zip(want.into_iter().chain([share]))
            {
                assert!((got - want).abs() < 1e-6, "{colour:?}: {got}, not {want}");
            }
        }
    }
}

#[test]
fn a_byte_is_the_one_whose_light_is_nearest() {
    for n in 0..=255_u8 {
        let whole = Rgba::rgb(n, n, n);
        assert_eq!(srgb_byte(whole.linear()[0]), n);
        assert_eq!(whole.premultiplied_srgb(), whole.0);
    }
    for step in 0..=4_000_u16 {
        let linear = f32::from(step) / 400_000.0;
        let byte = srgb_byte(linear);
        let edge = |channel: u8| {
            let next = light(channel.saturating_add(1));
            f64::midpoint(light(channel), next) + 2e-5
        };
        let linear = f64::from(linear);
        assert!(linear <= edge(byte), "{linear} is {byte}");
        assert!(
            byte == 0 || linear >= edge(byte - 1) - 4e-5,
            "{linear} is {byte}"
        );
    }
    assert_eq!(
        [srgb_byte(-1.0), srgb_byte(0.0), srgb_byte(9.0)],
        [0, 0, 255]
    );
    let half = Rgba::rgb(255, 0, 255).alpha(128).premultiplied_srgb();
    assert_eq!(half, [188, 0, 188, 128]);
}

const WORDS: &str = "A cosy little hotbar over the field";

#[test]
fn text_shaped_at_a_scale_is_that_much_larger_and_measured_the_same() {
    let mut fonts = Fonts::new([TEST_FONT.to_vec()]);
    let style = TextStyle {
        size: 16.0,
        line: 20.0,
        colour: Rgba::CLEAR,
    };
    for width in [None, Some(200.0), Some(90.0), Some(0.0), Some(-4.0)] {
        let (plain, [wide, high]) = fonts.shape(WORDS, style, 1.0, width).unwrap();
        let lines = f32::from(u16::try_from(plain.layout_runs().count()).unwrap());
        assert_eq!(high, 20.0 * lines);
        assert!(
            width.is_none_or(|most| wide <= most.max(20.0)),
            "{wide} in {width:?}"
        );
        assert_eq!(fonts.measure(WORDS, style, width), [wide, high]);
        for scale in [2.0, 0.5, 4.0] {
            let (shaped, [across, down]) = fonts.shape(WORDS, style, scale, width).unwrap();
            let metrics = shaped.metrics();
            assert_eq!(
                (metrics.font_size, metrics.line_height),
                (16.0 * scale, 20.0 * scale)
            );
            assert!(
                (across - wide).abs() < 0.1,
                "{across}, not {wide}, at {scale}"
            );
            assert_eq!(down, high, "{width:?} at {scale}");
        }
    }
    assert!(fonts.measure(WORDS, style, Some(90.0))[1] > 20.0);
    let endless = fonts.measure(WORDS, style, Some(f32::INFINITY));
    assert_eq!(endless, fonts.measure(WORDS, style, None));
}

fn brightness(look: Look) -> f32 {
    look.fill.linear().iter().take(3).sum()
}

#[test]
fn the_felt_theme_tells_its_boxes_apart() {
    let theme = Theme::default();
    let (card, button) = (theme.card, theme.button);
    assert!(card.stitch.is_some() && card.border_width > 0.0 && card.radius > 0.0);
    assert!(brightness(button) < brightness(card));
    assert!(
        button.radius < card.radius,
        "a button's corners fit in a card's"
    );
    let (sewn, seam) = (button.stitch.unwrap(), card.stitch.unwrap());
    assert!(sewn.inset < seam.inset);
    assert!(
        sewn.colour.linear()[1] > seam.colour.linear()[1],
        "a light thread"
    );
    assert_eq!((sewn.dash, sewn.width), (seam.dash, seam.width));
    let (hot, down) = (theme.button_hot, theme.button_down);
    assert!(brightness(hot) > brightness(button) && brightness(button) > brightness(down));
    assert_eq!((hot.shadow, hot.stitch), (button.shadow, button.stitch));
    assert!(
        down.shadow.offset[1] < button.shadow.offset[1],
        "pressed in"
    );
    assert!(down.shadow.blur < button.shadow.blur);
    assert_eq!(down.shadow.colour, button.shadow.colour);
    for flat in [theme.badge, theme.tooltip] {
        assert_eq!((flat.border_width, flat.stitch), (0.0, None));
        assert!(brightness(flat) < brightness(card));
    }
    assert!(theme.badge.radius > 100.0, "a pill");
    assert_eq!(theme.badge.shadow, super::Shadow::default());
    assert!(theme.tooltip.radius < button.radius);
    assert_eq!(theme.tooltip.shadow, card.shadow);
}
