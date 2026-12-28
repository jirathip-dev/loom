use crate::grain::{about, sides};
use crate::{Detail, Painted};
use std::num::NonZeroUsize;

const REACH: usize = 5;
const PATCH: [(usize, usize); 9] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (1, 0),
    (1, 1),
    (1, 2),
    (2, 0),
    (2, 1),
    (2, 2),
];
const ALIKE: f32 = 1.0;
const ROUNDED: f32 = 1e-4;
const FIBRE: f32 = 0.28;
const MET: [f32; 4] = [0.42, FIBRE, 0.56, 0.14];
const WAYS: usize = 16;
const LONG: isize = 7;
const LINED: f32 = 4.0;
const FAINTEST: f32 = 0.015;
const MORE: f32 = 1.5;

type Whole = [f32; 10];
type Lines = Box<[Line; WAYS]>;

struct Picture<'a> {
    size: [usize; 2],
    whole: Vec<Whole>,
    lit: Vec<Lit>,
    lines: Vec<Option<Lines>>,
    detail: &'a [Detail],
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Line {
    sides: [f32; 2],
    chance: f32,
}

impl Line {
    fn apart(&self, other: &Self) -> f32 {
        let ([a, b], [c, d]) = (self.sides, other.sides);
        let (before, after) = (a - c, b - d);
        let chance = self.chance + other.chance;
        let [own, others] = [self, other].map(|line| line.sides[0].midpoint(line.sides[1]));
        let least = (MORE * own.min(others)).max(FAINTEST);
        before * after / (LINED * chance).max(least * least)
    }
}

fn steps(way: usize, side: isize) -> impl Iterator<Item = [isize; 2]> {
    let [way, half] = [way, WAYS / 2].map(|own| isize::try_from(own).unwrap_or_default());
    (1..=LONG).map(move |step| {
        let long = side * step;
        let aside = |slope: isize| (2 * long * slope + half / 2).div_euclid(half);
        if way < half {
            [long, aside(way - half / 2)]
        } else {
            [aside(way - half - half / 2 + 1), long]
        }
    })
}

fn banded<T: Clone + Default + Send>(cells: usize, of: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); cells];
    let bands = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let long = cells.div_ceil(bands).max(1);
    let of = &of;
    std::thread::scope(|threads| {
        for (band, out) in out.chunks_mut(long).enumerate() {
            threads.spawn(move || {
                for (at, out) in (band * long..).zip(out) {
                    *out = of(at);
                }
            });
        }
    });
    out
}

#[derive(Clone, Copy, Default)]
struct Lit {
    whole: [f32; 3],
    parts: [[f32; 3]; 3],
    cover: f32,
    chances: [f32; 3],
}

impl Lit {
    fn apart(&self, other: &Self) -> [f32; 3] {
        let mut apart = [
            gap(self.whole, other.whole),
            self.parts
                .iter()
                .zip(other.parts)
                .map(|(a, b)| gap(*a, b))
                .sum(),
            gap([self.cover], [other.cover]),
        ];
        let chances = self.chances.iter().zip(other.chances);
        for (apart, (own, other)) in apart.iter_mut().zip(chances) {
            *apart = beyond(*apart, *own, other);
        }
        apart
    }
}

fn chances(light: [f32; 3], own: &Detail) -> [f32; 3] {
    let last = ROUNDED * ROUNDED;
    let size = last * gap(light, [0.0; 3]);
    let size = if size.is_finite() { size } else { 0.0 };
    let [error, parts, cover] = [own.error, own.parts, own.cover].map(|off| off * off);
    [error + size, parts + size, cover + last]
}

fn each(mut a: [f32; 3], b: [f32; 3], by: fn(f32, f32) -> f32) -> [f32; 3] {
    for (a, b) in a.iter_mut().zip(b) {
        *a = by(*a, b);
    }
    a
}

fn beyond(apart: f32, own: f32, other: f32) -> f32 {
    let chance = own + other;
    if chance > 0.0 {
        (apart - own - own.min(other)) / (ALIKE * chance)
    } else if apart > 0.0 || apart.is_nan() {
        f32::INFINITY
    } else {
        0.0
    }
}

