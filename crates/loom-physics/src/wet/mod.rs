mod dip;
mod form;
mod patch;
mod pour;
mod soak;
mod stain;
#[cfg(test)]
mod tests;
mod walk;

pub use soak::Soak;
pub use stain::{Damp, Stain, Stains};

use crate::drops::{SURE, exact, short};
use crate::ground::Height;
use crate::shape::finite_or;
use crate::world::LONGEST;
use crate::{Drops, Thing, World};
use glam::{Vec2, Vec3};
use patch::{Going, Patch, Pose};
use pour::Pour;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FINE: f64 = 60.0;
const ROUGH: f64 = 15.0;
const COAT: f32 = 2e-5;
const KEEPS: f32 = 0.3;
const COARSEST: f32 = 1.0;
const SECOND: u16 = 60;
const WIDE: f32 = 1.3;

/// Where things are wet from drops, and how much: it soaks in, spreads a little, runs down and dries. The caller keeps it beside its `Drops` and saves it with those. All of its water comes out of drops. It moves only when stepped, and the same calls give the same bits.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wetness {
    /// What everything is made of that `make` was not told of.
    pub other: Soak,
    /// The most wet places there are at once. Where there is no more room, the thing that has the most of them gets places twice as far apart, and keeps its water.
    pub most: u32,
    /// The smaller setting, for a live frame: a quarter as many steps.
    pub rough: bool,
    soaks: Vec<(Option<Thing>, Soak)>,
    patches: Vec<Patch>,
    last: BTreeMap<u32, (Option<Thing>, Vec3)>,
    #[serde(with = "crate::drops::bits")]
    gone: f64,
    steps: u16,
}

impl Default for Wetness {
    fn default() -> Self {
        Self {
            other: Soak::default(),
            most: 200_000,
            rough: false,
            soaks: Vec::new(),
            patches: Vec::new(),
            last: BTreeMap::new(),
            gone: 0.0,
            steps: 0,
        }
    }
}

fn soak_of(soaks: &[(Option<Thing>, Soak)], other: Soak, on: Option<Thing>) -> Soak {
    let own = soaks.iter().find(|own| own.0 == on);
    own.map_or(other, |own| own.1).sound()
}

impl Wetness {
    /// Wetness for a live frame: `rough`, no more than 4000 places at once, twice as far apart, that dry in half a minute.
    #[must_use]
    pub fn live() -> Self {
        let other = Soak {
            grain: 0.01,
            dries: 1.5e-5,
            ..Soak::default()
        };
        Self {
            other,
            most: 4000,
            rough: true,
            ..Self::default()
        }
    }

    /// Says what a thing is made of, or the ground if it is none. It may be changed at any time.
    pub fn make(&mut self, on: Option<Thing>, of: Soak) {
        self.soaks.retain(|own| own.0 != on);
        self.soaks.push((on, of));
    }

    /// Dries all at once.
    pub fn clear(&mut self) {
        self.patches.clear();
        self.last.clear();
    }

    /// Wets what the drops lie on, landed on and ran over, with water out of those drops, and lets it soak in, spread, run down and dry for `dt` seconds, at most a twentieth. Call it after `Drops::step`, with the same `dt`, world and ground.
    pub fn step(
        &mut self,
        dt: f32,
        drops: &mut Drops,
        world: &World,
        ground: &dyn Fn(Vec2) -> f32,
    ) {
        let dt = finite_or(dt, 0.0).clamp(0.0, LONGEST);
        if dt <= 0.0 {
            return;
        }
        self.ready(world, ground);
        let pace = if self.rough { ROUGH } else { FINE };
        let going = Going {
            h: short(1.0 / pace),
            film: drops.liquid.films(world.pull().length(), COAT),
            down: world.pull().normalize_or_zero(),
        };
        let mut next = (1.0 - self.gone) / pace;
        self.gone += exact(dt) * pace;
        drops.share(&mut |each, shared| {
            let last = std::mem::take(&mut self.last);
            let mut pour = Pour::new(each, last, shared, (world, ground));
            while self.gone >= 1.0 - SURE {
                self.gone = (self.gone - 1.0).max(0.0);
                self.advance(&going, world, ground);
                pour.follow(short(next), self);
                pour.covers(self);
                self.patches.iter_mut().for_each(Patch::land);
                next += 1.0 / pace;
            }
            pour.follow(f32::INFINITY, self);
            self.last = pour.end(self);
            if self.gone <= SURE {
                self.patches.iter_mut().for_each(Patch::land);
            }
            pour.took
        });
    }

