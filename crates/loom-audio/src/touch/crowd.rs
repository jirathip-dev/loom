use std::collections::{BTreeMap, BTreeSet};

use super::cells::{Cell, cell};
use super::{Contact, Part, apart};
use crate::SoundId;

const MANY: f32 = 4.0;
const AT_ONCE_SECS: f32 = 0.15;
const FORGOTTEN_SECS: f32 = 0.7;
const SAME_REACH: f32 = 1.1;
const MURMUR_EVERY_SECS: f32 = 0.05;
const ROUNDING_SECS: f32 = 1e-4;
const SIDE_TO_REACH: f64 = 4.0;
const ROUNDING_REACH: f64 = 1.001;

#[derive(Clone, Debug)]
struct Murmur {
    sound: SoundId,
    wait: f32,
    now: Option<Part>,
    next: Option<Part>,
}

#[derive(Clone, Debug)]
struct Crowd {
    contact: Contact,
    at: [f64; 3],
    pull: [f64; 3],
    reach: f32,
    busy: f32,
    idle: f32,
    came: Vec<(SoundId, Part)>,
    murmurs: Vec<Murmur>,
    known: BTreeMap<SoundId, usize>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Crowds {
    all: Vec<Crowd>,
    reach: f32,
    cells: BTreeSet<(Contact, Cell, usize)>,
    late: Vec<(SoundId, Part)>,
}

#[derive(Debug)]
pub(super) struct Told {
    pub(super) few: Vec<(SoundId, Part)>,
    pub(super) many: Vec<(SoundId, Part)>,
}

impl Crowds {
    pub(super) fn pass(&mut self, secs: f32, reach: f32) {
        let kept = (-secs / AT_ONCE_SECS).exp();
        for crowd in &mut self.all {
            crowd.busy *= kept;
            crowd.idle += secs;
            for murmur in &mut crowd.murmurs {
                murmur.wait = (murmur.wait - secs).max(0.0);
            }
        }
        let over = self.all.extract_if(.., |crowd| crowd.over(reach));
        let murmurs = over.flat_map(|crowd| crowd.murmurs);
        self.late.extend(murmurs.filter_map(Murmur::left));
        self.reach = reach;
        let (side, crowds) = (self.side(), self.all.iter().enumerate());
        self.cells = crowds
            .map(|(n, crowd)| (crowd.contact, cell(crowd.at, side), n))
            .collect();
    }

    fn side(&self) -> f64 {
        f64::from(self.reach) * SIDE_TO_REACH
    }

    fn around(&self, contact: Contact, at: [f64; 3]) -> impl Iterator<Item = usize> {
        let side = self.side();
        let reach = f64::from(self.reach) * ROUNDING_REACH;
        let edge = |way: f64| cell(at.map(|one| one + way * reach), side);
        let ([x, y, z], [to_x, to_y, to_z]) = (edge(-1.0), edge(1.0));
        let both = |one: i64, other: i64| [Some(one), (one != other).then_some(other)];
        let (xs, ys) = (both(x, to_x), both(y, to_y));
        xs.into_iter()
            .flatten()
            .flat_map(move |x| ys.into_iter().flatten().map(move |y| (x, y)))
            .flat_map(move |(x, y)| {
                let first = (contact, [x, y, z], 0);
                self.cells
                    .range(first..=(contact, [x, y, to_z], usize::MAX))
            })
            .map(|(_, _, n)| *n)
    }

    fn first_near(&self, contact: Contact, at: [f64; 3]) -> Option<usize> {
        let reach = f64::from(self.reach);
        let near = |one: &Crowd| apart(one.at, at) <= reach * reach;
        self.around(contact, at)
            .filter(|n| self.all.get(*n).is_some_and(near))
            .min()
    }

    pub(super) fn join(&mut self, contact: Contact, at: [f64; 3], voices: Vec<(SoundId, Part)>) {
        let near = self.first_near(contact, at);
        if let Some(crowd) = near.and_then(|n| self.all.get_mut(n)) {
            for ((pull, to), from) in crowd.pull.iter_mut().zip(at).zip(crowd.at) {
                *pull += to - from;
            }
            crowd.busy += 1.0;
            crowd.idle = 0.0;
            crowd.came.extend(voices);
        } else {
            let cell = cell(at, self.side());
            self.cells.insert((contact, cell, self.all.len()));
            self.all.push(Crowd {
                contact,
                at,
                pull: [0.0; 3],
                reach: self.reach,
                busy: 1.0,
                idle: 0.0,
                came: voices,
                murmurs: Vec::new(),
                known: BTreeMap::new(),
            });
        }
    }

    pub(super) fn tell(&mut self) -> Told {
        let mut told = Told {
            few: Vec::new(),
            many: std::mem::take(&mut self.late),
        };
        for crowd in &mut self.all {
            crowd.follow();
            if crowd.busy >= MANY {
                crowd.gather();
            } else {
                told.few.append(&mut crowd.came);
            }
            told.many
                .extend(crowd.murmurs.iter_mut().filter_map(Murmur::due));
        }
        told
    }
}

impl Crowd {
    fn over(&self, reach: f32) -> bool {
        let alike = self.reach / SAME_REACH..=self.reach * SAME_REACH;
        self.idle + ROUNDING_SECS >= FORGOTTEN_SECS || !alike.contains(&reach)
    }

    fn follow(&mut self) {
        for (at, pull) in self.at.iter_mut().zip(&mut self.pull) {
            *at += std::mem::take(pull) / f64::from(self.busy.max(1.0));
        }
    }

    fn gather(&mut self) {
        for (sound, part) in self.came.drain(..) {
            let next = self.murmurs.len();
            let slot = *self.known.entry(sound).or_insert(next);
            if let Some(murmur) = self.murmurs.get_mut(slot) {
                murmur.now = Some(murmur.now.map_or(part, |now| now.join(part)));
            } else {
                self.murmurs.push(Murmur {
                    sound,
                    wait: 0.0,
                    now: Some(part),
                    next: None,
                });
            }
        }
    }
}

impl Murmur {
    fn left(self) -> Option<(SoundId, Part)> {
        Some((self.sound, self.next?))
    }

    fn due(&mut self) -> Option<(SoundId, Part)> {
        let stronger = |now: &Part| self.next.is_none_or(|next| now.power > next.power);
        if let Some(now) = self.now.take().filter(stronger) {
            self.next = Some(now);
        }
        if self.wait > ROUNDING_SECS {
            return None;
        }
        let part = self.next.take()?;
        self.wait = MURMUR_EVERY_SECS;
        Some((self.sound, part))
    }
}

#[cfg(test)]
mod tests;
