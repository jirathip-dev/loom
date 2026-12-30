use crate::drops::{DROP, NONE, dropped, still, wet};
use crate::wet::{Ground, cloth, lasting, soak_by, state};
use crate::{TICK, block, fixed, orb};
use loom_physics::{
    Drops, Kind, Landing, Piece, Quat, Soak, Stains, Thing, Vec2, Vec3, Wetness, World,
};

const FRAME: f32 = 1.0 / 24.0;

fn glass(live: bool) -> Wetness {
    let mut wetness = lasting(Soak::hard());
    if live {
        wetness.rough = true;
        wetness.other.grain = 0.01;
    }
    wetness
}

struct Scene<'a> {
    name: &'static str,
    world: World,
    on: Option<Thing>,
    ground: Ground<'a>,
}

fn board(half: Vec3) -> Scene<'static> {
    let mut world = World::default();
    let id = world.add(fixed(block(half), Vec3::NEG_Y * half.y));
    Scene {
        name: "board",
        world,
        on: Some(id.into()),
        ground: &NONE,
    }
}

fn floors() -> Vec<Scene<'static>> {
    let mut each = vec![
        board(Vec3::new(1.0, 0.01, 0.2)),
        Scene {
            name: "ground",
            world: World::default(),
            on: None,
            ground: &|_| 0.0,
        },
    ];
    let mut world = World::default();
    let half = Vec3::new(1.0, 0.01, 0.2);
    let moved = Piece::new(Kind::Moved, [block(half)]);
    let id = world.add(moved.placed(Vec3::NEG_Y * half.y, Quat::IDENTITY));
    each.push(Scene {
        name: "board that is carried",
        world,
        on: Some(id.into()),
        ground: &NONE,
    });
    each
}

fn own(scene: &Scene, at: Vec3) -> Vec3 {
    match scene.on {
        Some(Thing::Piece(id)) => {
            let place = scene.world.piece(id).unwrap().matrix();
            place.inverse().transform_point3(at)
        }
        _ => at,
    }
}

fn frames(
    scene: &mut Scene,
    (wetness, drops): (&mut Wetness, &mut Drops),
    dt: f32,
    count: u16,
) -> Vec<(Landing, Vec3)> {
    let mut landings = Vec::new();
    for tick in 0..count {
        if let Some(Thing::Piece(id)) = scene.on
            && scene.world.piece(id).unwrap().kind == Kind::Moved
        {
            let at = Vec3::new(0.5 * f32::from(tick + 1) * dt, -0.01, 0.0);
            scene.world.carry(id, at, Quat::IDENTITY, dt);
            scene.world.step(dt, scene.ground);
        }
        soak_by((wetness, drops), (&scene.world, scene.ground), dt, 1);
        let each = drops.landings().iter().filter(|own| own.on == scene.on);
        let back = |own: &Landing| match scene.name {
            "board that is carried" => Vec3::X * 0.5 * (dt - own.after),
            _ => Vec3::ZERO,
        };
        landings.extend(each.map(|own| (*own, self::own(scene, own.at + back(own)))));
    }
    landings
}

fn film(stains: &Stains, on: Option<Thing>, at: Vec3) -> f32 {
    stains.at(on, at, Vec3::Y).film
}

#[test]
fn a_drop_that_slides_wets_where_it_struck_and_all_its_way_from_there() {
    for dt in [FRAME, TICK] {
        for live in [false, true] {
            for speed in [0.3, 3.0, 6.0] {
                for mut scene in floors() {
                    let name = scene.name;
                    let told = format!("{name} {speed} {live} {dt}");
                    let velocity = Vec3::new(speed, -1.0, 0.0);
                    let mut drops = dropped(Vec3::new(0.0, 0.008, 0.0025), DROP, velocity);
                    drops.liquid.cling = 0.0;
                    let before = wet(&drops);
                    let mut wetness = glass(live);
                    let both = (&mut wetness, &mut drops);
                    let landings = frames(&mut scene, both, dt, 2);
                    let [(_, struck)] = landings[..] else {
                        panic!("{told}: {landings:?}");
                    };
                    let bead = drops.beads().next().unwrap();
                    let end = own(&scene, bead.at);
                    let stains = wetness.stains();
                    for part in 0..=40_u8 {
                        let at = struck.lerp(end, f32::from(part) / 40.0);
                        let film = film(&stains, scene.on, at);
                        let least = if live { 0.05 } else { 0.2 };
                        assert!(film > least, "{told}: {film} at {at} of {struck} to {end}");
                    }
                    let now = wet(&drops) + wetness.volume();
                    assert!((now / before - 1.0).abs() < 1e-3, "{told}");
                }
            }
        }
    }
}