    fn ready(&mut self, world: &World, ground: Height) {
        self.soaks.retain(|own| match own.0 {
            None => true,
            Some(Thing::Piece(id)) => world.piece(id).is_some(),
            Some(Thing::Soft(id)) => world.soft(id).is_some(),
        });
        let (soaks, other) = (&self.soaks, self.other);
        self.patches
            .retain_mut(|own| own.fit(soak_of(soaks, other, own.on).grain, world, ground));
        self.bound(ground);
    }

    fn room(&self) -> usize {
        let count: usize = self.patches.iter().map(|own| own.each.len()).sum();
        let most = usize::try_from(self.most).unwrap_or(usize::MAX);
        most.saturating_sub(count)
    }

    fn patch(&mut self, on: Option<Thing>, world: &World) -> Option<&mut Patch> {
        let at = match self.patches.binary_search_by_key(&on, |own| own.on) {
            Ok(at) => at,
            Err(at) => {
                let grain = soak_of(&self.soaks, self.other, on).grain;
                self.patches.insert(at, Patch::new(on, grain, world)?);
                at
            }
        };
        self.patches.get_mut(at)
    }

    fn uncover(&mut self) {
        self.patches.iter_mut().for_each(Patch::uncover);
    }

    fn advance(&mut self, going: &Going, world: &World, height: Height) {
        self.steps = (self.steps + 1) % SECOND;
        let mut room = self.room();
        for patch in &mut self.patches {
            if self.steps == 0 {
                patch.follow(height);
            }
            let soak = soak_of(&self.soaks, self.other, patch.on);
            let pose = Pose::of(patch.on, world);
            patch.go(&soak, going, &pose, (&mut room, height));
        }
        for patch in &mut self.patches {
            let dry = patch.each.iter().filter(|own| !own.is_wet()).count();
            if dry * 2 > patch.each.len() {
                patch.tidy();
            }
        }
        self.patches.retain(|own| !own.each.is_empty());
        self.bound(height);
    }

    fn bound(&mut self, height: Height) {
        if self.room() > 0 {
            return;
        }
        self.patches.iter_mut().for_each(Patch::tidy);
        self.patches.retain(|own| !own.each.is_empty());
        while self.room() == 0 {
            let finer = self.patches.iter_mut().filter(|own| own.grain < COARSEST);
            let Some(patch) = finer.max_by_key(|own| own.each.len()) else {
                break;
            };
            patch.lay(patch.grain * 2.0, height);
        }
    }

    /// All that is wet now as plain values: save it beside each frame of a film, and draw the film from those.
    #[must_use]
    pub fn stains(&self) -> Stains {
        let each = self.patches.iter().flat_map(|patch| {
            let soak = soak_of(&self.soaks, self.other, patch.on);
            let wet = patch.each.iter().filter(|own| own.is_wet());
            wet.map(move |own| {
                let spot = own.spot();
                let share = own.soaked / soak.holds.max(f32::MIN_POSITIVE);
                Stain {
                    on: patch.on,
                    at: spot.at,
                    normal: (!patch.is_sheet()).then_some(spot.out),
                    radius: WIDE * spot.area(patch.grain).sqrt(),
                    damp: Damp {
                        soaked: share.min(1.0),
                        film: (own.lies() / COAT).min(1.0),
                    },
                }
            })
        });
        each.collect()
    }

    /// The cubic metres of water in and on all that is wet.
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.patches.iter().fold(0.0, |all, own| all + own.volume())
    }
}
