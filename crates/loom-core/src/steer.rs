mod neighbors;
#[cfg(test)]
mod tests;

use glam::Vec2;
use neighbors::Member;
use serde::{Deserialize, Serialize};

/// One moving agent in the local crowd steering solver.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SteerAgent {
    pub id: u64,
    pub pos: Vec2,
    pub vel: Vec2,
    pub goal: Vec2,
    pub radius: f32,
    pub max_speed: f32,
}

/// One circular static obstacle in the world XZ plane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    pub center: Vec2,
    pub radius: f32,
}

/// Tuning knobs for deterministic local collision avoidance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SteerParams {
    pub separation_radius: f32,
    pub separation_weight: f32,
    pub obstacle_margin: f32,
    pub obstacle_weight: f32,
    pub arrival_radius: f32,
    pub blend_rate: f32,
}

impl Default for SteerParams {
    fn default() -> Self {
        Self {
            separation_radius: 1.4,
            separation_weight: 2.2,
            obstacle_margin: 0.6,
            obstacle_weight: 3.0,
            arrival_radius: 0.8,
            blend_rate: 8.0,
        }
    }
}

/// Advances every agent by `dt` seconds with pairwise separation and obstacle avoidance.
#[must_use]
pub fn step_crowd(
    agents: &[SteerAgent],
    obstacles: &[Obstacle],
    params: SteerParams,
    dt: f32,
) -> Vec<(Vec2, Vec2)> {
    let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    let blend = if dt > 0.0 {
        (params.blend_rate.max(0.0) * dt).clamp(0.0, 1.0)
    } else {
        0.0
    };
    neighbors::solve(agents, params.separation_radius, |member, nearby| {
        advance(member, nearby, obstacles, params, dt, blend)
    })
}

fn advance(
    (idx, agent): Member<'_>,
    nearby: &[Member<'_>],
    obstacles: &[Obstacle],
    params: SteerParams,
    dt: f32,
    blend: f32,
) -> (Vec2, Vec2) {
    let desired = desired_velocity(*agent, nearby, idx, obstacles, params);
    let vel = agent.vel.lerp(desired, blend);
    let speed = vel.length();
    let max_speed = usable_speed(agent.max_speed);
    let capped = if speed > max_speed && speed > f32::EPSILON {
        vel * (max_speed / speed)
    } else {
        vel
    };
    let next_pos = resolve_overlaps(agent.pos + capped * dt, *agent, obstacles);
    (next_pos, capped)
}

fn usable_speed(max_speed: f32) -> f32 {
    if max_speed.is_finite() && max_speed > 0.0 {
        max_speed
    } else {
        0.0
    }
}

fn usable_weight(weight: f32) -> f32 {
    if weight.is_nan() {
        0.0
    } else {
        weight.clamp(-f32::MAX, f32::MAX)
    }
}

fn desired_velocity(
    agent: SteerAgent,
    others: &[Member<'_>],
    self_index: usize,
    obstacles: &[Obstacle],
    params: SteerParams,
) -> Vec2 {
    let params = SteerParams {
        separation_weight: usable_weight(params.separation_weight),
        obstacle_weight: usable_weight(params.obstacle_weight),
        ..params
    };
    let max_speed = usable_speed(agent.max_speed);
    let combined = steering_sum(agent, others, self_index, obstacles, params, max_speed);
    let total = combined.length();
    if total.is_finite() {
        return if total > max_speed && total > 1e-4 {
            combined * (max_speed / total)
        } else {
            combined
        };
    }
    let scale = params
        .separation_weight
        .abs()
        .max(params.obstacle_weight.abs())
        .max(1.0);
    let unit = steering_sum(agent, others, self_index, obstacles, params, scale.recip());
    let len = unit.length();
    if len > scale.recip() {
        unit * (max_speed / len)
    } else {
        unit * scale * max_speed
    }
}

fn steering_sum(
    agent: SteerAgent,
    others: &[Member<'_>],
    self_index: usize,
    obstacles: &[Obstacle],
    params: SteerParams,
    gain: f32,
) -> Vec2 {
    let to_goal = agent.goal - agent.pos;
    let dist = to_goal.length();
    let seek = if dist > 1e-4 {
        let ramp = if params.arrival_radius > 1e-4 {
            (dist / params.arrival_radius).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (to_goal / dist) * (gain * ramp)
    } else {
        Vec2::ZERO
    };
    seek + (separation_push(agent, others, self_index, params, gain)
        + obstacle_push(agent, to_goal, obstacles, params, gain))
}

fn separation_push(
    agent: SteerAgent,
    others: &[Member<'_>],
    self_index: usize,
    params: SteerParams,
    gain: f32,
) -> Vec2 {
    let mut push = Vec2::ZERO;
    for &(other_idx, other) in others {
        if other_idx == self_index {
            continue;
        }
        let gap = agent.pos - other.pos;
        let reach = agent.radius + other.radius + params.separation_radius;
        let len = gap.length();
        if len < reach {
            let dir = if len > 1e-4 {
                gap / len
            } else if (agent.id, self_index) < (other.id, other_idx) {
                Vec2::new(1.0, 0.0)
            } else {
                Vec2::new(-1.0, 0.0)
            };
            let strength = (1.0 - len / reach.max(1e-4)) * params.separation_weight * gain;
            let side = Vec2::new(-dir.y, dir.x) * (0.25 * strength);
            push += dir * strength + side;
        }
    }
    push
}

fn obstacle_push(
    agent: SteerAgent,
    to_goal: Vec2,
    obstacles: &[Obstacle],
    params: SteerParams,
    gain: f32,
) -> Vec2 {
    let mut push = Vec2::ZERO;
    for obstacle in obstacles {
        let gap = agent.pos - obstacle.center;
        let reach = agent.radius + obstacle.radius + params.obstacle_margin;
        let len = gap.length();
        if len < reach {
            let dir = if len > 1e-4 {
                gap / len
            } else {
                Vec2::new(0.0, 1.0)
            };
            let strength = (1.0 - len / reach.max(1e-4)) * params.obstacle_weight * gain;
            let tangent = Vec2::new(-dir.y, dir.x);
            let slide_sign = if tangent.dot(to_goal) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            push += dir * strength + tangent * (slide_sign * strength * 0.45);
        }
    }
    push
}

fn resolve_overlaps(mut pos: Vec2, agent: SteerAgent, obstacles: &[Obstacle]) -> Vec2 {
    for obstacle in obstacles {
        let gap = pos - obstacle.center;
        let min_dist = agent.radius + obstacle.radius;
        let len = gap.length();
        if len < min_dist {
            let dir = if len > 1e-4 {
                gap / len
            } else {
                Vec2::new(0.0, 1.0)
            };
            pos = obstacle.center + dir * min_dist;
        }
    }
    pos
}
