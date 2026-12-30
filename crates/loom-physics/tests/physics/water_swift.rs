use crate::drops_soft::{leaf, sheet};
use crate::water::{BASE, THICK, cup, deep, pass};
use crate::{TICK, block, none, weightless};
use loom_physics::{Kind, Part, Piece, PieceId, Quat, Splash, Thing, Vec3, Water, World};

const HALF: Vec3 = Vec3::new(0.006, 0.02, 0.02);

fn hangs() -> (World, Water) {
    let world = weightless();
    let mut water = Water::live();
    let came = water.fill(block(HALF), Vec3::ZERO, &world, &none);
    assert!(came > 0.0);
    (world, water)
}

fn paddle(world: &mut World, half: f32, at: Vec3) -> PieceId {
    let own = Piece::new(Kind::Moved, [block(Vec3::new(half, 0.15, 0.15))]);
    world.add(own.placed(at, Quat::IDENTITY))
}

fn is_hit(splashes: &[Splash], on: Thing, speed: f32, told: &str) {
    let hits = splashes.iter().filter(|own| own.on == Some(on));
    let fastest = hits.map(|own| own.speed).fold(0.0, f32::max);
    assert!(
        (fastest / speed - 1.0).abs() < 0.15,
        "{told}: hit at {fastest}"
    );
}

#[test]
fn a_wall_takes_the_water_along_however_fast_it_is() {
    for speed in [3.0, 6.0, 12.0, 15.0, 20.0, 45.0] {
        for half in [0.005, 0.03] {
            for (dt, rests) in [(TICK, 0), (TICK, 3), (1.0 / 24.0, 1), (1.0 / 120.0, 0)] {
                let told = format!("{speed} {half} {dt} {rests}");
                let (mut world, mut water) = hangs();
                let mut at = -0.07 - half;
                let id = paddle(&mut world, half, Vec3::X * at);
                pass((&mut world, &mut water), &none, dt, rests);
                let (mut splashes, mut touched) = (Vec::new(), false);
                while at < 0.1 {
                    at += speed * dt;
                    world.carry(id, Vec3::X * at, Quat::IDENTITY, dt);
                    splashes.extend(pass((&mut world, &mut water), &none, dt, 1));
                    touched |= water.touches().iter().any(|own| own.on == Some(id.into()));
                    let skin = water.skin().places;
                    let least = skin.iter().map(|to| to.x).fold(f32::INFINITY, f32::min);
                    assert!(least > at + half - 0.003, "{told}: {least} {at}");
                }
                assert!(touched, "{told}: no touch");
                is_hit(&splashes, id.into(), speed, &told);
            }
        }
    }
}

#[test]
fn a_wall_that_has_stopped_short_by_the_end_of_the_tick_has_hit_the_water_too() {
    for speed in [12.0, 20.0] {
        let (mut world, mut water) = hangs();
        let stop = Piece::new(Kind::Fixed, [block(Vec3::new(0.005, 0.2, 0.01))]);
        world.add(stop.placed(Vec3::new(0.05, 0.0, 0.1), Quat::IDENTITY));
        let part = Part {
            density: 50.0,
            ..block(Vec3::new(0.005, 0.15, 0.15)).into()
        };
        let mut own = Piece::new(Kind::Free, [part]).placed(Vec3::X * -0.06, Quat::IDENTITY);
        own.surface.bounce = 0.0;
        let id = world.add(own);
        pass((&mut world, &mut water), &none, TICK, 1);
        world.piece_mut(id).unwrap().velocity = Vec3::X * speed;
        let mut touched = false;
        for _ in 0..2 {
            pass((&mut world, &mut water), &none, TICK, 1);
            touched |= water.touches().iter().any(|own| own.on == Some(id.into()));
        }
        assert!(touched, "{speed}");
    }
}

#[test]
fn a_blade_that_turns_fast_hits_the_water_that_it_sweeps_over() {
    for spin in [20.0, 60.0, 120.0] {
        for thin in [0.005, 0.01] {
            let (mut world, mut water) = hangs();
            let blade = Part {
                at: Vec3::Y * -0.1,
                ..block(Vec3::new(thin, 0.13, 0.05)).into()
            };
            let hub = Vec3::Y * 0.15;
            let turn = |angle: f32| Quat::from_rotation_z(angle);
            let own = Piece::new(Kind::Moved, [blade]).placed(hub, turn(-1.2));
            let id = world.add(own);
            let mut angle = -1.2;
            let mut splashes = Vec::new();
            while angle < 0.6 {
                angle += spin * TICK;
                world.carry(id, hub, turn(angle), TICK);
                splashes.extend(pass((&mut world, &mut water), &none, TICK, 1));
            }
            let hits = splashes.iter().filter(|own| own.on == Some(id.into()));
            let fastest = hits.map(|own| own.speed).fold(0.0, f32::max);
            let due = spin * 0.15;
            assert!(
                (0.7..1.4).contains(&(fastest / due)),
                "{spin} {thin}: {fastest}"
            );
        }
    }
}

#[test]
fn a_cloth_or_a_leaf_that_is_flung_at_the_water_hits_it() {
    let turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let mut own = leaf(0.12, 0.12, 0.0015, 4);
    own.let_go();
    for soft in [sheet(0.06), own] {
        for speed in [8.0, 12.0, 20.0] {
            let (mut world, mut water) = hangs();
            let mut own = soft.clone().placed(Vec3::X * -0.06, turn);
            let middle = own.centre();
            own.put(Vec3::new(-0.06, -middle.y, -middle.z), turn);
            own.throw(Vec3::X * speed, Vec3::ZERO);
            let id = world.add_soft(own);
            let mut splashes = Vec::new();
            let mut touched = false;
            for _ in 0..2 {
                splashes.extend(pass((&mut world, &mut water), &none, TICK, 1));
                touched |= water.touches().iter().any(|own| own.on == Some(id.into()));
            }
            assert!(touched, "{speed}");
            assert!(
                splashes.iter().any(|own| own.on == Some(id.into())),
                "{speed}"
            );
        }
    }
}

#[test]
fn a_paddle_that_is_drawn_fast_through_a_cup_splashes() {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.05, 0.06, THICK));
    let mut water = Water::live();
    water.most = 1e-3;
    water.fill(deep(0.05, 0.03), Vec3::ZERO, &world, &none);
    let half = Vec3::new(0.005, 0.03, 0.03);
    let high = BASE + 0.045;
    let id = world.add(
        Piece::new(Kind::Moved, [block(half)]).placed(Vec3::new(-0.04, high, 0.0), Quat::IDENTITY),
    );
    pass((&mut world, &mut water), &none, TICK, 20);
    let mut splashes = Vec::new();
    for x in [0.0, 0.04] {
        world.carry(id, Vec3::new(x, high, 0.0), Quat::IDENTITY, TICK);
        splashes.extend(pass((&mut world, &mut water), &none, TICK, 1));
    }
    let on = |own: &&Splash| own.on == Some(id.into()) && own.normal.x > 0.7;
    let fastest = splashes.iter().filter(on).map(|own| own.speed);
    let fastest = fastest.fold(0.0, f32::max);
    assert!(fastest > 1.8, "{fastest}");
}
