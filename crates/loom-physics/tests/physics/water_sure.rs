use crate::drops_soft::stuffed;
use crate::water::{BASE, THICK, beyond, cup, deep, full, pass};
use crate::{TICK, block, cube, dense, flat, free, none, orb};
use loom_physics::{
    Flow, Kind, Liquid, Part, Piece, PieceId, Quat, Soft, Splash, Tap, Vec2, Vec3, Water, World,
};
use std::f32::consts::TAU;

fn busy(far: Vec3) -> (World, Water, PieceId) {
    let mut world = World::default();
    let own = cup(Kind::Moved, 0.03, 0.08, THICK);
    let id = world.add(own.placed(far + Vec3::Y * BASE, Quat::IDENTITY));
    let ball = dense(orb(0.012), 600.0);
    world.add(free(ball, far + Vec3::new(0.004, BASE + 0.07, 0.0)));
    let soft: Soft = stuffed(orb(0.012), 0.012);
    world.add_soft(soft.placed(far + Vec3::new(-0.012, BASE + 0.06, 0.004), Quat::IDENTITY));
    let mut water = Water::live();
    let form = deep(0.03, 0.036);
    let form = Part {
        at: form.at + far,
        ..form
    };
    water.fill(form, Vec3::ZERO, &world, &none);
    let tap = Tap::new(far + Vec3::new(0.01, BASE + 0.12, 0.01), 0.004, Vec3::NEG_Y);
    water.taps.push(tap);
    (world, water, id)
}

fn shake((world, water): (&mut World, &mut Water), id: PieceId, ticks: std::ops::Range<u16>) {
    for tick in ticks {
        let time = f32::from(tick) * TICK;
        let at = Vec3::new((time * 15.0).sin() * 0.01, BASE, 0.0);
        world.carry(id, at, Quat::from_rotation_y(time), TICK);
        pass((world, water), &none, TICK, 1);
    }
}

#[test]
fn the_same_calls_give_the_same_bits_and_a_saved_water_goes_on_alike() {
    let run = |cut: Option<u16>| {
        let (mut world, mut water, id) = busy(Vec3::ZERO);
        let end = 40;
        let first = cut.unwrap_or(end);
        shake((&mut world, &mut water), id, 0..first);
        if cut.is_some() {
            let text = serde_json::to_string(&(&world, &water)).unwrap();
            (world, water) = serde_json::from_str(&text).unwrap();
            shake((&mut world, &mut water), id, first..end);
        }
        let world = serde_json::to_string(&world).unwrap();
        (serde_json::to_string(&water).unwrap(), world, water.frame())
    };
    let whole = run(None);
    assert!(whole == run(None), "two runs differ");
    assert!(whole == run(Some(17)), "a saved one goes on otherwise");
}

#[test]
fn a_frame_is_plain_values_that_come_back_as_they_were() {
    let (mut world, mut water, id) = busy(Vec3::ZERO);
    let mut told = 0;
    for tick in 0..12 {
        shake((&mut world, &mut water), id, tick..tick + 1);
        let frame = water.frame();
        told += frame.splashes.len();
        let text = serde_json::to_string(&frame).unwrap();
        let back: Flow = serde_json::from_str(&text).unwrap();
        assert_eq!(back, frame);
        assert_eq!(frame.skin, water.skin());
        assert_eq!(frame.splashes, water.splashes());
    }
    assert!(told > 0);
}

#[test]
fn the_skin_is_closed_faces_outwards_and_holds_as_much_as_there_is() {
    for grain in [0.003, 0.006] {
        let mut water = Water::new(grain);
        let half = Vec3::new(0.02, 0.012, 0.015);
        let far = Vec3::new(3.0, 1.0, -2.0);
        let form = Part {
            at: far,
            turn: Quat::from_rotation_y(0.4),
            ..block(half).into()
        };
        water.fill(form, Vec3::ZERO, &World::default(), &none);
        let skin = water.skin();
        let holds = skin.volume() / water.volume();
        assert!((0.8..1.15).contains(&holds), "{grain}: {holds}");
        assert_eq!(skin.places.len(), skin.outs.len());
        let mut edges = std::collections::BTreeMap::new();
        for face in &skin.faces {
            let [a, b, c] = face.map(|at| skin.places[usize::try_from(at).unwrap()]);
            let own = (b - a).cross(c - a);
            let outs = face.map(|at| skin.outs[usize::try_from(at).unwrap()]);
            assert!(own.dot(outs[0] + outs[1] + outs[2]) >= 0.0);
            for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                *edges.entry((face[from], face[to])).or_insert(0) += 1;
            }
        }
        for ((from, to), count) in &edges {
            assert_eq!(edges.get(&(*to, *from)), Some(count), "an open edge");
        }
        for (at, out) in skin.places.iter().zip(&skin.outs) {
            assert!((out.length() - 1.0).abs() < 1e-3);
            assert!((*at - far).length() < half.length() + grain);
        }
    }
}

