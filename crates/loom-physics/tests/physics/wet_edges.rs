use crate::drops::{DROP, NONE, dropped, pass, slope, still, wet};
use crate::drops_soft::{leaf, stuffed};
use crate::wet::{cloth, lasting, soak, soak_by, state};
use crate::{TICK, block, cube, fixed, flat, orb};
use loom_physics::{
    Drops, Kind, Part, Piece, Quat, Rain, Soak, Soft, Stain, Thing, Vec2, Vec3, Wetness, World,
};

fn thirsty() -> Soak {
    Soak {
        soaks: 0.002,
        spreads: 2e-5,
        ..Soak::default()
    }
}

fn wetted(world: &World, at: Vec3, of: Soak, ticks: usize) -> (Wetness, Vec<Stain>) {
    let mut drops = still();
    drops.liquid.cling = 100.0;
    drops.add(at, 0.002, Vec3::ZERO).unwrap();
    let before = wet(&drops);
    let mut wetness = lasting(of);
    soak(&mut wetness, &mut drops, world, ticks);
    let now = wet(&drops) + wetness.volume();
    assert!((now / before - 1.0).abs() < 1e-3, "{now} of {before}");
    let stains = wetness.stains().each().to_vec();
    (wetness, stains)
}

fn faces(stains: &[Stain], way: Vec3) -> usize {
    let on = |own: &&Stain| own.normal.is_some_and(|out| out.dot(way) > 0.9);
    stains.iter().filter(on).count()
}

#[test]
fn water_goes_round_an_edge_and_into_a_crease_but_not_through_a_board() {
    let mut world = World::default();
    world.add(fixed(cube(0.05), Vec3::ZERO));
    let (_, stains) = wetted(&world, Vec3::new(0.047, 0.053, 0.0), thirsty(), 1200);
    assert!(faces(&stains, Vec3::Y) > 2 && faces(&stains, Vec3::X) > 2);

    let mut world = World::default();
    let half = Vec3::new(0.05, 0.004, 0.05);
    let id = world.add(fixed(block(half), Vec3::ZERO));
    let (wetness, stains) = wetted(&world, Vec3::Y * 0.007, thirsty(), 1200);
    assert_eq!(faces(&stains, Vec3::Y), stains.len());
    let read = |up: f32| {
        wetness
            .stains()
            .at(Some(id.into()), Vec3::Y * 0.004 * up, Vec3::Y * up)
    };
    assert!(read(1.0).soaked > 0.25 && read(-1.0).soaked == 0.0);

    let mut world = World::default();
    let wall = Part {
        at: Vec3::new(0.05, 0.05, 0.0),
        ..Part::from(cube(0.05))
    };
    let floor = Part {
        at: Vec3::new(0.0, -0.01, 0.0),
        ..Part::from(block(Vec3::new(0.1, 0.01, 0.05)))
    };
    world.add(Piece::new(Kind::Fixed, [floor, wall]));
    let (_, stains) = wetted(&world, Vec3::new(-0.003, 0.003, 0.0), thirsty(), 1200);
    assert!(
        faces(&stains, Vec3::Y) > 1 && faces(&stains, Vec3::NEG_X) > 1,
        "{stains:?}"
    );
    let buried = |own: &Stain| own.at.x > 0.001 && own.at.y < 0.09;
    assert!(!stains.iter().any(buried), "{stains:?}");
}

fn hung(soft: Soft) -> (World, Option<Thing>) {
    let mut world = crate::weightless();
    let id = world.add_soft(soft.placed(Vec3::Y, Quat::IDENTITY));
    (world, Some(id.into()))
}

#[test]
fn a_cloth_is_wet_right_through_and_a_leaf_on_one_side() {
    for (soft, thin, through) in [
        (cloth(), 0.0005, true),
        (leaf(0.1, 0.06, 0.002, 3), 0.001, false),
    ] {
        let (world, on) = hung(soft);
        let mut drops = dropped(Vec3::new(0.05, 1.01, 0.0), DROP, Vec3::NEG_Y);
        let mut wetness = lasting(Soak::default());
        soak(&mut wetness, &mut drops, &world, 300);
        let stains = wetness.stains();
        let read = |up: f32| stains.at(on, Vec3::new(0.05, thin * up, 0.0), Vec3::Y * up);
        assert!(read(1.0).soaked > 0.1, "{:?}", stains.each());
        assert_eq!(read(-1.0).soaked > 0.1, through);
        assert_eq!(stains.each()[0].normal.is_none(), through);
    }
}

