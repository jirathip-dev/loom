use super::motion::Motion;
use super::one::{Bed, One};
use super::shell::Shell;
use crate::soft::Mould;
use crate::{Kind, Piece, PieceId, Soft, SoftId, Thing, World};
use glam::{DVec3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Kept {
    mould: Mould,
    goes: [Vec<Vec3>; 2],
    shells: Vec<Shell>,
}

/// Where each thing that may move was at the end of the last step, and how often it had been put elsewhere by then.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Before {
    pieces: Vec<(PieceId, u32, Vec3, Quat)>,
    softs: Vec<(SoftId, u32, Vec<Vec3>)>,
    #[serde(skip)]
    kept: BTreeMap<SoftId, Kept>,
}

fn places(soft: &Soft, was: Option<&Vec<Vec3>>, dt: f32) -> Vec<Vec3> {
    let was = was.filter(|was| was.len() == soft.at.len());
    was.cloned().unwrap_or_else(|| {
        let back = if soft.asleep() { 0.0 } else { dt };
        let each = soft.at.iter().zip(&soft.speeds);
        each.map(|(at, speed)| *at - *speed * back).collect()
    })
}

fn put<T>(all: &mut Vec<T>, at: Result<usize, usize>, own: Option<T>) {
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

impl Before {
    /// How a piece went in the last `dt` seconds, if it did. One that was not seen before, or was put where it is, is taken to have gone as fast as it goes now.
    pub fn motion(&self, id: PieceId, piece: &Piece, dt: f32) -> Option<Motion> {
        if piece.kind == Kind::Fixed {
            return None;
        }
        let known = self.pieces.binary_search_by_key(&id, |own| own.0).ok();
        let known = known.and_then(|at| self.pieces.get(at));
        let known = known.filter(|(_, puts, ..)| *puts == piece.puts);
        let back = if piece.asleep() { 0.0 } else { dt };
        let turn = Quat::from_scaled_axis(piece.spin * -back) * piece.turn;
        let guess = (piece.at - piece.velocity * back, turn);
        let was = known.map_or(guess, |(_, _, at, turn)| (*at, *turn));
        Motion::new(was, (piece.at, piece.turn))
    }

    /// Where the places of a soft piece were `dt` seconds ago.
    pub fn was(&self, id: SoftId, soft: &Soft, dt: f32) -> Vec<Vec3> {
        let known = self.softs.binary_search_by_key(&id, |own| own.0).ok();
        let known = known.and_then(|at| self.softs.get(at));
        let known = known.filter(|(_, puts, _)| *puts == soft.puts);
        places(soft, known.map(|(.., was)| was), dt)
    }

    /// Finds the outside of each soft piece and how it went in the last `dt` seconds.
    pub fn follow(&mut self, world: &World, dt: f32) {
        self.follow_those(world, dt, &|_| true);
    }

    /// Does so only for those that `counts` names.
    pub fn follow_those(&mut self, world: &World, dt: f32, counts: &dyn Fn(SoftId) -> bool) {
        self.kept.retain(|id, _| world.soft(*id).is_some());
        for (id, soft) in world.softs().filter(|own| counts(own.0)) {
            let was = self.was(id, soft, dt);
            let goes = [was, soft.at.clone()];
            let mould = soft.mould();
            let kept = self.kept.get_mut(&id);
            if let Some(kept) = kept.filter(|kept| kept.mould == mould) {
                if kept.goes != goes {
                    let was = (kept.goes[1] != goes[0]).then_some(goes[0].as_slice());
                    for shell in &mut kept.shells {
                        shell.go(was, &goes[1]);
                    }
                    kept.goes = goes;
                }
                continue;
            }
            let covers = soft.covers().into_iter();
            let shells = covers.map(|cover| {
                let mut shell = Shell::new(id, cover, soft.rest());
                shell.go(Some(&goes[0]), &goes[1]);
                shell
            });
            let kept = Kept {
                mould,
                shells: shells.collect(),
                goes,
            };
            self.kept.insert(id, kept);
        }
    }

    pub fn shells(&self) -> impl Iterator<Item = &Shell> {
        self.kept.values().flat_map(|kept| &kept.shells)
    }

    /// Those of one soft piece.
    pub fn shells_of(&self, id: SoftId) -> impl Iterator<Item = &Shell> {
        self.kept.get(&id).into_iter().flat_map(|kept| &kept.shells)
    }

    /// How fast the place that a drop lies on goes by now. Where a soft piece has its outside is known from the last step.
    pub fn goes(&self, one: &One, world: &World) -> Vec3 {
        let goes = one.bed.and_then(|bed| match bed.on? {
            Thing::Piece(id) => Some(world.piece(id)?.velocity_at(one.at().as_vec3())),
            Thing::Soft(id) => {
                let speeds = &world.soft(id)?.speeds;
                let shells = &self.kept.get(&id)?.shells;
                let mut each = shells.iter();
                each.find_map(|shell| shell.goes(one.at(), bed.out, speeds))
            }
        });
        goes.unwrap_or(Vec3::ZERO)
    }

    /// Where a place that `bed` lies at is in the thing's own space, as it is at rest: none if there is no such thing.
    pub fn own(&self, bed: &Bed, at: DVec3, world: &World) -> Option<Vec3> {
        match bed.on {
            None => Some(at.as_vec3()),
            Some(Thing::Piece(id)) => {
                let (from, turn) = world.piece(id)?.place();
                Some(turn.inverse() * (at - from.as_dvec3()).as_vec3())
            }
            Some(Thing::Soft(id)) => {
                let soft = world.soft(id)?;
                let mut shells = self.shells_of(id);
                let rest = shells.find_map(|shell| shell.goes(at, bed.out, soft.rest()))?;
                Some(rest + soft.origin())
            }
        }
    }

    /// Whether any soft piece went anywhere in the last step.
    pub fn stirred(&self) -> bool {
        self.kept.values().any(|kept| kept.goes[0] != kept.goes[1])
    }

    /// Keeps where those are now that `each` names, and all others where they were.
    pub fn note_those(&mut self, world: &World, each: &BTreeSet<Thing>) {
        for thing in each {
            match thing {
                Thing::Piece(id) => {
                    let own = world.piece(*id).filter(|own| own.kind != Kind::Fixed);
                    let own = own.map(|own| (*id, own.puts, own.at, own.turn));
                    let at = self.pieces.binary_search_by_key(id, |own| own.0);
                    put(&mut self.pieces, at, own);
                }
                Thing::Soft(id) => {
                    let own = world.soft(*id);
                    let own = own.map(|own| (*id, own.puts, own.at.clone()));
                    let at = self.softs.binary_search_by_key(id, |own| own.0);
                    put(&mut self.softs, at, own);
                }
            }
        }
    }

    /// Keeps where all is now for the next step.
    pub fn note(&mut self, world: &World) {
        let pieces = world.pieces().filter(|(_, own)| own.kind != Kind::Fixed);
        let pieces = pieces.map(|(id, own)| (id, own.puts, own.at, own.turn));
        self.pieces = pieces.collect();
        let softs = world.softs();
        let softs = softs.map(|(id, own)| (id, own.puts, own.at.clone()));
        self.softs = softs.collect();
    }
}
