use std::collections::BTreeMap;

use loom_core::{Or, Registry, SimId, With, Without, World};
use proptest::collection::vec;
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use crate::shared::core_world;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Mass(u32);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Pull(i32);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Tag;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Sum(u32);

type Kept = (Option<Mass>, Option<Pull>, Option<Tag>);

#[derive(Clone, Debug)]
struct Model {
    sum: Sum,
    entities: BTreeMap<u64, Kept>,
}

#[derive(Clone, Copy, Debug)]
enum Call {
    Spawn(u64, Kept),
    Insert(u64, Kept),
    Remove(u64, u8),
    Despawn(u64),
    Lend(u64, u32),
    Resume,
}

fn kept() -> impl Strategy<Value = Kept> {
    let mass = proptest::option::of((0..1000_u32).prop_map(Mass));
    let pull = proptest::option::of((-500..500_i32).prop_map(Pull));
    (mass, pull, proptest::option::of(Just(Tag)))
}

fn call() -> impl Strategy<Value = Call> {
    let id = || 0..40_u64;
    prop_oneof![
        6 => (id(), kept()).prop_map(|(id, kept)| Call::Spawn(id, kept)),
        3 => (id(), kept()).prop_map(|(id, kept)| Call::Insert(id, kept)),
        3 => (id(), 0..3_u8).prop_map(|(id, which)| Call::Remove(id, which)),
        2 => id().prop_map(Call::Despawn),
        2 => (id(), 0..9_u32).prop_map(|(id, more)| Call::Lend(id, more)),
        1 => Just(Call::Resume),
    ]
}

fn registry() -> Registry {
    let named = Registry::default().component::<Mass>("Mass");
    let named = named.component::<Pull>("Pull").component::<Tag>("Tag");
    named.resource::<Sum>("Sum")
}

fn insert(world: &mut World, id: SimId, (mass, pull, tag): Kept) -> bool {
    let mut lives = world.insert(id, ());
    lives &= mass.is_none_or(|mass| world.insert(id, (mass,)));
    lives &= pull.is_none_or(|pull| world.insert(id, (pull,)));
    lives & tag.is_none_or(|tag| world.insert(id, (tag,)))
}

fn spawn(world: &mut World, id: SimId, kept: Kept) -> bool {
    match kept {
        (Some(mass), Some(pull), Some(tag)) => world.spawn(id, (mass, pull, tag)),
        (Some(mass), None, Some(tag)) => world.spawn(id, (tag, mass)),
        (None, Some(pull), None) => world.spawn(id, (pull,)),
        _ => world.spawn(id, ()) && insert(world, id, kept),
    }
}

fn make_on_both(call: Call, world: &mut World, model: &mut Model) {
    match call {
        Call::Spawn(id, kept) => {
            let free = !model.entities.contains_key(&id);
            assert_eq!(spawn(world, SimId(id), kept), free);
            model.entities.entry(id).or_insert(kept);
        }
        Call::Insert(id, kept) => {
            let one = model.entities.get_mut(&id);
            assert_eq!(insert(world, SimId(id), kept), one.is_some());
            if let Some(one) = one {
                *one = (kept.0.or(one.0), kept.1.or(one.1), kept.2.or(one.2));
            }
        }
        Call::Remove(id, which) => {
            let mut none = (None, None, None);
            let one = model.entities.get_mut(&id).unwrap_or(&mut none);
            match which {
                0 => assert_eq!(world.remove::<Mass>(SimId(id)), one.0.take()),
                1 => assert_eq!(world.remove::<Pull>(SimId(id)), one.1.take()),
                _ => assert_eq!(world.remove::<Tag>(SimId(id)), one.2.take()),
            }
        }
        Call::Despawn(id) => {
            let lived = model.entities.remove(&id).is_some();
            assert_eq!(world.despawn(SimId(id)), lived);
        }
        Call::Lend(id, more) => {
            world.resource_scope(|world, sum: &mut Sum| {
                sum.0 += more;
                if let Some(mass) = world.get_mut::<Mass>(SimId(id)) {
                    mass.0 += sum.0;
                }
            });
            model.sum.0 += more;
            let one = model.entities.get_mut(&id);
            if let Some((Some(mass), ..)) = one {
                mass.0 += model.sum.0;
            }
        }
        Call::Resume => {
            let state = registry().capture(world).unwrap();
            let text = serde_json::to_string(&state).unwrap();
            *world = registry()
                .restore(&serde_json::from_str(&text).unwrap())
                .unwrap();
            assert_eq!(registry().capture(world).unwrap(), state);
        }
    }
}

