use crate::drops_soft::{leaf, stuffed};
use crate::water::{BASE, THICK, cup, deep, level, pass};
use crate::{TICK, block, cube, dense, drum, fixed, flat, free, none, orb, slice};
use loom_physics::{
    Cloth, Kind, Panel, Part, Piece, PieceId, Quat, Shape, Soft, Tap, Thing, Vec3, Water, World,
};

fn pool() -> (World, Water) {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.04, 0.2, THICK));
    let mut water = Water::live();
    water.most = 1e-3;
    water.fill(deep(0.04, 0.05), Vec3::ZERO, &world, &none);
    pass((&mut world, &mut water), &none, TICK, 20);
    (world, water)
}

fn dropped(shape: Shape, density: f32) -> (World, Water, PieceId) {
    let (mut world, water) = pool();
    let id = world.add(free(dense(shape, density), Vec3::Y * (BASE + 0.09)));
    (world, water, id)
}

fn round() -> [Shape; 2] {
    [orb(0.02), drum(0.012, 0.02)]
}

fn square() -> [Shape; 2] {
    [cube(0.016), block(Vec3::new(0.028, 0.006, 0.02))]
}

#[test]
fn what_is_round_and_lighter_than_water_floats_as_deep_as_it_is_heavy() {
    float(round());
}

#[test]
fn what_is_square_and_lighter_than_water_floats_as_deep_as_it_is_heavy() {
    float(square());
}

fn float(forms: [Shape; 2]) {
    for shape in forms {
        for density in [100.0, 850.0] {
            let (mut world, mut water, id) = dropped(shape, density);
            pass((&mut world, &mut water), &none, TICK, 100);
            let own = world.piece(id).unwrap();
            let told = format!("{shape:?} {density}: {:?}", own.centre());
            assert!(own.velocity.length() < 0.03, "{told} {}", own.velocity);
            let [top, _] = level(&water, 0.04);
            let rise = own.mass() / 1000.0 / (0.08 * 0.08);
            assert!((top - BASE - 0.05 - rise).abs() < 0.007, "{told} {top}");
            let low = match shape {
                Shape::Block { half } => half.y,
                Shape::Drum { half, .. } => half,
                Shape::Ball { radius } | Shape::Capsule { radius, .. } => radius,
            };
            let out = own.centre().y + low - top;
            let share = (out / (2.0 * low)).clamp(-0.5, 1.0);
            let due = 1.0 - density / 1000.0;
            assert!((share - due).abs() < 0.3, "{told} {share} {due}");
            assert!(out > -water.grain(), "{told} is under");
        }
    }
}

#[test]
fn what_is_round_and_heavier_than_water_sinks_slower_than_it_falls_and_lies_on_the_floor() {
    sink(round());
}

#[test]
fn what_is_square_and_heavier_than_water_sinks_slower_than_it_falls_and_lies_on_the_floor() {
    sink(square());
}

fn sink(forms: [Shape; 2]) {
    for shape in forms {
        for density in [1500.0, 5000.0] {
            let (mut world, mut water, id) = dropped(shape, density);
            let splashes = pass((&mut world, &mut water), &none, TICK, 8);
            assert!(!splashes.is_empty(), "{shape:?} {density}");
            let fell = |ticks: f32| 9.81 * 0.5 * (ticks * TICK) * (ticks * TICK);
            let high = world.piece(id).unwrap().centre().y;
            assert!(high > BASE + 0.09 - fell(8.0) + 0.001, "{shape:?} {high}");
            pass((&mut world, &mut water), &none, TICK, 170);
            let own = world.piece(id).unwrap();
            let told = format!("{shape:?} {density} {:?}", own.centre());
            let high = own.centre().y - BASE;
            let halves = match shape {
                Shape::Block { half } => half,
                Shape::Drum { half, radius } => Vec3::new(radius, half, radius),
                Shape::Ball { radius } | Shape::Capsule { radius, .. } => Vec3::splat(radius),
            };
            let least = halves.min_element();
            let ball = matches!(shape, Shape::Ball { .. });
            let grains = if ball { 1.0 } else { 2.0 };
            assert!(
                high > least - 0.0015 && high < least + grains * water.grain() + 0.001,
                "{told}"
            );
            assert!(own.velocity.length() < 0.02, "{told}");
        }
    }
}

