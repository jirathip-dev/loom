use loom_film::soft;
use loom_physics::{Quat, Vec3};

use super::cast::Toy;
use super::form::eased;

pub(crate) const SECS: f32 = 8.0;
pub(crate) const BEFORE: f32 = 1.5;
pub(crate) const RAIN: [f32; 2] = [3.4, 6.4];
pub(crate) const SPLASH: f32 = 4.5;
pub(crate) const ROLLS: f32 = 1.9;

type Keys<const N: usize> = &'static [(f32, [f32; N])];

fn keyed<const N: usize>(keys: Keys<N>, at: f32) -> [f32; N] {
    let mut now = keys.first().map_or([0.0; N], |own| own.1);
    for ((from, one), (to, next)) in keys.iter().zip(keys.iter().skip(1)) {
        if at > *from {
            let share = soft((at - from) / (to - from));
            now = *one;
            for (own, next) in now.iter_mut().zip(next) {
                *own += (next - *own) * share;
            }
        }
    }
    now
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    lean: f32,
    bow: f32,
    turn: f32,
    tilt: f32,
    nod: f32,
    arms: [f32; 2],
    squash: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Mien {
    pub gaze: [f32; 2],
    pub shut: f32,
    pub open: f32,
    pub smile: f32,
}

const FIRST: Keys<8> = &[
    (0.0, [0.015, 0.0, 0.1, 0.0, 0.0, 1.0, 0.1, 0.0]),
    (1.0, [0.0, 0.0, 0.45, 0.05, -0.05, 1.0, 0.1, 0.0]),
    (2.5, [0.225, 0.03, 0.3, 0.12, 0.05, 1.22, 0.35, 0.05]),
    (3.4, [0.225, 0.02, 0.2, 0.16, 0.0, 1.165, 0.4, 0.05]),
    (4.0, [0.217, 0.0, 0.1, 0.1, -0.22, 1.33, 0.35, 0.02]),
    (4.55, [0.217, 0.0, 0.1, 0.1, -0.2, 1.33, 0.35, 0.0]),
    (4.8, [0.195, 0.08, 0.3, 0.02, 0.18, 1.22, 0.55, 0.16]),
    (5.6, [0.225, 0.02, 0.4, 0.14, 0.02, 1.22, 0.4, 0.04]),
    (6.6, [0.232, 0.02, 0.3, 0.2, 0.05, 1.22, 0.4, 0.06]),
    (8.0, [0.045, 0.0, 0.15, 0.04, 0.0, 1.11, 0.15, 0.0]),
];

const SECOND: Keys<8> = &[
    (0.0, [-0.015, 0.0, 0.0, 0.0, 0.02, 0.1, 0.1, 0.0]),
    (1.2, [0.0, 0.0, -0.35, -0.04, 0.0, 0.1, 0.1, 0.0]),
    (2.7, [-0.15, 0.02, -0.2, -0.1, 0.05, 0.3, 0.15, 0.05]),
    (3.1, [-0.15, 0.02, 0.1, -0.08, 0.05, 0.3, 0.3, 0.04]),
    (3.5, [-0.18, 0.04, 0.5, -0.04, 0.16, 0.3, 0.55, 0.08]),
    (4.4, [-0.165, 0.03, 0.3, -0.06, 0.1, 0.3, 0.4, 0.05]),
    (4.75, [-0.15, 0.1, 0.1, 0.02, 0.2, 0.55, 0.7, 0.2]),
    (5.6, [-0.165, 0.0, -0.4, -0.12, 0.0, 0.3, 0.3, 0.04]),
    (6.6, [-0.165, 0.02, -0.25, -0.18, 0.04, 0.3, 0.2, 0.06]),
    (8.0, [-0.03, 0.0, -0.1, -0.03, 0.0, 0.15, 0.1, 0.0]),
];

const FIRST_FACE: Keys<4> = &[
    (0.0, [0.0, 0.0, 0.0, 0.4]),
    (0.8, [0.6, 0.0, 0.0, 0.6]),
    (2.4, [0.5, -0.1, 0.0, 1.0]),
    (3.5, [0.2, 0.1, 0.1, 0.8]),
    (4.0, [0.0, 0.7, 0.45, 0.3]),
    (4.5, [0.2, 0.6, 0.5, 0.2]),
    (4.75, [0.7, -0.3, 1.0, 0.0]),
    (5.5, [0.7, 0.0, 0.3, 0.9]),
    (6.5, [0.4, 0.0, 0.0, 1.0]),
    (8.0, [0.0, 0.0, 0.0, 0.7]),
];

const SECOND_FACE: Keys<4> = &[
    (0.0, [0.3, 0.0, 0.0, 0.2]),
    (1.1, [-0.6, 0.0, 0.0, 0.5]),
    (2.7, [-0.4, 0.0, 0.0, 0.9]),
    (3.2, [0.7, -0.4, 0.3, 0.4]),
    (4.3, [0.6, -0.4, 0.2, 0.5]),
    (4.7, [0.5, 0.2, 1.0, 0.0]),
    (5.6, [-0.7, 0.1, 0.5, 0.8]),
    (6.6, [-0.4, 0.0, 0.1, 1.0]),
    (8.0, [0.0, 0.0, 0.0, 0.6]),
];

const BLINKS: [&[f32]; 2] = [&[0.5, 2.2, 3.7, 4.85, 6.4], &[1.3, 2.9, 4.9, 5.9, 7.3]];
const BLINK: f32 = 0.11;
const LEVEL: f32 = 0.5;

pub(crate) fn pose(who: usize, at: f32) -> Pose {
    let keys = if who == 0 { FIRST } else { SECOND };
    let [lean, bow, turn, tilt, nod, left, right, squash] = keyed(keys, at);
    Pose {
        lean,
        bow,
        turn,
        tilt,
        nod,
        arms: [left - LEVEL, right - LEVEL],
        squash,
    }
}

pub(crate) fn mien(who: usize, at: f32) -> Mien {
    let keys = if who == 0 { FIRST_FACE } else { SECOND_FACE };
    let [x, y, open, smile] = keyed(keys, at);
    let blinks = BLINKS.get(who).copied().unwrap_or_default().iter();
    let shut = blinks.map(|own| 1.0 - eased(0.0, BLINK, (at - own).abs()));
    Mien {
        gaze: [x, y],
        shut: shut.fold(0.0, f32::max),
        open,
        smile,
    }
}

impl Pose {
    pub(crate) fn hold(&self, toy: &Toy) -> Quat {
        let hand = toy.arm.mirrored().to;
        let up = self.place(toy, hand + Vec3::Y * 0.004) - self.place(toy, hand - Vec3::Y * 0.004);
        Quat::from_rotation_arc(Vec3::Y, up.normalize_or(Vec3::Y))
    }

    pub(crate) fn place(&self, toy: &Toy, at: Vec3) -> Vec3 {
        let mut at = at;
        for (side, raised) in [-1.0, 1.0].into_iter().zip(self.arms) {
            let arm = if side < 0.0 {
                toy.arm.mirrored()
            } else {
                toy.arm
            };
            let along = arm.to - arm.from;
            let far = (at - arm.from).dot(along) / along.length_squared();
            let [own, others] = [true, false].map(|wanted| {
                let lumps = toy.lumps().filter(|own| (*own == arm) == wanted);
                lumps.map(|own| own.off(at)).fold(f32::MAX, f32::min)
            });
            let share = eased(-0.1, 0.5, far) * eased(0.0, arm.radius * 0.6, others - own);
            let turn = Quat::from_rotation_z(side * raised * share);
            at = arm.from + turn * (at - arm.from);
        }
        let share = eased(toy.neck - toy.blend, toy.neck + toy.blend, at.y);
        let head = Quat::from_rotation_z(-self.tilt * share)
            * Quat::from_rotation_y(self.turn * share)
            * Quat::from_rotation_x(self.nod * share);
        let neck = Vec3::Y * toy.neck;
        at = neck + head * (at - neck);
        let wider = (1.0 - self.squash).sqrt().recip();
        at *= Vec3::new(wider, 1.0 - self.squash, wider);
        let up = (at.y / toy.neck).clamp(0.0, 1.0);
        let up = up * up * (1.5 - 0.5 * up);
        let body = Quat::from_rotation_z(-self.lean * up) * Quat::from_rotation_x(self.bow * up);
        body * at
    }
}

#[cfg(test)]
mod tests {
    use super::{BEFORE, Pose, SECS, mien, pose};
    use crate::proof::cast::{long_limbed, round};
    use loom_physics::Vec3;

    fn all() -> impl Iterator<Item = (usize, f32)> {
        let times = (0..=950_u16).map(|own| f32::from(own) * 0.01 - BEFORE);
        times.flat_map(|at| [(0, at), (1, at)])
    }

    #[test]
    fn a_pose_never_jumps() {
        for cast in [round(), long_limbed()] {
            for (who, at) in all().filter(|(_, at)| *at < SECS) {
                let toy = &cast.toys[who];
                let top = toy.head.to + Vec3::Y * toy.head.radius;
                for place in [top, toy.arm.to, toy.arm.mirrored().to] {
                    let [now, next] = [at, at + 0.01].map(|at| pose(who, at).place(toy, place));
                    let speed = now.distance(next) / 0.01;
                    assert!(
                        speed < 0.8,
                        "toy {who}, {} m apart, at {at}: {speed} m/s",
                        cast.apart
                    );
                }
            }
        }
    }

    #[test]
    fn a_toy_that_does_nothing_is_as_it_was_made() {
        let still = Pose {
            lean: 0.0,
            bow: 0.0,
            turn: 0.0,
            tilt: 0.0,
            nod: 0.0,
            arms: [0.0; 2],
            squash: 0.0,
        };
        for toy in round().toys.iter().chain(&long_limbed().toys) {
            for lump in toy.lumps() {
                assert!(still.place(toy, lump.to).distance(lump.to) < 1e-6);
            }
        }
    }

    #[test]
    fn eyes_look_about_and_shut_and_mouths_open_and_smile() {
        for who in [0, 1] {
            let own = all().filter(|(one, at)| *one == who && *at >= 0.0);
            let own: Vec<_> = own.map(|(_, at)| mien(who, at)).collect();
            let span = |of: fn(&super::Mien) -> f32| {
                let each = own.iter().map(of);
                each.clone().fold(f32::MIN, f32::max) - each.fold(f32::MAX, f32::min)
            };
            assert!(span(|own| own.gaze[0]) > 0.5 && span(|own| own.gaze[1]) > 0.4);
            assert!(span(|own| own.shut) > 0.9 && span(|own| own.open) > 0.9);
            assert!(span(|own| own.smile) > 0.7);
        }
    }
}
