use glam::{Quat, Vec3};
use std::f32::consts::PI;

const ALIKE: f32 = 1.0 - 2.0 * f32::EPSILON;
const SLACK: f32 = 2e-4;

/// What `glam` does with a turn by other steps on ARM than on `x86_64`, and so to other last bits: here it is the same sum on each (D11).
pub trait Turn: Copy {
    fn turns(self, at: Vec3) -> Vec3;
    fn unit(self) -> Self;
    fn is_unit(self) -> bool;
    fn mixed(self, next: Self, share: f32) -> Self;
    fn arc(from: Vec3, to: Vec3) -> Self;
}

fn dot(one: Quat, other: Quat) -> f32 {
    (one.x * other.x + one.y * other.y) + (one.z * other.z + one.w * other.w)
}

impl Turn for Quat {
    #[inline]
    fn turns(self, at: Vec3) -> Vec3 {
        let (axis, w) = (self.xyz(), self.w);
        let along = at * (w * w - axis.length_squared()) + axis * (at.dot(axis) * 2.0);
        along + axis.cross(at) * (w * 2.0)
    }

    #[inline]
    fn unit(self) -> Self {
        self * dot(self, self).sqrt().recip()
    }

    fn is_unit(self) -> bool {
        (1.0 - SLACK..=1.0 + SLACK).contains(&dot(self, self))
    }

    fn mixed(self, next: Self, share: f32) -> Self {
        let back = dot(self, next).is_sign_negative();
        let next = if back { -next } else { next };
        (self * (1.0 - share) + next * share).unit()
    }

    fn arc(from: Vec3, to: Vec3) -> Self {
        let along = from.dot(to);
        if along > ALIKE {
            Self::IDENTITY
        } else if along < -ALIKE {
            Self::from_axis_angle(from.any_orthonormal_vector(), PI)
        } else {
            let Vec3 { x, y, z } = from.cross(to);
            Self::from_xyzw(x, y, z, 1.0 + along).unit()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ALIKE, Turn, dot};
    use glam::{Mat3, Mat4, Quat, Vec3, Vec4};

    const NEAR: f32 = 2e-6;
    const OFTEN: usize = 4000;
    const SUMS: [u64; 5] = [
        0x48a0_70ef_db79_d513,
        0x268b_543e_a82f_7954,
        0xb1bd_5950_b406_ce55,
        0xa3a9_9f33_e50d_e1ea,
        0xf874_5655_223c_ef01,
    ];

    const GLAM: [u64; 4] = [
        0x9bc6_364a_a354_2a89,
        0x82a3_0216_8364_9800,
        0xaab0_2176_1239_e084,
        0xcd11_ef74_fdab_5f24,
    ];

    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            let bits = u16::try_from(self.0 >> 48).unwrap();
            f32::from(bits) / 32768.0 - 1.0 + f32::EPSILON
        }

        fn way(&mut self) -> Vec3 {
            Vec3::new(self.roll(), self.roll(), self.roll())
        }

