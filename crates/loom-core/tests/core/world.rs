use std::panic::{AssertUnwindSafe, catch_unwind};

use loom_core::{Or, Registry, SimId, With, Without, World};

#[derive(Clone, Debug, PartialEq)]
struct Mass(u32);

#[derive(Clone, Debug, PartialEq)]
struct Pull(i32);

#[derive(Debug, PartialEq)]
struct Tag;

#[derive(Debug, PartialEq)]
struct Wind(f32);

#[derive(Debug, PartialEq)]
struct Day(u32);

fn world() -> World {
    let mut world = World::new();
    assert!(world.spawn(SimId(7), (Mass(70), Tag)));
    assert!(world.spawn(SimId(2), (Mass(20), Pull(-2))));
    assert!(world.spawn(SimId(9), (Pull(-9), Tag)));
    assert!(world.spawn(SimId(4), ()));
    assert!(world.spawn(SimId(5), (Mass(50), Pull(-5), Tag)));
    world
}

fn ids<T>(found: impl Iterator<Item = (SimId, T)>) -> Vec<u64> {
    found.map(|(id, _)| id.0).collect()
}

#[test]
fn a_shared_value_is_one_of_its_type_read_changed_and_replaced() {
    let mut world = World::new();
    assert_eq!(world.get_resource::<Day>(), None);
    assert_eq!(world.get_resource_mut::<Day>(), None);
    world.insert_resource(Day(1));
    world.insert_resource(Wind(0.5));
    world.resource_mut::<Day>().0 += 1;
    assert_eq!(world.resource::<Day>(), &Day(2));
    world.insert_resource(Day(9));
    world.get_resource_mut::<Day>().unwrap().0 += 1;
    assert_eq!(world.get_resource::<Day>(), Some(&Day(10)));
    assert_eq!(world.resource::<Wind>(), &Wind(0.5));
}

#[test]
#[should_panic(expected = "the world has no shared value core::world::Day")]
fn reading_a_shared_value_that_is_not_there_stops_with_its_type() {
    assert_eq!(World::new().resource::<Day>(), &Day(1));
}

#[test]
#[should_panic(expected = "the world has no shared value core::world::Day")]
fn changing_a_shared_value_that_is_not_there_stops_with_its_type() {
    World::new().resource_mut::<Day>().0 = 1;
}

#[test]
#[should_panic(expected = "the world has no shared value core::world::Day")]
fn lending_a_shared_value_that_is_not_there_stops_with_its_type() {
    World::new().resource_scope(|_, _: &mut Day| ());
}

#[test]
fn a_lent_value_is_away_while_the_rest_of_the_world_stays_usable() {
    let mut world = world();
    world.insert_resource(Day(1));
    world.insert_resource(Wind(2.0));
    let said = world.resource_scope(|world, day: &mut Day| {
        assert_eq!(world.get_resource::<Day>(), None);
        world.resource_scope(|world, wind: &mut Wind| {
            wind.0 *= 2.0;
            assert!(world.spawn(SimId(1), (Mass(10),)));
            assert!(world.despawn(SimId(9)));
            for (_, mass) in world.query_mut::<&mut Mass>() {
                day.0 += mass.0;
            }
        });
        "done"
    });
    assert_eq!(said, "done");
    assert_eq!(world.resource::<Wind>(), &Wind(4.0));
    assert_eq!(world.resource::<Day>(), &Day(151));
    assert_eq!(ids(world.query::<()>()), [1, 2, 4, 5, 7]);
}

fn stopped<T>(work: impl FnOnce() -> T) -> String {
    let Err(said) = catch_unwind(AssertUnwindSafe(work)) else {
        return "it went on".to_owned();
    };
    let fixed = said.downcast_ref::<&str>().map(|said| (*said).to_owned());
    fixed.unwrap_or_else(|| *said.downcast::<String>().unwrap())
}

#[test]
fn a_lent_value_comes_back_changed_when_its_scope_panics() {
    let mut world = World::new();
    world.insert_resource(Day(1));
    let said = stopped(|| {
        world.resource_scope(|world, day: &mut Day| {
            day.0 = 2;
            world.resource::<Wind>().0
        })
    });
    assert_eq!(said, "the world has no shared value core::world::Wind");
    assert_eq!(world.get_resource::<Day>(), Some(&Day(2)));
}