#[test]
fn a_drop_that_leaves_a_narrow_board_in_the_same_frame_has_wetted_it() {
    for (half, speed) in [(0.01, 3.0), (0.01, 2.5), (0.004, 3.0), (0.02, 6.0)] {
        let mut scene = board(Vec3::new(half, 0.01, 0.1));
        let velocity = Vec3::new(speed, -2.0, 0.0);
        let at = Vec3::new(-0.002 - speed * 0.0005, 0.0025, 0.0025);
        let mut drops = dropped(at, DROP, velocity);
        drops.liquid.cling = 0.0;
        let before = wet(&drops);
        let mut wetness = glass(false);
        let both = (&mut wetness, &mut drops);
        let landings = frames(&mut scene, both, FRAME, 1);
        let bead = drops.beads().next().unwrap();
        assert!(bead.normal.is_none() && bead.at.x > half, "{bead:?}");
        let stains = wetness.stains();
        let film = film(&stains, scene.on, landings[0].1);
        assert!(film > 0.2, "{half} {speed}: {film}");
        let lost = before - wet(&drops);
        assert!(lost > 0.0 && (wetness.volume() / lost - 1.0).abs() < 1e-2);
    }
}

#[test]
fn two_that_become_one_in_the_same_frame_both_wet_where_they_struck() {
    let mut scene = board(Vec3::new(0.2, 0.01, 0.2));
    let mut drops = still();
    for (x, radius) in [(-0.0012, 0.001), (0.0012, 0.0015)] {
        let at = Vec3::new(x * 4.0, 0.0025, 0.0025);
        let velocity = Vec3::new(-x.signum() * 0.8, -0.4, 0.0);
        drops.add(at, radius, velocity).unwrap();
    }
    drops.liquid.cling = 0.0;
    let before = wet(&drops);
    let mut wetness = glass(false);
    wetness.other.grain = 0.001;
    let both = (&mut wetness, &mut drops);
    let landings = frames(&mut scene, both, FRAME, 1);
    assert_eq!((landings.len(), drops.beads().count()), (2, 1));
    let stains = wetness.stains();
    for (landing, at) in landings {
        let film = film(&stains, scene.on, at);
        assert!(film > 0.2, "{film} {landing:?}");
    }
    let now = wet(&drops) + wetness.volume();
    assert!((now / before - 1.0).abs() < 1e-3);
}

#[test]
fn a_mist_that_dries_where_it_lands_has_wetted_that() {
    for (radius, live) in [(4e-5, false), (4e-5, true), (5.2e-5, true)] {
        let mut scene = board(Vec3::new(0.2, 0.01, 0.2));
        let mut drops = if live {
            Drops::live()
        } else {
            Drops::default()
        };
        for i in 0..100_u8 {
            let [x, z] = [i % 10, i / 10].map(|i| f32::from(i) * 0.002);
            let at = Vec3::new(x, 0.003, z);
            drops.add(at, radius, Vec3::NEG_Y * 0.4).unwrap();
        }
        let before = wet(&drops);
        let mut wetness = lasting(Soak::default());
        frames(&mut scene, (&mut wetness, &mut drops), TICK, 6);
        let now = wet(&drops) + wetness.volume();
        assert!(
            now > before * 0.999 && now < before * 1.001,
            "{now} {before}"
        );
    }
}

#[test]
fn a_drop_on_a_cloth_that_swings_wets_where_it_struck() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let mut soft = cloth();
    for corner in [(-0.1, -0.1), (0.1, -0.1), (0.1, 0.1), (-0.1, 0.1)] {
        soft = soft.held(Vec3::new(corner.0, 0.0, corner.1));
    }
    let id = world.add_soft(soft);
    let mut drops = dropped(
        Vec3::new(-0.02, 0.006, 0.0),
        DROP,
        Vec3::new(1.5, -1.0, 0.0),
    );
    drops.liquid.cling = 0.0;
    let mut wetness = glass(false);
    let both = (&mut wetness, &mut drops);
    soak_by(both, (&world, &NONE), FRAME, 1);
    let landing = drops.landings()[0];
    let film = film(&wetness.stains(), Some(id.into()), landing.at);
    assert!(film > 0.2, "{film} {landing:?}");
}

