use super::{Bound, Load, SoftId};
use crate::shape::held_in;
use crate::solve::End;
use crate::world::{index, number};
use crate::{PieceId, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Something of a world that can be sewn on or touched, hard or soft.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Thing {
    Piece(PieceId),
    Soft(SoftId),
}

impl From<PieceId> for Thing {
    fn from(id: PieceId) -> Self {
        Self::Piece(id)
    }
}

impl From<SoftId> for Thing {
    fn from(id: SoftId) -> Self {
        Self::Soft(id)
    }
}

/// Names one seam of one world; it names nothing once the seam is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SeamId {
    slot: u32,
    born: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum Held {
    Piece(PieceId, Vec3),
    Soft(SoftId, Bound),
}

/// Two places, one of them in a soft piece, that are held together.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Seam {
    held: [Held; 2],
    pub pulled: Vec3,
    pub bore: Option<Vec3>,
    pub taut: [Load; 2],
    #[serde(skip)]
    pub live: [End; 2],
    #[serde(skip)]
    pub posed: [Option<(End, f32)>; 2],
}

impl Seam {
    pub fn things(&self) -> [Thing; 2] {
        self.held.map(|held| match held {
            Held::Piece(id, _) => Thing::Piece(id),
            Held::Soft(id, _) => Thing::Soft(id),
        })
    }

    pub fn ends(&self, mut hook: impl FnMut(usize, Bound) -> End) -> [End; 2] {
        self.held.map(|held| match held {
            Held::Piece(id, on) => End::Piece(index(id.slot), on, Vec3::ZERO),
            Held::Soft(id, on) => hook(index(id.slot), on),
        })
    }
}

impl World {
    /// Sews two things together at a point of the world, at least one of them soft. They turn about it freely; two seams make a hinge and three hold fast. What is sewn does not push each other away, so hard pieces with joints may be the bones inside a soft one. None if a thing is gone, both are one, both are hard, or the point is further out than anything of a world can be.
    pub fn sew(
        &mut self,
        one: impl Into<Thing>,
        other: impl Into<Thing>,
        at: Vec3,
    ) -> Option<SeamId> {
        let things = [one.into(), other.into()];
        let hard = |thing: &Thing| matches!(thing, Thing::Piece(_));
        if held_in(at) != at || things[0] == things[1] || things.iter().all(hard) {
            return None;
        }
        let held = [self.hold(things[0], at)?, self.hold(things[1], at)?];
        for thing in things {
            self.rouse_thing(thing);
        }
        let seam = Seam {
            held,
            pulled: Vec3::ZERO,
            bore: None,
            taut: [Load::default(); 2],
            live: [End::Still; 2],
            posed: [None; 2],
        };
        let softs = &mut self.softs;
        let empty = softs.seams.iter().position(Option::is_none);
        let slot = empty.unwrap_or(softs.seams.len());
        if let Some(own) = softs.seams.get_mut(slot) {
            *own = Some(seam);
        } else {
            softs.seams.push(Some(seam));
            softs.sewn.push(0);
        }
        Some(SeamId {
            slot: number(slot),
            born: softs.sewn.get(slot).copied().unwrap_or(0),
        })
    }

    fn hold(&self, thing: Thing, at: Vec3) -> Option<Held> {
        Some(match thing {
            Thing::Piece(id) => {
                let piece = self.piece(id)?;
                Held::Piece(id, piece.turn.inverse() * (at - piece.at))
            }
            Thing::Soft(id) => Held::Soft(id, self.soft(id).map(|soft| soft.under(at))?),
        })
    }

    /// Cuts a seam. False if it was gone.
    pub fn unsew(&mut self, id: SeamId) -> bool {
        let slot = index(id.slot);
        self.softs.sewn.get(slot) == Some(&id.born) && self.cut(slot)
    }

    fn cut(&mut self, slot: usize) -> bool {
        let Some(gone) = self.softs.seams.get_mut(slot).and_then(Option::take) else {
            return false;
        };
        if let Some(born) = self.softs.sewn.get_mut(slot) {
            *born = born.wrapping_add(1);
        }
        for thing in gone.things() {
            self.rouse_thing(thing);
        }
        true
    }

    pub(crate) fn cut_seams_of(&mut self, thing: Thing) {
        for slot in 0..self.softs.seams.len() {
            let seam = self.softs.seams.get(slot).and_then(Option::as_ref);
            if seam.is_some_and(|seam| seam.things().contains(&thing)) {
                self.cut(slot);
            }
        }
    }
}