fn track(of: Soak) -> (Wetness, Thing) {
    let (world, id) = slope(1.2);
    let mut drops = still();
    let turn = Quat::from_rotation_z(-1.2);
    let at = Vec3::Y + turn * Vec3::new(-0.3, 0.0125, 0.0025);
    drops.add(at, 0.0025, Vec3::ZERO).unwrap();
    let mut wetness = lasting(of);
    let both = (&mut wetness, &mut drops);
    soak_by(both, (&world, &NONE), 1.0 / 24.0, 30);
    (wetness, id.into())
}

#[test]
fn a_drop_that_runs_leaves_a_track_without_a_gap() {
    let (wetness, on) = track(Soak::hard());
    let stains = wetness.stains();
    for at in 0..35_u8 {
        let x = f32::from(at) * 0.01 - 0.25;
        let damp = stains.at(Some(on), Vec3::new(x, 0.01, 0.0025), Vec3::Y);
        assert!(damp.film > 0.3 && damp.soaked == 0.0, "{x}: {damp:?}");
    }
    assert!(track(thirsty()).0.stains().each().len() > 50);
}

#[test]
fn a_thing_that_is_carried_and_one_that_is_led_keep_their_stains() {
    let mut world = World::default();
    let board = Piece::new(Kind::Moved, [block(Vec3::new(0.1, 0.01, 0.1))]);
    let id = world.add(board.placed(Vec3::Y, Quat::IDENTITY));
    let (other, on) = hung(stuffed(cube(0.05), 0.05));
    let Some(Thing::Soft(soft)) = on else {
        unreachable!()
    };
    world.gravity = Vec3::ZERO;
    let soft = world.add_soft(
        other
            .soft(soft)
            .unwrap()
            .clone()
            .placed(Vec3::X, Quat::IDENTITY),
    );
    let mut drops = still();
    drops.liquid.cling = 100.0;
    for at in [Vec3::new(0.03, 1.012, 0.02), Vec3::new(1.03, 0.052, 0.02)] {
        drops.add(at, 0.001, Vec3::ZERO).unwrap();
    }
    let mut wetness = lasting(Soak::default());
    for tick in 0..240_u16 {
        let secs = f32::from(tick) * TICK;
        let turn = Quat::from_rotation_z((secs * 3.0).sin() * 0.3);
        world.carry(
            id,
            Vec3::new(0.05 - 0.05 * (secs * 2.0).cos(), 1.0, 0.0),
            turn,
            TICK,
        );
        world.lead(soft, &|own| Vec3::X + turn * own, 0.0);
        world.step(TICK, &NONE);
        soak(&mut wetness, &mut drops, &world, 1);
    }
    let stains = wetness.stains();
    for (on, high) in [(Thing::Piece(id), 0.01), (Thing::Soft(soft), 0.05)] {
        let own = stains.on(Some(on));
        assert!(!own.is_empty(), "{on:?}");
        let near = |own: &Stain| own.at.distance(Vec3::new(0.03, high, 0.02)) < 0.012;
        assert!(own.iter().all(near), "{own:?}");
    }
}

#[test]
fn water_runs_down_the_ground_and_stays_on_ground_that_is_raised() {
    let hill = |at: Vec2| -at.x * 0.9;
    let raised = |at: Vec2| hill(at) + 0.2;
    let gone = |at: Vec2| if at.x > 0.0 { f32::NAN } else { hill(at) };
    let world = World::default();
    let mut drops = dropped(Vec3::Y * 0.01, 0.002, Vec3::ZERO);
    drops.liquid.cling = 100.0;
    let of = Soak {
        soaks: 0.002,
        ..Soak::default()
    };
    let mut wetness = lasting(of);
    soak_by((&mut wetness, &mut drops), (&world, &hill), TICK, 900);
    let far = |wetness: &Wetness| {
        let each = wetness.stains().each().to_vec();
        let far = each.iter().map(|own| own.at.x);
        far.fold([0.0; 2], |[low, high]: [f32; 2], x| {
            [low.min(x), high.max(x)]
        })
    };
    let [up, down] = far(&wetness);
    assert!(down > 0.004 - up, "{up} {down}");
    let before = wetness.volume();
    drops.clear();
    soak_by((&mut wetness, &mut drops), (&world, &raised), TICK, 61);
    assert!((wetness.volume() / before - 1.0).abs() < 1e-3);
    let on = |own: &Stain| (own.at.y - raised(Vec2::new(own.at.x, own.at.z))).abs() < 1e-5;
    assert!(wetness.stains().each().iter().all(on));
    soak_by((&mut wetness, &mut drops), (&world, &gone), TICK, 61);
    assert!(wetness.volume() < before && far(&wetness)[1] <= 0.0);
}

