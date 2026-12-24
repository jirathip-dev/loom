#[cfg(kani)]
mod proofs;

use std::collections::BTreeMap;

use glam::Vec2;

use super::SteerAgent;

type Cell = (i32, i32);
pub(super) type Member<'a> = (usize, &'a SteerAgent);
type Grid<'a> = BTreeMap<Cell, Vec<Member<'a>>>;

const MIN_INDEXED: usize = 128;

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the range check leaves room for both adjacent cells"
)]
fn axis(value: f32, width: f64) -> Option<i32> {
    let cell = (f64::from(value) / width).floor();
    (cell.abs() < f64::from(i32::MAX)).then_some(cell as i32)
}

fn grid(agents: &[SteerAgent], margin: f32) -> Option<Grid<'_>> {
    if agents.len() < MIN_INDEXED || !margin.is_finite() {
        return None;
    }
    let mut radius = 0.0_f32;
    for agent in agents {
        if !agent.radius.is_finite() || !agent.pos.is_finite() {
            return None;
        }
        radius = radius.max(agent.radius);
    }
    let reach = radius + radius + margin;
    if !reach.is_finite() || reach < f32::MIN_POSITIVE.sqrt() {
        return None;
    }
    let width = f64::from(reach) * (1.0 + 4.0 * f64::from(f32::EPSILON));
    let mut cells = Grid::new();
    for (idx, agent) in agents.iter().enumerate() {
        let key = (axis(agent.pos.x, width)?, axis(agent.pos.y, width)?);
        cells.entry(key).or_default().push((idx, agent));
    }
    Some(cells)
}

pub(super) fn solve(
    agents: &[SteerAgent],
    margin: f32,
    mut advance: impl FnMut(Member<'_>, &[Member<'_>]) -> (Vec2, Vec2),
) -> Vec<(Vec2, Vec2)> {
    let Some(cells) = grid(agents, margin) else {
        let all: Vec<_> = agents.iter().enumerate().collect();
        return all.iter().map(|&a| advance(a, &all)).collect();
    };
    let mut next = vec![(Vec2::ZERO, Vec2::ZERO); agents.len()];
    let mut nearby = Vec::new();
    for (&(x, y), members) in &cells {
        nearby.clear();
        for col in x - 1..=x + 1 {
            for row in y - 1..=y + 1 {
                if let Some(bucket) = cells.get(&(col, row)) {
                    nearby.extend_from_slice(bucket);
                }
            }
        }
        nearby.sort_unstable_by_key(|&(idx, _)| idx);
        for &member in members {
            if let Some(out) = next.get_mut(member.0) {
                *out = advance(member, &nearby);
            }
        }
    }
    next
}
