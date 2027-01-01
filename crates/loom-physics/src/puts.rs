use crate::{PieceId, SoftId, Thing, World};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The number of what has none yet: it is new or was put elsewhere.
pub const NONE: u32 = u32::MAX;
/// What a world gives is no less than this. Things were once saved with their own count of how often each was put, from 0: no such count gets as far.
pub const COUNTS: u32 = 1 << 31;

/// Where things were, in the order of their names, and the number each had there: those that were new or put as the last step began, or where they were put since that; or those handed out since then to be changed. What stands elsewhere than where it was handed out, or has another number, was put there, however that came about, and has no way behind it: a copy from earlier, from another world or from a save may have the very number of what stood there.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Places {
    pub pieces: Vec<(PieceId, u32, Vec3, Quat)>,
    pub softs: Vec<(SoftId, u32, Vec<Vec3>)>,
}

#[derive(PartialEq)]
enum Stand<'a> {
    Hard(Vec3, Quat),
    Soft(&'a [Vec3]),
}

/// Has `own`, if there is any, where a search among `all` found its name or the place for that.
pub fn put<T>(all: &mut Vec<T>, at: Result<usize, usize>, own: Option<T>) {
    match (at, own) {
        (Ok(at), Some(own)) => {
            if let Some(was) = all.get_mut(at) {
                *was = own;
            }
        }
        (Err(at), Some(own)) => all.insert(at, own),
        (_, None) => {}
    }
}

impl Places {
    fn find(&self, on: Thing) -> Option<(u32, Stand<'_>)> {
        match on {
            Thing::Piece(id) => {
                let at = self.pieces.binary_search_by_key(&id, |own| own.0).ok()?;
                let (_, puts, at, turn) = self.pieces.get(at)?;
                Some((*puts, Stand::Hard(*at, *turn)))
            }
            Thing::Soft(id) => {
                let at = self.softs.binary_search_by_key(&id, |own| own.0).ok()?;
                let (_, puts, at) = self.softs.get(at)?;
                Some((*puts, Stand::Soft(at)))
            }
        }
    }

    fn note(&mut self, on: Thing, world: &World) {
        match on {
            Thing::Piece(id) => {
                let own = world.piece(id);
                let own = own.map(|own| (id, own.puts, own.at, own.turn));
                let at = self.pieces.binary_search_by_key(&id, |own| own.0);
                put(&mut self.pieces, at, own);
            }
            Thing::Soft(id) => {
                let own = world.soft(id);
                let own = own.map(|own| (id, own.puts, own.at.clone()));
                let at = self.softs.binary_search_by_key(&id, |own| own.0);
                put(&mut self.softs, at, own);
            }
        }
    }
}

impl World {
    pub(crate) fn lend(&mut self, on: Thing) {
        if self.lent.find(on).is_none() {
            let mut lent = std::mem::take(&mut self.lent);
            lent.note(on, self);
            self.lent = lent;
        }
    }

    fn find(&self, on: Thing) -> Option<(u32, Stand<'_>)> {
        Some(match on {
            Thing::Piece(id) => {
                let own = self.piece(id)?;
                (own.puts, Stand::Hard(own.at, own.turn))
            }
            Thing::Soft(id) => {
                let own = self.soft(id)?;
                (own.puts, Stand::Soft(&own.at))
            }
        })
    }

    fn is_new(&self, on: Thing) -> bool {
        let lent = self.lent.find(on);
        let own = self.find(on);
        own.is_some_and(|own| own.0 == NONE || lent.is_some_and(|was| was != own))
    }

    pub(crate) fn noted(&self, those: &BTreeSet<Thing>) -> Places {
        let mut all = Places::default();
        for on in those {
            all.note(*on, self);
        }
        for own in &mut all.pieces {
            if self.is_new(own.0.into()) {
                own.1 = NONE;
            }
        }
        for own in &mut all.softs {
            if self.is_new(own.0.into()) {
                own.1 = NONE;
            }
        }
        all
    }

    pub(crate) fn stays(&self, on: Thing, last: &Places) -> bool {
        let new = self.is_new(on);
        match (last.find(on), self.find(on)) {
            (Some((NONE, was)), Some((_, now))) => {
                let came = self.came.find(on).map(|own| own.1);
                let put = if new { Some(now) } else { came };
                put.is_none_or(|put| put == was)
            }
            (Some((was, _)), Some((now, _))) => !new && was == now,
            (None, _) => !new && self.came.find(on).is_none(),
            (_, None) => false,
        }
    }

    pub(crate) fn unnumbered(&self) -> BTreeSet<Thing> {
        let hard = self.pieces().map(|own| Thing::from(own.0));
        let all = hard.chain(self.softs().map(|own| own.0.into()));
        all.filter(|on| self.is_new(*on)).collect()
    }

    pub(crate) fn number(&mut self, those: &BTreeSet<Thing>) {
        let mut came = std::mem::take(&mut self.came);
        for on in those {
            self.puts = self.puts.wrapping_add(1).max(COUNTS);
            let last = self.puts;
            match on {
                Thing::Piece(id) => {
                    self.leaves(*id);
                    self.lent.pieces.retain(|own| own.0 != *id);
                    if let Some(own) = self.own(*id) {
                        (own.puts, own.put) = (last, true);
                        own.turned = Vec3::ZERO;
                        own.wake();
                        own.let_go();
                    }
                }
                Thing::Soft(id) => {
                    if let Some(own) = self.own_soft(*id) {
                        (own.puts, own.put) = (last, true);
                        own.wake();
                        own.unladen();
                        own.leaves_kin();
                    }
                }
            }
            came.note(*on, self);
        }
        self.came = came;
    }

    pub(crate) fn number_new(&mut self, on: Thing) {
        if self.is_new(on) {
            self.number(&BTreeSet::from([on]));
        }
    }

    pub(crate) fn number_all(&mut self) {
        let new = self.unnumbered();
        self.number(&new);
        self.lent = Places::default();
    }
}
