use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, ResMut};
use bevy_ecs::world::World;
use glam::{Vec2, Vec3};
use loom_core::{
    Around, Body, Footing, Gait, LimitReached, Registry, Runner, SimId, Solid, Wish,
    cheapest_route, in_order, reach_within,
};
use proptest::collection::{btree_map, vec};
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use crate::shared;

#[derive(Component, Clone, Debug, Serialize, Deserialize)]
struct Mass(u32);

#[derive(Component, Clone, Debug, Serialize, Deserialize)]
struct Pull(i32);

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
struct Sum(u64);

fn drag(mut all: Query<(&SimId, (&mut Mass, Option<&Pull>))>, mut sum: ResMut<Sum>) {
    for (id, (mut mass, pull)) in in_order(&mut all) {
        let own = u64::from(mass.0) ^ id.0;
        sum.0 = sum.0.rotate_left(7) ^ own;
        mass.0 = mass.0.wrapping_add_signed(pull.map_or(1, |pull| pull.0));
    }
}

fn settle(mut all: Query<(&SimId, &mut Mass)>, mut sum: ResMut<Sum>) {
    for (_, mut mass) in in_order(&mut all) {
        mass.0 ^= u32::from(sum.0.to_le_bytes()[0]);
        sum.0 += 1;
    }
}

fn registry() -> Registry {
    let named = Registry::default().component::<Mass>("Mass");
    named.component::<Pull>("Pull").resource::<Sum>("Sum")
}

const HIGHER_THAN_ANY_SOLID: f32 = 5.1;

type Things = Vec<(u64, (u32, Option<i32>))>;

fn world(things: &Things) -> World {
    let mut world = shared::core_world(0, 100, 7);
    world.insert_resource(Sum(1));
    for &(id, (mass, pull)) in things {
        let mut one = world.spawn((SimId(id), Mass(mass)));
        if let Some(pull) = pull {
            one.insert(Pull(pull));
        }
    }
    world
}

fn edges() -> impl Strategy<Value = Vec<(u8, u8, u32)>> {
    vec((0..7_u8, 0..7_u8, 0..40_u32), 0..24)
}

fn solid() -> impl Strategy<Value = Solid> {
    let at = [-4.0..4.0_f32, -4.0..4.0_f32].prop_map(Vec2::from);
    let half = [0.1..1.5_f32, 0.1..1.5_f32].prop_map(Vec2::from);
    let turn = (0.0..6.3_f32).prop_map(Vec2::from_angle);
    let (low, tall) = (-1.0..2.0_f32, 0.1..3.0_f32);
    (at, half, turn, low, tall, any::<bool>()).prop_map(|(at, half, turn, low, tall, round)| {
        if round {
            Solid::post(at, half.x, [low, low + tall])
        } else {
            Solid::block(at, half, turn, [low, low + tall])
        }
    })
}

