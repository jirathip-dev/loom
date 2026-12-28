use super::six::{Both, NONE, Six};
use glam::{DMat3, DQuat, DVec3};

const SMALL: f64 = 0.02;

/// A place of a bendy thing as the solver moves it.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: DVec3,
    pub turn: DQuat,
    pub speed: Both<DVec3>,
}

impl Place {
    pub fn on(&self, h: f64) -> Self {
        let turn = turn_by(self.speed.turns * h) * self.turn;
        Self {
            at: self.at + self.speed.goes * h,
            turn: turn.normalize(),
            speed: self.speed,
        }
    }
}

/// How two places next to each other are tied: from each to where they are joined, how the second is turned against the first when nothing bends them, how the tie lies in the first, and what resists being pulled apart and bent.
#[derive(Clone, Copy, Debug)]
pub struct Tie {
    pub arms: [DVec3; 2],
    pub rest: DQuat,
    pub lies: DQuat,
    pub pulls: f64,
    pub bends: DVec3,
}

/// What a tie does to its two places: the pushes, and how they grow with the way each goes.
pub struct Strain {
    pub pushes: [Both<DVec3>; 2],
    pub own: [Six; 2],
    pub tie: Six,
}

/// What crosses with `of`, from the left.
pub fn skew(of: DVec3) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(0.0, of.z, -of.y),
        DVec3::new(-of.z, 0.0, of.x),
        DVec3::new(of.y, -of.x, 0.0),
    )
}

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// The way from one turn to another, about the shorter side.
pub fn between(from: DQuat, to: DQuat) -> DVec3 {
    let by = to * from.inverse();
    let by = if by.w < 0.0 { -by } else { by };
    if by.xyz().length_squared() > SMALL * by.w * by.w {
        return by.to_scaled_axis();
    }
    let flat = by.xyz() / by.w;
    let square = flat.length_squared();
    flat * (2.0 * series(square, |i| 1.0 / (2.0 * i + 1.0), -1.0))
}

fn series(square: f64, share: impl Fn(f64) -> f64, sign: f64) -> f64 {
    let each = [8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0, 0.0].into_iter();
    each.fold(0.0, |sum, i| sum * square * sign + share(i))
}

/// The turn that goes `by` radians about its own way. Most turns of a part of a step are small, and cost a few terms.
pub fn turn_by(by: DVec3) -> DQuat {
    let square = by.length_squared() * 0.25;
    if square > SMALL {
        return DQuat::from_scaled_axis(by);
    }
    let sine =
        1.0 - square / 6.0 * (1.0 - square / 20.0 * (1.0 - square / 42.0 * (1.0 - square / 72.0)));
    let cosine =
        1.0 - square / 2.0 * (1.0 - square / 12.0 * (1.0 - square / 30.0 * (1.0 - square / 56.0)));
    let flat = by * (0.5 * sine);
    DQuat::from_xyzw(flat.x, flat.y, flat.z, cosine)
}

fn stands(arm: DVec3, pull: DVec3) -> DMat3 {
    let along = arm.dot(pull);
    if along <= 0.0 {
        return DMat3::ZERO;
    }
    let most = f64::midpoint(along, arm.length() * pull.length());
    DMat3::from_diagonal(DVec3::splat(most)) - (outer(arm, pull) + outer(pull, arm)) * 0.5
}

impl Tie {
    fn arms(&self, [one, next]: [&Place; 2]) -> [DVec3; 2] {
        [one.turn * self.arms[0], next.turn * self.arms[1]]
    }