#[test]
fn every_lent_value_comes_back_when_a_scope_within_scopes_panics() {
    let mut world = world();
    world.insert_resource(Day(1));
    world.insert_resource(Wind(1.0));
    let said = stopped(|| {
        world.resource_scope(|world, day: &mut Day| {
            day.0 = 2;
            world.resource_scope(|world, wind: &mut Wind| {
                wind.0 = 2.0;
                world.resource_scope(|_, _: &mut Mass| ());
            });
        });
    });
    assert_eq!(said, "the world has no shared value core::world::Mass");
    assert_eq!(world.get_resource::<Day>(), Some(&Day(2)));
    assert_eq!(world.get_resource::<Wind>(), Some(&Wind(2.0)));
    world.resource_scope(|world, day: &mut Day| {
        let inner = stopped(|| world.resource_scope(|_, _: &mut Wind| panic!("inner")));
        assert_eq!(inner, "inner");
        assert_eq!(world.get_resource::<Wind>(), Some(&Wind(2.0)));
        day.0 = 3;
    });
    assert_eq!(world.get_resource::<Day>(), Some(&Day(3)));
}

#[test]
fn a_second_value_put_in_while_the_first_is_lent_out_stops_and_the_lent_one_stays() {
    let second = "a second core::world::Day was put into the world while its own was lent out";
    let mut world = World::new();
    world.insert_resource(Day(1));
    let said = stopped(|| {
        world.resource_scope(|world, day: &mut Day| {
            day.0 = 2;
            world.insert_resource(Day(9));
        });
    });
    assert_eq!(said, second);
    assert_eq!(world.get_resource::<Day>(), Some(&Day(2)));
    let said = stopped(|| {
        world.resource_scope(|world, day: &mut Day| {
            day.0 = 3;
            world.insert_resource(Day(9));
            panic!("its own")
        })
    });
    assert_eq!(said, "its own");
    assert_eq!(world.get_resource::<Day>(), Some(&Day(3)));
}

#[test]
fn no_way_in_gives_a_part_to_an_entity_that_is_gone() {
    let ways: [fn(&mut World, SimId) -> bool; 4] = [
        |world, id| world.insert(id, (Mass(1),)),
        |world, id| world.insert(id, (Mass(1), Pull(1), Tag)),
        |world, id| world.insert(id, ()),
        |world, id| {
            world.insert_resource(Day(1));
            world.resource_scope(|world, _: &mut Day| world.insert(id, (Mass(1),)))
        },
    ];
    for id in [7, 2, 9, 3].map(SimId) {
        for (number, way) in ways.iter().enumerate() {
            let mut world = world();
            let _ = world.despawn(id);
            assert!(!way(&mut world, id), "way {number}, {id:?}");
            assert!(!world.has::<Mass>(id) && !world.has::<Pull>(id) && !world.has::<Tag>(id));
            let found = world.query::<(Option<&Mass>, Option<&Pull>, Option<&Tag>)>();
            assert!(!ids(found).contains(&id.0));
            assert!(!ids(world.query::<&Mass>()).contains(&id.0));
            assert!(!ids(world.query_mut::<&mut Mass>()).contains(&id.0));
            assert!(world.spawn(id, ()), "way {number}, {id:?}");
            assert!(!world.has::<Mass>(id) && !world.has::<Pull>(id) && !world.has::<Tag>(id));
        }
    }
    let mut world = world();
    assert!(!world.spawn(SimId(4), (Mass(1),)), "taken");
    assert!(!world.has::<Mass>(SimId(4)));
}

