mod clear;
mod comb;
mod curves;
#[cfg(kani)]
mod proofs;
mod tuft;
#[cfg(test)]
pub(crate) use comb::{Combed, Skin as RestSkin, Weathered};
pub use curves::{Around, CURVE_POINTS, Curves, MAX_CURVES};
#[cfg(test)]
pub(crate) use tuft::{nearest_lock, of_cell};

use crate::material::{finite_non_neg, finite_or_zero, finite_unit, settings};
use crate::wind::{Air, Blown};
use crate::{Coat, Figure, Root, Vertex};
use glam::Vec3;

/// How many places of one figure may be pressed or wet; later ones are left out.
pub const MAX_WORN: usize = 256;

const LONGEST: f32 = 10.0;
const LEAST_TUFT: f32 = 1e-5;
const MOST_FINER: f32 = 1000.0;

settings! {
    /// Fibres for any surface, from one description: fur, felt, yarn, hair, carpet, moss or grass. `Device::fibres` draws them live, and `curves` makes them round and dense for a film, in the same tufts and colours. As it is by default, all but `coat` changes nothing.
    #[cfg_attr(kani, derive(kani::Arbitrary))]
    pub struct Fibres {
        /// How long, wide, curled, steep and many the live fibres are, their locks and their seed.
        pub coat: Coat = Coat::default() => Coat::sanitized,
        /// Metres across one tuft, for `clump`, `mottle` and wet fibres; 0 takes the coat's lock, or half its length without one.
        pub tuft: f32 = 0.0 => |tuft| finite_non_neg(tuft).min(LONGEST),
        /// How far the tips of a tuft draw together while dry, 0 to 1.
        pub clump: f32 = 0.0 => finite_unit,
        /// How much one tuft is darker or lighter than the next, 0 to 1.
        pub mottle: f32 = 0.0 => finite_unit,
        /// The share of long fibres that stray alone.
        pub strays: f32 = 0.0 => finite_unit,
        /// The share of fibres half as long that stand loose.
        pub loose: f32 = 0.0 => finite_unit,
        /// The share of fibres that make a short coat under the others.
        pub under: f32 = 0.0 => finite_unit,
        /// How long the short coat is, a share of the coat's length.
        pub short: f32 = 0.2 => finite_unit,
        /// What the short coat's colour is multiplied by.
        pub pale: [f32; 3] = [1.0; 3] => |pale: [f32; 3]| pale.map(|part| finite_non_neg(part).min(8.0)),
        /// What a fibre's colour is multiplied by at its tip, 0 to 2; at the root it is 1.
        pub tip: [f32; 3] = [1.0; 3] => |tip: [f32; 3]| tip.map(|part| finite_non_neg(part).min(2.0)),
        /// 1 stands still in the wind, 0 lies down in a breeze.
        pub stiff: f32 = 1.0 => finite_unit,
        /// 0 leans as a straight pin does, 1 stands up at the root and bends over towards the tip.
        pub droop: f32 = 0.0 => finite_unit,
        /// Lays the fibres along the way the mesh's `u` runs, turned by this many radians, as in a spun thread; `None` lays them down the skin.
        pub thread: Option<f32> = None => |turn: Option<f32>| turn.map(finite_or_zero),
        /// The seconds in which a pressed fibre comes half the way up.
        pub rises: f32 = 1.0 => finite_non_neg,
        /// Metres across one round fibre of a film.
        pub thick: f32 = 0.000_76 => |thick| finite_non_neg(thick).min(LONGEST),
        /// How many fibres a film has for each live one, 1 at least.
        pub finer: f32 = 15.0 => |finer| finite_non_neg(finer).clamp(1.0, MOST_FINER),
        /// How thick a film's lock is from its middle out, a share of `Coat::wool`.
        pub bundle: f32 = 0.112 => finite_unit,
        /// How far a film's lock turns from root to tip, in radians; about half as much in some, more in others.
        pub turn: f32 = 4.6 => |turn| finite_non_neg(turn).min(100.0),
        /// The share of a film's locks that wave instead.
        pub waves: f32 = 0.32 => finite_unit,
        /// How far a film's lock opens at its tip, a share of its thickness.
        pub open: f32 = 0.4 => |open| finite_non_neg(open).min(LONGEST),
    }
}

settings! {
    /// A ball in the mesh's own space, at rest, in which fibres are pressed down, wet or both: all of it to half its radius, then less, to none at its edge. The skin takes it along.
    pub struct Worn {
        pub at: Vec3 = Vec3::ZERO => |at: Vec3| at.map(finite_or_zero),
        /// One of 0 holds nothing.
        pub radius: f32 = 0.0 => finite_non_neg,
        /// How flat the fibres lie, 0 to 1. `Fibres::risen` tells how much is left of it later.
        pub pressed: f32 = 0.0 => finite_unit,
        /// How wet they are, 0 to 1: darker, and drawn together.
        pub wet: f32 = 0.0 => finite_unit,
    }
}

