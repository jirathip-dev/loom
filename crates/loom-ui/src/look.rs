/// A colour in sRGB, 0 to 255 a channel, its alpha straight (not premultiplied).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const CLEAR: Self = Self([0; 4]);

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }

    #[must_use]
    pub const fn alpha(self, a: u8) -> Self {
        let [r, g, b, _] = self.0;
        Self([r, g, b, a])
    }

    /// The colour in linear light, premultiplied by its alpha: what the quad shader blends.
    #[must_use]
    pub fn linear(self) -> [f32; 4] {
        let [r, g, b, a] = self.0.map(|c| f32::from(c) / 255.0);
        let decode = |c: f32| {
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        [decode(r) * a, decode(g) * a, decode(b) * a, a]
    }

    pub(crate) fn premultiplied_srgb(self) -> [u8; 4] {
        let [r, g, b, _] = self.linear();
        [srgb_byte(r), srgb_byte(g), srgb_byte(b), self.0[3]]
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 0 to 255 first, so the cast only drops the fraction"
)]
pub(crate) fn srgb_byte(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

/// A soft shadow under a box, `offset` and `blur` in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Shadow {
    pub offset: [f32; 2],
    pub blur: f32,
    pub colour: Rgba,
}

/// A dashed seam `inset` pixels inside a box's edge, as sewn on felt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stitch {
    pub inset: f32,
    pub dash: f32,
    pub width: f32,
    pub colour: Rgba,
}

/// A nine-slice of the skin: `uv` its region, `margin` a corner in uv, `inset` a corner on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    pub uv: [f32; 4],
    pub margin: [f32; 2],
    pub inset: f32,
}

/// How a box is drawn: one SDF rounded quad with a fill, border, shadow, seam and skin.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Look {
    pub fill: Rgba,
    pub border: Rgba,
    pub border_width: f32,
    pub radius: f32,
    pub shadow: Shadow,
    pub stitch: Option<Stitch>,
    pub skin: Option<Slice>,
}

/// How text is set: its size and line height in logical pixels, its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line: f32,
    pub colour: Rgba,
}

/// The looks the widgets of a `Ui` take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub card: Look,
    pub button: Look,
    pub button_hot: Look,
    pub button_down: Look,
    pub badge: Look,
    pub tooltip: Look,
    pub text: TextStyle,
    pub badge_text: TextStyle,
    pub tooltip_text: TextStyle,
}

impl Theme {
    /// A warm felt theme: cream cards with a brown seam, soft shadows and round, plush buttons.
    #[must_use]
    pub fn cozy() -> Self {
        let card = felt();
        let (button, button_hot, button_down) = plush(card);
        let text = |size: f32, line: f32, colour: Rgba| TextStyle { size, line, colour };
        Self {
            card,
            button,
            button_hot,
            button_down,
            badge: Look {
                fill: Rgba::rgb(126, 170, 110),
                border_width: 0.0,
                radius: 999.0,
                stitch: None,
                shadow: Shadow::default(),
                ..card
            },
            tooltip: Look {
                fill: Rgba::rgb(70, 50, 40).alpha(235),
                border_width: 0.0,
                radius: 8.0,
                stitch: None,
                ..card
            },
            text: text(18.0, 24.0, Rgba::rgb(70, 46, 30)),
            badge_text: text(13.0, 16.0, Rgba::rgb(255, 255, 255)),
            tooltip_text: text(15.0, 20.0, card.fill),
        }
    }
}

fn felt() -> Look {
    let brown = Rgba::rgb(110, 72, 48);
    Look {
        fill: Rgba::rgb(250, 238, 214),
        border: brown,
        border_width: 2.0,
        radius: 14.0,
        shadow: Shadow {
            offset: [0.0, 3.0],
            blur: 6.0,
            colour: Rgba::rgb(60, 36, 20).alpha(90),
        },
        stitch: Some(Stitch {
            inset: 5.0,
            dash: 4.0,
            width: 1.5,
            colour: brown.alpha(150),
        }),
        skin: None,
    }
}

fn plush(card: Look) -> (Look, Look, Look) {
    let button = Look {
        fill: Rgba::rgb(236, 150, 110),
        radius: 12.0,
        stitch: card.stitch.map(|stitch| Stitch {
            inset: 4.0,
            colour: Rgba::rgb(255, 240, 225).alpha(170),
            ..stitch
        }),
        ..card
    };
    let hot = Look {
        fill: Rgba::rgb(244, 170, 130),
        ..button
    };
    let down = Look {
        fill: Rgba::rgb(210, 125, 90),
        shadow: Shadow {
            offset: [0.0, 1.0],
            blur: 2.0,
            ..card.shadow
        },
        ..button
    };
    (button, hot, down)
}

impl Default for Theme {
    fn default() -> Self {
        Self::cozy()
    }
}
