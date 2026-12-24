use std::collections::BTreeMap;

use glam::Vec2;
use loom_core::{
    FORMAT, InputLog, LogHeader, Obstacle, Seed, Stamped, SteerAgent, SteerParams, StreamName,
    Streams, Tick, canonical, step_crowd,
};
use proptest::collection::vec;
use proptest::prelude::*;
use serde::Serialize;

fn near() -> impl Strategy<Value = Vec2> {
    [-20.0_f32..20.0, -20.0_f32..20.0].prop_map(Vec2::from)
}

fn agent() -> impl Strategy<Value = SteerAgent> {
    let size = (0.0_f32..2.0, 0.0_f32..10.0);
    (0_u64..4, near(), near(), near(), size).prop_map(
        |(id, pos, vel, goal, (radius, max_speed))| SteerAgent {
            id,
            pos,
            vel,
            goal,
            radius,
            max_speed,
        },
    )
}

fn obstacle() -> impl Strategy<Value = Obstacle> {
    (near(), 0.0_f32..4.0).prop_map(|(center, radius)| Obstacle { center, radius })
}

fn params() -> impl Strategy<Value = SteerParams> {
    let any_float = || proptest::num::f32::ANY;
    [
        any_float(),
        any_float(),
        any_float(),
        any_float(),
        any_float(),
        any_float(),
    ]
    .prop_map(|[a, b, c, d, e, f]| SteerParams {
        separation_radius: a,
        separation_weight: b,
        obstacle_margin: c,
        obstacle_weight: d,
        arrival_radius: e,
        blend_rate: f,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
enum Part {
    Empty,
    Text(String),
    Numbers(Vec<u8>),
    Maybe { first: Option<u8>, rest: Option<u8> },
}

fn part() -> impl Strategy<Value = Part> {
    let small = || proptest::option::of(0_u8..2);
    prop_oneof![
        Just(Part::Empty),
        "[ab]{0,2}".prop_map(Part::Text),
        vec(0_u8..2, 0..3).prop_map(Part::Numbers),
        (small(), small()).prop_map(|(first, rest)| Part::Maybe { first, rest }),
    ]
}

fn bytes(parts: &[Part]) -> Vec<u8> {
    let mut out = Vec::new();
    canonical(parts, &mut out).unwrap();
    out
}

proptest! {
    #[test]
    fn a_crowd_stays_finite_and_under_its_speed_whatever_the_params(
        agents in vec(agent(), 1..8),
        obstacles in vec(obstacle(), 0..4),
        params in params(),
        dt in 0.0_f32..0.5,
    ) {
        let next = step_crowd(&agents, &obstacles, params, dt);
        prop_assert_eq!(next.len(), agents.len());
        for (agent, (pos, vel)) in agents.iter().zip(next) {
            prop_assert!(pos.is_finite() && vel.is_finite(), "{} {}", pos, vel);
            prop_assert!(vel.length() <= agent.max_speed * 1.0001 + f32::EPSILON, "{}", vel);
        }
    }

    #[test]
    fn a_log_of_any_text_reads_back_as_written(
        seed: u64,
        sim: u32,
        cmds in prop::collection::btree_map((any::<u64>(), any::<u32>()), any::<String>(), 0..8),
    ) {
        let header = LogHeader { format: FORMAT, sim, setup: seed };
        let entries: Vec<Stamped<String>> = cmds
            .into_iter()
            .map(|((tick, seq), cmd)| Stamped { tick: Tick(tick), seq, cmd })
            .collect();
        let mut text = serde_json::to_string(&header).unwrap();
        for entry in &entries {
            text.push('\n');
            text.push_str(&serde_json::to_string(entry).unwrap());
        }
        prop_assert_eq!(InputLog::parse(&text, sim), Ok(InputLog { header, entries }));
    }

    #[test]
    fn canonical_bytes_are_equal_only_for_equal_values(
        values in vec(vec(part(), 0..3), 64),
    ) {
        let mut seen = BTreeMap::new();
        for value in &values {
            let first = *seen.entry(bytes(value)).or_insert(value);
            prop_assert_eq!(first, value);
        }
    }

    #[test]
    fn a_stream_saved_after_any_draws_resumes_with_the_same_numbers_in_range(
        seed: u64,
        bounds in vec(prop_oneof![0_u32..8, any::<u32>()], 1..32),
        cut: prop::sample::Index,
    ) {
        let name = StreamName("props");
        let mut straight = Streams::new(Seed(seed));
        let mut resumed = straight.clone();
        let cut = cut.index(bounds.len());
        for (i, &n) in bounds.iter().enumerate() {
            if i == cut {
                let saved = serde_json::to_string(&resumed).unwrap();
                resumed = serde_json::from_str(&saved).unwrap();
            }
            let drawn = straight.of(name).below(n);
            prop_assert!(drawn < n || (n, drawn) == (0, 0), "{} of {}", drawn, n);
            prop_assert_eq!(resumed.of(name).below(n), drawn);
        }
        prop_assert_eq!(resumed, straight);
    }
}