fn rained(wetness: &mut Wetness, ticks: usize) -> (World, Drops) {
    let mut world = World::default();
    world.add(fixed(orb(0.1), Vec3::Y * 0.1));
    world.add(fixed(cube(0.05), Vec3::new(0.2, 0.05, 0.0)));
    let mut drops = Drops::live();
    drops.dries = 0.0;
    let mut rain = Rain::new(Vec3::Y * 0.5, Vec2::splat(0.3), 600.0, [0.001, 0.002]);
    rain.velocity = Vec3::NEG_Y * 5.0;
    drops.rain.push(rain);
    for _ in 0..ticks {
        soak_by((wetness, &mut drops), (&world, &flat), TICK, 1);
        assert!(wetness.stains().each().len() <= usize::try_from(wetness.most).unwrap());
    }
    (world, drops)
}

#[test]
fn there_are_never_more_places_than_most_and_no_water_is_lost_for_it() {
    let mut wetness = Wetness::live();
    wetness.other.dries = 0.0;
    wetness.most = 300;
    let (world, mut drops) = rained(&mut wetness, 240);
    let count = wetness.stains().each().len();
    assert!(count > 60, "{count}");
    drops.rain.clear();
    pass(&mut drops, &world, 120);
    let all = |wetness: &Wetness, drops: &Drops| wetness.volume() + wet(drops);
    let before = all(&wetness, &drops);
    wetness.most = 100;
    soak_by((&mut wetness, &mut drops), (&world, &flat), TICK, 120);
    assert!(wetness.stains().each().len() <= 100);
    let now = all(&wetness, &drops);
    assert!((now / before - 1.0).abs() < 0.01, "{now} of {before}");
}

#[test]
fn a_material_or_a_form_that_is_changed_keeps_its_water_saved_or_not() {
    let mut world = World::default();
    let id = world.add(fixed(cube(0.05), Vec3::ZERO));
    let (mut wetness, _) = wetted(&world, Vec3::Y * 0.053, thirsty(), 600);
    let before = wetness.volume();
    let same = |wetness: &Wetness| (wetness.volume() / before - 1.0).abs() < 1e-3;
    let mut drops = still();
    for grain in [0.02, 0.003] {
        let finer = Soak {
            grain,
            dries: 0.0,
            ..thirsty()
        };
        wetness.make(Some(id.into()), finer);
        soak(&mut wetness, &mut drops, &world, 1);
        assert!(same(&wetness), "{grain}: {} {before}", wetness.volume());
    }
    let mut other: Wetness = serde_json::from_str(&state(&wetness)).unwrap();
    *world.piece_mut(id).unwrap() = fixed(cube(0.03), Vec3::ZERO);
    for wetness in [&mut wetness, &mut other] {
        soak(wetness, &mut drops, &world, 1);
        assert!(same(wetness));
        let on = |own: &Stain| (own.at.abs().max_element() - 0.03).abs() < 1e-5;
        assert!(wetness.stains().each().iter().all(on));
    }
    assert_eq!(state(&wetness), state(&other));
}

#[test]
fn numbers_that_are_no_good_do_no_harm() {
    let mut world = World::default();
    world.add(fixed(cube(0.05), Vec3::ZERO));
    for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30] {
        let mut wetness = Wetness::default();
        wetness.other = Soak {
            grain: bad,
            holds: bad,
            soaks: bad,
            spreads: bad,
            runs: bad,
            dries: bad,
        };
        let mut drops = dropped(Vec3::Y * 0.06, DROP, Vec3::ZERO);
        soak(&mut wetness, &mut drops, &world, 30);
        wetness.step(bad, &mut drops, &world, &NONE);
        assert!(wetness.volume().is_finite(), "{bad}");
        for own in wetness.stains().each() {
            let damp = own.damp;
            assert!((0.0..=1.0).contains(&damp.soaked) && (0.0..=1.0).contains(&damp.film));
            assert!(own.at.is_finite() && own.radius.is_finite());
        }
    }
}

#[test]
fn what_is_wet_is_darker_and_glossier_and_can_be_had_as_few_balls() {
    let mut wetness = Wetness::live();
    rained(&mut wetness, 200);
    let stains = wetness.stains();
    let balls = stains.gathered(None, 256);
    assert!(stains.on(None).len() > 256 && balls.len() <= 256 && balls.len() > 30);
    for own in stains.on(None) {
        let near = |ball: &&Stain| ball.at.distance(own.at) + own.radius <= ball.radius * 1.001;
        assert!(balls.iter().any(|ball| near(&ball)));
        let read = stains.at(None, own.at, Vec3::Y);
        assert!(read.soaked >= own.damp.soaked && read.film >= own.damp.film);
        assert!(read.shade() < 1.0 && read.shade() >= 0.55);
        assert!(read.roughness(0.8) < 0.8 && read.roughness(0.8) >= 0.08);
    }
    let dry = stains.at(None, Vec3::X * 9.0, Vec3::Y);
    assert_eq!((dry.shade(), dry.roughness(0.8)), (1.0, 0.8));
}
