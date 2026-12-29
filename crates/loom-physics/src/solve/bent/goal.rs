use super::super::link::{Place, between, turn_by};
use super::super::six::Both;
use super::places;
use crate::soft::{Led, Row};
use glam::{DVec2, DVec3, Vec3};
use std::f64::consts::TAU;

const HALF: f64 = 3.1;
const ASIDE: f64 = 0.0005;

/// The way that one place of a bendy thing goes in a pose: straight on, and turning evenly.
pub struct Goal {
    pub from: Place,
    to: Place,
    by: DVec3,
}

fn sine(of: f64) -> f64 {
    DVec2::from_angle(of).y
}

fn slope(of: f64) -> f64 {
    let own = DVec2::from_angle(of);
    own.y / own.x
}

impl Goal {
    pub fn at(&self, share: f64) -> Place {
        Place {
            at: self.from.at.lerp(self.to.at, share),
            turn: (turn_by(self.by * share) * self.from.turn).normalize(),
            speed: self.from.speed,
        }
    }

    fn aside(&self) -> [DVec3; 2] {
        let way = self.to.at - self.from.at;
        let along = way.project_onto_normalized(self.about());
        [along, way - along]
    }

    fn about(&self) -> DVec3 {
        self.by.normalize_or(DVec3::Y)
    }

    fn half(&self) -> f64 {
        self.by.length() * 0.5
    }

    fn round(&self, share: f64) -> Place {
        let (half, own) = (self.half(), self.at(share));
        if half == 0.0 {
            return own;
        }
        let [along, aside] = self.aside();
        let chord = turn_by(self.about() * (half * (share - 1.0))) * aside;
        let at = along * share + chord * (sine(half * share) / sine(half));
        Place {
            at: self.from.at + at,
            ..own
        }
    }

    fn off(&self, arm: DVec3) -> f64 {
        let half = self.half();
        if half == 0.0 {
            return 0.0;
        }
        let [_, aside] = self.aside();
        let middle = (aside + self.about().cross(aside) / slope(half)) * 0.5;
        self.about().cross(arm - middle).length()
    }

    fn bulge(&self) -> f64 {
        let [_, aside] = self.aside();
        aside.length() * 0.5 * slope(self.by.length() * 0.25)
    }
}

fn alike(by: DVec3, last: DVec3) -> DVec3 {
    let other = by - by.normalize_or_zero() * TAU;
    let nearer = other.distance_squared(last) < by.distance_squared(last);
    if by.length() > HALF && nearer {
        other
    } else {
        by
    }
}

pub fn goals(row: &Row, led: &Led, dt: f64) -> Vec<Goal> {
    let [from, to] = [&led.from, &led.to].map(|all| places(row, all, &row.turned(all)));
    let mut last = DVec3::ZERO;
    let each = from.into_iter().zip(to).map(|(from, to)| {
        let by = alike(between(from.turn, to.turn), last);
        last = by;
        let speed = Both {
            goes: (to.at - from.at) / dt,
            turns: by / dt,
        };
        let [from, to] = [from, to].map(|end| Place { speed, ..end });
        Goal { from, to, by }
    });
    each.collect()
}

/// The whole way that a pose takes a bendy thing in one step.
pub struct Path(Vec<Goal>);

impl Path {
    pub fn of(row: &Row, led: &Led) -> Self {
        Self(goals(row, led, 1.0))
    }

    /// Where its points are once `share` of the way is gone.
    pub fn at(&self, row: &Row, share: f64) -> Vec<Vec3> {
        let each = self.0.iter().map(|goal| goal.round(share));
        let each = each.flat_map(|own| row.points(own.at.as_vec3(), own.turn.as_quat()));
        each.collect()
    }

    /// In how many parts all of its outside goes near enough to straight on in each: `rest` is where its points are at rest.
    pub fn parts(&self, row: &Row, rest: &[Vec3]) -> f64 {
        let middles: Vec<Vec3> = Row::middles(rest).collect();
        let each = row.sides().filter_map(|(place, side)| {
            let (goal, middle) = (self.0.get(place)?, middles.get(place)?);
            let arm = goal.from.turn * (side.blend(rest) - *middle).as_dvec3();
            Some(goal.by.length() * (goal.off(arm) / (8.0 * ASIDE)).sqrt())
        });
        each.fold(1.0, f64::max).ceil()
    }

