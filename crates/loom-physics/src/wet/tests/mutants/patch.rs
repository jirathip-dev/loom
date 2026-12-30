use crate::wet::form::Spot;
use crate::wet::patch::{Going, Patch, Pose};
use crate::wet::{COAT, KEEPS, Soak};
use crate::{Kind, Part, Piece, Quat, Shape, Soft, Thing, World};
use glam::{Vec2, Vec3};

const NONE: fn(Vec2) -> f32 = |_| f32::NAN;
const GRAIN: f32 = 0.01;
const H: f32 = 0.02;
const STILL: Soak = Soak {
    grain: GRAIN,
    holds: 4e-4,
    soaks: 0.0,
    spreads: 0.0,
    runs: 0.0,
    dries: 0.0,
};
const LOTS: usize = 1000;

fn is(own: f32, other: f32) {
    let most = (other.abs() * 1e-3).max(1e-12);
    assert!((own - other).abs() < most, "{own} and not {other}");
}

fn on(parts: Vec<Part>, grain: f32) -> (World, Patch) {
    let mut world = World::default();
    let id = world.add(Piece::new(Kind::Fixed, parts));
    let patch = Patch::new(Some(Thing::Piece(id)), grain, &world);
    (world, patch.unwrap())
}

fn cube() -> (World, Patch) {
    let half = Vec3::splat(0.1);
    on(vec![Shape::Block { half }.into()], GRAIN)
}

fn top(x: f32, z: f32) -> Spot {
    Spot {
        at: Vec3::new(x, 0.1, z),
        out: Vec3::Y,
    }
}

fn wetted(patch: &mut Patch, spot: Spot, [soaked, film]: [f32; 2]) -> usize {
    let mut room = LOTS;
    let count = patch.each.len();
    patch.cover(spot, 0.0, 0.0, (&mut room, &NONE));
    assert_eq!((patch.each.len(), room), (count + 1, LOTS - 1));
    (patch.each[count].soaked, patch.each[count].film) = (soaked, film);
    count
}

fn go(patch: &mut Patch, soak: Soak, turn: Quat) {
    let going = Going {
        h: H,
        film: 0.0,
        down: Vec3::NEG_Y,
    };
    let mut room = LOTS;
    patch.go(&soak, &going, &Pose::Hard(turn), (&mut room, &NONE));
}

fn alone(soak: Soak, place: [f32; 2]) -> [f32; 2] {
    let (_, mut patch) = cube();
    let own = wetted(&mut patch, top(0.005, 0.005), place);
    go(&mut patch, soak, Quat::IDENTITY);
    [patch.each[own].soaked, patch.each[own].film]
}

#[test]
fn a_film_soaks_in_by_its_depth_and_no_more_than_there_is_room_for() {
    let soak = Soak {
        soaks: 1e-4,
        ..STILL
    };
    for (film, goes) in [
        (2.0 * COAT, 2e-6),
        (COAT * 0.5, 1e-6),
        (COAT * 1e-3, 2e-8_f32.min(COAT * 1e-3)),
        (1e-9, 1e-9),
    ] {
        let [soaked, left] = alone(soak, [0.0, film]);
        is(soaked, goes);
        is(left, film - goes);
    }
    let [soaked, left] = alone(soak, [4e-4 - 1e-6, COAT]);
    is(soaked, 4e-4);
    assert!((left - (COAT - 1e-6)).abs() < 1e-9);
}

