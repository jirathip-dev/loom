use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use loom_core::{
    NextId, Registry, RegistryError, SectionName, Seed, SimId, State, StateHash, Streams, Tick,
};
use serde::{Deserialize, Serialize};

#[derive(Component, Serialize, Deserialize)]
struct Mass(f32);

#[derive(Component, Serialize, Deserialize)]
struct Tag;

#[derive(Resource, Serialize, Deserialize)]
struct Wind(f32);

#[derive(Resource, Serialize, Deserialize)]
struct Day(u32);

#[derive(Resource)]
struct Cache;

fn core_world() -> World {
    let mut world = World::new();
    world.insert_resource(Tick(1));
    world.insert_resource(NextId(SimId(5)));
    world.insert_resource(Streams::new(Seed(1)));
    world
}

fn name(section: &str) -> SectionName {
    SectionName(section.to_owned())
}

#[test]
fn bug_163_every_part_present_and_not_registered_is_counted_once() {
    for present in 0_u8..32 {
        for registered in 0_u8..32 {
            let has = |set: u8, part: u8| set & (1 << part) != 0;
            let mut world = core_world();
            if has(present, 0) {
                world.spawn((SimId(1), Mass(1.0)));
                world.spawn((SimId(2), Mass(2.0)));
            }
            if has(present, 1) {
                world.spawn((SimId(3), Tag));
            }
            if has(present, 2) {
                world.insert_resource(Wind(1.0));
            }
            if has(present, 3) {
                world.insert_resource(Day(1));
            }
            if has(present, 4) {
                world.insert_resource(Cache);
            }
            let mut registry = Registry::default();
            if has(registered, 0) {
                registry = registry.component::<Mass>("Mass");
            }
            if has(registered, 1) {
                registry = registry.component::<Tag>("Tag");
            }
            if has(registered, 2) {
                registry = registry.resource::<Wind>("Wind");
            }
            if has(registered, 3) {
                registry = registry.resource::<Day>("Day");
            }
            if has(registered, 4) {
                registry = registry.derived::<Cache>("Cache");
            }
            let hidden = usize::try_from((present & !registered).count_ones()).unwrap();
            assert_eq!(
                registry.unregistered(&world),
                hidden,
                "present {present:b}, registered {registered:b}"
            );
        }
    }
}

fn registry() -> Registry {
    Registry::default()
        .resource::<Wind>("Wind")
        .component::<Tag>("Tag")
        .component::<Mass>("Mass")
}

#[test]
fn a_float_that_is_not_finite_fails_to_load_instead_of_changing_the_run() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut part = core_world();
        part.spawn((SimId(1), Mass(bad)));
        let mut resource = core_world();
        resource.insert_resource(Wind(bad));
        for (section, mut world) in [("Mass", part), ("Wind", resource)] {
            let state = registry().capture(&mut world).unwrap();
            let refused = registry().restore(&state).err();
            assert!(
                matches!(&refused, Some(RegistryError::Value { section: s, .. }) if *s == name(section)),
                "{bad} in {section}: {refused:?}"
            );
        }
    }
}

#[test]
fn a_world_without_a_core_resource_or_with_a_shared_id_is_refused() {
    let captured = |edit: fn(&mut World)| {
        let mut world = core_world();
        edit(&mut world);
        registry().capture(&mut world).map(|state| state.tick)
    };
    assert_eq!(captured(|_| ()), Ok(Tick(1)));
    let missing = |core| Err(RegistryError::Missing(core));
    let no_tick = captured(|w| assert!(w.remove_resource::<Tick>().is_some()));
    assert_eq!(no_tick, missing("Tick"));
    let no_next = captured(|w| assert!(w.remove_resource::<NextId>().is_some()));
    assert_eq!(no_next, missing("NextId"));
    let no_streams = captured(|w| assert!(w.remove_resource::<Streams>().is_some()));
    assert_eq!(no_streams, missing("Streams"));
    let shared = captured(|w| {
        w.spawn(SimId(4));
        w.spawn((SimId(4), Tag));
    });
    assert_eq!(shared, Err(RegistryError::DuplicateId(SimId(4))));
}

#[test]
fn a_state_with_an_unknown_section_is_refused() {
    let mut world = core_world();
    world.insert_resource(Wind(2.0));
    world.spawn((SimId(1), Mass(1.0)));
    let state: State = registry().capture(&mut world).unwrap();
    let no_wind = Registry::default().component::<Mass>("Mass");
    let refused = no_wind.restore(&state).err();
    assert_eq!(refused, Some(RegistryError::Unknown(name("Wind"))));
    let no_mass = Registry::default().resource::<Wind>("Wind");
    let refused = no_mass.restore(&state).err();
    assert_eq!(refused, Some(RegistryError::Unknown(name("Mass"))));
}

#[test]
fn a_refusal_says_which_section_or_id_is_wrong() {
    let value = RegistryError::Value {
        section: name("Mass"),
        message: "no number".to_owned(),
    };
    let said = [
        RegistryError::Missing("Tick").to_string(),
        RegistryError::DuplicateId(SimId(4)).to_string(),
        RegistryError::Unknown(name("Wind")).to_string(),
        value.to_string(),
    ];
    assert_eq!(
        said,
        [
            "the world has no Tick resource",
            "two entities share SimId 4",
            "no registered section is named Wind",
            "section Mass: no number",
        ]
    );
}

#[test]
fn only_components_are_listed_in_name_order() {
    let names: Vec<&str> = registry().components().collect();
    assert_eq!(names, ["Mass", "Tag"]);
    assert_eq!(Registry::default().components().count(), 0);
}

#[test]
fn ids_and_ticks_count_up_by_one_and_a_hash_is_xxh3_128() {
    let mut next = NextId(SimId(0));
    let issued: Vec<u64> = (0..4).map(|_| next.issue().0).collect();
    assert_eq!(issued, [0, 1, 2, 3]);
    assert_eq!(next, NextId(SimId(4)));
    assert_eq!(
        [Tick(0).next(), Tick(1).next(), Tick(8).next()],
        [1, 2, 9].map(Tick)
    );
    let empty = StateHash(0x99AA_06D3_0147_98D8_6001_C324_468D_497F);
    assert_eq!(StateHash::of(&[]), empty);
    assert_ne!(StateHash::of(&[0]), empty);
}