#[test]
fn touches_are_on_the_outside_of_things_as_they_are_at_rest() {
    let (mut world, mut water, id) = busy(Vec3::ZERO);
    shake((&mut world, &mut water), id, 0..30);
    let mut seen = [0; 3];
    for touch in water.touches() {
        assert!(touch.area > 0.0 && touch.at.is_finite());
        let Some(on) = touch.on else {
            continue;
        };
        if let loom_physics::Thing::Soft(soft) = on {
            let own = world.soft(soft).unwrap();
            let near = own.skin().map(|(at, _)| at);
            let at = own.at(&own.bind(touch.at));
            let near = near.map(|on| on.distance(at)).fold(f32::INFINITY, f32::min);
            assert!(near < 0.012, "{near}");
            seen[2] += 1;
        } else if on == id.into() {
            let inner = touch.at.x.abs().max(touch.at.z.abs()) - 0.03;
            let off = inner.abs().min(touch.at.y.abs());
            assert!(off < 1e-3 || touch.at.y > 0.07, "{touch:?}");
            seen[0] += 1;
        } else {
            assert!((touch.at.length() - 0.012).abs() < 1e-3, "{touch:?}");
            seen[1] += 1;
        }
    }
    assert!(seen.iter().all(|count| *count > 0), "{seen:?}");
}

#[test]
fn no_water_gets_out_of_a_cup_that_is_carried_turned_and_stopped() {
    for dt in [1.0 / 24.0, 1.0 / 30.0, TICK, 1.0 / 120.0] {
        let (mut world, id, mut water) = full(Kind::Moved, [0.03, 0.09, THICK], 0.036);
        let came = water.volume();
        let mut time = 0.0;
        while time < 1.2 {
            time += dt;
            let goes = (time.min(0.6) * TAU / 0.6).sin() * 0.03;
            let at = Vec3::new(time.min(0.8) * 0.5, BASE + goes, 0.0);
            let lean = Quat::from_rotation_z((time * 6.0).sin() * 0.15);
            world.carry(id, at, Quat::from_rotation_y(time * 3.0) * lean, dt);
            pass((&mut world, &mut water), &none, dt, 1);
            let out = beyond(&water, &world, id, 0.03);
            assert!(out < 0.004, "{dt} {time}: {out}");
        }
        assert!((water.volume() - came).abs() < 1e-9);
    }
}

#[test]
fn a_jet_does_not_pass_what_stands_or_comes_however_fast() {
    for speed in [5.0, 30.0, 100.0] {
        for moves in [0.0, 10.0] {
            let mut world = World::default();
            let own = Piece::new(Kind::Moved, [block(Vec3::new(0.005, 0.3, 0.3))]);
            let id = world.add(own.placed(Vec3::X * 0.3, Quat::IDENTITY));
            let mut water = Water::live();
            let form = Part {
                at: Vec3::X * 0.1,
                ..block(Vec3::splat(0.012)).into()
            };
            water.fill(form, Vec3::X * speed, &world, &none);
            for tick in 0..12_u8 {
                let far = (0.3 - moves * TICK * f32::from(tick + 1)).max(-0.5);
                world.carry(id, Vec3::X * far, Quat::IDENTITY, TICK);
                pass((&mut world, &mut water), &none, TICK, 1);
                let places = water.skin().places;
                let within = |at: &&Vec3| at.y.abs() < 0.28 && at.z.abs() < 0.28;
                for at in places.iter().filter(within) {
                    assert!(at.x < far + 0.004, "{speed} {moves}: {at} {far}");
                }
            }
        }
    }
}

#[test]
fn far_from_the_middle_of_the_world_it_does_as_well() {
    let run = |far: Vec3| {
        let mut world = World::default();
        let own = cup(Kind::Fixed, 0.03, 0.08, THICK);
        world.add(own.placed(far, Quat::IDENTITY));
        let mut water = Water::live();
        let form = Part {
            at: far + Vec3::new(0.006, 0.05, 0.0),
            ..block(Vec3::splat(0.018)).into()
        };
        let came = water.fill(form, Vec3::ZERO, &world, &none);
        pass((&mut world, &mut water), &none, TICK, 60);
        assert!((water.volume() - came).abs() < 1e-9);
        let places = water.skin().places;
        let ends = [Vec3::min, Vec3::max].map(|of| places.iter().copied().reduce(of).unwrap());
        (came, ends.map(|at| at - far))
    };
    let (came, near) = run(Vec3::ZERO);
    for far in [Vec3::new(1000.0, 200.0, -3000.0), Vec3::X * -8000.0] {
        let (other, ends) = run(far);
        assert!((came - other).abs() < 0.1 * came, "{far}: {came} {other}");
        for (own, other) in near.iter().zip(ends) {
            assert!(own.distance(other) < 0.012, "{far}: {own} {other}");
        }
    }
}

