use std::cmp::Reverse;

use glyphon::cosmic_text::skrifa::{FontRef, MetadataProvider, Tag};
use glyphon::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache};

pub use glyphon::fontdb;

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

/// The fonts text is shaped with, and the cache of their rasterised glyphs. CPU only: a layout needs no GPU.
pub struct Fonts {
    pub(crate) system: FontSystem,
    pub(crate) glyphs: SwashCache,
}

impl Fonts {
    /// The caller's fonts, from their files' bytes (TrueType or OpenType); the first one's family is the default.
    #[must_use]
    pub fn new(fonts: impl IntoIterator<Item = Vec<u8>>) -> Self {
        let mut db = fontdb::Database::new();
        for font in fonts {
            db.load_font_data(font);
        }
        let first = db
            .faces()
            .next()
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone());
        if let Some(name) = first {
            db.set_sans_serif_family(name);
        }
        Self::from_db(db)
    }

    /// Fonts from a caller-built `fontdb::Database`; its sans-serif family is the default, in the weight nearest to normal.
    #[must_use]
    pub fn from_db(mut db: fontdb::Database) -> Self {
        keep_default_as_normal(&mut db);
        Self {
            system: FontSystem::new_with_locale_and_db("en-US".to_owned(), db),
            glyphs: SwashCache::new(),
        }
    }

    /// How many faces are loaded: none, and text takes no space and draws nothing.
    #[must_use]
    pub fn faces(&self) -> usize {
        self.system.db().len()
    }

    pub(crate) fn shape(
        &mut self,
        text: &str,
        style: TextStyle,
        scale: f32,
        width: Option<f32>,
    ) -> Option<(Buffer, [f32; 2])> {
        let size = style.size * scale;
        let line = style.line * scale;
        let usable = [style.size, style.line, scale, size, line]
            .iter()
            .all(|value| value.is_finite() && *value > 0.0);
        if self.faces() == 0 || !usable {
            return None;
        }
        let mut buffer = Buffer::new_empty(Metrics::new(size, line));
        let wrap = width
            .map(|w| w * scale)
            .filter(|w| w.is_finite())
            .map(|w| w.max(0.0));
        buffer.set_size(wrap, None);
        buffer.set_text(
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut self.system, false);
        let (mut wide, mut lines) = (0.0_f32, 0.0_f32);
        for run in buffer.layout_runs() {
            wide = wide.max(run.line_w);
            lines += 1.0;
        }
        Some((buffer, [wide / scale, lines * style.line]))
    }

    /// The size of `text` in `style`, in logical pixels, wrapped at `width` when given.
    #[must_use]
    pub fn measure(&mut self, text: &str, style: TextStyle, width: Option<f32>) -> [f32; 2] {
        self.measure_at(1.0, text, style, width)
    }

    pub(crate) fn measure_at(
        &mut self,
        scale: f32,
        text: &str,
        style: TextStyle,
        width: Option<f32>,
    ) -> [f32; 2] {
        self.shape(text, style, scale, width)
            .map_or([0.0, 0.0], |(_, size)| size)
    }
}

fn keep_default_as_normal(db: &mut fontdb::Database) {
    let family = db.family_name(&Family::SansSerif);
    let nearest = db
        .faces()
        .filter(|face| face.families.iter().any(|(name, _)| name == family))
        .map(|face| (from_normal(db, face), face))
        .min_by(|(a, one), (b, other)| a.total_cmp(b).then_with(|| oddity(one).cmp(&oddity(other))))
        .filter(|(away, _)| *away > 0.0)
        .map(|(_, face)| face.clone());
    if let Some(mut face) = nearest {
        db.remove_face(face.id);
        face.weight = fontdb::Weight::NORMAL;
        db.push_face_info(face);
    }
}

fn from_normal(db: &fontdb::Database, face: &fontdb::FaceInfo) -> f32 {
    let normal = f32::from(fontdb::Weight::NORMAL.0);
    let registered = (f32::from(face.weight.0) - normal).abs();
    let reached = db.with_face_data(face.id, |data, index| {
        let axis = FontRef::from_index(data, index)
            .ok()?
            .axes()
            .get_by_tag(Tag::new(b"wght"))?;
        Some(
            (axis.min_value() - normal)
                .max(normal - axis.max_value())
                .max(0.0),
        )
    });
    reached
        .flatten()
        .map_or(registered, |away| away.min(registered))
}

fn oddity(face: &fontdb::FaceInfo) -> (u16, bool, Reverse<u16>) {
    let normal = fontdb::Stretch::Normal.to_number();
    (
        face.stretch.to_number().abs_diff(normal),
        face.style != fontdb::Style::Normal,
        Reverse(face.weight.0),
    )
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
        let flat = |fill, radius, shadow| Look {
            fill,
            border_width: 0.0,
            radius,
            shadow,
            stitch: None,
            ..card
        };
        let text = |size, line, colour| TextStyle { size, line, colour };
        Self {
            card,
            button,
            button_hot: Look {
                fill: Rgba::rgb(244, 170, 130),
                ..button
            },
            button_down: Look {
                fill: Rgba::rgb(210, 125, 90),
                shadow: Shadow {
                    offset: [0.0, 1.0],
                    blur: 2.0,
                    ..card.shadow
                },
                ..button
            },
            badge: flat(Rgba::rgb(126, 170, 110), 999.0, Shadow::default()),
            tooltip: flat(Rgba::rgb(70, 50, 40).alpha(235), 8.0, card.shadow),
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

impl Default for Theme {
    fn default() -> Self {
        Self::cozy()
    }
}

#[cfg(test)]
mod tests;