#[test]
fn water_soaks_in_from_when_it_came_and_no_sooner() {
    let of = Soak::default();
    let mut late = 0;
    for part in 1..=120_u8 {
        let mut scene = board(Vec3::new(0.2, 0.01, 0.2));
        let high = DROP + f32::from(part) * 0.0005;
        let mut drops = dropped(Vec3::Y * high, DROP, Vec3::NEG_Y);
        let mut wetness = lasting(of);
        let already = f32::from(part % 2) * 0.5 * TICK;
        let none = &mut Drops::default();
        wetness.step(already, none, &scene.world, scene.ground);
        let both = (&mut wetness, &mut drops);
        let landings = frames(&mut scene, both, FRAME, 1);
        let Some((landing, struck)) = landings.first() else {
            assert_eq!(wetness.stains().each(), []);
            continue;
        };
        let stains = wetness.stains();
        let most = of.soaks * (FRAME - landing.after) / of.holds;
        for own in stains.each() {
            assert!(own.damp.soaked <= most * 1.001, "{landing:?} {own:?}");
        }
        let least = of.soaks * (FRAME - landing.after - 1.5 * TICK) / of.holds;
        let soaked = stains.each().iter().map(|own| own.damp.soaked);
        assert!(soaked.fold(0.0, f32::max) >= least * 0.999, "{landing:?}");
        if landing.after > 2.0 * TICK {
            late += 1;
            let film = film(&stains, scene.on, *struck);
            assert!(film > 0.5, "{film}");
        }
    }
    assert!(late > 6, "{late}");
}

#[test]
fn a_cloth_is_wet_on_both_sides_right_after_it_is_loaded() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(cloth());
    let on = Some(id.into());
    let mut drops = dropped(Vec3::Y * 0.01, DROP, Vec3::NEG_Y);
    let mut wetness = lasting(Soak::default());
    let both = (&mut wetness, &mut drops);
    soak_by(both, (&world, &NONE), TICK, 60);
    let loaded: Wetness = serde_json::from_str(&state(&wetness)).unwrap();
    assert_eq!(loaded.stains(), wetness.stains());
    let stains = loaded.stains();
    assert_ne!(stains.each(), []);
    for up in [Vec3::Y, Vec3::NEG_Y] {
        assert!(stains.at(on, Vec3::ZERO, up).soaked > 0.1, "{up}");
    }
}

fn goes_on_alike(name: &str, was: Ground, is: Ground, of: Soak) {
    let mut world = World::default();
    world.add(fixed(orb(0.02), Vec3::new(0.5, 0.0, 0.0)));
    for changes in [7_u16, 20, 59] {
        let mut wetness = lasting(of);
        let mut drops = dropped(Vec3::new(-0.0025, 0.02, 0.0025), 0.002, Vec3::ZERO);
        drops.liquid.cling = 100.0;
        soak_by((&mut wetness, &mut drops), (&world, was), TICK, 90);
        soak_by(
            (&mut wetness, &mut drops),
            (&world, was),
            TICK,
            changes.into(),
        );
        assert!(!wetness.stains().each().is_empty(), "{name}");
        let mut other: Wetness = serde_json::from_str(&state(&wetness)).unwrap();
        let mut others: Drops =
            serde_json::from_str(&serde_json::to_string(&drops).unwrap()).unwrap();
        for tick in 0..130_u16 {
            soak_by((&mut wetness, &mut drops), (&world, is), TICK, 1);
            soak_by((&mut other, &mut others), (&world, is), TICK, 1);
            assert_eq!(state(&wetness), state(&other), "{name} {changes} {tick}");
            if tick % 9 == 0 {
                other = serde_json::from_str(&state(&other)).unwrap();
            }
        }
    }
}

#[test]
fn a_saved_one_goes_on_the_same_where_the_ground_is_changed() {
    let of = Soak {
        soaks: 0.002,
        spreads: 2e-5,
        ..Soak::default()
    };
    let ends = |at: Vec2| if at.x > 0.001 { f32::NAN } else { 0.0 };
    let flat = |_: Vec2| 0.0;
    let steep = |at: Vec2| at.x * -0.6;
    let ledge = |at: Vec2| if at.x > 0.001 { 0.02 } else { 0.0 };
    goes_on_alike("grows", &ends, &flat, of);
    goes_on_alike("ends", &flat, &ends, of);
    goes_on_alike("leans", &flat, &steep, of);
    goes_on_alike("rises", &flat, &ledge, of);
    goes_on_alike("is glass", &ends, &steep, Soak::hard());
}
