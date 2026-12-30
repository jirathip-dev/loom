use crate::shape::finite_or;
use serde::{Deserialize, Serialize};

/// How a material takes water in and lets it go. The one it starts with is a plain woven cloth.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Soak {
    /// How far apart the places are that it is wet by, in metres: less than what it is on is wide, and about as wide as a drop lies if one drop is to be seen.
    pub grain: f32,
    /// How deep the water would stand that it takes in, in metres: 0.0004 is a shirt, 0.003 a thick coat of wool, 0 glass.
    pub holds: f32,
    /// How much of that depth goes in a second where water lies on it: 0.0003 is a shirt, 0.00002 leather.
    pub soaks: f32,
    /// How fast it draws water on to what is dry beside it, in square metres a second.
    pub spreads: f32,
    /// How fast the water in it runs down where it hangs straight, in metres a second.
    pub runs: f32,
    /// How much depth of water a second dries from it, in metres, and less once it is nearly dry. 0 keeps it wet for ever.
    pub dries: f32,
}

impl Default for Soak {
    fn default() -> Self {
        Self {
            grain: 0.005,
            holds: 4e-4,
            soaks: 3e-4,
            spreads: 4e-6,
            runs: 8e-3,
            dries: 2e-6,
        }
    }
}

impl Soak {
    /// What takes no water in, as glass, glaze or paint: it is only covered by a thin film, which shines until it dries.
    #[must_use]
    pub fn hard() -> Self {
        Self {
            holds: 0.0,
            ..Self::default()
        }
    }

    pub(super) fn sound(self) -> Self {
        let cloth = Self::default();
        let within = |own: f32, other: f32, most: f32| finite_or(own, other).clamp(0.0, most);
        Self {
            grain: finite_or(self.grain, cloth.grain).clamp(5e-4, 1.0),
            holds: within(self.holds, cloth.holds, 0.1),
            soaks: within(self.soaks, cloth.soaks, 1.0),
            spreads: within(self.spreads, cloth.spreads, 1.0),
            runs: within(self.runs, cloth.runs, 1.0),
            dries: within(self.dries, cloth.dries, 1.0),
        }
    }
}
