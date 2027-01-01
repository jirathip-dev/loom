use loom_core::{
    NextId, Registry, RegistryError, SectionName, Seed, SimId, State, StateHash, Streams, Tick,
    World,
};
use serde::{Deserialize, Serialize};

use crate::shared;

#[derive(Serialize, Deserialize)]
struct Mass(f32);

#[derive(Serialize, Deserialize)]
struct Tag;

#[derive(Serialize, Deserialize)]
struct Wind(f32);

#[derive(Serialize, Deserialize)]
struct Day(u32);

struct Cache;

fn core_world() -> World {
    shared::core_world(1, 5, 1)
}

pub fn name(section: &str) -> SectionName {
    SectionName(section.to_owned())
}

#[test]
fn bug_163_every_part_present_and_not_registered_is_counted_once() {
    let put: [fn(&mut World); 5] = [
        |world| {
            assert!(world.spawn(SimId(1), (Mass(1.0),)));
            assert!(world.spawn(SimId(2), (Mass(2.0),)));
        },
        |world| {
            assert!(world.spawn(SimId(3), (Tag,)));
        },
        |world| world.insert_resource(Wind(1.0)),
        |world| world.insert_resource(Day(1)),
        |world| world.insert_resource(Cache),
    ];
    let register: [fn(Registry) -> Registry; 5] = [
        |registry| registry.component::<Mass>("Mass"),
        |registry| registry.component::<Tag>("Tag"),
        |registry| registry.resource::<Wind>("Wind"),
        |registry| registry.resource::<Day>("Day"),
        |registry| registry.derived::<Cache>("Cache"),
    ];
    let parts_of = |set: u8| (0..5_usize).filter(move |part| set & (1_u8 << part) != 0);
    for present in 0_u8..32 {
        for registered in 0_u8..32 {
            let mut world = core_world();
            for part in parts_of(present) {
                put[part](&mut world);
            }
            let mut registry = Registry::default();
            for part in parts_of(registered) {
                registry = register[part](registry);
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

#[test]
fn a_type_that_is_part_and_shared_value_is_known_only_where_it_is_registered() {
    let worlds: [fn(&mut World); 4] = [
        |_| (),
        |world| assert!(world.spawn(SimId(1), (Mass(1.0),))),
        |world| world.insert_resource(Mass(2.0)),
        |world| {
            assert!(world.spawn(SimId(1), (Mass(1.0),)));
            world.insert_resource(Mass(2.0));
        },
    ];
    let registries: [fn(Registry) -> Registry; 6] = [
        |registry| registry,
        |registry| registry.component::<Mass>("Mass"),
        |registry| registry.resource::<Mass>("Mass"),
        |registry| registry.component::<Mass>("Mass").resource::<Mass>("Mass"),
        |registry| registry.derived::<Mass>("Mass"),
        |registry| registry.component::<Mass>("Mass").derived::<Mass>("Mass"),
    ];
    let hidden = [
        [0, 0, 0, 0, 0, 0],
        [1, 0, 1, 0, 1, 0],
        [1, 1, 0, 0, 0, 0],
        [2, 1, 1, 0, 1, 0],
    ];
    for (put, hidden) in worlds.iter().zip(hidden) {
        let mut world = core_world();
        put(&mut world);
        let counted = registries.map(|register| register(Registry::default()).unregistered(&world));
        assert_eq!(counted, hidden);
    }
}

#[test]
fn a_type_that_is_part_and_shared_value_comes_back_as_both() {
    let registry = || registry().resource::<Mass>("Stock");
    let mut world = core_world();
    world.insert_resource(Mass(2.0));
    assert!(world.spawn(SimId(1), (Mass(1.0),)));
    assert_eq!(registry().unregistered(&world), 0);
    let state = registry().capture(&world).unwrap();
    let back = registry().restore(&state).unwrap();
    assert_eq!(back.resource::<Mass>().0.to_bits(), 2.0_f32.to_bits());
    let part = back.get::<Mass>(SimId(1)).unwrap();
    assert_eq!(part.0.to_bits(), 1.0_f32.to_bits());
}

#[test]
fn a_core_value_held_as_a_part_is_counted_as_it_is_not_saved() {
    let mut world = core_world();
    assert!(world.spawn(SimId(1), (Tick(4), NextId(SimId(2)), Streams::new(Seed(1)))));
    assert_eq!(Registry::default().unregistered(&world), 3);
    let born = Registry::default().component::<Tick>("Born");
    assert_eq!(born.unregistered(&world), 2);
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
        assert!(part.spawn(SimId(1), (Mass(bad),)));
        let mut resource = core_world();
        resource.insert_resource(Wind(bad));
        for (section, world) in [("Mass", part), ("Wind", resource)] {
            let state = registry().capture(&world).unwrap();
            let refused = registry().restore(&state).err();
            assert!(
                matches!(&refused, Some(RegistryError::Value { section: s, .. }) if *s == name(section)),
                "{bad} in {section}: {refused:?}"
            );
        }
    }
}

#[test]
fn a_world_without_a_core_resource_is_refused() {
    for missing in ["Tick", "NextId", "Streams"] {
        let mut world = World::new();
        if missing != "Tick" {
            world.insert_resource(Tick(1));
        }
        if missing != "NextId" {
            world.insert_resource(NextId(SimId(5)));
        }
        if missing != "Streams" {
            world.insert_resource(Streams::new(Seed(1)));
        }
        let refused = registry().capture(&world);
        assert_eq!(refused, Err(RegistryError::Missing(missing)));
    }
    assert!(registry().capture(&core_world()).is_ok());
}

#[test]
fn a_state_with_an_unknown_section_is_refused() {
    let mut world = core_world();
    world.insert_resource(Wind(2.0));
    assert!(world.spawn(SimId(1), (Mass(1.0),)));
    let state: State = registry().capture(&world).unwrap();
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
        RegistryError::Unknown(name("Wind")).to_string(),
        value.to_string(),
    ];
    assert_eq!(
        said,
        [
            "the world has no Tick resource",
            "no registered section is named Wind",
            "section Mass: no number",
        ]
    );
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

#[test]
fn a_part_that_no_entity_has_any_more_is_still_counted() {
    let mut world = core_world();
    assert!(world.spawn(SimId(1), (Mass(1.0),)) && world.spawn(SimId(2), (Tag,)));
    assert!(world.despawn(SimId(1)) && world.remove::<Tag>(SimId(2)).is_some());
    assert_eq!(Registry::default().unregistered(&world), 2);
    assert_eq!(world.query_mut::<&mut Wind>().count(), 0);
    let searched = Registry::default().unregistered(&world);
    assert_eq!(searched, 2, "a search puts nothing into the world");
    assert_eq!(registry().unregistered(&world), 0);
}
