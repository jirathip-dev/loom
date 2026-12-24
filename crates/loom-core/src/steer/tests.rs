use glam::Vec2;
use proptest::collection::vec;
use proptest::prelude::*;

use super::{Obstacle, SteerAgent, SteerParams, advance, neighbors, step_crowd};

fn agent(i: u16) -> SteerAgent {
    let x = f32::from((i * 31) % 53) - 26.0;
    let y = f32::from((i * 23) % 29) - 14.0;
    SteerAgent {
        id: u64::from(i % 17),
        pos: Vec2::new(x, y) * 0.51,
        vel: Vec2::new(y, -x) * 0.01,
        goal: Vec2::new(-x, -y),
        radius: f32::from(i % 7) * 0.12,
        max_speed: 1.5,
    }
}

fn bits((p, v): (Vec2, Vec2)) -> [u32; 4] {
    [p.x, p.y, v.x, v.y].map(f32::to_bits)
}

fn compare(agents: &mut [SteerAgent], margin: f32) {
    let obstacles = [Obstacle {
        center: Vec2::new(-1.0, 0.0),
        radius: 0.75,
    }];
    let params = SteerParams {
        separation_radius: margin,
        ..SteerParams::default()
    };
    let dt = 0.05;
    let all: Vec<_> = agents.iter().enumerate().collect();
    let next = step_crowd(agents, &obstacles, params, dt);
    assert_eq!(next.len(), all.len());
    for (&member, &actual) in all.iter().zip(&next) {
        let expected = advance(member, &all, &obstacles, params, dt, params.blend_rate * dt);
        assert_eq!(bits(actual), bits(expected), "agent {}", member.0);
    }
    for (agent, (pos, vel)) in agents.iter_mut().zip(next) {
        agent.pos = pos;
        agent.vel = vel;
    }
}

#[test]
fn moving_and_overlapping_crowds_match_a_full_scan_bit_for_bit() {
    for count in [0, 1, 127, 128, 129, 512] {
        let mut crowd: Vec<_> = (0..count).map(agent).collect();
        for a in crowd.iter_mut().take(40) {
            a.pos = Vec2::ZERO;
            a.id = 1;
        }
        for margin in [1.4, 0.0, -0.1, 0.6, 1.4, 2.0] {
            compare(&mut crowd, margin);
        }
    }
}

#[test]
fn boundaries_and_out_of_range_cells_preserve_full_scan_results() {
    let mut crowd: Vec<_> = (0..192).map(agent).collect();
    for (a, i) in crowd.iter_mut().zip(-96_i16..96) {
        let x = f32::from(i);
        a.radius = 0.5;
        a.pos = Vec2::new(
            if i % 2 == 0 {
                x.next_up()
            } else {
                x.next_down()
            },
            0.0,
        );
    }
    compare(&mut crowd, 0.0);
    for a in &mut crowd {
        a.pos = Vec2::splat(f32::MAX);
    }
    compare(&mut crowd, 1.4);
    compare(&mut crowd, f32::INFINITY);
}

