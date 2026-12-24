use glam::Vec2;

const SQUARES_FIT: std::ops::RangeInclusive<f32> = 1e-18..=1e18;
const DIAGONAL: f32 = 1.415;

fn is_length(v: Vec2, length: f32) -> bool {
    if v.is_nan() {
        return length.is_nan();
    }
    let side = v.x.abs().max(v.y.abs());
    if side > *SQUARES_FIT.end() {
        length >= side
    } else if side < *SQUARES_FIT.start() {
        (0.0..=SQUARES_FIT.start() * DIAGONAL).contains(&length)
    } else {
        (side..=side * DIAGONAL).contains(&length)
    }
}

#[cfg(test)]
#[test]
fn glams_length_keeps_the_contract_the_proofs_assume() {
    let mut sides = vec![0.0, f32::from_bits(1), f32::MAX, f32::INFINITY, f32::NAN];
    for exponent in -45..=38 {
        for lead in [1.0_f32, 1.000_000_1, 1.37, 2.999_999, 3.3, 7.1, 9.999_999] {
            sides.push(lead * 10.0_f32.powi(exponent));
        }
    }
    for &x in &sides {
        for &y in &sides {
            for v in [Vec2::new(x, y), Vec2::new(-x, y), Vec2::new(x, -y)] {
                assert!(is_length(v, v.length()), "{v} is {} long", v.length());
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::is_length;
    use crate::steer::neighbors::Member;
    use crate::steer::{
        Obstacle, SteerAgent, SteerParams, advance, away, capped, desired_velocity,
        resolve_overlaps,
    };
    use glam::Vec2;

    fn any_length(v: Vec2) -> f32 {
        let length = kani::any();
        kani::assume(is_length(v, length));
        length
    }

    fn within(most: f32) -> f32 {
        let value: f32 = kani::any();
        kani::assume(value.abs() <= most);
        value
    }

    fn vec_within(most: f32) -> Vec2 {
        Vec2::new(within(most), within(most))
    }

    #[kani::proof]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec2::length, any_length)]
    fn a_push_never_has_a_side_over_one() {
        if let Some((dir, _)) = away(vec_within(1e17), 1e18, Vec2::Y) {
            assert!(dir.x.abs() <= 1.0);
        }
    }

    #[kani::proof]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec2::length, any_length)]
    fn two_things_push_by_a_share_only_when_they_touch() {
        let (gap, reach) = (vec_within(1e17), within(1e17));
        let side = gap.x.abs().max(gap.y.abs());
        match away(gap, reach, Vec2::Y) {
            Some((_, depth)) => assert!(side < reach.max(1e-18) && (0.0..=1.0).contains(&depth)),
            None => assert!(reach <= side.max(1e-18) * 1.415),
        }
    }

    #[kani::proof]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec2::length, any_length)]
    fn a_capped_velocity_is_no_faster_than_before_and_never_turned_round() {
        let vel = vec_within(1e17);
        let out = capped(vel, vel.length(), within(1e17).abs(), f32::EPSILON);
        assert!(out.x.abs() <= vel.x.abs());
        assert!(out.x == 0.0 || out.x.is_sign_positive() == vel.x.is_sign_positive());
    }

    fn agent(pos: Vec2, goal: Vec2) -> SteerAgent {
        SteerAgent {
            id: 1,
            pos,
            vel: Vec2::ZERO,
            goal,
            radius: 0.5,
            max_speed: 1.5,
        }
    }

    #[kani::proof]
    #[kani::unwind(3)]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec2::length, any_length)]
    fn an_agent_clear_of_an_obstacle_is_not_moved_by_it() {
        let pos = vec_within(1e17);
        kani::assume(pos.x.abs().max(pos.y.abs()) >= 1.5);
        let obstacle = Obstacle {
            center: Vec2::ZERO,
            radius: 1.0,
        };
        assert!(resolve_overlaps(pos, agent(pos, pos), &[obstacle]) == pos);
    }

    #[kani::proof]
    #[kani::unwind(3)]
    #[kani::solver(kissat)]
    #[kani::stub(glam::Vec2::length, any_length)]
    fn a_lone_agent_at_its_goal_stays_there() {
        let pos = vec_within(1e17);
        let still = agent(pos, pos);
        let all = [(0, &still)];
        let next = advance(all[0], &all, &[], SteerParams::default(), 0.05, 0.4);
        assert!(next == (pos, Vec2::ZERO));
    }

    fn any_sum(
        _: SteerAgent,
        _: &[Member<'_>],
        _: usize,
        _: &[Obstacle],
        _: SteerParams,
        _: f32,
    ) -> Vec2 {
        let side = || f32::from(kani::any::<i8>()) * 0.25;
        Vec2::new(side(), side())
    }

    #[kani::proof]
    #[kani::stub(glam::Vec2::length, any_length)]
    #[kani::stub(crate::steer::steering_sum, any_sum)]
    fn no_sum_of_pushes_wants_more_than_the_top_speed() {
        let walker = agent(Vec2::ZERO, Vec2::ZERO);
        let wanted = desired_velocity(walker, &[], 0, &[], SteerParams::default());
        assert!(wanted.x.abs() <= 1.500_001);
    }
}
