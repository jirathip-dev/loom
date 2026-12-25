use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZero;
use std::ops::RangeInclusive;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use glam::{Vec2, Vec3};

/// One square tile of a grid at one level of detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tile<L> {
    pub x: i16,
    pub z: i16,
    pub lod: L,
}

/// Where tiles are kept: the grid's tile size and extent, and the level each distance band from the eye gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Bands<L> {
    pub tile: f32,
    pub tiles: (i16, i16),
    pub bands: Vec<(f32, L)>,
}

type Build<L, B> = Arc<dyn Fn(Tile<L>) -> B + Send + Sync>;

/// Tiles around the eye, built on worker threads off the frame and dropped once out of reach.
pub struct Streamer<L, B, T> {
    origin: (i16, i16),
    bands: Bands<L>,
    coarsest: Option<L>,
    jobs: Sender<Tile<L>>,
    done: Receiver<(Tile<L>, B)>,
    cells: BTreeMap<(i16, i16), L>,
    pending: BTreeSet<Tile<L>>,
    ready: BTreeMap<Tile<L>, T>,
    here: Option<Build<L, B>>,
}

impl<L, B, T> Streamer<L, B, T>
where
    L: Copy + Ord + Send + 'static,
    B: Send + 'static,
{
    /// A streamer that builds each tile with `build` on its own worker threads, or where there are none, as on a page, one an `update` on the caller's.
    pub fn new(bands: Bands<L>, build: impl Fn(Tile<L>) -> B + Send + Sync + 'static) -> Self {
        Self::new_with_origin((0, 0), bands, build)
    }

    /// A streamer whose tile grid begins at signed cell coordinates `origin`.
    pub fn new_with_origin(
        origin: (i16, i16),
        bands: Bands<L>,
        build: impl Fn(Tile<L>) -> B + Send + Sync + 'static,
    ) -> Self {
        let workers = thread::available_parallelism().map_or(1, NonZero::get);
        Self::with_workers(workers.saturating_sub(1).max(1), origin, bands, build)
    }

    fn with_workers(
        workers: usize,
        origin: (i16, i16),
        mut bands: Bands<L>,
        build: impl Fn(Tile<L>) -> B + Send + Sync + 'static,
    ) -> Self {
        bands.bands.sort_by(|a, b| a.0.total_cmp(&b.0));
        let coarsest = bands.bands.last().map(|band| band.1);
        let (jobs, queue) = channel::<Tile<L>>();
        let (made, done) = channel();
        let queue = Arc::new(Mutex::new(queue));
        let build: Build<L, B> = Arc::new(build);
        let spawned = (0..workers).filter(|_| {
            let (queue, made, build) = (Arc::clone(&queue), made.clone(), Arc::clone(&build));
            let worker = thread::Builder::new().spawn(move || {
                while let Some(tile) = queue.lock().ok().and_then(|jobs| jobs.recv().ok()) {
                    if made.send((tile, build(tile))).is_err() {
                        return;
                    }
                }
            });
            worker.is_ok()
        });
        let here = (spawned.count() == 0).then_some(build);
        Self {
            origin,
            bands,
            coarsest,
            jobs,
            done,
            cells: BTreeMap::new(),
            pending: BTreeSet::new(),
            ready: BTreeMap::new(),
            here,
        }
    }

    /// Takes the tiles built since the last call, drops those out of reach and asks for new ones; never waits for a worker.
    pub fn update(&mut self, eye: Vec3, mut made: impl FnMut(B) -> T, mut gone: impl FnMut(T)) {
        while let Ok(built) = self.done.try_recv() {
            self.take(built, &mut made);
        }
        let near = near(self.origin, &self.bands, Vec2::new(eye.x, eye.z));
        self.cells = near
            .iter()
            .map(|(_, tile)| ((tile.x, tile.z), tile.lod))
            .collect();
        let (cells, coarsest) = (&self.cells, self.coarsest);
        let far = |tile: &Tile<L>, _: &mut T| !wanted(cells, coarsest, *tile);
        self.ready
            .extract_if(.., far)
            .for_each(|(_, value)| gone(value));
        if self.here.is_some() {
            self.pending.clear();
        }
        let asks = self.asks(near);
        let first = asks.first().copied();
        for tile in asks {
            if self.here.is_some() || self.jobs.send(tile).is_ok() {
                self.pending.insert(tile);
            }
        }
        if let (Some(build), Some(tile)) = (&self.here, first) {
            let built = build(tile);
            self.take((tile, built), &mut made);
        }
    }

    fn asks(&self, near: Vec<(f32, Tile<L>)>) -> Vec<Tile<L>> {
        let mut asks: Vec<(bool, f32, Tile<L>)> = Vec::new();
        for (distance, tile) in near {
            for lod in [self.coarsest, Some(tile.lod)].into_iter().flatten() {
                let ask = Tile { lod, ..tile };
                if !self.ready.contains_key(&ask) && !self.pending.contains(&ask) {
                    asks.push((Some(lod) != self.coarsest, distance, ask));
                }
            }
        }
        asks.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        asks.dedup_by_key(|ask| ask.2);
        asks.into_iter().map(|(_, _, tile)| tile).collect()
    }

    /// Waits for every tile asked for so far, as a loading screen does before its first frame.
    pub fn settle(&mut self, mut made: impl FnMut(B) -> T) {
        while !self.pending.is_empty() {
            let built = match (&self.here, self.pending.first()) {
                (Some(build), Some(&tile)) => (tile, build(tile)),
                _ => match self.done.recv() {
                    Ok(built) => built,
                    Err(_) => return,
                },
            };
            self.take(built, &mut made);
        }
    }

    /// The tile to draw in each cell in reach: its own level once built, else the coarsest level.
    pub fn drawn(&self) -> impl Iterator<Item = (Tile<L>, &T)> {
        self.cells.iter().filter_map(|(&(x, z), &lod)| {
            [Some(lod), self.coarsest]
                .into_iter()
                .flatten()
                .map(|lod| Tile { x, z, lod })
                .find_map(|tile| self.ready.get(&tile).map(|value| (tile, value)))
        })
    }

    /// How many tiles are asked for and not yet taken.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    fn take(&mut self, (tile, built): (Tile<L>, B), made: &mut impl FnMut(B) -> T) {
        self.pending.remove(&tile);
        if wanted(&self.cells, self.coarsest, tile) {
            self.ready.insert(tile, made(built));
        }
    }
}

