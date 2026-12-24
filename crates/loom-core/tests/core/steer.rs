use glam::Vec2;
use loom_core::{Obstacle, SteerAgent, SteerParams, step_crowd};

fn agent(id: u64, pos: Vec2, goal: Vec2) -> SteerAgent {
    SteerAgent {
        id,
        pos,
        vel: Vec2::ZERO,
        goal,
        radius: 0.45,
        max_speed: 2.0,
    }
}

fn run(agents: &mut [SteerAgent], obstacles: &[Obstacle], steps: u32) -> f32 {
    let mut closest = f32::MAX;
    for _ in 0..steps {
        let next = step_crowd(agents, obstacles, SteerParams::default(), 0.05);
        for (a, (pos, vel)) in agents.iter_mut().zip(next) {
            a.pos = pos;
            a.vel = vel;
        }
        for (i, a) in agents.iter().enumerate() {
            for b in agents.iter().skip(i + 1) {
                closest = closest.min(a.pos.distance(b.pos));
            }
        }
    }
    closest
}

#[test]
fn two_agents_crossing_head_on_keep_apart_and_arrive() {
    let mut agents = [
        agent(1, Vec2::new(-4.0, 0.0), Vec2::new(4.0, 0.0)),
        agent(2, Vec2::new(4.0, 0.0), Vec2::new(-4.0, 0.0)),
    ];
    let closest = run(&mut agents, &[], 400);
    assert!(closest > 0.75, "agents overlapped: closest={closest}");
    for a in &agents {
        assert!(
            a.pos.distance(a.goal) < 0.2,
            "agent {} stopped at {}",
            a.id,
            a.pos
        );
    }
}

#[test]
fn agents_on_the_same_spot_are_pushed_apart() {
    let mut agents = [
        agent(1, Vec2::ZERO, Vec2::ZERO),
        agent(2, Vec2::ZERO, Vec2::ZERO),
        agent(3, Vec2::new(0.1, 0.0), Vec2::new(0.1, 0.0)),
    ];
    let _ = run(&mut agents, &[], 60);
    for (i, a) in agents.iter().enumerate() {
        for b in agents.iter().skip(i + 1) {
            assert!(
                a.pos.distance(b.pos) > 0.5,
                "{} and {} still stacked",
                a.id,
                b.id
            );
        }
    }
    let mut same_id = [
        agent(7, Vec2::ZERO, Vec2::ZERO),
        agent(7, Vec2::ZERO, Vec2::ZERO),
    ];
    let _ = run(&mut same_id, &[], 60);
    let [first, second] = same_id;
    assert!(first.pos.distance(second.pos) > 0.5);
}

#[test]
fn an_agent_never_enters_an_obstacle_and_still_arrives() {
    let obstacle = Obstacle {
        center: Vec2::ZERO,
        radius: 1.0,
    };
    let mut agents = [SteerAgent {
        radius: 0.4,
        ..agent(7, Vec2::new(-4.0, 0.1), Vec2::new(4.0, 0.1))
    }];
    for _ in 0..400 {
        let _ = run(&mut agents, &[obstacle], 1);
        for a in &agents {
            assert!(a.pos.distance(obstacle.center) >= a.radius + obstacle.radius - 1e-4);
        }
    }
    for a in &agents {
        assert!(a.pos.distance(a.goal) < 0.25);
    }
}

#[test]
fn the_same_crowd_and_steps_give_the_same_bits() {
    let start = [
        agent(1, Vec2::new(-3.0, 0.2), Vec2::new(3.0, 0.0)),
        agent(2, Vec2::new(3.0, -0.1), Vec2::new(-3.0, 0.0)),
        agent(3, Vec2::new(0.0, 3.0), Vec2::new(0.0, -3.0)),
    ];
    let mut a = start;
    let mut b = start;
    let _ = run(&mut a, &[], 120);
    let _ = run(&mut b, &[], 120);
    let bits = |s: &[SteerAgent]| -> Vec<[u32; 4]> {
        s.iter()
            .map(|x| {
                [
                    x.pos.x.to_bits(),
                    x.pos.y.to_bits(),
                    x.vel.x.to_bits(),
                    x.vel.y.to_bits(),
                ]
            })
            .collect()
    };
    assert_eq!(bits(&a), bits(&b));
}

#[test]
fn a_zero_or_bad_time_step_moves_nothing() {
    let crowd = [agent(1, Vec2::new(1.0, 2.0), Vec2::new(5.0, 2.0))];
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let next = step_crowd(&crowd, &[], SteerParams::default(), dt);
        assert_eq!(next, vec![(Vec2::new(1.0, 2.0), Vec2::ZERO)], "dt={dt}");
    }
}

#[test]
fn a_bad_max_speed_stops_the_agent_instead_of_freeing_it() {
    for max_speed in [-2.0, f32::NAN, f32::INFINITY] {
        let crowd = [SteerAgent {
            vel: Vec2::new(50.0, 0.0),
            max_speed,
            ..agent(1, Vec2::ZERO, Vec2::new(5.0, 0.0))
        }];
        let next = step_crowd(&crowd, &[], SteerParams::default(), 0.05);
        assert_eq!(
            next,
            vec![(Vec2::ZERO, Vec2::ZERO)],
            "max_speed={max_speed}"
        );
    }
}

