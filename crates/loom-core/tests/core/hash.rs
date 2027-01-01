use loom_core::{
    Registry, SectionName, SimId, State, StateHash, Stream, StreamName, Streams, Tick, World,
};
use serde::{Deserialize, Serialize};

use crate::registry_laws::name;
use crate::shared::{bytes, core_world};

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Pos(f32, f32);

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Walker;

#[derive(Serialize, Deserialize)]
struct Clock {
    day: u32,
}

#[derive(Serialize, Deserialize)]
struct Weather(String);

fn registry() -> Registry {
    Registry::default()
        .component::<Pos>("Pos")
        .component::<Walker>("Walker")
        .resource::<Clock>("Clock")
        .resource::<Weather>("Weather")
}

fn world() -> World {
    core_world(9, 4, 3)
}

fn forward() -> World {
    let mut world = world();
    world.insert_resource(Clock { day: 2 });
    world.insert_resource(Weather("rain".to_owned()));
    assert!(world.spawn(SimId(1), (Walker, Pos(1.5, 2.0),)));
    assert!(world.spawn(SimId(2), (Pos(0.25, 8.0),)));
    assert!(world.spawn(SimId(3), (Walker, Pos(-4.0, 0.0),)));
    world
}

fn backward() -> World {
    let mut world = world();
    world.insert_resource(Weather("rain".to_owned()));
    world.insert_resource(Clock { day: 2 });
    assert!(world.spawn(SimId(3), (Pos(-4.0, 0.0),)));
    assert!(world.spawn(SimId(2), (Pos(0.25, 8.0),)));
    assert!(world.spawn(SimId(1), (Pos(1.5, 2.0),)));
    assert!(world.insert(SimId(1), (Walker,)));
    assert!(world.insert(SimId(3), (Walker,)));
    world
}

#[test]
fn equal_state_built_in_another_order_hashes_equal() -> Result<(), Box<dyn std::error::Error>> {
    let registry = registry();
    let a = registry.capture(&forward())?.hash()?;
    let b = registry.capture(&backward())?.hash()?;
    assert_eq!(a, b);
    assert_eq!(a.tick, Tick(9));
    let names: Vec<&str> = a.sections.keys().map(|name| name.0.as_str()).collect();
    assert_eq!(names, ["Clock", "Pos", "Streams", "Walker", "Weather"]);
    Ok(())
}

#[test]
fn one_changed_bit_changes_the_hash_and_names_its_section() -> Result<(), Box<dyn std::error::Error>>
{
    let registry = registry();
    let before = registry.capture(&forward())?.hash()?;

    let mut changed = forward();
    let pos = changed.get_mut::<Pos>(SimId(2)).unwrap();
    pos.0 = f32::from_bits(pos.0.to_bits() ^ 1);
    let after = registry.capture(&changed)?.hash()?;

    assert_ne!(before.total, after.total);
    let differ: Vec<&SectionName> = before
        .sections
        .iter()
        .filter(|(name, hash)| after.sections.get(*name) != Some(*hash))
        .map(|(name, _)| name)
        .collect();
    assert_eq!(differ, [&name("Pos")]);
    Ok(())
}

#[test]
fn a_state_saved_as_json_restores_to_the_same_hash() -> Result<(), Box<dyn std::error::Error>> {
    let registry = registry();
    let mut original = forward();
    original
        .resource_mut::<Streams>()
        .of(StreamName("drift"))
        .bits();
    let state = registry.capture(&original)?;
    let saved: State = serde_json::from_str(&serde_json::to_string(&state)?)?;
    let restored = registry.capture(&registry.restore(&saved)?)?;
    assert_eq!(restored, state);
    assert_eq!(restored.hash()?, state.hash()?);
    Ok(())
}

#[test]
fn the_total_is_the_hash_of_the_states_canonical_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let state = registry().capture(&forward())?;
    assert_eq!(state.hash()?.total, StateHash::of(&bytes(&state)));
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Dice(Stream);

#[test]
fn a_component_that_holds_a_stream_saves_and_restores() -> Result<(), Box<dyn std::error::Error>> {
    let registry = Registry::default().component::<Dice>("Dice");
    let mut original = world();
    let stream = original
        .resource_mut::<Streams>()
        .of(StreamName("dice"))
        .clone();
    assert!(original.spawn(SimId(1), (Dice(stream),)));
    let state = registry.capture(&original)?;
    let saved: State = serde_json::from_str(&serde_json::to_string(&state)?)?;
    assert_eq!(registry.capture(&registry.restore(&saved)?)?, state);
    Ok(())
}

struct Ground;

#[test]
fn a_derived_resource_is_neither_saved_nor_hashed_and_is_known_as_derived()
-> Result<(), Box<dyn std::error::Error>> {
    let registry = registry().derived::<Ground>("Ground");
    let mut with = forward();
    with.insert_resource(Ground);

    assert_eq!(registry.unregistered(&with), 0);
    assert_eq!(self::registry().unregistered(&with), 1);
    let state = registry.capture(&with)?;
    assert_eq!(state, registry.capture(&forward())?);
    assert!(!state.resources.contains_key(&name("Ground")));
    assert_eq!(state.hash()?, registry.capture(&forward())?.hash()?);
    assert!(registry.is_derived("Ground"));
    assert!(!registry.is_derived("Clock"));
    Ok(())
}
