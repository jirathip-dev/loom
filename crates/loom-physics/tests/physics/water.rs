use crate::{TICK, block, flat, none};
use loom_physics::{Kind, Part, Piece, PieceId, Quat, Splash, Tap, Vec2, Vec3, Water, World};

pub(crate) type Ground<'a> = &'a dyn Fn(Vec2) -> f32;

pub(crate) const LITRE: f32 = 1e-3;
pub(crate) const BASE: f32 = 0.05;
pub(crate) const THICK: f32 = 0.01;

fn side(half: Vec3, at: Vec3, density: f32) -> Part {
    Part {
        at,
        density,
        ..block(half).into()
    }
}

pub(crate) fn walls(wide: f32, high: f32, thick: f32) -> [Part; 5] {
    let (t, up) = (thick * 0.5, high * 0.5);
    let out = wide + thick;
    let across = Vec3::new(t, up, out);
    let along = Vec3::new(wide, up, t);
    [
        side(Vec3::new(out, t, out), Vec3::NEG_Y * t, 2000.0),
        side(across, Vec3::new(wide + t, up, 0.0), 2000.0),
        side(across, Vec3::new(-wide - t, up, 0.0), 2000.0),
        side(along, Vec3::new(0.0, up, wide + t), 2000.0),
        side(along, Vec3::new(0.0, up, -wide - t), 2000.0),
    ]
}

pub(crate) fn cup(kind: Kind, wide: f32, high: f32, thick: f32) -> Piece {
    Piece::new(kind, walls(wide, high, thick)).placed(Vec3::Y * BASE, Quat::IDENTITY)
}

pub(crate) fn deep(wide: f32, high: f32) -> Part {
    Part {
        at: Vec3::Y * (BASE + high * 0.5),
        ..block(Vec3::new(wide, high * 0.5, wide)).into()
    }
}

pub(crate) fn full(
    kind: Kind,
    [wide, high, thick]: [f32; 3],
    depth: f32,
) -> (World, PieceId, Water) {
    let mut world = World::default();
    let id = world.add(cup(kind, wide, high, thick));
    let mut water = Water::live();
    water.most = LITRE;
    let came = water.fill(deep(wide, depth), Vec3::ZERO, &world, &none);
    assert!((came - water.volume()).abs() < 1e-9);
    (world, id, water)
}

pub(crate) fn pass(
    (world, water): (&mut World, &mut Water),
    ground: Ground,
    dt: f32,
    ticks: usize,
) -> Vec<Splash> {
    let mut splashes = Vec::new();
    for _ in 0..ticks {
        world.step(dt, ground);
        water.step(dt, world, ground);
        splashes.extend_from_slice(water.splashes());
    }
    splashes
}

pub(crate) fn level(water: &Water, wide: f32) -> [f32; 2] {
    let skin = water.skin();
    let each = skin.places.iter().zip(&skin.outs);
    let open =
        each.filter(|(at, out)| out.y > 0.8 && at.x.abs().max(at.z.abs()) < wide - water.grain());
    let high = open.map(|(at, _)| at.y);
    high.fold([f32::NEG_INFINITY, f32::INFINITY], |[most, least], y| {
        [most.max(y), least.min(y)]
    })
}

pub(crate) fn beyond(water: &Water, world: &World, id: PieceId, wide: f32) -> f32 {
    let (at, turn) = world.piece(id).unwrap().place();
    let skin = water.skin();
    let own = skin.places.iter().map(|to| turn.inverse() * (*to - at));
    own.map(|own| (own.x.abs() - wide).max(own.z.abs() - wide).max(-own.y))
        .fold(f32::NEG_INFINITY, f32::max)
}

#[test]
fn a_cup_is_filled_as_high_as_so_much_water_stands_in_it() {
    for (wide, depth) in [(0.021, 0.036), (0.03, 0.06), (0.045, 0.03), (0.06, 0.018)] {
        let (mut world, id, mut water) = full(Kind::Fixed, [wide, 0.1, THICK], depth);
        let came = water.volume();
        let holds = 4.0 * wide * wide * depth;
        assert!((came / holds - 1.0).abs() < 0.01, "{wide}: {came} {holds}");
        pass((&mut world, &mut water), &none, TICK, 45);
        let late = pass((&mut world, &mut water), &none, TICK, 15);
        assert!(late.is_empty(), "{wide}: {late:?}");
        assert!((water.volume() - came).abs() < 1e-9);
        let [most, least] = level(&water, wide).map(|y| y - BASE);
        let slack = 0.08 * depth + 0.002;
        assert!((most - depth).abs() < slack, "{wide} {depth}: {most}");
        assert!((least - depth).abs() < slack, "{wide} {depth}: {least}");
        let out = beyond(&water, &world, id, wide);
        assert!(out < 0.3 * water.grain(), "{wide}: {out}");
    }
}