#[test]
fn a_zero_time_step_still_pushes_an_agent_out_of_an_obstacle() {
    let obstacle = Obstacle {
        center: Vec2::ZERO,
        radius: 1.0,
    };
    let crowd = [SteerAgent {
        radius: 0.3,
        ..agent(1, Vec2::new(0.5, 0.0), Vec2::new(0.5, 0.0))
    }];
    let next = step_crowd(&crowd, &[obstacle], SteerParams::default(), 0.0);
    assert_eq!(next, vec![(Vec2::new(1.3, 0.0), Vec2::ZERO)]);
}

const EDGES: [f32; 11] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    -f32::MAX,
    f32::MIN_POSITIVE,
    0.0,
    -0.0,
    -1.0,
    1e-4,
    8.0,
];

fn edge_params(field: usize, value: f32) -> SteerParams {
    let mut p = SteerParams::default();
    let slot = match field {
        0 => &mut p.separation_radius,
        1 => &mut p.separation_weight,
        2 => &mut p.obstacle_margin,
        3 => &mut p.obstacle_weight,
        4 => &mut p.arrival_radius,
        _ => &mut p.blend_rate,
    };
    *slot = value;
    p
}

fn edge_crowd() -> ([SteerAgent; 4], [Obstacle; 2]) {
    let crowd = [
        agent(1, Vec2::new(1.0, 2.0), Vec2::new(5.0, 2.0)),
        agent(2, Vec2::new(1.0, 2.0), Vec2::new(-5.0, 2.0)),
        agent(3, Vec2::new(1.3, 2.1), Vec2::new(1.3, 2.1)),
        SteerAgent {
            vel: Vec2::new(-3.0, 1.0),
            ..agent(4, Vec2::new(2.2, 1.5), Vec2::new(9.0, -4.0))
        },
    ];
    let obstacles = [
        Obstacle {
            center: Vec2::new(2.0, 1.4),
            radius: 0.4,
        },
        Obstacle {
            center: Vec2::new(3.0, 2.0),
            radius: 0.5,
        },
    ];
    (crowd, obstacles)
}

fn edge_cases() -> Vec<SteerParams> {
    let mut cases: Vec<SteerParams> = (0..6)
        .flat_map(|field| EDGES.map(|value| edge_params(field, value)))
        .collect();
    cases.extend(EDGES.iter().flat_map(|&a| {
        EDGES.map(|b| SteerParams {
            separation_radius: a,
            separation_weight: b,
            obstacle_margin: a,
            obstacle_weight: b,
            arrival_radius: a,
            blend_rate: b,
        })
    }));
    cases
}

#[test]
fn bug_165_non_finite_steer_params_and_dt_keep_the_crowd_finite() {
    let (crowd, obstacles) = edge_crowd();
    let dts = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0,
        -0.0,
        0.0,
        f32::MIN_POSITIVE,
        0.05,
        1e30,
    ];
    for params in edge_cases() {
        for dt in dts {
            let next = step_crowd(&crowd, &obstacles, params, dt);
            for ((pos, vel), a) in next.iter().zip(&crowd) {
                assert!(
                    pos.is_finite() && vel.is_finite(),
                    "agent {} got ({pos}, {vel}) from {params:?}, dt={dt}",
                    a.id
                );
                assert!(vel.length() <= a.max_speed * (1.0 + 1e-6));
            }
        }
    }
}

#[test]
fn bug_165_any_blend_rate_with_no_time_step_moves_nothing() {
    let lone = [agent(1, Vec2::new(1.0, 2.0), Vec2::new(5.0, 2.0))];
    for blend_rate in EDGES {
        let params = SteerParams {
            blend_rate,
            ..SteerParams::default()
        };
        for dt in [0.0, -0.0, -1.0, f32::NAN, f32::NEG_INFINITY] {
            let next = step_crowd(&lone, &[], params, dt);
            assert_eq!(
                next,
                vec![(Vec2::new(1.0, 2.0), Vec2::ZERO)],
                "blend_rate={blend_rate}, dt={dt}"
            );
        }
    }
}

#[test]
fn an_infinite_push_still_points_away_at_the_capped_speed() {
    let crowd = [
        agent(1, Vec2::new(-0.2, 0.0), Vec2::new(-0.2, 0.0)),
        agent(2, Vec2::new(0.2, 0.0), Vec2::new(0.2, 0.0)),
    ];
    let params = SteerParams {
        separation_weight: f32::INFINITY,
        blend_rate: f32::INFINITY,
        ..SteerParams::default()
    };
    let next = step_crowd(&crowd, &[], params, 0.05);
    let [(_, left), (_, right)] = [next[0], next[1]];
    assert!((left.length() - 2.0).abs() < 1e-5, "{left}");
    assert!((right.length() - 2.0).abs() < 1e-5, "{right}");
    assert!(left.x < 0.0 && right.x > 0.0, "{left} {right}");
}
