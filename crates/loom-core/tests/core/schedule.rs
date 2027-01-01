use loom_core::{Runner, SimId, Tick, World};

#[derive(Default)]
struct Seen(Vec<String>);

fn first(world: &mut World) {
    world.resource_mut::<Seen>().0.push("first".to_owned());
}

fn second(world: &mut World) {
    world.resource_mut::<Seen>().0.push("second".to_owned());
}

fn visit(world: &mut World) {
    let ids: Vec<String> = world
        .query::<()>()
        .map(|(id, ())| id.0.to_string())
        .collect();
    world.resource_mut::<Seen>().0.extend(ids);
}

#[test]
fn a_step_runs_each_system_once_in_order_then_advances_the_tick() {
    let mut world = World::new();
    world.insert_resource(Seen::default());
    for id in [5, 1, 3] {
        assert!(world.spawn(SimId(id), ()));
    }
    let mut runner = Runner::new(&[second, visit, first]);
    runner.step(&mut world);
    runner.step(&mut world);
    let seen = &world.resource::<Seen>().0;
    assert_eq!(
        seen,
        &[
            "second", "1", "3", "5", "first", "second", "1", "3", "5", "first"
        ]
    );
    assert_eq!(*world.resource::<Tick>(), Tick(2));
}
