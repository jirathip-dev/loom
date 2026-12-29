use super::stretch::turned;
use super::{FITS, Soft};
use crate::shape::FURTHEST;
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
        let (mut whole, mut from, mut at) = (0.0, Vec3::ZERO, Vec3::ZERO);
        for ((rest, now), (pin, mass)) in each() {
            let by = if pinned { pin } else { mass };
            whole += by;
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
        self.at + self.turn * (rest - self.from)
    }
}