fn gap<const N: usize>(a: [f32; N], b: [f32; N]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

pub(crate) fn weighed([r, g, b]: [f32; 3]) -> [f32; 3] {
    [0.461_1 * r, 0.845_7 * g, 0.268_7 * b]
}

pub(crate) fn split(whole: [f32; 3], front: [f32; 3], open: [f32; 3]) -> [[f32; 3]; 3] {
    let less = |a, b| each(a, b, |a, b| a - b);
    [less(less(whole, front), open), front, open].map(weighed)
}

fn unlike(a: &Detail, b: &Detail) -> f32 {
    let gaps = [
        gap(a.normal, b.normal),
        gap([a.fibre], [b.fibre]),
        gap(a.lies, b.lies),
        gap(a.colour, b.colour),
    ];
    let errors = a.errors.iter().zip(b.errors);
    let parts = gaps.iter().zip(errors).zip(MET);
    let parts = parts.map(|((gap, (a, b)), most)| {
        let chance = a * a + b * b;
        (gap - chance) / chance.max(most * most)
    });
    parts.fold(0.0, f32::max)
}

impl<'a> Picture<'a> {
    fn new(size: [usize; 2], drawn: &'a Painted) -> Self {
        let light = drawn.light.iter().zip(&drawn.front).zip(&drawn.open);
        let whole = light.map(|((&[r, g, b, cover], &[x, y, z]), &[u, v, w])| {
            [r, g, b, cover, x, y, z, u, v, w]
        });
        let whole = whole.collect();
        let lit = drawn.light.iter().zip(&drawn.front).zip(&drawn.open);
        let lit = lit.zip(&drawn.detail);
        let lit = lit.map(|(((&[r, g, b, cover], front), open), own)| Lit {
            whole: weighed([r, g, b]),
            parts: split([r, g, b], *front, *open),
            cover,
            chances: chances(weighed([r, g, b]), own),
        });
        let mut out = Self {
            size,
            whole,
            lit: lit.collect(),
            lines: Vec::new(),
            detail: &drawn.detail,
        };
        let about = |(at, own): (usize, &Lit)| Lit {
            chances: each(own.chances, out.noise(at), f32::max),
            ..*own
        };
        out.lit = out.lit.iter().enumerate().map(about).collect();
        out.lines = banded(out.lit.len(), |at| out.lines_at(at));
        out
    }

    fn fibre(&self, at: usize) -> Option<(f32, f32)> {
        let own = self.detail.get(at)?;
        let [_, off, ..] = own.errors;
        Some((own.fibre, off * off))
    }

    fn beside(&self, at: usize, (way, side): (usize, isize)) -> Option<(f32, f32)> {
        let [width, _] = self.size;
        let (own, off) = self.fibre(at)?;
        let (mut sum, mut all, mut many) = (0.0, 0.0, 0.0);
        for [aside, down] in steps(way, side) {
            let x = (at % width).checked_add_signed(aside);
            let y = (at / width).checked_add_signed(down);
            let cell = x.filter(|x| *x < width).zip(y);
            let Some((fibre, chance)) = cell.and_then(|(x, y)| self.fibre(y * width + x)) else {
                continue;
            };
            if (own - fibre) * (own - fibre) - off - chance < FIBRE * FIBRE {
                sum += fibre;
                all += chance;
                many += 1.0;
            }
        }
        (many > 0.0).then(|| (sum / many, all / (many * many)))
    }

    fn plain(&self, at: usize) -> Line {
        let (own, chance) = self.fibre(at).unwrap_or_default();
        Line {
            sides: [own; 2],
            chance,
        }
    }

    fn lines_at(&self, at: usize) -> Option<Lines> {
        let plain = self.plain(at);
        let lines = std::array::from_fn(|way| {
            let [before, after] = [-1, 1].map(|side| self.beside(at, (way, side)));
            let ends = before.or(after).zip(after.or(before));
            ends.map_or(plain, |((before, one), (after, other))| Line {
                sides: [before, after],
                chance: 0.25 * (one + other),
            })
        });
        let same = plain.chance <= 0.0 && lines.iter().all(|line| *line == plain);
        (!same).then(|| Box::new(lines))
    }

    fn lined(&self, a: usize, b: usize) -> f32 {
        let lines = |at: usize| self.lines.get(at).and_then(Option::as_deref);
        match [a, b].map(lines) {
            [None, None] => self.plain(a).apart(&self.plain(b)),
            own => {
                let [a, b] = [(a, own[0]), (b, own[1])]
                    .map(|(at, own)| own.copied().unwrap_or_else(|| [self.plain(at); WAYS]));
                let apart = a.iter().zip(&b).map(|(a, b)| a.apart(b));
                apart.fold(0.0, f32::max)
            }
        }
    }

    fn noise(&self, at: usize) -> [f32; 3] {
        let [width, height] = self.size;
        let (mut sums, mut many) = ([0.0; 3], 0.0);
        for y in about(at / width, height, 1) {
            for x in about(at % width, width, 1) {
                let own = self.lit.get(y * width + x).copied().unwrap_or_default();
                sums = each(sums, own.chances, |sum, chance| sum + chance);
                many += 1.0;
            }
        }
        sums.map(|sum| sum / many)
    }

    fn parted(&self, [ax, ay]: [usize; 2], [bx, by]: [usize; 2]) -> [f32; 3] {
        let (mut sums, mut many) = ([0.0; 3], 0.0);
        for (down, aside) in PATCH {
            let one = |x: usize, y: usize| {
                let (x, y) = ((x + aside).checked_sub(1)?, (y + down).checked_sub(1)?);
                let at = y * self.size[0] + x;
                self.lit.get(at).filter(|_| x < self.size[0])
            };
            if let (Some(a), Some(b)) = (one(ax, ay), one(bx, by)) {
                sums = each(sums, a.apart(b), |sum, apart| sum + apart);
                many += 1.0;
            }
        }
        sums.map(|sum| sum / many)
    }

    fn cleaned(&self, at: usize) -> Whole {
        let [width, height] = self.size;
        let (x, y) = (at % width, at / width);
        let own = self.whole.get(at).copied().unwrap_or_default();
        let Some(met) = self.detail.get(at) else {
            return own;
        };
        let (mut sum, mut all) = (own, 1.0);
        for v in about(y, height, REACH) {
            let row = v * width;
            for u in about(x, width, REACH) {
                let (Some(detail), Some(light)) =
                    (self.detail.get(row + u), self.whole.get(row + u))
                else {
                    continue;
                };
                if [u, v] == [x, y] {
                    continue;
                }
                let mut met = unlike(met, detail);
                if met < 1.0 {
                    met = met.max(self.lined(at, row + u));
                }
                if met < 1.0 {
                    let lit = self.parted([x, y], [u, v]);
                    if lit.iter().all(|own| *own < 1.0) {
                        let share = 1.0 - lit.into_iter().fold(met, f32::max);
                        all += share * share;
                        for (sum, light) in sum.iter_mut().zip(light) {
                            *sum += share * share * light;
                        }
                    }
                }
            }
        }
        sum.map(|sum| sum / all)
    }
}

impl Painted {
    /// The frame without its grain. Each pixel is mixed with those about it that chance alone parts it from, by its light and by what the eye met there, so a stray fibre stays. It looks at no other frame, and gives the same on any number of threads. A frame without `detail` stays as it is.
    #[must_use]
    pub fn cleaned(mut self) -> Self {
        let cells = self.light.len();
        let whole = [self.front.len(), self.open.len(), self.detail.len()] == [cells; 3];
        let Some(size) = sides(self.size)
            .ok()
            .filter(|[x, y]| whole && x * y == cells && cells > 0)
        else {
            return self;
        };
        let picture = Picture::new(size, &self);
        let out = banded(cells, |at| picture.cleaned(at));
        self.light = out
            .iter()
            .map(|&[r, g, b, cover, ..]| [r, g, b, cover])
            .collect();
        self.front = out
            .iter()
            .map(|&[_, _, _, _, r, g, b, ..]| [r, g, b])
            .collect();
        self.open = out.iter().map(|&[.., r, g, b]| [r, g, b]).collect();
        self.detail = Vec::new();
        self
    }
}

#[cfg(test)]
mod tests;
