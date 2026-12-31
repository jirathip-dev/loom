use crate::shape::finite_or;
use serde::{Deserialize, Serialize};

const LIGHTEST: f32 = 1.0;
const HEAVIEST: f32 = 1e5;
const SOFTEST: f32 = 100.0;
const STIFFEST: f32 = 1e9;
const ROUGHEST: f32 = 10.0;
const PACKED: f32 = 0.95;
const BULK: f32 = 1.0 / 1.2;
const SHEAR: f32 = 1.0 / 2.6;
const WHOLE: f32 = BULK + SHEAR * 4.0 / 3.0;

/// What thick matter is like. Snow, mud and dough are three sets of these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Matter {
    /// How many kilograms a cubic metre of it weighs before it is packed.
    pub density: f32,
    /// How hard it springs back before it gives way, in pascals. The stiffer and the lighter it is, the more steps it takes.
    pub stiffness: f32,
    /// How much it bears along itself before it flows, in pascals. A broad foot sinks in where it presses about five times as hard.
    pub bears: f32,
    /// How much more it bears for each pascal it is pressed by: 0 for clay, about 0.5 for sand.
    pub rubs: f32,
    /// The share of its room that it loses at the most when it is pressed together, 0 for what keeps all of it, and from how many pascals on it does.
    pub packs: f32,
    pub crushes: f32,
    /// How many pascals pull it apart.
    pub holds: f32,
    /// How many pascals it takes to get something off it, or along it beside what the two rub.
    pub clings: f32,
}

impl Default for Matter {
    fn default() -> Self {
        Self {
            density: 1200.0,
            stiffness: 3e5,
            bears: 1500.0,
            rubs: 0.0,
            packs: 0.0,
            crushes: 0.0,
            holds: 1500.0,
            clings: 200.0,
        }
    }
}

fn held(value: f32, other: f32, [least, most]: [f32; 2]) -> f32 {
    finite_or(value, other).clamp(least, most)
}

impl Matter {
    pub(super) fn sound(self) -> Self {
        let own = Self::default();
        let some = [0.0, STIFFEST];
        Self {
            density: held(self.density, own.density, [LIGHTEST, HEAVIEST]),
            stiffness: held(self.stiffness, own.stiffness, [SOFTEST, STIFFEST]),
            bears: held(self.bears, own.bears, some),
            rubs: held(self.rubs, own.rubs, [0.0, ROUGHEST]),
            packs: held(self.packs, own.packs, [0.0, PACKED]),
            crushes: held(self.crushes, own.crushes, some),
            holds: held(self.holds, own.holds, some),
            clings: held(self.clings, own.clings, some),
        }
    }

    pub(super) fn paces(&self, grain: f32) -> f32 {
        let firm = self.stiffness * WHOLE;
        (firm / self.density).sqrt() / grain
    }

    pub(super) fn firm(&self, [grain, h]: [f32; 2]) -> [f32; 2] {
        let fast = grain / h;
        let most = fast * fast * self.density / WHOLE;
        let own = self.stiffness.min(most);
        [own * BULK, own * SHEAR]
    }
}