#[test]
fn it_dries_from_the_film_first_and_slower_when_nearly_dry() {
    let soak = Soak {
        dries: 1e-5,
        ..STILL
    };
    let by = 1e-5 * H;
    let full = 4e-4 * KEEPS;
    for ([soaked, film], [left, last]) in [
        ([0.0, COAT], [0.0, COAT - by]),
        ([0.0, COAT * 0.5], [0.0, COAT * 0.5 - by * 0.5]),
        ([full * 0.5, 0.0], [full * 0.5 - by * 0.5, 0.0]),
        ([full, by * 0.25], [full - by * 0.75, 0.0]),
        ([full * 0.01, 0.0], [full * 0.01 - by * 0.1, 0.0]),
        ([by * 0.01, 0.0], [0.0, 0.0]),
    ] {
        let own = alone(soak, [soaked, film]);
        assert!((own[0] - left).abs() < 1e-10, "{own:?} {left}");
        assert!((own[1] - last).abs() < 1e-10, "{own:?} {last}");
    }
}

#[test]
fn it_draws_evenly_to_each_side_that_is_drier() {
    let soak = Soak {
        spreads: 1e-4,
        ..STILL
    };
    let share = 1e-4 * H / (GRAIN * GRAIN);
    let (_, mut patch) = cube();
    let one = wetted(&mut patch, top(0.005, 0.005), [4e-4, 0.0]);
    let other = wetted(&mut patch, top(0.015, 0.005), [3e-4, 0.0]);
    let before = patch.volume();
    is(before, 7e-4 * GRAIN * GRAIN);
    go(&mut patch, soak, Quat::IDENTITY);
    assert_eq!(patch.each.len(), 8);
    is(patch.volume(), before);
    let [over, less] = [4e-4 - 1.2e-4, 3e-4 - 1.2e-4];
    let gives = share * (3.0 * over + (over - less));
    is(patch.each[one].soaked, 4e-4 - gives);
    let gives = share * (3.0 * less - (over - less));
    is(patch.each[other].soaked, 3e-4 - gives);
    let new = |over: f32| {
        let same = |own: &f32| (own - share * over).abs() < 1e-9;
        let each = patch.each[2..].iter().map(|own| own.soaked);
        each.filter(same).count()
    };
    assert_eq!((new(over), new(less)), (3, 3));
}

#[test]
fn it_runs_down_by_how_steep_it_is_and_the_film_by_its_own_speed() {
    let soak = Soak {
        runs: 0.05,
        ..STILL
    };
    let (_, mut patch) = cube();
    let own = wetted(&mut patch, top(0.005, 0.005), [3.2e-4, COAT]);
    let going = Going {
        h: H,
        film: 0.1,
        down: Vec3::NEG_Y,
    };
    let turn = Quat::from_rotation_z(0.643_501_1);
    let mut room = LOTS;
    patch.go(&soak, &going, &Pose::Hard(turn), (&mut room, &NONE));
    assert_eq!(patch.each.len(), 2);
    let next = &patch.each[1];
    assert!(next.spot().at.distance(Vec3::new(-0.005, 0.1, 0.005)) < 1e-6);
    let soaked = 0.05 * H / GRAIN * 0.6 * 2e-4;
    let film = 0.1 * H / GRAIN * 0.6 * COAT * (1.0 - KEEPS);
    is(next.soaked, soaked);
    is(next.film, film);
    is(patch.each[own].soaked, 3.2e-4 - soaked);
    is(patch.each[own].film, COAT - film);
    let level = Soak { runs: 1.0, ..STILL };
    assert_eq!(alone(level, [4e-4, COAT]), [4e-4, COAT]);
}

#[test]
fn what_is_more_than_a_place_can_hold_lies_on_it() {
    let soak = Soak { runs: 1.0, ..STILL };
    let hill = |at: Vec2| if at.x < -0.009 { f32::NAN } else { at.x * 0.75 };
    let mut patch = Patch::new(None, GRAIN, &World::default()).unwrap();
    let mut room = LOTS;
    for (x, soaked, film) in [(-0.005, 3.9e-4, 1e-6), (0.005, 4e-4, 0.0)] {
        let at = Vec3::new(x, x * 0.75, 0.005);
        let out = Vec3::new(-0.6, 0.8, 0.0);
        patch.cover(Spot { at, out }, 0.0, 0.0, (&mut room, &hill));
        let own = patch.each.last_mut().unwrap();
        (own.soaked, own.film) = (soaked, film);
    }
    let before = patch.volume();
    is(before, 7.91e-4 * GRAIN * GRAIN / 0.8);
    let going = Going {
        h: H,
        film: 0.0,
        down: Vec3::NEG_Y,
    };
    patch.go(&soak, &going, &Pose::Still, (&mut room, &hill));
    assert_eq!(patch.each.len(), 2);
    is(patch.volume(), before);
    is(patch.each[0].soaked, 4e-4);
    is(patch.each[0].film, 1e-6 + 0.25 * 0.6 * 2.8e-4 - 1e-5);
}