#[test]
fn water_lifts_a_thing_that_lay_dry_when_it_comes() {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.04, 0.2, THICK));
    let id = world.add(free(dense(orb(0.012), 400.0), Vec3::Y * (BASE + 0.012)));
    pass((&mut world, &mut Water::live()), &none, TICK, 90);
    assert!(world.piece(id).unwrap().asleep());
    let mut water = Water::live();
    water.taps.push(Tap::new(
        Vec3::new(0.028, BASE + 0.15, 0.028),
        0.01,
        Vec3::NEG_Y * 0.7,
    ));
    pass((&mut world, &mut water), &none, TICK, 90);
    let high = world.piece(id).unwrap().centre().y - BASE;
    assert!(high > 0.025, "{high}: it did not wake or rise");
}

#[test]
fn a_stream_pushes_what_it_hits_and_weighs_on_it() {
    let shove = |water: bool| {
        let mut world = World::default();
        let mut body = free(dense(cube(0.02), 300.0), Vec3::Y * 0.02);
        body.surface.friction = 0.05;
        let id = world.add(body);
        let mut own = Water::live();
        if water {
            let from = Vec3::new(-0.08, 0.025, 0.0);
            own.taps.push(Tap::new(from, 0.012, Vec3::X * 1.5));
        }
        pass((&mut world, &mut own), &flat, TICK, 30);
        world.piece(id).unwrap().centre().x
    };
    assert!(shove(false).abs() < 1e-4);
    let far = shove(true);
    assert!((0.02..0.6).contains(&far), "{far}");
}

#[test]
fn a_leaf_is_bent_down_by_a_stream_and_springs_back() {
    let tip = |world: &World, id| {
        let soft: &Soft = world.soft(id).unwrap();
        let each = soft.skin().map(|(at, _)| at);
        each.max_by(|a, b| a.x.total_cmp(&b.x)).unwrap().y
    };
    let mut world = World::default();
    let mut own = leaf(0.1, 0.05, 0.001, 4).placed(Vec3::Y * 0.3, Quat::IDENTITY);
    own.firmness = 3e7;
    let id = world.add_soft(own);
    let mut water = Water::live();
    water.falls = 0.25;
    pass((&mut world, &mut water), &none, TICK, 60);
    let was = tip(&world, id);
    let from = Vec3::new(0.08, 0.4, 0.0);
    water.taps.push(Tap::new(from, 0.009, Vec3::NEG_Y * 1.0));
    pass((&mut world, &mut water), &none, TICK, 40);
    let bent = tip(&world, id);
    water.taps.clear();
    pass((&mut world, &mut water), &none, TICK, 120);
    let back = tip(&world, id);
    assert!(was - bent > 0.005, "{was} {bent}");
    assert!(
        (was - back).abs() < 0.3 * (was - bent),
        "{was} {bent} {back}"
    );
}

fn floats(soft: &Soft) {
    for dt in [1.0 / 24.0, TICK] {
        let (mut world, mut water) = pool();
        let at = Vec3::new(0.002, BASE + 0.08, 0.001);
        let id = world.add_soft(soft.clone().placed(at, Quat::IDENTITY));
        let ticks = if dt > 0.03 { 30 } else { 70 };
        pass((&mut world, &mut water), &none, dt, ticks);
        let own = world.soft(id).unwrap();
        let high = own.centre().y - BASE;
        let told = format!("{dt}: {high} {}", own.energy());
        assert!(own.energy() < 1e-3, "{told}");
        let [top, _] = level(&water, 0.04);
        assert!((top - BASE - 0.05).abs() < 0.02, "{told} {top}");
        assert!(high > 0.03 && high < 0.09, "{told}");
        assert!((own.volume() - 1.0).abs() < 0.3, "{told} {}", own.volume());
    }
}

fn held(half: f32, cloth: Cloth) -> Soft {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * half, 0.0, z * half));
    let soft = Soft::cloth([Panel::Four(corners)], cloth);
    corners.into_iter().fold(soft, Soft::held)
}

#[test]
fn a_leaf_floats() {
    let parts = [-0.025, 0.0, 0.025].map(|x| slice(Vec3::X * x, 0.04, 0.001));
    floats(&Soft::bendy(parts, Vec3::Z, 400.0, 4));
}

#[test]
fn a_small_cloth_floats() {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.025, 0.0, z * 0.025));
    let cloth = Cloth {
        grain: 0.01,
        ..Cloth::default()
    };
    floats(&Soft::cloth([Panel::Four(corners)], cloth));
}

#[test]
fn a_stuffed_ball_floats() {
    floats(&stuffed(orb(0.02), 0.015));
}

