use super::bind::pick;
use super::{Bound, Soft};
use crate::puts;
use crate::shape::{FURTHEST, at_most, held_in};
use crate::solve::FASTEST;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

const ALIKE: f32 = 0.001;
const OUTWARD: f32 = 0.5;

/// The pose a caller leads a soft piece along, a step at a time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Led {
    pub from: Vec<Vec3>,
    pub to: Vec<Vec3>,
    pub speeds: Vec<Vec3>,
    pub gives: f32,
    pub asked: bool,
}

/// `speed`, held to what anything may have by itself, or to that much beside a pose that goes at `posed`: a pose may go as fast as it likes and takes along what it holds.
pub fn paced(speed: Vec3, posed: Vec3) -> Vec3 {
    if at_most(speed, FASTEST) == speed {
        return speed;
    }
    posed + at_most(speed - posed, FASTEST)
}

impl Soft {
    pub(crate) fn posed_speeds(&self) -> impl Iterator<Item = Vec3> {
        let posed = self.led.as_ref().map(|led| led.speeds.as_slice());
        let still = std::iter::repeat(Vec3::ZERO);
        posed.unwrap_or(&[]).iter().copied().chain(still)
    }

    pub(crate) fn lead(&mut self, pose: &dyn Fn(Vec3) -> Vec3, gives: f32) {
        let pose = |own: Vec3| pose(self.origin + own);
        let to: Vec<Vec3> = match &self.row {
            Some(row) => row.posed(&self.rest, &pose),
            None => self.rest.iter().copied().map(pose).collect(),
        };
        if gives.is_nan() || !to.iter().all(|at| at.is_finite()) {
            return;
        }
        let to: Vec<Vec3> = to.into_iter().map(held_in).collect();
        let gives = gives.clamp(0.0, FURTHEST);
        if let Some(led) = &mut self.led {
            (led.to, led.gives, led.asked) = (to, gives, true);
            return;
        }
        let far = match &self.row {
            Some(row) => row.gone(&self.at, &to) > gives,
            None => self.at.iter().zip(&to).any(|(a, b)| a.distance(*b) > gives),
        };
        if far {
            self.at.clone_from(&to);
            self.forget_gone();
            self.speeds.fill(Vec3::ZERO);
            self.put = true;
            self.puts = puts::NONE;
        }
        for cell in &mut self.cells {
            cell.turn = Quat::IDENTITY;
        }
        let from = if self.row.is_some() || self.web.is_some() {
            &self.at
        } else {
            &to
        };
        let from = from.clone();
        if let Some(row) = self.row.as_mut().filter(|_| far) {
            row.face(&to);
        }
        self.led = Some(Led {
            from,
            to,
            speeds: vec![Vec3::ZERO; self.rest.len()],
            gives,
            asked: true,
        });
    }

    pub(crate) fn follow(&mut self, dt: f32) {
        let Some(led) = &mut self.led else {
            return;
        };
        if !std::mem::take(&mut led.asked) {
            self.led = None;
            for cell in &mut self.cells {
                cell.turn = self.turn;
            }
            return;
        }
        let ways = led.from.iter().zip(&led.to);
        let to = ways.map(|(from, to)| (*to - *from) / dt);
        let goes = if self.row.is_some() || self.web.is_some() {
            0.0
        } else {
            1.0
        };
        for ((own, last), to) in self.speeds.iter_mut().zip(&mut led.speeds).zip(to) {
            *own += (to - *last) * goes;
            *last = to;
        }
    }

    pub(crate) fn holds(&self, place: usize) -> bool {
        let led = || place == 0 && self.led.is_some() && !self.is_held();
        self.row().is_some_and(|row| row.holds(place)) || led()
    }

    pub(super) fn at_limit(&self, node: u32, way: Vec3) -> bool {
        self.led.as_ref().is_some_and(|led| {
            let off = pick(&self.at, node) - pick(&led.to, node);
            let far = off.length();
            led.gives <= ALIKE || (far >= led.gives - ALIKE && off.dot(way) > far * OUTWARD)
        })
    }

    pub(crate) fn ways(&self, (on, held): (&Bound, bool), dt: f32) -> [Vec3; 2] {
        let own = on.blend(&self.speeds) * dt;
        let Some(led) = &self.led else {
            return [own; 2];
        };
        let posed = on.blend(&led.to) - self.at(on);
        let off = (own - posed).clamp_length_max(led.gives);
        if held || off.length() < ALIKE {
            return [posed; 2];
        }
        [posed + off, posed]
    }
}

#[cfg(test)]
mod tests {
    use super::{ALIKE, OUTWARD};
    use crate::{Bound, Shape, Slice, Soft};
    use glam::Vec3;

    #[test]
    fn a_pose_takes_what_is_out_of_reach_and_none_that_is_no_good_counts() {
        let bar = [0.0, 1.0].map(|x| Slice {
            at: Vec3::X * x,
            wide: 0.1,
            thick: 0.1,
        });
        let ball = [Shape::Ball { radius: 0.1 }];
        for mut soft in [
            Soft::stuffed(ball, 0.1),
            Soft::bendy(bar, Vec3::Y, 500.0, 4),
        ] {
            soft.throw(Vec3::X, Vec3::ZERO);
            let thrown = soft.speeds.clone();
            soft.lead(&|at| at, 0.0);
            assert_eq!(soft.speeds, thrown, "it was there");
            soft.lead(&|at| at - Vec3::X, 1.0);
            let led = soft.led.clone();
            soft.lead(&|_| Vec3::NAN, 0.5);
            soft.lead(&|at| at, f32::NAN);
            assert_eq!(soft.led, led);
            assert!(soft.at_limit(0, Vec3::X));
            assert!(!soft.at_limit(0, Vec3::X * OUTWARD));
        }
    }

    #[test]
    fn a_place_goes_by_itself_as_far_from_its_pose_as_it_may() {
        let mut soft = Soft::stuffed([Shape::Ball { radius: 0.1 }], 0.1);
        soft.lead(&|at| at, 0.5);
        let mut on = Bound::default();
        on.shares[0] = 1.0;
        for (speed, held, off) in [
            (2.0, false, 0.5),
            (ALIKE, false, ALIKE),
            (ALIKE * 0.5, false, 0.0),
            (2.0, true, 0.0),
        ] {
            soft.speeds.fill(Vec3::X * speed);
            let ways = soft.ways((&on, held), 1.0);
            assert_eq!(ways, [Vec3::X * off, Vec3::ZERO], "{speed} {held}");
        }
    }
}