fn wanted<L: Copy + PartialEq>(
    cells: &BTreeMap<(i16, i16), L>,
    coarsest: Option<L>,
    tile: Tile<L>,
) -> bool {
    cells
        .get(&(tile.x, tile.z))
        .is_some_and(|lod| tile.lod == *lod || Some(tile.lod) == coarsest)
}

pub(crate) fn near<L: Copy>(
    origin: (i16, i16),
    bands: &Bands<L>,
    eye: Vec2,
) -> Vec<(f32, Tile<L>)> {
    let Some((xs, zs)) = cells(origin, bands, eye) else {
        return Vec::new();
    };
    let size = bands.tile;
    let mut near = Vec::new();
    for z in zs {
        for x in xs.clone() {
            let (Ok(x), Ok(z)) = (i16::try_from(x), i16::try_from(z)) else {
                continue;
            };
            let centre = (Vec2::new(f32::from(x), f32::from(z)) + 0.5) * size;
            let distance = centre.distance(eye);
            if let Some(&(_, lod)) = bands.bands.iter().find(|band| distance <= band.0) {
                near.push((distance, Tile { x, z, lod }));
            }
        }
    }
    near
}

pub(crate) fn cells<L>(
    origin: (i16, i16),
    bands: &Bands<L>,
    eye: Vec2,
) -> Option<(RangeInclusive<i32>, RangeInclusive<i32>)> {
    let reach = bands.bands.last().map(|band| band.0)?;
    let size = bands.tile;
    if !size.is_finite() || size <= 0.0 || !reach.is_finite() || reach < 0.0 {
        return None;
    }
    let along = |at: f32, first: i16, count: i16| {
        let first = i32::from(first);
        let last = first + i32::from(count) - 1;
        cell((at - reach) / size).max(first)..=cell((at + reach) / size).min(last)
    };
    Some((
        along(eye.x, origin.0, bands.tiles.0),
        along(eye.y, origin.1, bands.tiles.1),
    ))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a float to int cast saturates; the result is clamped to the grid after"
)]
fn cell(at: f32) -> i32 {
    at.floor() as i32
}

#[cfg(test)]
mod tests;
