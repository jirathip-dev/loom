use super::{Detail, Painted, both, three};
use crate::PaintError;
use crate::clean::{split, weighed};
use crate::grain::{Sums, Tally, left, tally};
use crate::take::Frame;
use crate::words::{count, four, real};

pub(super) type Rows = [[f32; 4]; 6];

#[derive(Clone, Copy, Default)]
pub(super) struct Taken {
    pub rows: Rows,
    pub samples: u32,
}

#[derive(Clone, Copy)]
struct Half {
    taken: Taken,
    judge: Tally,
    still: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Pixel {
    halves: [Half; 2],
    pub samples: u32,
}

impl Default for Pixel {
    fn default() -> Self {
        let half = Half {
            taken: Taken::default(),
            judge: Tally::default(),
            still: true,
        };
        Self {
            halves: [half; 2],
            samples: 0,
        }
    }
}

impl Taken {
    fn tally(&self) -> Tally {
        let [light, open, front, .., squares] = self.rows;
        let sums = Sums {
            light: three(light),
            front: three(front),
            open: three(open),
            cover: light[3],
            colours: squares[0],
            parts: open[3],
        };
        tally(&sums, self.samples)
    }
}

impl Pixel {
    pub(super) fn still(&self) -> bool {
        self.halves.iter().any(|half| half.still)
    }

    pub(super) fn took(&mut self, drawn: &[Taken]) {
        if self.still() {
            self.samples = drawn.iter().map(|own| own.samples).sum();
        }
        let others = drawn.iter().rev();
        for ((half, own), other) in self.halves.iter_mut().zip(drawn).zip(others) {
            if half.still {
                half.taken = *own;
                half.judge = other.tally();
                half.judge.spread *= f64::from(other.samples) / f64::from(self.samples);
            }
        }
    }

    fn drawn(&self) -> impl Iterator<Item = &Taken> {
        let taken = self.halves.iter().map(|half| &half.taken);
        taken.filter(|own| own.samples > 0)
    }

    pub(super) fn tally(&self) -> Tally {
        let share = 1.0 / self.drawn().map(|_| 1.0).sum::<f64>();
        let halves = self.drawn().map(Taken::tally);
        halves.fold(Tally::default(), |all, own| Tally {
            grey: all.grey + share * own.grey,
            spread: all.spread + share * share * own.spread,
        })
    }

    pub(super) fn developed(&self, out: &mut Painted) {
        let share = 1.0 / self.drawn().map(|_| 1.0).sum::<f32>();
        let (mut means, mut error, mut many) = (Rows::default(), 0.0, 0);
        for own in self.drawn() {
            let samples = real(own.samples);
            for (mean, sum) in means
                .as_flattened_mut()
                .iter_mut()
                .zip(own.rows.as_flattened())
            {
                *mean += share * (sum / samples);
            }
            error += share * share / samples;
            many += own.samples;
        }
        let error = error * real(many) / real(many.max(2) - 1);
        let [light, open, front, faces, colour, squares] = means;
        let whole = both(light, open);
        out.light.push(four(whole, light[3]));
        out.front.push(three(front));
        out.open.push(three(open));
        let off = |square: f32, mean: &[f32]| {
            let spread = square - mean.iter().map(|own| own * own).sum::<f32>();
            (spread.max(0.0) * error).sqrt()
        };
        let (normal, fibre, lies) = (three(faces), faces[3], [front[3], colour[3]]);
        let colour = three(colour);
        out.detail.push(Detail {
            error: off(squares[0], &weighed(whole)),
            parts: off(
                open[3],
                split(whole, three(front), three(open)).as_flattened(),
            ),
            cover: off(light[3], &[light[3]]),
            errors: [
                off(squares[1], &normal),
                off(fibre, &[fibre]),
                off(squares[2], &lies),
                off(squares[3], &colour),
            ],
            normal,
            fibre,
            lies,
            colour,
        });
    }
}

fn too_grainy(ask: &Frame, left: f64) -> bool {
    ask.grain > 0.0 && left > f64::from(ask.grain)
}

pub(super) fn go_on(ask: &Frame, pixels: &mut [Pixel]) -> Result<bool, PaintError> {
    for which in 0..2 {
        let seen = pixels.iter().filter_map(|own| own.halves.get(which));
        let seen: Vec<Tally> = seen.map(|half| half.judge).collect();
        let left = left(ask.size, &seen)?;
        let halves = pixels
            .iter_mut()
            .filter_map(|own| own.halves.get_mut(which));
        for (half, left) in halves.zip(left) {
            half.still &= too_grainy(ask, left);
        }
    }
    Ok(pixels.iter().any(Pixel::still))
}

pub(super) fn over(ask: &Frame, pixels: &[Pixel]) -> Result<u32, PaintError> {
    let seen: Vec<Tally> = pixels.iter().map(Pixel::tally).collect();
    let left = left(ask.size, &seen)?;
    let out = pixels.iter().zip(left);
    let out = out.filter(|(own, left)| own.samples == ask.samples && too_grainy(ask, *left));
    count(out.count())
}

#[cfg(test)]
mod tests;