#[test]
fn water_that_is_let_fall_splashes_and_comes_to_lie() {
    let mut world = World::default();
    let id = world.add(cup(Kind::Fixed, 0.045, 0.2, THICK));
    let mut water = Water::live();
    let high = 0.1;
    let form = Part {
        at: Vec3::Y * (BASE + high + 0.02),
        ..block(Vec3::new(0.018, 0.02, 0.018)).into()
    };
    let came = water.fill(form, Vec3::ZERO, &world, &none);
    let splashes = pass((&mut world, &mut water), &none, TICK, 40);
    let first = splashes[0];
    let speed = (2.0 * 9.81 * high).sqrt();
    assert_eq!((first.on, first.water), (Some(id.into()), false));
    assert!((first.speed - speed).abs() < 0.15 * speed, "{first:?}");
    assert!((first.at.y - BASE).abs() < 0.002 && first.normal.y > 0.99);
    let hits = splashes.iter().filter(|own| !own.water);
    let mass: f32 = hits.map(|own| own.radius.powi(3) * 4188.8).sum();
    assert!(
        (0.3..4.0).contains(&(mass / came / 1000.0)),
        "{mass} {came}"
    );
    assert!(first.impulse > 0.0 && first.impulse < came * 1000.0 * speed);
    let side = splashes.iter().find(|own| own.normal.y.abs() < 0.1);
    assert!(side.is_some(), "it did not go up the walls");
    pass((&mut world, &mut water), &none, TICK, 60);
    let late = pass((&mut world, &mut water), &none, TICK, 10);
    assert!(late.is_empty(), "{late:?}");
    assert!(water.skin().places.iter().all(|at| at.y < BASE + 0.02));
    let left = water.volume();
    assert!((left - came).abs() < 1e-9, "{left} {came}");
}

#[test]
fn what_falls_into_water_is_told_as_a_splash_in_water() {
    let (mut world, _, mut water) = full(Kind::Fixed, [0.045, 0.2, THICK], 0.03);
    pass((&mut world, &mut water), &none, TICK, 30);
    let form = Part {
        at: Vec3::Y * (BASE + 0.13),
        ..block(Vec3::splat(0.009)).into()
    };
    water.fill(form, Vec3::ZERO, &world, &none);
    let splashes = pass((&mut world, &mut water), &none, TICK, 20);
    let into: Vec<&Splash> = splashes.iter().filter(|own| own.water).collect();
    let first = into.first().unwrap();
    assert_eq!(first.on, None);
    assert!((0.9..1.6).contains(&first.speed), "{first:?}");
    assert!((first.at.y - BASE - 0.033).abs() < 0.012, "{first:?}");
    assert!(first.normal.y > 0.9 && first.radius > 0.003, "{first:?}");
}

#[test]
fn a_jug_that_is_tilted_pours_into_the_cup_beside_it() {
    let (wide, high) = (0.024, 0.06);
    let mut world = World::default();
    let under = world.add(cup(Kind::Fixed, 0.04, 0.06, THICK));
    let stands = Vec3::new(-0.06, 0.18, 0.0);
    let jug = Piece::new(Kind::Moved, walls(wide, high, THICK));
    let jug = world.add(jug.placed(stands, Quat::IDENTITY));
    let mut water = Water::live();
    let form = Part {
        at: stands + Vec3::Y * 0.024,
        ..block(Vec3::new(wide, 0.024, wide)).into()
    };
    let came = water.fill(form, Vec3::ZERO, &world, &flat);
    let mut time = 0.0;
    while time < 2.0 {
        time += TICK;
        let lean = Quat::from_rotation_z(-(time * 1.2).min(2.1));
        let corner = Vec3::new(wide, high, 0.0);
        world.carry(jug, stands + corner - lean * corner, lean, TICK);
        pass((&mut world, &mut water), &flat, TICK, 1);
    }
    pass((&mut world, &mut water), &flat, TICK, 60);
    let skin = water.skin();
    let within = skin.places.iter().filter(|at| {
        let far = at.x.abs().max(at.z.abs());
        far < 0.042 && at.y > BASE - 0.002 && at.y < BASE + 0.06
    });
    let share = [within.count(), skin.places.len()];
    assert!(share[0] * 10 > share[1] * 9, "{share:?}");
    let [most, _] = level(&water, 0.04);
    let depth = came / (0.08 * 0.08);
    assert!((most - BASE - depth).abs() < 0.006, "{most} {depth}");
    assert!(world.piece(under).is_some() && (water.volume() - came).abs() < 1e-9);
}