    /// The strain of two places a time `h` on. How far they are pulled apart there counts from their arms as they lie `now`, as `Bent::lay` moves them so; how far they are bent, from how they lie `then`.
    pub fn strain(&self, now: [&Place; 2], places: [&Place; 2], h: f64) -> Strain {
        let [one, next] = self.arms(now);
        let speed = |of: &Place, arm: DVec3| of.speed.goes + of.speed.turns.cross(arm);
        let parts = speed(now[1], next) - speed(now[0], one);
        let held = (now[1].at + next - now[0].at - one) * self.pulls;
        let pull = held + parts * (h * self.pulls);
        let straight = places[0].turn * self.rest;
        let bent = between(straight, places[1].turn);
        let half = turn_by(bent * 0.5) * places[0].turn * self.lies;
        let axes = DMat3::from_quat(half);
        let bends = axes * DMat3::from_diagonal(self.bends) * axes.transpose();
        let wrung = bends * bent;
        let (one_by, next_by) = (skew(one), skew(next));
        let even = DMat3::from_diagonal(DVec3::splat(self.pulls));
        let stands = [stands(one, held), stands(next, -held)];
        let [holds, holds_next] =
            [(stands[0], now[0]), (stands[1], now[1])].map(|(by, own)| by * own.speed.turns * h);
        let own = |by: DMat3, stands: DMat3| Six {
            goes: [even, by * -self.pulls],
            turns: [by * self.pulls, by * by * -self.pulls + bends + stands],
        };
        Strain {
            pushes: [
                Both {
                    goes: pull,
                    turns: one.cross(pull) + wrung - holds,
                },
                NONE - Both {
                    goes: pull,
                    turns: next.cross(pull) + wrung + holds_next,
                },
            ],
            own: [own(one_by, stands[0]), own(next_by, stands[1])],
            tie: Six {
                goes: [even * -1.0, next_by * self.pulls],
                turns: [one_by * -self.pulls, one_by * next_by * self.pulls - bends],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Place, Tie, between, turn_by};
    use crate::solve::six::{Both, NONE};
    use glam::{DQuat, DVec3};
    use std::f64::consts::PI;

    #[test]
    fn a_tie_grows_its_pushes_as_it_says() {
        let half = DVec3::new(0.012, 0.03, -0.007);
        let tie = Tie {
            arms: [half, -half],
            rest: DQuat::IDENTITY,
            lies: DQuat::from_rotation_z(0.4),
            pulls: 4e3,
            bends: DVec3::new(0.2, 0.7, 5.0),
        };
        let turn = DQuat::from_rotation_x(0.9);
        let place = |at| Place {
            at,
            turn,
            speed: NONE,
        };
        let places = [place(DVec3::ONE), place(DVec3::ONE + turn * (half * 2.0))];
        let still = tie.strain([&places[0], &places[1]], [&places[0], &places[1]], 1e-6);
        let small = 1e-6;
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            for (goes, turns) in [(axis, DVec3::ZERO), (DVec3::ZERO, axis)] {
                let by = Both { goes, turns };
                for moved in [0, 1] {
                    let mut places = places;
                    places[moved].speed = by;
                    let ahead = places.map(|own| own.on(small));
                    let (places, ahead) = (places.each_ref(), ahead.each_ref());
                    let now = tie.strain(places, ahead, small);
                    for pushed in [0, 1] {
                        let said = match (pushed, moved) {
                            (0, 1) => still.tie * by,
                            (1, 0) => still.tie.flipped() * by,
                            _ => still.own[pushed] * by,
                        };
                        let push = now.pushes[pushed] - still.pushes[pushed];
                        let off = [
                            push.goes / small + said.goes,
                            push.turns / small + said.turns,
                        ];
                        let off = off[0].length() + off[1].length();
                        assert!(off < 0.05, "{pushed} for {moved} {by:?}: {off}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_turn_found_by_a_few_terms_is_the_turn() {
        let way = DVec3::new(0.3, -0.8, 0.5).normalize();
        for angle in [0.0, 1e-9, 1e-3, 0.1, 0.27, 0.29, 1.0, 3.1] {
            let turn = turn_by(way * angle);
            let whole = DQuat::from_axis_angle(way, angle);
            assert!((turn - whole).length() < 1e-9, "{angle}: {turn} {whole}");
            let from = DQuat::from_rotation_x(0.4);
            for turn in [turn, -turn] {
                let back = between(from, turn * from);
                assert!(back.distance(way * angle) < 1e-9, "{angle}: {back}");
            }
        }
    }

    #[test]
    fn a_half_turn_is_found_about_its_own_axis() {
        for axis in [DVec3::X, DVec3::Y, DVec3::Z, DVec3::ONE.normalize()] {
            for w in [0.0, -0.0, 1e-300, -1e-300, 1e-17, -1e-17] {
                for side in [1.0, -1.0] {
                    let turn = DQuat::from_vec4((axis * side).extend(w));
                    let by = between(DQuat::IDENTITY, turn);
                    assert!((by.length() - PI).abs() < 1e-9, "{axis} {w}: {by}");
                    assert!(by.cross(axis).length() < 1e-9, "{axis} {w}: {by}");
                }
            }
        }
        assert_eq!(between(DQuat::IDENTITY, DQuat::IDENTITY), DVec3::ZERO);
    }
}
