#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write};
use std::time::Instant;

use glam::Vec2;
use loom_core::{SteerAgent, SteerParams, step_crowd};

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

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for count in [200_u16, 1_000, 5_000, 10_000] {
        let crowd: Vec<_> = (0..count)
            .map(|i| {
                let pos = Vec2::new(f32::from(i % 100), f32::from(i / 100)) * 1.5;
                agent(u64::from(i), pos, pos + Vec2::new(12.0, -3.0))
            })
            .collect();
        let step = || step_crowd(black_box(&crowd), &[], SteerParams::default(), 0.05);
        let expected = step();
        let mut samples = Vec::new();
        for _ in 0..11 {
            let start = Instant::now();
            let result = black_box(step());
            samples.push(start.elapsed());
            assert_eq!(result, expected);
        }
        samples.sort_unstable();
        if let Some(median) = samples.get(samples.len() / 2) {
            writeln!(out, "{count} agents, median step over 11 runs: {median:?}")?;
        }
    }
    Ok(())
}