#[test]
fn a_drop_covers_what_it_lies_on_once_until_it_is_told_of_again() {
    let (_, mut patch) = cube();
    let area = GRAIN * GRAIN;
    let spot = top(0.005, 0.005);
    let cover = |patch: &mut Patch, wide: f32, most: f32| {
        let mut room = LOTS;
        patch.cover(spot, wide, most, (&mut room, &NONE))
    };
    is(cover(&mut patch, area * 0.25, 1.0), COAT * area * 0.25);
    is(cover(&mut patch, area * 0.5, 1.0), COAT * area * 0.5);
    is(patch.each[0].fresh, COAT * 0.75);
    is(cover(&mut patch, area, 1e-10), 1e-10);
    is(patch.each[0].fresh, COAT * 0.75 + 1e-6);
    is(patch.leave(spot, 1e-10, &NONE), 1e-10);
    is(patch.each[0].fresh, COAT * 0.75 + 2e-6);
    is(patch.leave(top(0.055, 0.005), 1e-10, &NONE), 0.0);
    patch.uncover();
    is(cover(&mut patch, area * 0.5, 1.0), 0.0);
    is(cover(&mut patch, area * 5.0, 1.0), COAT * area * 0.15);
    assert_eq!(patch.each.len(), 1);
    assert!(patch.each[0].is_wet());
    let mut none = 0;
    let far = top(0.055, 0.005);
    let took = patch.cover(far, area, 1.0, (&mut none, &NONE));
    assert_eq!((took, patch.each.len()), (0.0, 1));
}

#[test]
fn one_place_over_another_is_its_own_if_there_is_a_gap_between() {
    let slab = |high: f32| Part {
        at: Vec3::Y * high,
        ..Part::from(Shape::Block {
            half: Vec3::new(4.0, 0.125, 4.0),
        })
    };
    for (high, count) in [(0.375, 2), (0.3125, 2), (0.0, 1)] {
        let (_, mut patch) = on(vec![slab(-0.125), slab(high - 0.125)], 0.5);
        let mut room = LOTS;
        for y in [0.0, high] {
            let spot = Spot {
                at: Vec3::new(0.25, y, 0.25),
                out: Vec3::Y,
            };
            patch.cover(spot, 0.1, 1.0, (&mut room, &NONE));
        }
        assert_eq!(patch.each.len(), count, "{high}");
    }
}

#[test]
fn laid_out_anew_it_has_as_much_water_in_as_much_of_the_thing() {
    let (_, mut patch) = cube();
    for x in [0.005, 0.015] {
        wetted(&mut patch, top(x, 0.005), [2e-4, 1e-5]);
    }
    wetted(&mut patch, top(0.055, 0.005), [0.0, 0.0]);
    let half = GRAIN * GRAIN * 0.5;
    let took = patch.cover(top(0.015, 0.015), half, 1.0, (&mut 1, &NONE));
    is(took, COAT * half);
    patch.lay(0.02, &NONE);
    assert_eq!((patch.each.len(), patch.grain), (1, 0.02));
    is(patch.each[0].fresh, COAT * 0.125);
    let took = patch.cover(top(0.005, 0.005), 4e-4 * 0.5, 1.0, (&mut 0, &NONE));
    is(took, 4e-4 * (COAT * 0.5 - 5e-6));
    is(patch.each[0].soaked, 1e-4);
    is(patch.each[0].film, 5e-6);
    let none = wetted(&mut patch, top(0.055, 0.005), [0.0, 0.0]);
    assert!(!patch.each[none].is_wet());
    patch.tidy();
    assert_eq!(patch.each.len(), 1);
    assert_eq!(
        wetted(&mut patch, top(0.055, 0.005), [0.0, 1e-9]),
        1,
        "it is found by its place again"
    );
    assert!(patch.each[1].is_wet());
}