#[test]
fn a_cloth_that_hangs_as_a_bowl_holds_water_and_does_not_fling_it() {
    let usual = [0.8, 0.15, 0.01, 0.0];
    let others = [
        [0.95, 0.15, 0.01, 0.0],
        [0.6, 0.15, 0.01, 0.0],
        [0.8, 0.05, 0.01, 0.0],
        [0.8, 0.5, 0.02, 0.0],
        [0.8, 0.15, 0.01, 1.5],
    ];
    for [ends, weight, grain, falls] in others.into_iter().chain([usual]) {
        let told = format!("{ends} {weight} {grain} {falls}");
        let cloth = Cloth {
            grain,
            weight,
            ..Cloth::default()
        };
        let mut world = World::default();
        let id = world.add_soft(held(0.05, cloth).placed(Vec3::Y * 0.3, Quat::IDENTITY));
        let lead = |world: &mut World| {
            world.lead(id, &|at| Vec3::new(at.x * ends, 0.3, at.z * ends), 0.05);
        };
        for _ in 0..60 {
            lead(&mut world);
            world.step(TICK, &none);
        }
        let low = world.soft(id).unwrap().centre().y;
        let mut water = Water::live();
        let form = Part {
            at: Vec3::Y * (low + 0.03),
            ..block(Vec3::new(0.012, 0.009, 0.012)).into()
        };
        let came = water.fill(form, Vec3::NEG_Y * falls, &world, &none);
        assert!(came > 5e-6);
        let high = low + 0.045 + falls * falls / (2.0 * 9.81);
        for _ in 0..45 {
            lead(&mut world);
            pass((&mut world, &mut water), &none, TICK, 1);
            let skin = water.skin().places;
            let top = skin.iter().map(|at| at.y).fold(f32::NEG_INFINITY, f32::max);
            assert!(top < high, "{told}: it was flung to {top} from {high}");
        }
        let on = Some(Thing::Soft(id));
        assert!(water.touches().iter().any(|own| own.on == on), "{told}");
        let own = world.soft(id).unwrap();
        let low = own.skin().map(|(on, _)| on.y);
        let low = low.fold(f32::INFINITY, f32::min) - water.grain();
        let skin = water.skin().places;
        let through = skin.iter().filter(|at| at.y < low).count();
        if falls == 0.0 {
            assert_eq!(through, 0, "{told}");
        }
    }
}

#[test]
fn no_water_gets_through_a_cloth_however_fast_it_comes() {
    for (speed, grain, dt) in [
        (3.0, 0.02, TICK),
        (3.0, 0.01, 1.0 / 24.0),
        (6.0, 0.02, TICK),
        (10.0, 0.02, TICK),
    ] {
        let cloth = Cloth {
            grain,
            ..Cloth::default()
        };
        let ends = [-0.08, -0.04, 0.0, 0.04, 0.08];
        let rim = ends.into_iter().flat_map(|x| {
            [(x, -0.08), (x, 0.08), (-0.08, x), (0.08, x)].map(|(x, z)| Vec3::new(x, 0.0, z))
        });
        let soft = rim.fold(held(0.08, cloth), Soft::held);
        let mut world = World::default();
        let id = world.add_soft(soft.placed(Vec3::Y * 0.3, Quat::IDENTITY));
        let mut water = Water::live();
        let form = Part {
            at: Vec3::Y * 0.34,
            ..block(Vec3::new(0.012, 0.024, 0.012)).into()
        };
        water.fill(form, Vec3::NEG_Y * speed, &world, &none);
        let mut lands = false;
        for _ in 0..15 {
            pass((&mut world, &mut water), &none, dt, 1);
            let own = world.soft(id).unwrap();
            let low = own.skin().map(|(on, _)| on.y);
            let low = low.fold(f32::INFINITY, f32::min) - 0.004;
            let within = |at: &&Vec3| at.x.abs() < 0.07 && at.z.abs() < 0.07 && at.y < low;
            let skin = water.skin().places;
            assert_eq!(skin.iter().filter(within).count(), 0, "{speed} {grain}");
            lands |= water.touches().iter().any(|on| on.on == Some(id.into()));
        }
        assert!(lands);
    }
}

