use glam::Vec2;
use loom_core::{Obstacle, SteerAgent, SteerParams, step_crowd};

use crate::cases::Cases;

type V = [f64; 2];

fn v(at: Vec2) -> V {
    [at.x, at.y].map(f64::from)
}

fn add(a: V, b: V, scale: f64) -> V {
    [a[0] + b[0] * scale, a[1] + b[1] * scale]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn long(a: V) -> f64 {
    dot(a, a).sqrt()
}

fn turned(a: V) -> V {
    [-a[1], a[0]]
}

fn slowed(vel: V, most: f64) -> V {
    let speed = long(vel);
    let keep = if speed > most { most / speed } else { 1.0 };
    [vel[0] * keep, vel[1] * keep]
}

fn out_of(centre: V, at: V, reach: f64, on_top: V) -> Option<(V, f64)> {
    let gap = add(at, centre, -1.0);
    let far = long(gap);
    let way = if far == 0.0 {
        on_top
    } else {
        [gap[0] / far, gap[1] / far]
    };
    (far < reach).then(|| (way, 1.0 - far / reach))
}

fn model(
    crowd: &[SteerAgent],
    me: usize,
    obstacles: &[Obstacle],
    params: SteerParams,
    dt: f64,
) -> (V, V) {
    let agent = crowd[me];
    let (at, most, radius) = (
        v(agent.pos),
        agent.max_speed.into(),
        f64::from(agent.radius),
    );
    let to_goal = add(v(agent.goal), at, -1.0);
    let mut want = [0.0, 0.0];
    if long(to_goal) > 0.0 {
        let near = (long(to_goal) / f64::from(params.arrival_radius)).min(1.0);
        want = add(want, to_goal, near / long(to_goal));
    }
    for (i, other) in crowd.iter().enumerate().filter(|&(i, _)| i != me) {
        let reach = radius + f64::from(other.radius) + f64::from(params.separation_radius);
        let first = (agent.id, me) < (other.id, i);
        let on_top = [if first { 1.0 } else { -1.0 }, 0.0];
        if let Some((way, depth)) = out_of(v(other.pos), at, reach, on_top) {
            let push = depth * f64::from(params.separation_weight);
            want = add(add(want, way, push), turned(way), push / 4.0);
        }
    }
    for obstacle in obstacles {
        let reach = radius + f64::from(obstacle.radius) + f64::from(params.obstacle_margin);
        if let Some((way, depth)) = out_of(v(obstacle.center), at, reach, [0.0, 1.0]) {
            let push = depth * f64::from(params.obstacle_weight);
            let side = turned(way);
            let goalward = if dot(side, to_goal) >= -1e-9 {
                0.45
            } else {
                -0.45
            };
            want = add(add(want, way, push), side, push * goalward);
        }
    }
    let want = slowed([want[0] * most, want[1] * most], most);
    let blend = (f64::from(params.blend_rate) * dt).min(1.0);
    let old = v(agent.vel);
    let vel = slowed(add(old, add(want, old, -1.0), blend), most);
    let mut pos = add(at, vel, dt);
    for obstacle in obstacles {
        let reach = radius + f64::from(obstacle.radius);
        if let Some((way, _)) = out_of(v(obstacle.center), pos, reach, [0.0, 1.0]) {
            pos = add(v(obstacle.center), way, reach);
        }
    }
    (pos, vel)
}

fn eighths(cases: &mut Cases, most: u16) -> f32 {
    f32::from(cases.below(most * 8)) / 8.0
}

fn point(cases: &mut Cases, most: u16) -> Vec2 {
    Vec2::new(eighths(cases, most), eighths(cases, most))
}

fn undecided(agent: &SteerAgent, obstacle: &Obstacle) -> bool {
    let gap = add(v(agent.pos), v(obstacle.center), -1.0);
    let side = dot(turned(gap), add(v(agent.goal), v(agent.pos), -1.0));
    side == 0.0 && gap[0] != 0.0 && gap[1] != 0.0
}

#[test]
fn a_crowd_steps_like_a_plain_account_of_its_pushes() {
    let mut cases = Cases::new(161);
    let (mut checked, mut shoved, mut stacked) = (0, 0, 0);
    for _ in 0..6_000 {
        let crowd: Vec<_> = (0..=cases.below(4))
            .map(|_| SteerAgent {
                id: cases.below(3).into(),
                pos: point(&mut cases, 2),
                vel: point(&mut cases, 3) - Vec2::ONE,
                goal: point(&mut cases, 6) - Vec2::splat(2.0),
                radius: eighths(&mut cases, 1),
                max_speed: 0.25 + eighths(&mut cases, 3),
            })
            .collect();
        let obstacles: Vec<_> = (0..cases.below(3))
            .map(|_| Obstacle {
                center: point(&mut cases, 2),
                radius: 0.125 + eighths(&mut cases, 1),
            })
            .collect();
        let params = SteerParams {
            separation_radius: eighths(&mut cases, 2),
            separation_weight: eighths(&mut cases, 3),
            obstacle_margin: eighths(&mut cases, 1),
            obstacle_weight: eighths(&mut cases, 4),
            arrival_radius: 0.125 + eighths(&mut cases, 3),
            blend_rate: eighths(&mut cases, 12),
        };
        let dt = cases.pick(&[0.0625, 0.125, 0.5]);
        let next = step_crowd(&crowd, &obstacles, params, dt);
        assert_eq!(next.len(), crowd.len());
        for (i, (agent, &(pos, vel))) in crowd.iter().zip(&next).enumerate() {
            if obstacles.iter().any(|o| undecided(agent, o)) {
                continue;
            }
            let (want_pos, want_vel) = model(&crowd, i, &obstacles, params, dt.into());
            let off = long(add(v(pos), want_pos, -1.0)).max(long(add(v(vel), want_vel, -1.0)));
            assert!(
                off < 1e-4,
                "{pos} {vel}, not {want_pos:?} {want_vel:?}\n{i} of {crowd:#?}\n{obstacles:?} {params:?} {dt}"
            );
            checked += 1;
            shoved += u32::from((pos - agent.pos).distance(vel * dt) > 1e-3);
            stacked += u32::from(crowd.iter().filter(|b| b.pos == agent.pos).count() > 1);
        }
    }
    assert!(
        checked > 8_000 && shoved > 500 && stacked > 50,
        "{checked} {shoved} {stacked}"
    );
}

fn standing(pos: Vec2, goal: Vec2) -> SteerAgent {
    SteerAgent {
        id: 1,
        pos,
        vel: Vec2::ZERO,
        goal,
        radius: 0.0,
        max_speed: 2.0,
    }
}

fn at_once() -> SteerParams {
    SteerParams {
        separation_radius: 1.0,
        separation_weight: 1.0,
        blend_rate: f32::INFINITY,
        ..SteerParams::default()
    }
}

fn first_velocity(crowd: &[SteerAgent], params: SteerParams) -> Vec2 {
    step_crowd(crowd, &[], params, 0.5)[0].1
}

#[test]
fn an_agent_a_ten_thousandth_from_its_goal_or_another_agent_counts_as_there() {
    let edge = 1e-4_f32;
    let arriving = |gap| {
        let params = SteerParams {
            arrival_radius: 0.0,
            ..at_once()
        };
        first_velocity(&[standing(Vec2::ZERO, Vec2::new(gap, 0.0))], params)
    };
    assert_eq!(arriving(edge), Vec2::ZERO);
    assert_eq!(arriving(edge.next_up()), Vec2::new(2.0, 0.0));

    let pushed = |gap| {
        let (me, other) = (Vec2::new(gap, 0.0), Vec2::ZERO);
        first_velocity(&[standing(me, me), standing(other, other)], at_once()).x
    };
    assert!(pushed(edge) > 0.0, "the first of a tied pair goes to +x");
    assert!(pushed(-edge) > 0.0, "on top of each other: the tie decides");
    assert!(pushed((-edge).next_down()) < 0.0, "apart: straight away");
}

#[test]
fn a_reach_ends_at_its_edge_however_short_it_is() {
    let reach = 5e-5_f32;
    let params = SteerParams {
        separation_radius: reach,
        ..at_once()
    };
    let pushed = |gap| {
        let (me, other) = (Vec2::new(gap, 0.0), Vec2::ZERO);
        first_velocity(&[standing(me, me), standing(other, other)], params)
    };
    assert_eq!(pushed(reach), Vec2::ZERO);
    let inside = pushed(2.5e-5);
    assert!((inside - Vec2::new(1.5, 0.375)).length() < 1e-5, "{inside}");
}

#[test]
fn a_crawl_is_left_alone_and_anything_faster_is_held_to_the_top_speed() {
    let held = |vel, max_speed| {
        let agent = SteerAgent {
            vel: Vec2::new(vel, 0.0),
            max_speed,
            ..standing(Vec2::ZERO, Vec2::ZERO)
        };
        step_crowd(&[agent], &[], at_once(), 0.0)[0].1.x
    };
    assert_eq!(held(f32::EPSILON, 0.0).to_bits(), f32::EPSILON.to_bits());
    for none in [0.0, -0.0, -1.0, f32::NAN] {
        let stopped = held(f32::EPSILON.next_up(), none);
        assert_eq!(stopped.to_bits(), 0.0_f32.to_bits(), "top speed {none}");
    }
    let drifting = SteerAgent {
        vel: Vec2::X,
        ..standing(Vec2::splat(-0.0), Vec2::ZERO)
    };
    let [ahead, back] = [0.0, -0.0].map(|dt| step_crowd(&[drifting], &[], at_once(), dt)[0].0);
    assert_eq!(ahead.x.to_bits(), back.x.to_bits(), "no time has no sign");
    assert_eq!(held(3.0, 2.0), 2.0);
    assert_eq!(held(1.5, 2.0), 1.5);
}

#[test]
fn pushes_that_cancel_leave_the_walk_to_the_goal_at_any_weight() {
    let goal = Vec2::new(5.0, 0.0);
    let crowd = [0.0, 0.25, -0.25].map(|x| standing(Vec2::new(x, 0.0), goal));
    for weight in [1.0, 1e30, f32::MAX, f32::INFINITY] {
        let params = SteerParams {
            separation_weight: weight,
            ..at_once()
        };
        let vel = first_velocity(&crowd, params);
        assert!(
            (vel - Vec2::new(2.0, 0.0)).length() < 1e-5,
            "{weight}: {vel}"
        );
    }
    let fast = crowd.map(|a| SteerAgent {
        max_speed: 1e38,
        ..a
    });
    let params = SteerParams {
        separation_weight: 8.0,
        ..at_once()
    };
    assert!(first_velocity(&fast, params).is_finite());
}