#[test]
fn a_spread_out_crowd_visits_only_local_candidates_in_slice_order() {
    let mut crowd = Vec::new();
    for y in 0_u16..100 {
        for x in 0_u16..100 {
            let mut a = agent(x);
            a.pos = Vec2::new(f32::from(x), f32::from(y)) * 1.5;
            a.radius = 0.45;
            crowd.push(a);
        }
    }
    let mut visits = 0;
    let out = neighbors::solve(&crowd, 1.4, |(idx, a), nearby| {
        assert!(nearby.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(nearby.iter().any(|&(i, _)| i == idx));
        visits += nearby.len() - 1;
        (a.pos, a.vel)
    });
    assert_eq!(out.len(), crowd.len());
    assert!(visits < 32 * crowd.len(), "{visits} pair checks");
}

fn line(count: u16, gap: f32) -> Vec<SteerAgent> {
    let stand = |i| SteerAgent {
        pos: Vec2::new(f32::from(i) * gap, 0.0),
        radius: 0.0,
        ..agent(0)
    };
    (0..count).map(stand).collect()
}

fn offered(crowd: &[SteerAgent], margin: f32) -> Vec<Vec<usize>> {
    let mut seen = vec![Vec::new(); crowd.len()];
    let out = neighbors::solve(crowd, margin, |(idx, a), nearby| {
        seen[idx] = nearby.iter().map(|&(i, _)| i).collect();
        (a.pos, a.goal)
    });
    let expected: Vec<_> = crowd.iter().map(|a| (a.pos, a.goal)).collect();
    assert_eq!(out.len(), expected.len());
    for (got, want) in out.into_iter().zip(expected) {
        assert_eq!(bits(got), bits(want));
    }
    seen
}

fn scans_everyone(crowd: &[SteerAgent], margin: f32) -> bool {
    let all: Vec<usize> = (0..crowd.len()).collect();
    offered(crowd, margin).iter().all(|seen| *seen == all)
}

#[test]
fn every_agent_in_reach_is_offered_and_none_beyond_two_cells() {
    for (margin, spread) in [(0.3, 0.2), (1.4, 0.3), (0.9, 0.45), (-0.2, 0.3)] {
        for radius in [0.35, 0.5, 1.9, 4.0] {
            let mut crowd: Vec<_> = (0..300).map(agent).collect();
            for a in &mut crowd {
                a.radius = radius - a.radius * 0.1;
                a.pos *= (2.0 * radius + margin) * spread;
            }
            let two_cells = 2.0 * (2.0 * radius + margin) * 1.0001;
            let mut dropped = 0;
            for (a, seen) in crowd.iter().zip(offered(&crowd, margin)) {
                for (j, b) in crowd.iter().enumerate() {
                    let gap = a.pos - b.pos;
                    if seen.contains(&j) {
                        assert!(gap.abs().max_element() <= two_cells);
                    } else {
                        assert!(gap.length() >= a.radius + b.radius + margin);
                        dropped += 1;
                    }
                }
            }
            assert!(dropped > 0, "margin {margin}, radius {radius}: no grid");
        }
    }
}

#[test]
fn a_crowd_is_binned_from_128_agents_when_every_input_fits_the_grid() {
    assert!(scans_everyone(&line(127, 3.0), 1.0));
    assert!(!scans_everyone(&line(128, 3.0), 1.0));
    let smallest = f32::MIN_POSITIVE.sqrt();
    assert!(!scans_everyone(&line(200, smallest), smallest));
    for (margin, radius) in [
        (smallest.next_down(), 0.0),
        (0.0, 0.0),
        (-1.0, 0.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (1.0, f32::MAX),
    ] {
        let mut crowd = line(200, 3.0);
        crowd[7].radius = radius;
        assert!(scans_everyone(&crowd, margin), "{margin} around {radius}");
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut crowd = line(200, 3.0);
        crowd[7].radius = bad;
        assert!(scans_everyone(&crowd, 1.0), "radius {bad}");
        crowd[7].radius = 0.0;
        crowd[7].pos.y = bad;
        assert!(scans_everyone(&crowd, 1.0), "position {bad}");
    }
}

#[test]
fn rounding_at_a_cell_edge_never_hides_an_agent_in_reach() {
    let eps = f32::EPSILON;
    let (a, b) = (1.0 - 4.5 * eps, 2.0 - 7.0 * eps);
    assert!(b - a < 1.0);
    let mut crowd = line(200, 3.0);
    for at in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)] {
        crowd[0].pos = at * a;
        crowd[1].pos = at * b;
        let seen = offered(&crowd, 1.0);
        assert!(seen[0].contains(&1) && seen[1].contains(&0));
    }
}

#[test]
fn the_last_cells_of_the_index_range_fall_back_to_a_full_scan() {
    let reach = 1.0 + 1.0 / 4096.0;
    let x = (0..4).fold(2_147_483_648.0 * reach, |x: f32, _| x.next_up());
    let width = f64::from(reach) * (1.0 + 4.0 * f64::from(f32::EPSILON));
    let cell = (f64::from(x) / width).floor();
    assert_eq!(cell.to_bits(), f64::from(i32::MAX).to_bits());
    for sign in [1.0, -1.0] {
        let mut crowd = line(200, 3.0);
        crowd[0].pos.x = sign * x;
        assert!(scans_everyone(&crowd, reach));
        crowd[0].pos.x = sign * x * 0.99;
        assert!(!scans_everyone(&crowd, reach));
    }
}

fn stands() -> impl Strategy<Value = SteerAgent> {
    let spot = || prop_oneof![-20.0..20.0_f32, (-8..8_i8).prop_map(f32::from)];
    let point = move || (spot(), spot()).prop_map(Vec2::from);
    let own = (0..40_u64, 0.0..0.8_f32, 0.0..3.0_f32);
    (own, point(), point(), point()).prop_map(|((id, radius, max_speed), pos, vel, goal)| {
        SteerAgent {
            id,
            pos,
            vel,
            goal,
            radius,
            max_speed,
        }
    })
}

proptest! {
    #[test]
    fn prop_any_binned_crowd_steps_exactly_like_a_full_scan(
        mut crowd in vec(stands(), 128..180),
        margin in -0.5..3.0_f32,
    ) {
        compare(&mut crowd, margin);
        compare(&mut crowd, margin);
    }
}