    /// The box that it all stays in on its way.
    pub fn bounds(&self, row: &Row) -> [Vec3; 2] {
        let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let each = self.0.iter().zip(&row.rooms);
        each.fold(start, |[low, high], (goal, room)| {
            let [from, to] = [goal.from.at, goal.to.at].map(DVec3::as_vec3);
            let far = room.length() + DVec3::splat(goal.bulge()).as_vec3();
            [low.min(from.min(to) - far), high.max(from.max(to) + far)]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::link::{Place, turn_by};
    use super::super::super::six::NONE;
    use super::{Goal, HALF, Path, alike};
    use crate::{Slice, Soft};
    use glam::{DVec3, Quat, Vec3};
    use std::f64::consts::PI;

    #[test]
    fn a_place_goes_round_what_it_turns_about_and_on_along_it() {
        let ways = [DVec3::X, DVec3::new(0.6, 0.0, 0.8)];
        for (about, way) in [DVec3::ZERO, DVec3::new(0.3, -2.0, 1.0)]
            .into_iter()
            .zip(ways)
        {
            for angle in [0.0, 1e-12, 1e-6, 0.4, PI * 0.5, PI, PI + 0.04] {
                let start = DVec3::new(0.1, 0.3, -0.2);
                let on = |share: f64| Place {
                    at: about + turn_by(way * (angle * share)) * (start - about) + way * share,
                    turn: turn_by(way * (angle * share)),
                    speed: NONE,
                };
                let goal = Goal {
                    from: on(0.0),
                    to: on(1.0),
                    by: way * angle,
                };
                let arm = DVec3::new(0.05, -0.1, 0.02);
                let round = (way.cross(start + arm - about)).length();
                if angle > 0.1 {
                    assert!((goal.off(arm) - round).abs() < 1e-9, "{angle}");
                }
                for share in [0.0, 0.2, 0.5, 0.9, 1.0] {
                    let (own, told) = (goal.round(share), on(share));
                    let which = format!("{angle} about {about}, {share} of the way");
                    assert!(own.at.distance(told.at) < 1e-9, "{which}: {}", own.at);
                    assert!(own.turn.angle_between(told.turn) < 1e-6, "{which}");
                    let straight = goal.at(share).at.distance(own.at);
                    assert!(straight <= goal.bulge() + 1e-9, "{which}: {straight}");
                    let least = if (share - 0.5).abs() < 0.01 {
                        goal.bulge() - 1e-9
                    } else {
                        0.0
                    };
                    assert!(straight >= least, "{which}: {straight}");
                }
            }
        }
    }

    #[test]
    fn a_far_way_bends_aside_only_as_much_as_it_turns() {
        for far in [0.001, 1.0, 1e3, 1e6] {
            for angle in [0.0, 1e-200, 1e-12, 1e-9, 2e-9, 1e-6, 1e-3] {
                let [from, to] = [0.0, far].map(|x| Place {
                    at: DVec3::X * x,
                    turn: turn_by(DVec3::ZERO),
                    speed: NONE,
                });
                let by = DVec3::Y * angle;
                let goal = Goal { from, to, by };
                for share in [0.0, 0.25, 0.5, 1.0] {
                    let aside = far * angle * share * (1.0 - share) * 0.5;
                    let told = DVec3::new(far * share, 0.0, aside);
                    let off = goal.round(share).at.distance(told);
                    assert!(off <= far * (angle * angle + 1e-15), "{far} by {angle}");
                }
                let bent = if angle > 1e-100 { far } else { 0.0 };
                assert!((angle * goal.off(DVec3::ZERO) - bent).abs() <= far * 1e-6);
            }
        }
    }

    #[test]
    fn places_side_by_side_make_a_half_turn_the_same_way_round() {
        let half = DVec3::X * PI;
        for by in [half, -half, half * 0.9999, half * -0.9999] {
            assert_eq!(alike(by, DVec3::ZERO), by);
            for last in [half, -half] {
                let own = alike(by, last);
                assert!(own.distance(last) < 1e-3, "{by} beside {last}: {own}");
            }
        }
        for small in [DVec3::X * 0.1, DVec3::X * HALF] {
            assert_eq!(alike(small, -half), small);
        }
    }

    #[test]
    fn a_path_is_in_as_many_parts_wherever_its_own_space_begins() {
        let bar = [0.0, 1.0].map(|x| Slice {
            at: Vec3::X * x,
            wide: 0.1,
            thick: 0.1,
        });
        let mut soft = Soft::bendy(bar, Vec3::Y, 500.0, 4);
        soft.lead(&|at| Quat::from_rotation_z(2.0) * at, 9.0);
        let (row, led) = (soft.row().unwrap(), soft.led.as_ref().unwrap());
        let parts = [0.0, 5.0].map(|by| {
            let rest: Vec<Vec3> = soft.at.iter().map(|at| *at + by).collect();
            Path::of(row, led).parts(row, &rest)
        });
        assert!((parts[0] - parts[1]).abs() < 0.5, "{parts:?}");
    }
}
