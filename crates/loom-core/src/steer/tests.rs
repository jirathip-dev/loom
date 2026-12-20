use glam::Vec2;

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