/// A figure and the places where its fibres are pressed or wet.
#[derive(Clone, Debug, PartialEq)]
pub struct Dressed {
    pub figure: Figure,
    pub worn: Vec<Worn>,
}

impl From<Figure> for Dressed {
    fn from(figure: Figure) -> Self {
        Self {
            figure,
            worn: Vec::new(),
        }
    }
}

impl Figure {
    /// This figure with its fibres pressed or wet in places, for `Scene::figure`.
    #[must_use]
    pub fn worn(self, places: impl IntoIterator<Item = Worn>) -> Dressed {
        Dressed {
            figure: self,
            worn: places.into_iter().collect(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Dress {
    /// Metres across a tuft, how far it draws together, how its shade varies, and how stiff a fibre is.
    pub tuft: [f32; 4],
    /// The shares that stray, stand loose and lie under, and how long the last are.
    pub kinds: [f32; 4],
    /// The colour of those that lie under, and the droop.
    pub pale: [f32; 4],
    /// The tip's colour less 1, and the turn from the thread.
    pub tip: [f32; 4],
    pub air: Blown,
    /// Whether any of this counts, and whether the fibres follow a thread.
    pub flags: [u32; 4],
}

impl From<Coat> for Fibres {
    fn from(coat: Coat) -> Self {
        Self {
            coat,
            ..Self::default()
        }
    }
}

impl Worn {
    pub(crate) fn row(self) -> [f32; 8] {
        let Vec3 { x, y, z } = self.at;
        [x, y, z, self.radius, self.pressed, self.wet, 0.0, 0.0]
    }
}

pub(crate) fn shown(places: &[Worn]) -> impl Iterator<Item = Worn> {
    let clean = places.iter().map(|place| place.sanitized());
    let shown = clean.filter(|place| place.radius > 0.0 && place.pressed.max(place.wet) > 0.0);
    shown.take(MAX_WORN)
}

impl Fibres {
    /// Curled wool in uneven locks over a paler short coat, for a body about a metre and a half tall.
    #[must_use]
    pub fn wool() -> Self {
        Self {
            coat: Coat {
                length: 0.030,
                width: 0.0045,
                curl: 0.92,
                lean: 0.51,
                wool: 0.0094,
                density: 25_300.0,
                seed: 40,
            },
            mottle: 0.16,
            strays: 0.04,
            loose: 0.02,
            under: 0.28,
            pale: [0.775, 1.06, 1.28],
            ..Self::default()
        }
    }

    /// How much of `pressed` is left after `seconds` without a touch. Two steps leave as much as one that is as long as both.
    #[must_use]
    pub fn risen(&self, pressed: f32, seconds: f32) -> f32 {
        let Self { rises, .. } = self.sanitized();
        let gone = finite_non_neg(seconds) / rises;
        finite_unit(pressed) * (-(if gone.is_nan() { 0.0 } else { gone })).exp2()
    }

    /// The roots of a film's curves. The first of them are the live coat's, `Coat::roots`.
    #[must_use]
    pub fn film_roots(&self, vertices: &[Vertex], indices: &[u32], mask: &[f32]) -> Vec<Root> {
        let own = self.sanitized();
        let dense = Coat {
            density: (own.coat.density * own.finer).min(f32::MAX),
            ..own.coat
        };
        dense.scattered(vertices, indices, mask, MAX_CURVES)
    }

    fn across(&self) -> f32 {
        let sizes = [self.tuft, self.coat.wool, self.coat.length * 0.5];
        let set = sizes.into_iter().find(|size| *size > 0.0);
        set.unwrap_or_default().max(LEAST_TUFT)
    }

    pub(crate) fn dressed(&self) -> bool {
        let plain = Self::from(self.coat);
        let live = Self {
            clump: self.clump,
            mottle: self.mottle,
            strays: self.strays,
            loose: self.loose,
            under: self.under,
            tip: self.tip,
            stiff: self.stiff,
            droop: self.droop,
            thread: self.thread,
            ..plain
        };
        live != plain
    }

    pub(crate) fn dress(&self, air: &Air) -> Dress {
        let [red, green, blue] = self.pale;
        let [r, g, b] = self.tip.map(|part| part - 1.0);
        Dress {
            tuft: [self.across(), self.clump, self.mottle, self.stiff],
            kinds: [self.strays, self.loose, self.under, self.short],
            pale: [red, green, blue, self.droop],
            tip: [r, g, b, self.thread.unwrap_or_default()],
            air: air.blown(),
            flags: [1, u32::from(self.thread.is_some()), 0, 0],
        }
    }
}

#[cfg(test)]
mod tests;
