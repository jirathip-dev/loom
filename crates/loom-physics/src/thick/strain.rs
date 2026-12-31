use super::Matter;
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

const TIGHT: f32 = 0.25;
const ROUNDS: u8 = 3;
const DAMPS: f32 = 0.5;
const EASES: f32 = 60.0;
const THINNEST: f32 = 0.05;
const WIDEST: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Even {
    on: Vec3,
    off: Vec3,
}

/// How the matter at one place is strained.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strain {
    form: Even,
    room: f32,
    packed: f32,
    apart: f32,
    lags: Even,
}

#[cfg(test)]
mod tests;

impl Default for Strain {
    fn default() -> Self {
        Self {
            form: Even {
                on: Vec3::ONE,
                off: Vec3::ZERO,
            },
            room: 1.0,
            packed: 1.0,
            apart: 1.0,
            lags: Even::default(),
        }
    }
}

impl Even {
    fn whole(self) -> Mat3 {
        let Self { on, off } = self;
        Mat3::from_cols(
            Vec3::new(on.x, off.z, off.y),
            Vec3::new(off.z, on.y, off.x),
            Vec3::new(off.y, off.x, on.z),
        )
    }

    fn moved(self, by: Mat3) -> Self {
        let half = by * self.whole();
        let [x, y, z] = [half.x_axis, half.y_axis, half.z_axis];
        let row = |of: fn(Vec3) -> f32| {
            let own = Vec3::new(of(by.x_axis), of(by.y_axis), of(by.z_axis));
            x * own.x + y * own.y + z * own.z
        };
        let [first, second, third] = [row(|own| own.x), row(|own| own.y), row(|own| own.z)];
        Self {
            on: Vec3::new(first.x, second.y, third.z),
            off: Vec3::new(second.z, first.z, first.y),
        }
    }

    fn size(self) -> f32 {
        (self.on.length_squared() + 2.0 * self.off.length_squared()).sqrt()
    }

    fn third(self) -> f32 {
        (self.on.x + self.on.y + self.on.z) / 3.0
    }

    fn askew(self) -> Self {
        Self {
            on: self.on - self.third(),
            ..self
        }
    }

    fn times(self, by: f32) -> Self {
        Self {
            on: self.on * by,
            off: self.off * by,
        }
    }

    fn filled(self) -> Self {
        let (on, off) = (self.on, self.off);
        let twos = on.x * on.y + on.y * on.z + on.z * on.x - off.length_squared();
        let threes = on.x * on.y * on.z + 2.0 * off.x * off.y * off.z - on.dot(off * off);
        let mut all = 1.0;
        for _ in 0..ROUNDS {
            let over = (all * all + twos) * all + threes - 1.0;
            all -= over / (3.0 * all * all + twos).max(1.0);
        }
        Self { on: on + all, off }
    }
}

/// Matter as it bears: its numbers, and how hard it resists being made smaller and askew.
#[derive(Clone, Copy, Debug)]
pub struct Bearing {
    pub of: Matter,
    pub bulk: f32,
    pub shear: f32,
}

impl Bearing {
    /// How matter bears in steps of so many seconds, with places so far apart.
    pub fn new(of: Matter, sizes: [f32; 2]) -> Self {
        let [bulk, shear] = of.firm(sizes);
        Self { of, bulk, shear }
    }

    fn press(&self, room: f32) -> f32 {
        (1.0 - room * room) * 0.5 * self.bulk
    }

    fn room(&self, press: f32) -> f32 {
        (1.0 - 2.0 * press / self.bulk).max(THINNEST).sqrt()
    }

    fn crushes(&self, packed: f32) -> f32 {
        let left = (1.0 - (1.0 - packed) / self.of.packs).max(0.0);
        (self.of.crushes / (left * left)).min(self.bulk * TIGHT)
    }
}

impl Strain {
    /// Lets it go by `goes` for `h` seconds, and gives way where that is more than the matter bears.
    pub fn go(&mut self, goes: Mat3, h: f32, of: &Bearing) {
        let by = Mat3::IDENTITY + goes * h;
        let grew = by.determinant().clamp(0.5, 2.0);
        self.fit(grew, of);
        let press = of.press(self.room);
        let form = self.form.moved(by);
        let over = grew - 1.0;
        let own = form.times(1.0 - over * (2.0 - over * 5.0 / 3.0) / 3.0);
        let own = own.askew();
        let most = (of.of.bears + of.of.rubs * press).max(0.0) * std::f32::consts::SQRT_2;
        let has = own.size() * of.shear;
        let own = if has > most {
            own.times(most / has)
        } else {
            own
        };
        self.form = own.filled();
        let damps = 2.0 * of.shear * DAMPS * h;
        let keeps = 1.0 / (1.0 + h * EASES);
        let lags = Even {
            on: (self.lags.on + Vec3::new(goes.x_axis.x, goes.y_axis.y, goes.z_axis.z) * damps)
                * keeps,
            off: (self.lags.off
                + Vec3::new(
                    goes.y_axis.z + goes.z_axis.y,
                    goes.x_axis.z + goes.z_axis.x,
                    goes.x_axis.y + goes.y_axis.x,
                ) * (damps * 0.5))
                * keeps,
        };
        let left = (most - has).max(0.0);
        let has = lags.size();
        self.lags = if has > left {
            lags.times(left / has)
        } else {
            lags
        };
    }

    fn fit(&mut self, grew: f32, of: &Bearing) {
        let closed = (self.room * grew).max(1.0 / self.apart).min(1.0);
        self.apart *= closed;
        self.room *= grew / closed;
        let room = self.room.min(of.room(-of.of.holds));
        self.apart = (self.apart * (self.room / room)).min(WIDEST);
        self.room = room.max(of.room(of.crushes(self.packed)));
        self.packed = (self.packed * (room / self.room)).max(1.0 - of.of.packs);
    }

    /// How hard it pushes each way, in pascals of the room it had at first.
    pub fn stress(&self, of: &Bearing) -> Mat3 {
        let askew = self.form.askew().times(of.shear);
        let even = Even {
            on: askew.on + self.lags.on - of.press(self.room),
            off: askew.off + self.lags.off,
        };
        even.whole()
    }

    /// Lets it resist no more than what lies still does.
    pub fn calm(&mut self) {
        self.lags = Even::default();
    }
}
