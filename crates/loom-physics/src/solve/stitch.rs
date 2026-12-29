use super::dab::{HERTZ, most};
use super::ends::{End, Field};
use super::pace::of_late;
use super::{Soft as Springy, Step, over};
use crate::soft::{Load, Seam};
use glam::{Mat3, Vec3};

const DAMPING: f32 = 2.0;
const SEWN: f32 = 20.0;
const DRAWN: f32 = 0.2;

fn weight(field: &Field, ends: [End; 2]) -> Option<Mat3> {
    let moved = |way: Vec3| field.moves(ends[0], way) + field.moves(ends[1], way);
    let give = Mat3::from_cols(moved(Vec3::X), moved(Vec3::Y), moved(Vec3::Z));
    let size = give.determinant();
    (size > 0.0 && size.is_finite()).then(|| give.inverse())
}

impl Seam {
    pub fn refit(&mut self, h: f32) {
        self.pulled = self.bore.unwrap_or(Vec3::ZERO) * h;
        for taut in &mut self.taut {
            taut.pushed = taut.bore.unwrap_or(Vec3::ZERO).length() * h;
        }
    }

    fn stays(&self, strides: bool) -> [Option<([End; 2], f32)>; 2] {
        let [one, other] = self.live;
        let [first, second] = self.posed;
        let [own, next] = self.strides.map(|goes| goes == strides);
        [
            first
                .filter(|_| next)
                .map(|(end, gives)| ([other, end], gives)),
            second
                .filter(|_| own)
                .map(|(end, gives)| ([one, end], gives)),
        ]
    }

    /// Whether either is a cloth, which goes in strides.
    pub fn thin(&self) -> bool {
        self.strides.contains(&true)
    }

    pub fn remember(&mut self, step: &Step) {
        self.bore = Some(of_late(self.bore, self.pulled, step));
        for taut in &mut self.taut {
            taut.bore = Some(of_late(taut.bore, Vec3::X * taut.pushed, step));
        }
        let taut = self.taut.iter().map(|taut| taut.bore);
        let mut bore = taut.chain([self.bore, Some(self.pulled)]).flatten();
        if !bore.all(Vec3::is_finite) {
            (self.pulled, self.bore, self.taut) = (Vec3::ZERO, None, Default::default());
        }
    }

    pub fn warm(&self, field: &mut Field) {
        if !self.thin() {
            field.part(self.live, self.pulled);
        }
        for (taut, stay) in self.taut.iter().zip(self.stays(false)) {
            if let Some((ends, _)) = stay {
                let way = field.apart(ends).normalize_or_zero();
                field.part(ends, -way * taut.pushed);
            }
        }
    }

    pub fn solve(&mut self, field: &mut Field, step: &Step, biased: bool) {
        let ends = self.live;
        let firm = if biased {
            Springy::new(HERTZ.min(0.25 / step.h), DAMPING, step.h)
        } else {
            Springy::HARD
        };
        if !self.thin() {
            let Some(mass) = weight(field, ends) else {
                return;
            };
            let bias = (field.apart(ends) * firm.rate).clamp_length_max(SEWN);
            let by = mass * (field.parting(ends) + bias) * -firm.mass - self.pulled * firm.impulse;
            self.pulled += by;
            field.part(ends, by);
        }
        self.stay(field, step.h, biased.then_some(firm));
    }

    /// Holds the two together for one stride of a cloth, and what goes in strides where the pose of the other lets it go.
    pub fn stride(&self, field: &mut Field, on: (f32, f32, f32)) {
        let (gone, stride, h) = on;
        let ends = self.live;
        if let Some(mass) = weight(field, ends) {
            let apart = field.apart_by(ends, (gone, h));
            let bias = (apart * (DRAWN / stride)).clamp_length_max(SEWN);
            field.part(ends, mass * -(field.parting(ends) + bias));
        }
        for (ends, gives) in self.stays(true).into_iter().flatten() {
            let off = field.apart_by(ends, (gone, h)) + field.parting(ends) * stride;
            let far = off.length();
            if let Some(mass) = weight(field, ends).filter(|_| far > gives) {
                field.part(ends, mass * off * -((far - gives) / (far * stride)));
            }
        }
    }

    fn stay(&mut self, field: &mut Field, h: f32, firm: Option<Springy>) {
        let stays = self.stays(false);
        for (taut, stay) in self.taut.iter_mut().zip(stays) {
            let Some((ends, gives)) = stay else {
                *taut = Load::default();
                continue;
            };
            let apart = field.apart(ends);
            let (far, way) = (apart.length(), apart.normalize_or_zero());
            let gap = gives - far;
            let limit = most(gap, firm.is_some(), taut.pushed);
            let firm = firm.unwrap_or(Springy::HARD);
            let (bias, firm) = if gap > 0.0 {
                (gap / h, Springy::HARD)
            } else {
                ((firm.rate * gap).max(-SEWN), firm)
            };
            let speed = bias - field.parting(ends).dot(way);
            let moves = field.give(ends, way);
            if moves <= 0.0 {
                continue;
            }
            let mass = over(moves);
            let by = -mass * firm.mass * speed - firm.impulse * taut.pushed;
            let to = (taut.pushed + by).max(0.0).min(limit);
            field.part(ends, way * (taut.pushed - to));
            taut.pushed = to;
        }
    }
}