fn same_searches(world: &World, model: &Model) {
    fn same<T: std::fmt::Debug + PartialEq>(
        found: impl Iterator<Item = (SimId, T)>,
        model: &Model,
        wanted: impl Fn(Kept) -> Option<T>,
    ) {
        let all = model.entities.iter();
        let wanted = all.filter_map(|(id, kept)| Some((SimId(*id), wanted(*kept)?)));
        assert_eq!(found.collect::<Vec<_>>(), wanted.collect::<Vec<_>>());
    }
    let own = |mass: &Mass, pull: &Pull| (*mass, *pull);
    let pairs = world.query::<(&Mass, &Pull)>();
    let pairs = pairs.map(|(id, (mass, pull))| (id, own(mass, pull)));
    same(pairs, model, |(mass, pull, _)| mass.zip(pull));
    let maybe = world.query::<(Option<&Mass>, &Pull, Option<&Tag>)>();
    let maybe = maybe.map(|(id, (mass, pull, tag))| (id, (mass.copied(), *pull, tag.copied())));
    same(maybe, model, |(mass, pull, tag)| Some((mass, pull?, tag)));
    let with = world.query_filtered::<Option<&Mass>, With<Tag>>();
    let with = with.map(|(id, mass)| (id, mass.copied()));
    same(with, model, |(mass, _, tag)| tag.map(|_| mass));
    let without = world.query_filtered::<&Pull, Without<Mass>>();
    let without = without.map(|(id, pull)| (id, *pull));
    same(without, model, |(mass, pull, _)| {
        pull.filter(|_| mass.is_none())
    });
    let either = world.query_filtered::<(), Or<(With<Mass>, With<Tag>)>>();
    same(either, model, |(mass, _, tag)| {
        (mass.is_some() || tag.is_some()).then_some(())
    });
    same(world.query::<()>(), model, |_| Some(()));
}

fn same_changes(world: &mut World, model: &mut Model) {
    for (turn, (id, (mass, pull))) in (0..).zip(world.query_mut::<(&mut Mass, &mut Pull)>()) {
        (mass.0, pull.0) = (mass.0 + turn, pull.0 - 7);
        assert!(model.entities.contains_key(&id.0));
    }
    let rows = model.entities.values_mut();
    let rows = rows.filter_map(|(mass, pull, _)| mass.as_mut().zip(pull.as_mut()));
    for (turn, (mass, pull)) in (0..).zip(rows) {
        (mass.0, pull.0) = (mass.0 + turn, pull.0 - 7);
    }
    let found = world.query_filtered_mut::<(&mut Mass, Option<&Pull>), Without<Tag>>();
    for (turn, (_, (mass, pull))) in (0..).zip(found) {
        mass.0 += pull.map_or(turn, |pull| pull.0.unsigned_abs());
    }
    let rows = model.entities.values_mut().filter(|row| row.2.is_none());
    let rows = rows.filter_map(|(mass, pull, _)| Some((mass.as_mut()?, pull)));
    for (turn, (mass, pull)) in (0..).zip(rows) {
        mass.0 += pull.map_or(turn, |pull| pull.0.unsigned_abs());
    }
}

proptest! {
    #[test]
    fn prop_a_world_agrees_with_its_model_after_every_call(calls in vec(call(), 1..120)) {
        let mut world = core_world(0, 0, 1);
        world.insert_resource(Sum(0));
        let mut model = Model { sum: Sum(0), entities: BTreeMap::new() };
        for call in calls {
            make_on_both(call, &mut world, &mut model);
            same_searches(&world, &model);
            prop_assert_eq!(world.resource::<Sum>(), &model.sum);
            for id in 0..40 {
                let (mass, pull, tag) = model.entities.get(&id).copied().unwrap_or_default();
                let id = SimId(id);
                prop_assert_eq!(world.get::<Mass>(id).copied(), mass);
                prop_assert_eq!(world.get::<Pull>(id).copied(), pull);
                prop_assert_eq!(world.has::<Tag>(id), tag.is_some());
            }
        }
        same_changes(&mut world, &mut model);
        same_searches(&world, &model);
    }

    #[test]
    fn prop_a_part_that_few_or_many_have_is_found_wherever_it_is(
        (every, other, from) in (1..60_u64, 1..60_u64, 0..60_u64),
    ) {
        let mut world = World::new();
        let (few, many) = (|id| id >= from && id % every == 0, |id| id % other == 0);
        for id in 0..300_u64 {
            prop_assert!(world.spawn(SimId(id), ()));
            let number = Mass(u32::try_from(id).unwrap());
            prop_assert!(!few(id) || world.insert(SimId(id), (number,)));
            prop_assert!(!many(id) || world.insert(SimId(id), (number, Tag)));
        }
        let found = world.query::<(&Mass, Option<&Tag>)>();
        let found: Vec<_> = found.map(|(id, (mass, tag))| (id.0, mass.0, tag.is_some())).collect();
        let wanted = (0..300_u32).map(|id| (u64::from(id), id, many(u64::from(id))));
        let wanted: Vec<_> = wanted.filter(|(id, ..)| few(*id) || many(*id)).collect();
        prop_assert_eq!(found, wanted);
        let both = world.query_filtered::<&Tag, With<Mass>>().map(|(id, _)| id.0);
        prop_assert!(both.eq((0..300).filter(|id| many(*id))));
    }
}