#[test]
fn water_on_the_open_ground_is_a_puddle() {
    let mut world = World::default();
    let mut water = Water::live();
    let form = Part {
        at: Vec3::Y * 0.024,
        ..block(Vec3::new(0.024, 0.024, 0.024)).into()
    };
    let came = water.fill(form, Vec3::ZERO, &world, &flat);
    pass((&mut world, &mut water), &flat, TICK, 90);
    let places = water.skin().places;
    let wide = places
        .iter()
        .map(|at| at.with_y(0.0).length())
        .fold(0.0, f32::max);
    let high = places.iter().map(|at| at.y).fold(0.0, f32::max);
    assert!((0.05..0.5).contains(&wide), "{wide}");
    assert!(high < 0.012, "{high}");
    assert!((water.volume() - came).abs() < 1e-9);
    let was = places;
    pass((&mut world, &mut water), &flat, TICK, 30);
    let wider = water.skin().places;
    let wider = wider.iter().map(|at| at.with_y(0.0).length());
    assert!(wider.fold(0.0, f32::max) < wide * 1.15 && !was.is_empty());
}

#[test]
fn a_puddle_gathers_in_the_hollow_of_the_ground() {
    let bowl: Ground = &|at| at.length_squared() * 4.0;
    let mut world = World::default();
    let mut water = Water::live();
    let form = Part {
        at: Vec3::new(0.05, 0.06, 0.0),
        ..block(Vec3::splat(0.02)).into()
    };
    water.fill(form, Vec3::ZERO, &world, bowl);
    pass((&mut world, &mut water), bowl, TICK, 150);
    let places = water.skin().places;
    let ends = [Vec3::min, Vec3::max].map(|of| places.iter().copied().reduce(of).unwrap());
    let middle = ends[0].midpoint(ends[1]);
    assert!(middle.with_y(0.0).length() < 0.012, "{middle}");
    for at in &places {
        let under = bowl(Vec2::new(at.x, at.z));
        assert!(at.y > under - 0.004, "{at} {under}");
        assert!(at.y < 0.03, "{at}");
    }
}

#[test]
fn a_tap_gives_as_much_as_goes_through_it_until_it_is_shut_or_there_is_no_more() {
    for (radius, speed) in [(0.008, 0.5), (0.004, 1.0), (0.015, 0.2)] {
        let mut world = World::default();
        world.add(cup(Kind::Fixed, 0.045, 0.2, THICK));
        let mut water = Water::live();
        let tap = Tap::new(Vec3::Y * 0.2, radius, Vec3::NEG_Y * speed);
        water.taps.push(tap);
        pass((&mut world, &mut water), &none, TICK, 30);
        let due = std::f32::consts::PI * radius * radius * speed * 0.5;
        let came = water.volume();
        assert!((came / due - 1.0).abs() < 0.08, "{radius}: {came} {due}");
        water.taps[0].velocity = Vec3::ZERO;
        pass((&mut world, &mut water), &none, TICK, 10);
        assert!((water.volume() - came).abs() < 1e-9);
        water.taps[0].velocity = Vec3::NEG_Y * speed;
        water.most = came * 1.2;
        pass((&mut world, &mut water), &none, TICK, 40);
        let left = water.volume();
        assert!(left <= came * 1.2 && left > came, "{left} {came}");
    }
}

#[test]
fn water_that_falls_for_too_long_is_gone_and_what_lies_stays() {
    let (mut world, _, mut water) = full(Kind::Fixed, [0.03, 0.06, THICK], 0.03);
    let kept = water.volume();
    let form = Part {
        at: Vec3::new(0.2, 0.0, 0.0),
        ..block(Vec3::splat(0.01)).into()
    };
    let more = water.fill(form, Vec3::ZERO, &world, &none);
    assert!(more > 0.0);
    water.falls = 0.3;
    pass((&mut world, &mut water), &none, TICK, 17);
    assert!((water.volume() - kept - more).abs() < 1e-9);
    pass((&mut world, &mut water), &none, TICK, 4);
    assert!((water.volume() - kept).abs() < 1e-9);
}

#[test]
fn there_is_never_more_than_most_and_none_where_something_stands() {
    let mut world = World::default();
    world.add(Piece::new(Kind::Fixed, [block(Vec3::splat(0.03))]));
    let mut water = Water::live();
    assert!((water.most - 0.2 * LITRE).abs() < 1e-9 && water.rough);
    let half = Vec3::splat(0.045);
    let came = water.fill(block(half), Vec3::ZERO, &world, &none);
    let most = 8.0 * half.element_product();
    assert!(came < water.most * 1.001 && came > 0.0);
    water.clear(&mut world);
    assert!(water.volume() == 0.0 && water.skin().places.is_empty());
    water.most = LITRE;
    let came = water.fill(block(half), Vec3::ZERO, &world, &none);
    let room = most - 8.0 * 0.03 * 0.03 * 0.03;
    assert!((came / room - 1.0).abs() < 0.15, "{came} {room}");
    let again = water.fill(block(half), Vec3::ZERO, &world, &none);
    assert!(again.abs() < 1e-12, "{again}");
    let film = Water::default();
    assert!((film.most - 1.6 * LITRE).abs() < 1e-9 && !film.rough);
    assert!((film.grain() - 0.003).abs() < 1e-9 && (water.grain() - 0.006).abs() < 1e-9);
}