#[test]
fn it_is_laid_out_anew_only_for_another_grain_or_another_form() {
    let (mut world, mut patch) = cube();
    let Some(Thing::Piece(id)) = patch.on else {
        unreachable!()
    };
    wetted(&mut patch, top(0.055, 0.005), [1e-4, 0.0]);
    wetted(&mut patch, top(0.005, 0.005), [0.0, 0.0]);
    let count = |patch: &Patch| patch.each.len();
    assert!(patch.fit(GRAIN, &world, &NONE));
    world.put(id, Vec3::X, Quat::IDENTITY);
    assert!(patch.fit(GRAIN, &world, &NONE));
    assert_eq!(count(&patch), 2);

    let half = Vec3::splat(0.08);
    *world.piece_mut(id).unwrap() = Piece::new(Kind::Fixed, [Shape::Block { half }]);
    assert!(patch.fit(GRAIN, &world, &NONE));
    assert_eq!(count(&patch), 1);
    is(patch.each[0].spot().at.y, 0.08);

    wetted(
        &mut patch,
        Spot {
            at: Vec3::Y * 0.08,
            out: Vec3::Y,
        },
        [0.0, 0.0],
    );
    assert!(patch.fit(0.02, &world, &NONE));
    assert_eq!((count(&patch), patch.grain), (1, 0.02));
    world.remove(id);
    assert!(!patch.fit(0.02, &world, &NONE));
}

#[test]
fn on_ground_that_moved_it_is_laid_out_anew_and_else_not() {
    let world = World::default();
    let mut patch = Patch::new(None, GRAIN, &world).unwrap();
    let flat = |high: f32| move |_: Vec2| high;
    let mut room = LOTS;
    for x in [0.005, 0.055] {
        let spot = Spot {
            at: Vec3::new(x, 0.5, 0.005),
            out: Vec3::Y,
        };
        patch.cover(spot, 1.0, 1.0, (&mut room, &flat(0.5)));
    }
    patch.each[1].fresh = 0.0;
    patch.follow(&flat(0.5005));
    assert_eq!(patch.each.len(), 2);
    patch.follow(&flat(0.502));
    assert_eq!(patch.each.len(), 1);
    is(patch.each[0].spot().at.y, 0.502);

    let (_, mut patch) = cube();
    wetted(&mut patch, top(0.055, 0.005), [0.0, 0.0]);
    patch.follow(&flat(0.7));
    assert_eq!(patch.each.len(), 1);
}