#[test]
fn no_number_that_is_no_good_gets_far() {
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 1e30];
    for one in bad {
        let mut world = World::default();
        world.add(cup(Kind::Fixed, 0.03, 0.08, THICK));
        let grain = Water::new(one).grain();
        assert!(grain.is_finite() && grain > 0.0);
        let mut water = Water::live();
        water.fill(deep(0.03, 0.03), Vec3::splat(one), &world, &none);
        water.clear(&mut world);
        water.fill(deep(0.03, 0.03), Vec3::ZERO, &world, &none);
        let half = Vec3::splat(one);
        water.fill(
            Part {
                at: half,
                ..block(half).into()
            },
            Vec3::ZERO,
            &world,
            &none,
        );
        water.liquid = Liquid {
            density: one,
            tension: one,
            viscosity: one,
            cling: one,
        };
        water.falls = one;
        water.most = one.min(2e-4);
        water
            .taps
            .push(Tap::new(Vec3::splat(one), one, Vec3::splat(one)));
        for dt in [one.min(0.02), TICK, one.min(0.02), 1.0 / 24.0] {
            world.step(dt, &none);
            water.step(dt, &mut world, &none);
        }
        assert!(water.volume().is_finite());
        let frame = water.frame();
        let good = |own: &Splash| own.at.is_finite() && own.speed.is_finite();
        assert!(frame.splashes.iter().all(good), "{one}");
        assert!(frame.skin.places.iter().all(|at| at.is_finite()), "{one}");
        assert!(world.pieces().all(|(_, own)| own.centre().is_finite()));
    }
}

#[test]
fn what_falls_for_ever_takes_nothing_with_it_and_is_gone_in_the_end() {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.03, 0.08, THICK));
    let mut water = Water::live();
    water.falls = 0.0;
    let own = water.fill(deep(0.03, 0.03), Vec3::ZERO, &world, &none);
    let part = Part {
        at: Vec3::new(0.3, 0.0, 0.0),
        ..block(Vec3::splat(0.009)).into()
    };
    let more = water.fill(part, Vec3::NEG_Y * 100.0, &world, &none);
    assert!(more > 0.0);
    for at in 0..120_u8 {
        pass((&mut world, &mut water), &none, 1.0 / 24.0, 1);
        if at % 40 == 0 {
            assert!(water.skin().places.iter().all(|at| at.is_finite()));
        }
    }
    assert!((water.volume() - own).abs() < 1e-3 * own);
    let far = Part {
        at: Vec3::X * 1e5,
        ..block(Vec3::splat(0.009)).into()
    };
    assert_eq!(water.fill(far, Vec3::ZERO, &world, &none), 0.0);
}

#[test]
fn a_thick_liquid_goes_slower() {
    let far = |viscosity: f32| {
        let mut world = World::default();
        let mut water = Water::live();
        water.liquid.viscosity = viscosity;
        let form = Part {
            at: Vec3::Y * 0.024,
            ..block(Vec3::splat(0.024)).into()
        };
        water.fill(form, Vec3::ZERO, &world, &flat);
        pass((&mut world, &mut water), &flat, TICK, 15);
        let wide = water.skin().places.into_iter();
        wide.map(|at| at.with_y(0.0).length()).fold(0.0, f32::max)
    };
    let [thin, thick, honey] = [0.001, 1.0, 5.0].map(far);
    assert!(
        thin > thick * 1.05 && thick > honey,
        "{thin} {thick} {honey}"
    );
}

#[test]
fn however_the_ticks_are_cut_it_does_much_the_same() {
    let run = |dt: f32| {
        let mut world = World::default();
        let ground = |at: Vec2| at.length_squared() * 2.0;
        let mut water = Water::live();
        let form = Part {
            at: Vec3::new(0.03, 0.05, 0.0),
            ..block(Vec3::splat(0.018)).into()
        };
        water.fill(form, Vec3::ZERO, &world, &ground);
        world.add(free(dense(cube(0.01), 500.0), Vec3::new(0.0, 0.1, 0.0)));
        let mut time = 0.0;
        while time < 1.99 {
            pass((&mut world, &mut water), &ground, dt, 1);
            time += dt;
        }
        let places = water.skin().places;
        let high = places.iter().map(|at| at.y).fold(0.0, f32::max);
        let count = places.iter().fold(0.0, |count, _| count + 1.0);
        (places.iter().sum::<Vec3>() / count, high)
    };
    let (middle, high) = run(TICK);
    for dt in [1.0 / 24.0, 1.0 / 30.0, 1.0 / 120.0] {
        let (own, other) = run(dt);
        assert!(own.distance(middle) < 0.015, "{dt}: {own} {middle}");
        assert!((high - other).abs() < 0.01, "{dt}: {high} {other}");
    }
}
