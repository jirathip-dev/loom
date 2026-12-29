use super::DRY;
use super::fall::Air;
use super::floor::is_wall;
use super::now::Span;
use super::one::{Bed, One};
use crate::ground::STEEP;
use glam::Vec3;

const MOST: f32 = 8.0;
const SLACK: f32 = 1e-4;
const RESTS: f32 = 1.2;
const BLOCKED: f32 = 0.02;
const UPPER: f32 = 0.1;

fn went(off: Vec3, gone: Vec3) -> f32 {
    let long = gone.length_squared().max(f32::MIN_POSITIVE);
    ((off + gone).dot(gone) / long).clamp(0.0, 1.0)
}

impl Air<'_> {
    /// Lets a drop that has landed run, pushed aside by `aside`, and dry. If what it lies on ends or does not hold it, it lets go. This gives the seconds left when it does or has dried, and whether it has.
    pub fn run(&self, one: &mut One, aside: Vec3, span: Span) -> Option<(f32, bool)> {
        let wide = self.liquid.lies(one.radius)[0];
        let pushed = aside.length() > wide * RESTS * span.h;
        let aside = if pushed { aside } else { Vec3::ZERO };
        let far = one.velocity.length() * span.h + aside.length();
        let parts = (far / (wide * 0.5)).ceil().clamp(1.0, MOST);
        let (h, aside) = (span.h / parts, aside / parts);
        let ends = (span.h - span.stop) / h;
        let left = |gone: f32| span.h * ((parts - gone) / parts);
        let comes = |gone: f32| gone < parts && left(gone) >= span.stop;
        let mut gone = 0.0;
        let mut lets = None;
        let from = one.at();
        while let Some(bed) = one.bed.filter(|_| comes(gone)) {
            let whole = left(gone + 1.0) >= span.stop;
            let part = if whole {
                1.0
            } else {
                (ends - gone).clamp(0.0, 1.0)
            };
            let share = self.slide(one, &bed, aside, [h, part]);
            gone += share;
            let now = one.bed.is_none() && (whole || share <= 0.0);
            lets = now.then(|| left(gone));
            if !whole {
                break;
            }
        }
        if one.at() != from {
            one.since = 0.0;
        }
        let after = (one.radius - DRY) / self.dries.max(f32::MIN_POSITIVE);
        let dried = span.h - after.max(0.0);
        if self.dries > 0.0 && dried >= lets.unwrap_or(span.stop) {
            return Some((dried, true));
        }
        one.radius -= self.dries * h * gone;
        lets.map(|left| (left, false))
    }

    fn drop(&self, one: &mut One, (middle, by): (Vec3, Vec3), out: Vec3) {
        one.put(one.at() + (middle + by).as_dvec3());
        let rest = out * one.radius - middle;
        one.fall(self.around.free(one.at(), rest));
    }

    /// From where a drop lies to the middle of its height.
    pub fn middle(&self, one: &One, bed: &Bed) -> Vec3 {
        let high = self.liquid.lies(one.radius)[1];
        let level = bed.on.is_none() && !is_wall(bed.out);
        let out = if level { Vec3::Y } else { bed.out };
        self.around.free(one.at(), out * high * 0.5)
    }

    fn slide(&self, one: &mut One, bed: &Bed, aside: Vec3, [h, part]: [f32; 2]) -> f32 {
        let liquid = &self.liquid;
        let away = self.gravity.dot(bed.out);
        let most = liquid.holds(one.radius) / liquid.mass(one.radius);
        if away > most {
            let middle = self.middle(one, bed);
            self.drop(one, (middle, Vec3::ZERO), bed.out);
            return 0.0;
        }
        let speed = one.velocity + (self.gravity - bed.out * away) * h;
        let fast = speed.length();
        let stuck = liquid.sticks(one.radius) * h;
        let from = one.velocity;
        let (end, lasts) = if fast > stuck {
            let kept = (1.0 - stuck / fast) / (1.0 + liquid.slows(one.radius) * h);
            (speed * kept, 1.0)
        } else {
            let was = from.length().max(f32::MIN_POSITIVE);
            (Vec3::ZERO, was / (was + stuck - fast))
        };
        let runs = part.min(lasts);
        one.velocity = if runs < lasts {
            from + (end - from) * (runs / lasts)
        } else {
            end
        };
        let ran = (from + one.velocity) * (0.5 * h * runs);
        let aside = aside * part;
        if ran + aside == Vec3::ZERO {
            one.since += f64::from(h * part);
        } else {
            self.go(one, bed, (ran, aside), (most, [h, h * part]));
        }
        part
    }

    fn go(
        &self,
        one: &mut One,
        bed: &Bed,
        (ran, aside): (Vec3, Vec3),
        (most, [whole, h]): (f32, [f32; 2]),
    ) {
        let by = ran + aside;
        let middle = self.middle(one, bed);
        let gone = self.around.goes(one.at() + middle.as_dvec3(), by);
        let to = one.at() + gone.by.as_dvec3();
        for wall in &gone.walls {
            one.velocity -= wall * one.velocity.dot(*wall).min(0.0);
        }
        let turned = gone.walls.iter().any(|wall| wall.dot(bed.out) < STEEP);
        let reach = by.length() * 2.0 + SLACK;
        let Some(side) = self.around.lay(to, reach, bed) else {
            self.drop(one, (middle, gone.by), bed.out);
            return;
        };
        let leaves = one.velocity.dot(side.out);
        let round = whole.max(one.radius / one.velocity.length().max(f32::MIN_POSITIVE));
        if leaves > 0.0 && leaves / round + self.gravity.dot(side.out) > most {
            self.drop(one, (middle, gone.by), side.out);
            return;
        }
        let asked = if aside == Vec3::ZERO {
            by.length()
        } else {
            ran.length() + aside.length()
        };
        let moved = (side.at - one.at()).as_vec3();
        let blocked = moved.length() < asked * BLOCKED;
        if blocked && !(turned && self.reach(one, bed)) {
            one.velocity = Vec3::ZERO;
            one.since += f64::from(h);
            return;
        }
        if turned || bed.on.is_some() || side.on.is_some() {
            one.velocity *= went(moved - by, ran);
        }
        one.since = 0.0;
        if !blocked {
            one.put(side.at);
            let bed = side.bed();
            one.bed = Some(bed);
            self.reach(one, &bed);
        }
        let out = one.bed.map_or(side.out, |bed| bed.out);
        one.velocity -= out * one.velocity.dot(out);
    }

    fn reach(&self, one: &mut One, bed: &Bed) -> bool {
        let up = -self.gravity.normalize_or_zero();
        let middle = one.at() + self.middle(one, bed).as_dvec3();
        let other = self.around.nearest(middle, SLACK, Some(bed));
        if other.is_some_and(|side| side.out.dot(up) > bed.out.dot(up) + UPPER)
            && let Some(side) = self.around.lay(middle, SLACK, bed)
        {
            one.put(side.at);
            one.bed = Some(side.bed());
            return true;
        }
        false
    }
}