        fn turn(&mut self) -> Quat {
            let Vec3 { x, y, z } = self.way();
            Quat::from_xyzw(x, y, z, self.roll())
        }
    }

    fn rolled() -> impl Iterator<Item = (Quat, Quat, Vec3, Vec3)> {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        (0..OFTEN).map(move |_| (dice.turn(), dice.turn(), dice.way(), dice.way()))
    }

    fn heard(seen: &mut u64, parts: impl IntoIterator<Item = f32>) {
        for part in parts {
            *seen = (*seen ^ u64::from(part.to_bits())).wrapping_mul(0x0100_0000_01b3);
        }
    }

    #[test]
    fn bug_364_a_turn_is_the_same_to_its_last_bit_on_every_processor() {
        let mut seen = [0xcbf2_9ce4_8422_2325_u64; 5];
        for (one, other, at, to) in rolled() {
            let (turn, next) = (one.unit(), other.unit());
            let arc = Quat::arc(at.normalize(), to.normalize());
            let sums = [
                turn.to_array(),
                turn.turns(at).extend(0.0).to_array(),
                turn.mixed(next, 0.3).to_array(),
                arc.to_array(),
                [dot(one, other); 4],
            ];
            for (seen, sum) in seen.iter_mut().zip(sums) {
                heard(seen, sum);
            }
        }
        assert_eq!(seen, SUMS, "{seen:#018x?}");
    }

    #[test]
    fn bug_364_what_glam_does_alike_is_the_same_to_its_last_bit_on_every_processor() {
        let mut seen = [0xcbf2_9ce4_8422_2325_u64; 4];
        for (one, other, at, to) in rolled() {
            let (turn, next) = (one.unit(), other.unit());
            let axis = at.normalize();
            let turns = [
                turn * next,
                turn.inverse(),
                turn.conjugate(),
                -turn + next * to.x - one / to.y,
                Quat::from_axis_angle(axis, to.x),
                Quat::from_scaled_axis(at),
                Quat::from_rotation_x(to.x),
                Quat::from_rotation_y(to.x),
                Quat::from_rotation_z(to.x),
                Quat::from_mat3(&Mat3::from_quat(turn)),
                (turn.as_dquat() * next.as_dquat()).as_quat(),
            ];
            let fours = [one, other].map(Vec4::from);
            let [four, next_four] = fours;
            let all = [
                four * next_four + four / next_four - four * to.x,
                four.min(next_four).max(four.abs() * 0.5),
                Vec4::splat(four.max_element() + next_four.min_element()),
            ];
            let low = four.cmplt(next_four);
            let told =
                [low.any(), low.all(), low.bitmask() == 5].map(|told| f32::from(u8::from(told)));
            let moved = Mat4::from_rotation_translation(turn, at);
            let sized = Mat4::from_scale_rotation_translation(to, next, at);
            let [seen_turns, seen_ways, seen_fours, seen_frames] = &mut seen;
            heard(seen_turns, turns.iter().flat_map(Quat::to_array));
            heard(
                seen_ways,
                [turn.to_scaled_axis(), turn.xyz()]
                    .iter()
                    .flat_map(Vec3::to_array),
            );
            heard(seen_fours, all.iter().flat_map(Vec4::to_array).chain(told));
            heard(seen_frames, (moved * sized).to_cols_array());
            heard(seen_frames, (sized * four).to_array());
        }
        assert_eq!(seen, GLAM, "{seen:#018x?}");
    }

    #[test]
    fn prop_a_turn_does_what_its_matrix_does_and_keeps_every_length() {
        for (one, _, at, _) in rolled() {
            let turn = one.unit();
            assert!(turn.is_unit(), "{one} is {turn}");
            let turned = turn.turns(at);
            let off = turned.distance(Mat3::from_quat(turn) * at);
            assert!(off < NEAR, "{turn} on {at} is off by {off}");
            let back = turn.inverse().turns(turned).distance(at);
            assert!(back < NEAR, "{turn} on {at} and back is off by {back}");
        }
    }

    #[test]
    fn prop_an_arc_takes_one_way_to_another_and_an_axis_also_to_its_back() {
        let axes = Vec3::AXES.map(|axis| [axis, -axis]);
        let backs = axes
            .into_iter()
            .flat_map(|[on, back]| [(on, back), (back, on), (on, on)]);
        let pairs = rolled().map(|(_, _, from, to)| (from.normalize(), to.normalize()));
        for (from, to) in pairs.chain(backs) {
            let arc = Quat::arc(from, to);
            let off = arc.turns(from).distance(to);
            assert!(
                arc.is_unit() && off < 1e-5,
                "{from} to {to} is off by {off}"
            );
        }
    }

    #[test]
    fn an_arc_still_turns_where_two_ways_are_only_just_apart_or_just_not_back_to_back() {
        let aside = (1.0 - ALIKE * ALIKE).sqrt();
        for along in [ALIKE, -ALIKE] {
            let to = Vec3::new(along, aside, 0.0);
            let off = Quat::arc(Vec3::X, to).turns(Vec3::X).distance(to);
            assert!(off < NEAR, "{along} is off by {off}");
        }
    }

    #[test]
    fn prop_a_mix_starts_at_one_turn_ends_at_the_next_and_goes_the_shorter_way() {
        for (one, other, ..) in rolled() {
            let (turn, next) = (one.unit(), other.unit());
            let same = |one: Quat, other: Quat| 1.0 - dot(one, other).abs() < NEAR;
            assert!(same(turn.mixed(next, 0.0), turn), "{turn} to {next}");
            assert!(same(turn.mixed(next, 1.0), next), "{turn} to {next}");
            let half = turn.mixed(next, 0.5);
            let [near, far] = [turn, next].map(|end| dot(half, end).abs());
            assert!(
                half.is_unit() && (near - far).abs() < NEAR,
                "{turn} to {next}"
            );
            assert!(
                near > 0.5_f32.sqrt() - NEAR,
                "{turn} to {next} the long way"
            );
        }
    }

    #[test]
    fn a_turn_that_is_not_one_long_is_told_from_one_that_is() {
        for (long, told) in [
            (1.0, true),
            (1.000_05, true),
            (1.001, false),
            (0.999, false),
        ] {
            assert_eq!((Quat::IDENTITY * long).is_unit(), told, "{long}");
        }
        assert!(!Quat::from_xyzw(0.0, 0.0, 0.0, 0.0).unit().is_unit());
    }
}
