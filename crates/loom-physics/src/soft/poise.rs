use super::stretch::turned;
use super::{FITS, Soft};
use crate::shape::FURTHEST;
use crate::turn::Turn;
use glam::{Mat3, Quat, Vec3};

const PINS: f32 = 1000.0;

/// Where a cloth would be if it had kept its form: as its pins hold it, turned about them as the rest of it hangs, or as near as it lies if it has none.
pub struct Poise {
    from: Vec3,
    at: Vec3,
    turn: Quat,
}

impl Poise {
    /// None if it is no cloth, or if it has a pose to be told by. A pose that it may go any way from holds nothing, so it is told as if it had none.
    pub fn of(soft: &Soft) -> Option<Self> {
        let web = soft.web()?;
        let pinned = web.held.contains(&true);
        if soft.led.as_ref().is_some_and(|led| led.gives < FURTHEST) {
            return None;
        }
        let heavy = if pinned { PINS * soft.mass() } else { 0.0 };
        let weights = web.held.iter().zip(soft.masses());
        let weights = weights.map(|(held, mass)| (if *held { heavy } else { 0.0 }, *mass));
        let each = || soft.rest.iter().zip(&soft.at).zip(weights.clone());
        let near = soft.at.first().copied().unwrap_or_default();
        let told_by = |(pin, mass): (f32, f32)| if pinned { pin } else { mass };
        let whole: f32 = weights.clone().map(told_by).sum();
        let (mut from, mut at) = (Vec3::ZERO, Vec3::ZERO);
        for ((rest, now), own) in each() {
            let by = told_by(own);
            from += *rest * by;
            at += (*now - near) * by;
        }
        let (from, at) = (from / whole, near + at / whole);
        let mut form = Mat3::ZERO;
        for ((rest, now), (pin, mass)) in each() {
            let (now, own) = ((*now - at) * (pin + mass), *rest - from);
            form += Mat3::from_cols(now * own.x, now * own.y, now * own.z);
        }
        let turn = turned(form, soft.turn, FITS);
        Some(Self { from, at, turn })
    }

    pub fn place(&self, rest: Vec3) -> Vec3 {
        self.at + self.turn.turns(rest - self.from)
    }
}

#[cfg(test)]
mod tests {
    use super::Poise;
    use crate::{Cloth, Soft};
    use glam::{Quat, Vec3};

    #[test]
    fn a_heavy_cloth_is_turned_as_its_pins_say_and_about_few_as_it_hangs() {
        let of = Cloth {
            weight: 1000.0,
            grain: 0.1,
            ..Cloth::default()
        };
        let corners = [Vec3::X + Vec3::Z, Vec3::X, Vec3::Z, Vec3::ZERO];
        let [a, b, c, d] = corners;
        let turn = Quat::from_rotation_x(1.0);
        for (pins, told, sags) in [(3, 3, 1.0), (2, 4, 0.0), (1, 4, 0.0)] {
            let mut soft = Soft::cloth([[d, c, a, b]], of);
            for pin in &corners[..pins] {
                soft.hold(*pin);
            }
            let hung = |at: Vec3| Vec3::X * 1000.0 + turn * at;
            for at in &mut soft.at {
                *at = hung(at.with_y(sags * (at.x - 1.0) * (1.0 - at.z)));
            }
            let poise = Poise::of(&soft).unwrap();
            for corner in &corners[..told] {
                let off = poise.place(*corner - soft.origin).distance(hung(*corner));
                assert!(off < 0.002, "{corner} is off by {off} on {pins} pins");
            }
        }
    }
}
