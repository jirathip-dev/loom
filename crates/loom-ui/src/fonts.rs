use crate::TextStyle;
use glyphon::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache};

pub use glyphon::fontdb;

/// The fonts text is shaped with, and the cache of their rasterised glyphs. CPU only: a layout needs no GPU.
pub struct Fonts {
    pub(crate) system: FontSystem,
    pub(crate) glyphs: SwashCache,
}

impl Fonts {
    /// The caller's fonts, from their files' bytes (TrueType or OpenType); the first is the default face.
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

    /// Fonts from a caller-built `fontdb::Database`.
    #[must_use]
    pub fn from_db(db: fontdb::Database) -> Self {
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
        if self.faces() == 0
            || !positive(style.size)
            || !positive(style.line)
            || !positive(scale)
            || !positive(size)
            || !positive(line)
        {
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
        self.shape(text, style, 1.0, width)
            .map_or([0.0, 0.0], |(_, size)| size)
    }
}

fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}
