use crate::drops::Motion;
use crate::soft::Mould;
use crate::{Kind, Part, Piece, Soft, Surface, Thing, World};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

const SHIFTS: f32 = 1e-4;

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Form {
    Hard(Kind, Vec<Part>, (Vec3, Quat)),
    Soft(Mould, Vec<Vec3>),
}

/// What was near the matter as that fell asleep, whether it bore any of that or not: where it was then, and all else by which it may bear or shape the matter.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lain {
    pub on: Thing,
    puts: u32,
    surface: Surface,
    form: Form,
}

impl Form {
    fn hard(own: &Piece) -> Self {
        Self::Hard(own.kind, own.parts.clone(), (own.at, own.turn))
    }

    fn soft(own: &Soft) -> Self {
        Self::Soft(own.mould(), own.at.clone())
    }

    fn is_of(&self, own: &Piece, dt: f32) -> bool {
        let Self::Hard(kind, parts, was) = self else {
            return false;
        };
        let goes = Motion::new(*was, (own.at, own.turn), own.turned * dt);
        let went = goes.map_or(0.0, |goes| goes.most(own.reach));
        went <= SHIFTS && own.kind == *kind && own.parts == *parts
    }

    fn is_of_soft(&self, own: &Soft) -> bool {
        let Self::Soft(mould, was) = self else {
            return false;
        };
        let mut each = was.iter().zip(&own.at);
        was.len() == own.at.len()
            && each.all(|(was, at)| was.distance(*at) <= SHIFTS)
            && own.mould() == *mould
    }
}

impl Lain {
    pub fn new(on: Thing, world: &World) -> Option<Self> {
        let (puts, surface, form) = match on {
            Thing::Piece(id) => {
                let own = world.piece(id)?;
                (own.puts, own.surface, Form::hard(own))
            }
            Thing::Soft(id) => {
                let own = world.soft(id)?;
                (own.puts, own.surface, Form::soft(own))
            }
        };
        Some(Self {
            on,
            puts,
            surface,
            form,
        })
    }

    /// Whether it is still there and known to be as it was, with no place of it further from where that was than can be left unseen. In the last `dt` seconds it may have gone round and be where it was: then it does not stay.
    pub fn stays(&self, world: &World, dt: f32) -> bool {
        let same = |puts, surface| puts == self.puts && surface == self.surface;
        match self.on {
            Thing::Piece(id) => world
                .piece(id)
                .is_some_and(|own| same(own.puts, own.surface) && self.form.is_of(own, dt)),
            Thing::Soft(id) => world
                .soft(id)
                .is_some_and(|own| same(own.puts, own.surface) && self.form.is_of_soft(own)),
        }
    }
}