type Way = (&'static str, fn(&mut World));

fn all_refuse_sim_id(ways: &[Way]) {
    let wanted = "SimId is no part of an entity: each search gives it as the first of its pair, \
        and spawn and insert take it as their first argument";
    for make in [World::new, world] {
        for (way, name_it) in ways {
            let mut world = make();
            let before = ids(world.query::<()>());
            assert_eq!(stopped(|| name_it(&mut world)), wanted, "{way}");
            assert_eq!(ids(world.query::<()>()), before, "{way}");
        }
    }
}

#[test]
fn a_search_that_names_sim_id_stops_at_once_and_says_where_an_id_comes_from() {
    all_refuse_sim_id(&[
        ("read", |w| drop(w.query::<&SimId>())),
        ("read beside", |w| drop(w.query::<(&SimId, &Mass)>())),
        ("read after", |w| drop(w.query::<(&Day, &SimId)>())),
        ("read, maybe", |w| drop(w.query::<Option<&SimId>>())),
        ("write", |w| drop(w.query_mut::<&mut SimId>())),
        ("write, maybe", |w| {
            drop(w.query_mut::<Option<&mut SimId>>());
        }),
        ("read by a writer", |w| {
            drop(w.query_mut::<(&SimId, &mut Mass)>());
        }),
        ("maybe by a writer", |w| {
            drop(w.query_mut::<(&mut Mass, Option<&SimId>)>());
        }),
        ("read, filtered", |w| {
            drop(w.query_filtered::<&SimId, With<Mass>>());
        }),
        ("With", |w| drop(w.query_filtered::<&Mass, With<SimId>>())),
        ("Without", |w| {
            drop(w.query_filtered::<&Mass, Without<SimId>>());
        }),
        ("Or, first", |w| {
            drop(w.query_filtered::<(), Or<(With<SimId>, With<Mass>)>>());
        }),
        ("Or, second", |w| {
            drop(w.query_filtered::<(), Or<(With<Mass>, Without<SimId>)>>());
        }),
        ("With by a writer", |w| {
            drop(w.query_filtered_mut::<&mut Mass, With<SimId>>());
        }),
        ("Without by a writer", |w| {
            drop(w.query_filtered_mut::<&mut Mass, Without<SimId>>());
        }),
        ("Or by a writer", |w| {
            drop(w.query_filtered_mut::<&mut Mass, Or<(With<Tag>, With<SimId>)>>());
        }),
    ]);
}

#[test]
fn a_call_that_names_sim_id_as_a_part_stops_at_once_and_says_where_an_id_comes_from() {
    all_refuse_sim_id(&[
        ("get", |w| assert_eq!(w.get::<SimId>(SimId(7)), None)),
        ("get_mut", |w| {
            assert_eq!(w.get_mut::<SimId>(SimId(7)), None);
        }),
        ("has", |w| assert!(!w.has::<SimId>(SimId(7)))),
        ("remove", |w| assert_eq!(w.remove::<SimId>(SimId(7)), None)),
        ("insert", |w| {
            assert!(!w.insert(SimId(7), (Mass(1), SimId(7))));
        }),
        ("spawn", |w| {
            assert!(!w.spawn(SimId(7), (SimId(7), Mass(1))));
        }),
        ("spawn of a new one", |w| {
            assert!(!w.spawn(SimId(8), (SimId(8),)));
        }),
        ("Registry::component", |_| {
            drop(Registry::default().component::<SimId>("SimId"));
        }),
    ]);
}

#[test]
fn a_sim_id_can_be_a_shared_value_and_within_a_part() {
    #[derive(Debug, PartialEq)]
    struct Target(SimId);
    let mut world = world();
    world.insert_resource(SimId(7));
    assert!(world.insert(SimId(2), (Target(SimId(9)),)));
    assert_eq!(world.resource::<SimId>(), &SimId(7));
    let found: Vec<_> = world.query::<&Target>().collect();
    assert_eq!(found, [(SimId(2), &Target(SimId(9)))]);
}

#[test]
fn an_entity_is_its_id_and_an_id_is_given_once() {
    let mut world = world();
    assert!(!world.spawn(SimId(7), (Mass(1), Pull(1))), "taken");
    assert_eq!(world.get::<Mass>(SimId(7)), Some(&Mass(70)));
    assert!(!world.has::<Pull>(SimId(7)));
    assert!(!world.insert(SimId(8), (Mass(1),)), "nobody is there");
    assert!(!world.despawn(SimId(8)));
    assert_eq!(world.get::<Mass>(SimId(8)), None);
    assert!(world.despawn(SimId(7)));
    assert!(!world.despawn(SimId(7)));
    assert!(world.spawn(SimId(7), (Pull(1),)), "free again");
    assert!(!world.has::<Mass>(SimId(7)) && !world.has::<Tag>(SimId(7)));
}

#[test]
fn a_part_is_read_changed_replaced_and_taken_by_id() {
    let mut world = world();
    let id = SimId(5);
    assert!(world.has::<Mass>(id) && world.has::<Tag>(id));
    world.get_mut::<Mass>(id).unwrap().0 += 1;
    assert_eq!(world.get::<Mass>(id), Some(&Mass(51)));
    assert!(world.insert(id, (Mass(1), Pull(2))));
    assert_eq!(world.remove::<Mass>(id), Some(Mass(1)));
    assert_eq!(world.remove::<Mass>(id), None);
    assert_eq!(world.get::<Mass>(id), None);
    assert_eq!(world.get_mut::<Mass>(id), None);
    assert_eq!(world.get::<Pull>(id), Some(&Pull(2)));
    assert_eq!(world.get::<Mass>(SimId(2)), Some(&Mass(20)));
    assert_eq!(world.get::<Mass>(SimId(7)), Some(&Mass(70)));
    assert_eq!(world.remove::<Day>(id), None, "no entity has one");
}

#[test]
fn a_search_reads_parts_together_some_of_them_optional() {
    let world = world();
    let both: Vec<_> = world.query::<(&Mass, &Pull)>().collect();
    let wanted = [
        (SimId(2), (&Mass(20), &Pull(-2))),
        (SimId(5), (&Mass(50), &Pull(-5))),
    ];
    assert_eq!(both, wanted);
    let maybe: Vec<_> = world.query::<(&Mass, Option<&Pull>)>().collect();
    let wanted = [
        (SimId(2), (&Mass(20), Some(&Pull(-2)))),
        (SimId(5), (&Mass(50), Some(&Pull(-5)))),
        (SimId(7), (&Mass(70), None)),
    ];
    assert_eq!(maybe, wanted);
    let one: Vec<_> = world.query::<&Pull>().map(|(_, pull)| pull.0).collect();
    assert_eq!(one, [-2, -5, -9]);
    let none: Vec<_> = world.query::<Option<&Mass>>().collect();
    assert_eq!(none.len(), 5);
    assert_eq!(none[1], (SimId(4), None));
    assert_eq!(
        world.query::<(&Mass, &Day)>().count(),
        0,
        "no entity has it"
    );
    assert_eq!(world.query::<(&Mass, Option<&Day>)>().count(), 3);
}

#[test]
fn a_search_changes_one_or_both_of_two_parts() {
    let mut world = world();
    for (id, (mass, pull)) in world.query_mut::<(&mut Mass, &Pull)>() {
        mass.0 = mass.0.strict_add_signed(pull.0) * u32::try_from(id.0).unwrap();
    }
    for (_, (mass, pull)) in world.query_mut::<(&mut Mass, &mut Pull)>() {
        mass.0 += 1;
        pull.0 -= 1;
    }
    for (_, (mass, pull)) in world.query_mut::<(Option<&Mass>, &mut Pull)>() {
        pull.0 += mass.map_or(100, |_| 0);
    }
    let all: Vec<_> = world.query::<(Option<&Mass>, Option<&Pull>)>().collect();
    let wanted = [
        (SimId(2), (Some(&Mass(37)), Some(&Pull(-3)))),
        (SimId(4), (None, None)),
        (SimId(5), (Some(&Mass(226)), Some(&Pull(-6)))),
        (SimId(7), (Some(&Mass(70)), None)),
        (SimId(9), (None, Some(&Pull(91)))),
    ];
    assert_eq!(all, wanted);
}

#[test]
fn a_search_is_filtered_by_with_without_and_either_of_two() {
    let mut world = world();
    assert_eq!(ids(world.query_filtered::<&Mass, With<Tag>>()), [5, 7]);
    assert_eq!(ids(world.query_filtered::<&Mass, Without<Tag>>()), [2]);
    assert_eq!(ids(world.query_filtered::<(), Without<Tag>>()), [2, 4]);
    let either = world.query_filtered::<(), Or<(With<Mass>, With<Pull>)>>();
    assert_eq!(ids(either), [2, 5, 7, 9]);
    let either = world.query_filtered::<(), Or<(Without<Mass>, With<Pull>)>>();
    assert_eq!(ids(either), [2, 4, 5, 9]);
    let all = world.query_filtered::<&Mass, (With<Pull>, Without<Tag>)>();
    assert_eq!(ids(all), [2]);
    let changed = world.query_filtered_mut::<&mut Pull, (With<Tag>, With<Pull>)>();
    assert_eq!(ids(changed.map(|(id, pull)| (id, pull.0 = 0))), [5, 9]);
    let pulls: Vec<_> = world.query::<&Pull>().map(|(_, pull)| pull.0).collect();
    assert_eq!(pulls, [-2, 0, 0]);
}

#[test]
#[should_panic(expected = "names core::world::Mass twice")]
fn a_search_that_would_lend_one_part_twice_stops_with_its_type() {
    let _ = world().query_mut::<(&mut Mass, &Mass)>().count();
}

#[test]
#[should_panic(expected = "names core::world::Mass twice")]
fn a_search_that_names_a_part_twice_stops_even_while_nobody_has_one() {
    let _ = World::new().query_mut::<(&mut Mass, &mut Mass)>().count();
}

#[test]
fn a_world_can_be_sent_to_another_thread() {
    fn sent<T: Send + Sync>(_: &T) {}
    sent(&world());
}
