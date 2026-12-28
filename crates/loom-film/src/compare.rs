use crate::colour::encoded;
use crate::number::{byte, index};
use crate::record::named;
use crate::{Maker, Raw, Record, RecordError};
use std::collections::BTreeMap;

const BLOCK: usize = 8;
const BRIGHTER: f32 = 8.0;
const FRAMED: u8 = 96;

/// How far a frame drawn on another GPU, driver or OS may be from the one that was kept, in steps of 255 as a screen shows them. Blocks of eight pixels a side are compared by their mean, as grain falls in another pattern there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    /// For the block that is farthest off.
    pub block: f32,
    /// For the mean of all blocks.
    pub mean: f32,
}

impl Default for Limit {
    fn default() -> Self {
        Self {
            block: 8.0,
            mean: 1.0,
        }
    }
}

/// How far apart two frames of one size are.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    /// The block that is farthest off, by how much, and the mean of all, as `Limit` counts them.
    pub worst: f32,
    pub mean: f32,
    /// The top left pixel of that block.
    pub at: (u32, u32),
    /// How many pixels do not have the same bits.
    pub pixels: u64,
    /// What differs, eight times as bright, with the blocks past the limit in red: as `Film::image` reads it.
    pub picture: Vec<u8>,
}

/// What a frame that was drawn again is beside the one that was kept: the `Same` to the last byte, `Near` if another GPU, driver or OS drew it and it is within the limit, or an `Other` one: past the limit, or not the same bytes from the same GPU, driver and OS.
#[derive(Clone, Debug, PartialEq)]
pub enum Repeat {
    Same,
    Near(Difference),
    Other(Difference),
}

fn shown(light: [f32; 3]) -> [f32; 3] {
    light.map(|light| {
        let black_as_in_pixels = light.is_nan();
        let light = if black_as_in_pixels { 0.0 } else { light };
        encoded(light.clamp(0.0, 1.0)) * 255.0
    })
}

fn furthest(parts: [f32; 3]) -> f32 {
    parts
        .into_iter()
        .fold(0.0, |most, part| most.max(part.abs()))
}

struct Block {
    sum: [f32; 3],
    many: f32,
}

impl Raw {
    /// How far `other` is from this frame; `None` if it has another size.
    #[must_use]
    pub fn apart(&self, other: &Self, limit: Limit) -> Option<Difference> {
        if self.size() != other.size() {
            return None;
        }
        let wide = index(self.size().0);
        let across = wide.div_ceil(BLOCK);
        let both = || self.light().iter().zip(other.light());
        let apart = |(one, other): (&[f32; 3], &[f32; 3])| {
            let [one, other] = [*one, *other].map(shown);
            std::array::from_fn(|n| one.get(n).zip(other.get(n)).map_or(0.0, |(a, b)| a - b))
        };
        let steps: Vec<[f32; 3]> = both().map(apart).collect();
        let mut blocks = Vec::new();
        for rows in steps.chunks(wide * BLOCK) {
            let mut row: Vec<Block> = Vec::new();
            row.resize_with(across, || Block {
                sum: [0.0; 3],
                many: 0.0,
            });
            for pixels in rows.chunks(wide) {
                for (block, pixels) in row.iter_mut().zip(pixels.chunks(BLOCK)) {
                    for pixel in pixels {
                        block.many += 1.0;
                        for (sum, part) in block.sum.iter_mut().zip(pixel) {
                            *sum += part;
                        }
                    }
                }
            }
            let mean = |block: &Block| furthest(block.sum) / block.many;
            blocks.extend(row.iter().map(mean));
        }
        let (mut worst, mut at, mut sum, mut many) = (0.0, 0, 0.0, 0.0);
        for (nth, by) in blocks.iter().enumerate() {
            if *by > worst {
                (worst, at) = (*by, nth);
            }
            sum += f64::from(*by);
            many += 1.0;
        }
        let place = |blocks: usize| u32::try_from(blocks * BLOCK).unwrap_or(u32::MAX);
        let seen = |(nth, pixel): (usize, &[f32; 3])| {
            let (x, y) = (nth % wide, nth / wide);
            let own = blocks.get(y / BLOCK * across + x / BLOCK);
            let [red, green, blue] = pixel.map(|part| byte(part.abs() * BRIGHTER));
            let past = own.is_some_and(|by| *by > limit.block);
            let red = if past { red.max(FRAMED) } else { red };
            [red, green, blue, u8::MAX]
        };
        let bits = |light: &[f32; 3]| light.map(f32::to_bits);
        let pixels = both().filter(|(a, b)| bits(a) != bits(b)).count();
        Some(Difference {
            worst,
            mean: crate::number::nearest(sum / many),
            at: (place(at % across), place(at / across)),
            pixels: u64::try_from(pixels).unwrap_or(u64::MAX),
            picture: steps.iter().enumerate().flat_map(seen).collect(),
        })
    }
}

impl Record {
    /// Holds a frame that was drawn again by `makers` to the one that was `kept` in the master, which has to be the record's own. The record has to name who did each step of `makers`, and no other step, and neither may leave a part of a maker blank.
    pub fn compare(
        &self,
        number: u32,
        (kept, again): (&Raw, &Raw),
        makers: &BTreeMap<String, Maker>,
        limit: Limit,
    ) -> Result<Repeat, RecordError> {
        let steps: Vec<&str> = makers.keys().map(String::as_str).collect();
        self.made_in(&steps)?;
        named(makers)?;
        if !self.has(number, kept)? {
            return Err(RecordError::OtherFrame(number));
        }
        if self.has(number, again)? {
            return Ok(Repeat::Same);
        }
        let Some(apart) = kept.apart(again, limit) else {
            let sizes = [kept, again].map(|raw| format!("{:?}", raw.size()));
            return Err(RecordError::Mixed("size".into(), sizes));
        };
        let near = apart.worst <= limit.block && apart.mean <= limit.mean;
        Ok(if near && !self.repeats_on(makers) {
            Repeat::Near(apart)
        } else {
            Repeat::Other(apart)
        })
    }
}