proptest! {
    #[test]
    fn prop_a_world_saved_at_any_tick_goes_on_as_the_one_that_was_not(
        things in btree_map(0..50_u64, (any::<u32>(), any::<Option<i32>>()), 0..8),
        (before, after) in (0..6_u8, 1..6_u8),
        turned in 0..8_usize,
    ) {
        let mut things: Things = things.into_iter().collect();
        let mut one = world(&things);
        let whole = things.len().max(1);
        things.rotate_left(turned % whole);
        let mut other = world(&things);
        let run = |world: &mut World, ticks| {
            let mut runner = Runner::new((drag, settle));
            for _ in 0..ticks {
                runner.step(world);
            }
        };
        let hash = |world: &mut World| registry().capture(world).unwrap().hash().unwrap();
        run(&mut one, before);
        run(&mut other, before);
        prop_assert_eq!(hash(&mut one), hash(&mut other), "the order of spawning shows");

        let saved = registry().capture(&mut one).unwrap();
        let text = serde_json::to_string(&saved).unwrap();
        let mut again = registry().restore(&serde_json::from_str(&text).unwrap()).unwrap();
        prop_assert_eq!(registry().unregistered(&again), 0);
        run(&mut one, after);
        run(&mut again, after);
        prop_assert_eq!(hash(&mut one), hash(&mut again));
        prop_assert_eq!(hash(&mut one).tick.0, u64::from(before + after));
    }

    #[test]
    fn prop_a_search_finds_the_cheapest_way_or_says_that_its_limit_is_reached(
        edges in edges(),
        (goal, limit, budget) in (0..7_u8, 0..12_usize, 0..90_u32),
    ) {
        let steps = |at: u8| {
            let own = edges.iter().filter(move |(from, ..)| *from == at);
            own.map(|(_, to, cost)| (*to, *cost)).collect::<Vec<_>>()
        };
        let costs = shared::cheapest(&edges, 0);
        let wanted = costs.get(&goal).copied();
        match cheapest_route(0, goal, limit, |_| 0, steps) {
            Err(LimitReached) => prop_assert!(limit < costs.len()),
            Ok(None) => prop_assert_eq!(wanted, None),
            Ok(Some((path, cost))) => {
                prop_assert_eq!(Some(cost), wanted);
                prop_assert_eq!((path.first(), path.last()), (Some(&0), Some(&goal)));
                let step = |two: &[u8]| {
                    let all = steps(two[0]).into_iter().filter(|(to, _)| *to == two[1]);
                    all.map(|(_, cost)| cost).min()
                };
                let sum = path.windows(2).map(step).sum::<Option<u32>>();
                prop_assert_eq!(sum, Some(cost));
            }
        }
        if let Ok(reach) = reach_within(0, budget, 7, steps) {
            let within = costs.iter().filter(|(_, cost)| **cost <= budget);
            let within = within.map(|(at, cost)| (*at, *cost));
            prop_assert!(reach.cells().eq(within));
        }
    }

    #[test]
    fn prop_a_body_under_any_orders_stays_on_or_above_its_ground(
        levels in vec(-0.5..1.5_f32, 9),
        solids in vec(solid(), 0..4),
        sea in proptest::option::of(-0.5..1.5_f32),
        orders in vec(([-9.0..9.0_f32, -9.0..9.0_f32], any::<bool>(), 0.004..0.12_f32), 1..60),
    ) {
        let level = |x: usize, z: usize| levels[x.min(2) + 3 * z.min(2)];
        let ground = |at: Vec2| {
            let at = ((at + 4.0) / 4.0).clamp(Vec2::ZERO, Vec2::splat(1.999));
            let (x, z) = (usize::from(at.x >= 1.0), usize::from(at.y >= 1.0));
            let part = at.fract();
            let near = level(x, z) + (level(x + 1, z) - level(x, z)) * part.x;
            let far = level(x, z + 1) + (level(x + 1, z + 1) - level(x, z + 1)) * part.x;
            near + (far - near) * part.y
        };
        let water = |_: Vec2| sea;
        let around = Around { ground: &ground, water: &water, solids: &solids };
        let gait = Gait::default();
        let mut body = Body::new(Vec3::Y * HIGHER_THAN_ANY_SOLID);
        body.footing = Footing::Air;
        let mut twin = body;
        for (velocity, jump, dt) in orders {
            let wish = Wish { velocity: velocity.into(), jump };
            let before = body;
            for one in [&mut body, &mut twin] {
                one.step(wish, &gait, &around, dt);
            }
            prop_assert_eq!(body, twin);
            prop_assert!(body.at.is_finite() && body.velocity.is_finite(), "{:?}", body);
            let feet = ground(Vec2::new(body.at.x, body.at.z));
            prop_assert!(body.at.y >= feet - 1e-3, "{:?} under {}", body, feet);
            let speed = Vec2::new(before.velocity.x, before.velocity.z).length();
            let most = speed.max(wish.velocity.length()) * dt.min(0.1);
            let gone = (body.at - before.at).with_y(0.0).length();
            prop_assert!(gone <= most + 1e-3, "{} m, not {}", gone, most);
        }
    }
}