#[test]
fn a_film_alone_runs_each_way_that_is_down() {
    let going = Going {
        h: H,
        film: 0.1,
        down: Vec3::NEG_Y,
    };
    let half = Vec3::splat(0.1);
    let stuffed = Soft::stuffed([Part::from(Shape::Block { half })], 0.1);
    for (turn, way) in [
        (Quat::from_rotation_z(0.5), Vec3::NEG_X),
        (Quat::from_rotation_z(-0.5), Vec3::X),
        (Quat::from_rotation_x(0.5), Vec3::Z),
        (Quat::from_rotation_x(-0.5), Vec3::NEG_Z),
    ] {
        let mut world = World::default();
        let at = Vec3::new(5.0, 3.0, -4.0);
        let soft = world.add_soft(stuffed.clone().placed(at, turn));
        let hard = Piece::new(Kind::Fixed, [Shape::Block { half }]);
        let hard = world.add(hard.placed(-at, turn));
        for on in [Thing::Soft(soft), Thing::Piece(hard)] {
            let on = Some(on);
            let mut patch = Patch::new(on, GRAIN, &world).unwrap();
            wetted(&mut patch, top(0.005, 0.005), [0.0, COAT]);
            let mut room = LOTS;
            let pose = Pose::of(on, &world);
            patch.go(&STILL, &going, &pose, (&mut room, &NONE));
            let much = |own: &&crate::wet::patch::Place| own.film > COAT * 1e-3;
            assert_eq!(patch.each.iter().filter(much).count(), 2, "{on:?} {way}");
            let next = patch.each[1..].iter().find(much).unwrap();
            let to = next.spot().at - Vec3::new(0.005, 0.1, 0.005);
            assert!(to.distance(way * GRAIN) < 1e-6, "{on:?} {way} {to}");
            let share = 0.2 * 0.5_f32.sin() * (1.0 - KEEPS);
            assert!((next.film / COAT / share - 1.0).abs() < 0.01);
        }
    }
}

#[test]
fn of_a_film_on_a_full_place_all_is_there_to_run() {
    let soak = Soak {
        soaks: 1e-4,
        ..STILL
    };
    let (_, mut patch) = cube();
    wetted(&mut patch, top(0.005, 0.005), [4e-4, COAT]);
    let going = Going {
        h: H,
        film: 0.1,
        down: Vec3::NEG_Y,
    };
    let turn = Quat::from_rotation_z(0.643_501_1);
    let mut room = LOTS;
    patch.go(&soak, &going, &Pose::Hard(turn), (&mut room, &NONE));
    let runs = 0.2 * 0.6 * COAT * (1.0 - KEEPS);
    is(patch.each[1].film + patch.each[1].soaked, runs);
}

#[test]
fn ground_that_goes_on_by_now_is_run_on_to() {
    let world = World::default();
    let mut patch = Patch::new(None, GRAIN, &world).unwrap();
    let hill = |end: f32| move |at: Vec2| if at.x < end { f32::NAN } else { at.x * 0.75 };
    let mut room = LOTS;
    let spot = Spot {
        at: Vec3::new(0.005, 0.00375, 0.005),
        out: Vec3::new(-0.6, 0.8, 0.0),
    };
    patch.cover(spot, 1.0, 1.0, (&mut room, &hill(0.001)));
    patch.land();
    let going = Going {
        h: H,
        film: 0.1,
        down: Vec3::NEG_Y,
    };
    for (end, count) in [(0.001, 1), (-1.0, 2)] {
        patch.follow(&hill(end));
        patch.go(&STILL, &going, &Pose::Still, (&mut room, &hill(end)));
        assert_eq!(patch.each.len(), count);
    }
}

#[test]
fn what_is_fresh_does_nothing_until_it_has_landed() {
    let soak = Soak {
        soaks: 1e-4,
        dries: 1e-6,
        ..STILL
    };
    let (_, mut patch) = cube();
    let area = GRAIN * GRAIN;
    let spot = top(0.005, 0.005);
    let took = patch.cover(spot, area, 1.0, (&mut 1, &NONE));
    for _ in 0..3 {
        go(&mut patch, soak, Quat::from_rotation_z(0.5));
        let own = &patch.each[0];
        assert_eq!((own.soaked, own.film, own.is_wet()), (0.0, 0.0, true));
        is(own.lies(), COAT);
        is(patch.volume(), took);
    }
    patch.each[0].film = 1e-6;
    patch.land();
    assert_eq!(patch.each[0].fresh, 0.0);
    is(patch.each[0].film, COAT + 1e-6);
    go(&mut patch, soak, Quat::IDENTITY);
    is(patch.each[0].soaked, 2e-6);
    is(patch.each[0].film, COAT + 1e-6 - 2e-6 - 2e-8);
}
