#[cfg(kani)]
mod proofs;

use std::collections::{BTreeMap, VecDeque};

const SLACK: f64 = 1.0 / 1024.0;

/// One line of a [`List`]. Its `key` tells it from the others however the list changes, and `gone` is how it looks once there is no more of it.
pub trait Row: Sized {
    type Key: Ord;
    fn key(&self) -> Self::Key;
    #[must_use]
    fn gone(self) -> Self;
}

/// Rows of which only a few show at once, one of them chosen by keys, a wheel or a click.
#[derive(Clone, Debug)]
pub struct List<R> {
    rows: Vec<R>,
    shown: usize,
    row: usize,
    first: usize,
    spun: f64,
}

fn settled<R: Row>(kept: Vec<R>, fresh: Vec<R>) -> Vec<R> {
    let mut places: BTreeMap<R::Key, VecDeque<usize>> = BTreeMap::new();
    for (at, row) in fresh.iter().enumerate() {
        places.entry(row.key()).or_default().push_back(at);
    }
    let mut fresh: Vec<_> = fresh.into_iter().map(Some).collect();
    let old = kept.into_iter().map(|row| {
        let at = places.get_mut(&row.key()).and_then(VecDeque::pop_front);
        let same = at.and_then(|at| fresh.get_mut(at)?.take());
        same.unwrap_or_else(|| row.gone())
    });
    let mut all: Vec<_> = old.collect();
    all.extend(fresh.into_iter().flatten());
    all
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the value is whole, and one past the ends of `isize` stops at them"
)]
const fn lines_of(whole: f64) -> isize {
    whole as isize
}

impl<R> List<R> {
    /// An empty list that shows `shown` rows at once, at least one.
    #[must_use]
    pub const fn new(shown: usize) -> Self {
        Self {
            rows: Vec::new(),
            shown: if shown == 0 { 1 } else { shown },
            row: 0,
            first: 0,
            spun: 0.0,
        }
    }

    /// Takes new rows in place of the old.
    pub fn replace(&mut self, fresh: Vec<R>) {
        self.rows = fresh;
        self.row = self.row.min(self.last());
        self.first = self.first.min(self.last_first());
    }

    /// Takes new rows, but moves none that is there already: what is gone stays as [`Row::gone`], and what is new comes last.
    pub fn settle(&mut self, fresh: Vec<R>)
    where
        R: Row,
    {
        let kept = std::mem::take(&mut self.rows);
        self.replace(settled(kept, fresh));
    }

    const fn last(&self) -> usize {
        self.rows.len().saturating_sub(1)
    }

    const fn last_first(&self) -> usize {
        self.rows.len().saturating_sub(self.shown)
    }

    /// Chooses the row `by` lines further down, and scrolls to it.
    pub fn step(&mut self, by: isize) {
        self.show(self.row.saturating_add_signed(by));
    }

    fn show(&mut self, row: usize) {
        self.row = row.min(self.last());
        let top = (self.row + 1).saturating_sub(self.shown);
        self.first = self.first.clamp(top, self.row);
    }

    /// Scrolls down by `lines`, or up when it is less than nothing. Parts of a line add up, and the choice stays in sight.
    pub fn scroll(&mut self, lines: f32) {
        if lines.is_finite() {
            self.spun += f64::from(lines);
        }
        let whole = (self.spun + SLACK.copysign(self.spun)).trunc();
        self.spun -= whole;
        let next = self.first.saturating_add_signed(lines_of(whole));
        self.first = next.min(self.last_first());
        self.row = self.row.clamp(self.first, self.first + self.shown - 1);
        self.row = self.row.min(self.last());
    }

    /// Chooses `row` and scrolls to it, or keeps the choice for `None`, and gives what is chosen.
    pub fn choose(&mut self, row: Option<usize>) -> Option<&R> {
        self.show(row.unwrap_or(self.row));
        self.rows.get(self.row)
    }

    /// Every row, in sight or not.
    #[must_use]
    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    /// The rows in sight from the top, each with its place in the whole list.
    pub fn in_sight(&self) -> impl Iterator<Item = (usize, &R)> {
        let rows = self.rows.iter().enumerate();
        rows.skip(self.first).take(self.shown)
    }

    /// The place of the first row in sight.
    #[must_use]
    pub const fn first(&self) -> usize {
        self.first
    }

    /// The place of the chosen row.
    #[must_use]
    pub const fn row(&self) -> usize {
        self.row
    }
}

#[cfg(test)]
mod tests;
