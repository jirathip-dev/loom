use crate::colour::{encoded, light};
use crate::number::{byte, float, index, nearest, signed, whole};
use crate::soft;

/// A picture of the caller's laid over a stretch of the film.
#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    size: (u32, u32),
    pixels: Vec<u8>,
    /// The middle of it, as shares of the film's width and height from the top left.
    pub at: [f32; 2],
    /// Its width as a share of the film's, at most what keeps it inside the film's sides and height.
    pub width: f32,
    /// The second of the film it begins to show.
    pub from: f64,
    /// The second it is gone.
    pub until: f64,
    /// The seconds it takes to come, and to go.
    pub fade: f32,
}

pub struct Laid {
    title: [f64; 3],
    left: i64,
    top: i64,
    wide: usize,
    film: usize,
    texels: Vec<[f32; 4]>,
}

impl Title {
    /// A picture of `size` pixels, RGBA8 in sRGB row by row from the top left, its colour not multiplied by its alpha. It lies over the middle of the whole film; `None` if `pixels` is not that many.
    #[must_use]
    pub fn new(size: (u32, u32), pixels: Vec<u8>) -> Option<Self> {
        let count = u64::from(size.0) * u64::from(size.1);
        let (texels, rest) = pixels.as_chunks::<4>();
        let all = rest.is_empty() && u64::try_from(texels.len()) == Ok(count);
        (all && count > 0).then_some(Self {
            size,
            pixels,
            at: [0.5; 2],
            width: 0.6,
            from: 0.0,
            until: f64::INFINITY,
            fade: 0.5,
        })
    }

    pub(crate) fn laid(&self, film: (u32, u32)) -> Laid {
        let [wide, high] = [self.size.0, self.size.1].map(float);
        let share = float(film.0) * self.width.clamp(0.0, 1.0) / wide;
        let share = share.min(float(film.1) / high);
        let size = (
            whole(wide * share).clamp(1, film.0),
            whole(high * share).clamp(1, film.1),
        );
        let edge = |at: f32, film: u32, size: u32| {
            let [film, size] = [film, size].map(f64::from);
            signed((f64::from(at) * film - size / 2.0).clamp(-size, film))
        };
        Laid {
            title: [self.from, self.until, f64::from(self.fade)],
            left: edge(self.at[0], film.0, size.0),
            top: edge(self.at[1], film.1, size.1),
            wide: index(size.0),
            film: index(film.0),
            texels: self.scaled(size),
        }
    }

    fn scaled(&self, size: (u32, u32)) -> Vec<[f32; 4]> {
        let whole = self.pixels.as_chunks::<4>().0;
        let across = spans(self.size.0, size.0);
        let rows: Vec<Vec<[f32; 4]>> = whole
            .chunks(index(self.size.0))
            .map(|row| {
                let row: Vec<_> = row.iter().map(|texel| weighed(*texel)).collect();
                across.iter().map(|span| mean(span, &row)).collect()
            })
            .collect();
        let down = spans(self.size.1, size.1);
        let texel = |span: &Vec<(usize, f32)>, x: usize| {
            let column = |(y, share): &(usize, f32)| {
                let texel = rows.get(*y).and_then(|row| row.get(x));
                texel.copied().unwrap_or_default().map(|part| part * share)
            };
            span.iter().map(column).fold([0.0; 4], added)
        };
        let row = |span| (0..across.len()).map(move |x| texel(span, x));
        down.iter().flat_map(row).collect()
    }
}

fn weighed([red, green, blue, alpha]: [u8; 4]) -> [f32; 4] {
    let alpha = f32::from(alpha) / 255.0;
    let [red, green, blue] = [red, green, blue].map(|part| f32::from(part) * alpha);
    [red, green, blue, alpha]
}

fn added(mut sum: [f32; 4], more: [f32; 4]) -> [f32; 4] {
    for (sum, more) in sum.iter_mut().zip(more) {
        *sum += more;
    }
    sum
}

fn mean(span: &[(usize, f32)], row: &[[f32; 4]]) -> [f32; 4] {
    let part = |(at, share): &(usize, f32)| {
        let texel = row.get(*at).copied().unwrap_or_default();
        texel.map(|part| part * share)
    };
    span.iter().map(part).fold([0.0; 4], added)
}

fn spans(from: u32, to: u32) -> Vec<Vec<(usize, f32)>> {
    let step = float(from) / float(to);
    let span = |n: u32| {
        let [start, end] = [n, n + 1].map(|n| float(n) * step);
        let first = whole(start.floor());
        let last = whole(end.ceil()).min(from).max(first + 1);
        let share = |at: u32| (end.min(float(at + 1)) - start.max(float(at))).max(0.0) / step;
        (first..last).map(|at| (index(at), share(at))).collect()
    };
    (0..to).map(span).collect()
}

impl Laid {
    fn strength(&self, secs: f64) -> f32 {
        let [from, until, fade] = self.title;
        if !(from..until).contains(&secs) {
            return 0.0;
        }
        if fade > 0.0 {
            soft(nearest((secs - from).min(until - secs) / fade))
        } else {
            1.0
        }
    }

    /// Lays the title over a picture of RGBA8 in sRGB.
    pub fn over(&self, picture: &mut [u8], secs: f64) {
        self.lie(picture.as_chunks_mut::<4>().0, secs, |under, over, left| {
            for (under, over) in under.iter_mut().zip(over).take(3) {
                *under = byte(f32::from(*under) * left + over);
            }
        });
    }

    /// Lays the title over a picture in linear light, blended in sRGB as `over` does; what it does not touch keeps every bit.
    pub fn over_light(&self, picture: &mut [[f32; 3]], secs: f64) {
        self.lie(picture, secs, |under, over, left| {
            if left < 1.0 {
                for (under, over) in under.iter_mut().zip(over) {
                    let blended = encoded(*under) * left + over / 255.0;
                    *under = light(blended.clamp(0.0, 1.0));
                }
            }
        });
    }

    fn lie<T>(&self, texels: &mut [T], secs: f64, blend: impl Fn(&mut T, [f32; 4], f32)) {
        let strength = self.strength(secs);
        if strength <= 0.0 {
            return;
        }
        for (y, row) in (self.top..).zip(self.texels.chunks(self.wide)) {
            let Some(under) = usize::try_from(y)
                .ok()
                .and_then(|y| texels.chunks_mut(self.film).nth(y))
            else {
                continue;
            };
            for (x, over) in (self.left..).zip(row) {
                let under = usize::try_from(x).ok().and_then(|x| under.get_mut(x));
                if let Some(under) = under {
                    let over = over.map(|part| part * strength);
                    let [.., alpha] = over;
                    blend(under, over, 1.0 - alpha);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