#[test]
fn a_cup_that_is_free_is_heavier_by_its_water_and_floats_things_too() {
    let swing = |fills: bool| {
        let mut world = World::default();
        let post = world.add(fixed(cube(0.01), Vec3::new(0.0, 0.5, 0.0)));
        let id = world.add(cup(Kind::Free, 0.03, 0.05, THICK));
        let other = world.add(free(dense(cube(0.03), 2200.0), Vec3::new(0.3, BASE, 0.0)));
        let _ = (post, other);
        let mut water = Water::live();
        if fills {
            water.fill(deep(0.03, 0.036), Vec3::ZERO, &world, &flat);
        }
        world.push(id, Vec3::X * 0.4, Vec3::Y * BASE);
        let ground = |_| BASE - THICK;
        pass((&mut world, &mut water), &ground, TICK, 4);
        let own = world.piece(id).unwrap();
        (own.velocity.x, own.mass())
    };
    let [(dry, mass), (wet, _)] = [false, true].map(swing);
    assert!(dry > 0.1 && mass > 0.1, "{dry} {mass}");
    assert!(wet < dry * 0.98, "{wet} {dry}: the water is no load");
}

#[test]
fn what_no_water_touches_goes_as_it_would_without() {
    let run = |fills: bool| {
        let mut world = World::default();
        let own = Piece::new(Kind::Free, [cube(0.05)]);
        let id = world.add(own.placed(Vec3::new(1.0, 0.3, 0.0), Quat::from_rotation_z(0.4)));
        let sleeps = world.add(free(cube(0.05), Vec3::new(2.0, 0.05, 0.0)));
        let mut water = Water::live();
        if fills {
            let part = Part {
                at: Vec3::Y * 0.02,
                ..block(Vec3::splat(0.018)).into()
            };
            water.fill(part, Vec3::ZERO, &world, &flat);
        }
        pass((&mut world, &mut water), &flat, TICK, 60);
        let own = world.piece(id).unwrap();
        let (at, turn) = own.place();
        let asleep = world.piece(sleeps).unwrap().asleep();
        (
            at.to_array().map(f32::to_bits),
            turn.to_array().map(f32::to_bits),
            asleep,
        )
    };
    let [with, without] = [true, false].map(run);
    assert_eq!(with, without);
    assert!(with.2);
}

#[test]
fn a_thing_that_is_taken_away_or_put_in_is_no_trouble() {
    let (mut world, mut water, id) = dropped(orb(0.02), 500.0);
    pass((&mut world, &mut water), &none, TICK, 30);
    assert!(water.touches().iter().any(|own| own.on == Some(id.into())));
    world.remove(id);
    pass((&mut world, &mut water), &none, TICK, 40);
    let [most, least] = level(&water, 0.04);
    assert!(
        most - least < 0.006 && (most - BASE - 0.05).abs() < 0.006,
        "{most} {least}"
    );
    let inside = world.add(free(dense(orb(0.02), 500.0), Vec3::Y * (BASE + 0.025)));
    pass((&mut world, &mut water), &none, TICK, 90);
    let own = world.piece(inside).unwrap();
    assert!(own.centre().y > BASE + 0.04 && own.velocity.length() < 0.1);
    let soft = world.add_soft(
        stuffed(orb(0.015), 0.015).placed(Vec3::new(0.02, BASE + 0.02, 0.0), Quat::IDENTITY),
    );
    pass((&mut world, &mut water), &none, TICK, 40);
    assert!(
        water
            .touches()
            .iter()
            .any(|own| own.on == Some(Thing::Soft(soft)))
    );
    world.remove_soft(soft);
    pass((&mut world, &mut water), &none, TICK, 5);
    assert!(
        water
            .skin()
            .places
            .iter()
            .all(|at| at.is_finite() && at.y < 0.3)
    );
}

#[test]
fn a_thing_that_is_swapped_for_one_elsewhere_does_not_rush_through_the_water() {
    for kind in [Kind::Moved, Kind::Free] {
        let own = || Piece::new(kind, [dense(cube(0.016), 500.0)]);
        let aside = Vec3::new(0.9, 0.3, 0.0);
        let [put, swapped] = [false, true].map(|swapped| {
            let (mut world, mut water) = pool();
            let id = world.add(own().placed(Vec3::Y * (BASE + 0.05), Quat::IDENTITY));
            pass((&mut world, &mut water), &none, TICK, 30);
            if swapped {
                *world.piece_mut(id).unwrap() = own().placed(aside, Quat::IDENTITY);
            } else {
                world.put(id, aside, Quat::IDENTITY);
            }
            pass((&mut world, &mut water), &none, TICK, 5);
            level(&water, 0.04)
        });
        assert_eq!(put, swapped, "{kind:?}");
    }
}
