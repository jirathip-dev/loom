use super::ahead::goes;
use super::{Ahead, Bound, Load, Soft, SoftId};
use crate::shape::held_in;
use crate::solve::End;
use crate::turn::Turn;
use crate::world::{index, number};
use crate::{Kind, Piece, PieceId, World};
use glam::{Quat, Vec3};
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
    /// Which of the two is a cloth, which goes in strides.
    #[serde(skip)]
    pub strides: [bool; 2],
}

impl Seam {
    pub fn things(&self) -> [Thing; 2] {
        self.held.map(|held| match held {
            Held::Piece(id, _) => Thing::Piece(id),
            Held::Soft(id, _) => Thing::Soft(id),
        })
    }

    /// The corners of the soft piece in `slot` that it holds.
    pub fn nodes(&self, slot: usize) -> Vec<u32> {
        let each = self.held.iter().filter_map(|held| match held {
            Held::Soft(id, on) if index(id.slot) == slot => Some(on),
            _ => None,
        });
        let each = each.flat_map(|on| on.nodes.iter().zip(on.shares));
        let each = each.filter(|(_, share)| *share > 0.0);
        each.map(|(node, _)| *node).collect()
    }

    /// Which place of the soft piece in `slot` it holds, and where what that is sewn to takes it in the next step.
    pub fn takes(
        &self,
        slot: usize,
        (pieces, softs): (&[Option<Piece>], &[Option<Soft>]),
        ahead: &Ahead,
    ) -> Option<(Bound, Vec3)> {
        let own = |held: &Held| matches!(held, Held::Soft(id, _) if index(id.slot) == slot);
        let [one, other] = self.held;
        let (one, other) = if own(&one) {
            (one, other)
        } else {
            (other, one)
        };
        let Held::Soft(_, on) = Some(one).filter(own)? else {
            return None;
        };
        let to = match other {
            Held::Piece(id, at) => pieces.get(index(id.slot))?.as_ref()?.taken(at, ahead),
            Held::Soft(id, on) => {
                let soft = softs.get(index(id.slot))?.as_ref()?;
                let by = match soft.web() {
                    Some(web) => on.blend(&goes(soft, web, ahead)),
                    None => soft.ways((&on, false), ahead.dt)[0],
                };
                soft.at(&on) + by
            }
        };
        Some((on, to))
    }

    pub fn ends(&self, mut hook: impl FnMut(usize, Bound) -> End) -> [End; 2] {
        self.held.map(|held| match held {
            Held::Piece(id, on) => End::Piece(index(id.slot), on, Vec3::ZERO),
            Held::Soft(id, on) => hook(index(id.slot), on),
        })
    }
}

impl Piece {
    fn taken(&self, on: Vec3, ahead: &Ahead) -> Vec3 {
        if self.asleep() {
            return self.at + self.turn.turns(on);
        }
        let falls = if self.kind == Kind::Free {
            ahead.gravity * ahead.dt
        } else {
            Vec3::ZERO
        };
        let turned = Quat::from_scaled_axis(self.spin * ahead.dt) * self.turn;
        self.at + (self.velocity + falls) * ahead.dt + turned.turns(on)
    }
}

impl World {
    /// Sews two things together at a point of the world, at least one of them soft. They turn about it freely; two seams make a hinge and three hold fast. What is sewn does not push each other away, so hard pieces with joints may be the bones inside a soft one. Of a cloth that holds only for the triangles that a seam holds a corner of: the rest of it lies on what it is sewn to, as a cape does on the back that wears it. None if a thing is gone, both are one, both are hard, or the point is further out than anything of a world can be.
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
            strides: [false; 2],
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
                Held::Piece(id, piece.turn.inverse().turns(at - piece.at))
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

impl Seam {
    pub(super) fn rebind(&mut self, tear: &super::Tear, world: &World, origin: Vec3, old: &[Vec3]) {
        for end in &mut self.held {
            let Held::Soft(id, bound) = end else { continue };
            if *id == tear.original
                && let Some((new, on)) = tear.bind(world, origin + bound.blend(old))
            {
                *end = Held::Soft(new, on);
                self.pulled = Vec3::ZERO;
                self.bore = None;
                self.taut = [Load::default(); 2];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::soft::Ahead;
    use crate::{Kind, Piece, Shape, Soft, World};
    use glam::{Quat, Vec3};

    #[test]
    fn a_seam_tells_where_the_next_step_takes_what_a_thing_is_sewn_to() {
        let ball = [Shape::Ball { radius: 0.1 }];
        let (at, on) = (Vec3::new(5.0, 6.0, 7.0), Vec3::new(0.01, 0.05, 0.02));
        let (speed, spin, gravity) = (Vec3::new(3.0, 1.0, -2.0), Vec3::X * 2.0, Vec3::Y * -10.0);
        let dt = 0.1;
        let mut world = World::default();
        let soft = Soft::stuffed(ball, 0.1).placed(at, Quat::IDENTITY);
        let mut thrown = soft.clone();
        thrown.throw(speed, Vec3::ZERO);
        let mut piece = Piece::new(Kind::Free, ball).placed(at, Quat::IDENTITY);
        (piece.velocity, piece.spin) = (speed, spin);
        let own = world.add_soft(soft);
        let [flies, lies] = [(); 2].map(|()| world.add(piece.clone()));
        let turned = Quat::from_scaled_axis(spin * dt) * on;
        let cases: [(super::Thing, Vec3); 3] = [
            (world.add_soft(thrown).into(), at + on + speed * dt),
            (flies.into(), at + turned + (speed + gravity * dt) * dt),
            (lies.into(), at + on),
        ];
        for (other, _) in cases {
            world.sew(own, other, at + on).unwrap();
        }
        world.pieces[1].as_mut().unwrap().asleep = Some(0);
        let ahead = Ahead {
            dt,
            gravity,
            ..Ahead::default()
        };
        for (seam, (other, wanted)) in world.softs.seams.iter().flatten().zip(cases) {
            let all = (&world.pieces[..], &world.softs.each[..]);
            let (_, to) = seam.takes(0, all, &ahead).unwrap();
            assert!(to.distance(wanted) < 1e-5, "{other:?}: {to}, not {wanted}");
            assert_eq!(seam.nodes(9), [0; 0], "it holds nothing of another");
        }
    }
}
