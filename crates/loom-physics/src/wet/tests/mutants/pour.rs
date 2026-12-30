use crate::drops::{Bed, Before, Deed, One, Rest, Shared, Under};
use crate::wet::pour::{Last, Pour, round_of, track};
use crate::wet::{COAT, Soak, Wetness};
use crate::{Drops, Kind, Liquid, Part, Piece, Quat, Shape, Soft, Thing, World};
use glam::{DVec3, Vec2, Vec3};
use std::f32::consts::PI;

const NONE: fn(Vec2) -> f32 = |_| f32::NAN;
const TICK: f32 = 1.0 / 60.0;

#[test]
fn a_drop_lies_on_a_round_of_places_that_share_its_area() {
    let at = Vec3::new(1.0, 2.0, 3.0);
    let points = round_of(at, Vec3::Y, 0.01, 0.005);
    assert_eq!(points.len(), 16);
    let (x, y) = Vec3::Y.any_orthonormal_pair();
    for (own, (to, area)) in (0_u8..).zip(&points) {
        let own = f32::from(own);
        assert!((area - PI * 1e-4 / 16.0).abs() < 1e-9);
        let way = Vec2::from_angle(own * 2.399_963) * 0.01 * (own / 16.0).sqrt();
        assert!(to.distance(at + x * way.x + y * way.y) < 1e-6, "{own}");
    }
    assert_eq!(round_of(at, Vec3::Y, 0.0075, 0.005).len(), 9);
    assert_eq!(round_of(at, Vec3::Y, 1.0, 0.001).len(), 64);
    assert_eq!(round_of(at, Vec3::Y, 0.001, 0.005).len(), 1);
}

#[test]
fn a_drop_that_ran_leaves_places_all_along_its_way() {
    let points = track([Vec3::ZERO, Vec3::X * 0.125], 0.004, 0.0625);
    assert_eq!(points.len(), 4);
    for (own, (to, area)) in (0_u8..).zip(&points) {
        let x = (f32::from(own) + 0.5) * 0.03125;
        assert!(to.distance(Vec3::X * x) < 1e-6, "{to}");
        assert!((area - 0.00025).abs() < 1e-8, "{area}");
    }
}

fn ball(at: Vec3) -> Part {
    Part {
        at,
        ..Part::from(Shape::Ball { radius: 0.05 })
    }
}

fn lasting() -> Wetness {
    let mut wetness = Wetness::default();
    wetness.other.dries = 0.0;
    wetness
}

fn drip(world: &World, at: Vec3, wetness: &mut Wetness, ticks: usize) -> Drops {
    let mut drops = Drops::default();
    drops.dries = 0.0;
    drops.liquid.cling = 100.0;
    drops.add(at, 0.0015, Vec3::ZERO).unwrap();
    for _ in 0..ticks {
        drops.step(TICK, world, &NONE);
        wetness.step(TICK, &mut drops, world, &NONE);
    }
    drops
}

#[test]
fn a_stain_is_where_the_mesh_of_its_thing_was_made() {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let from = Vec3::new(0.3, 0.1, 0.2);
    let aside = Soft::stuffed([ball(Vec3::ZERO)], 0.03);
    world.add_soft(aside.placed(Vec3::NEG_Y, Quat::IDENTITY));
    let soft = Soft::stuffed([ball(from)], 0.03);
    let soft = world.add_soft(soft.placed(Vec3::ZERO, Quat::IDENTITY));
    let turn = Quat::from_rotation_z(0.6);
    let hard = Piece::new(Kind::Fixed, [ball(from)]);
    let hard = world.add(hard.placed(Vec3::X * 2.0, turn));
    let middle = world.piece(hard).unwrap().matrix().transform_point3(from);
    world.gravity = Vec3::NEG_Y * 9.81;
    for (on, over, up) in [(Thing::Soft(soft), world.soft(soft).unwrap(), Vec3::Y)]
        .map(|(on, soft, up)| (on, soft.at(&soft.bind(from)), up))
        .into_iter()
        .chain([(Thing::Piece(hard), middle, turn.inverse() * Vec3::Y)])
    {
        let mut wetness = lasting();
        drip(&world, over + Vec3::Y * 0.052, &mut wetness, 60);
        let stains = wetness.stains();
        assert!(!stains.each().is_empty(), "{on:?}");
        for own in stains.each() {
            assert_eq!(own.on, Some(on));
            let far = own.at.distance(from + up * 0.05);
            assert!(far < 0.012, "{on:?} {far}");
            let off = own.at.distance(from) - 0.05;
            assert!(off.abs() < 1e-5, "{on:?} is round: {off}");
        }
    }
}

fn board() -> (World, Option<Thing>) {
    let mut world = World::default();
    let half = Vec3::new(0.2, 0.01, 0.2);
    let id = world.add(Piece::new(Kind::Fixed, [Shape::Block { half }]));
    (world, Some(id.into()))
}

#[test]
fn a_stain_is_as_wet_as_its_place_and_reaches_the_next_ones() {
    let (world, on) = board();
    let mut wetness = lasting();
    wetness.make(None, Soak::hard());
    wetness.make(on, Soak::hard());
    let soak = Soak {
        soaks: 0.0,
        grain: 0.01,
        ..Soak::default()
    };
    wetness.make(on, soak);
    drip(&world, Vec3::new(0.005, 0.02, 0.005), &mut wetness, 30);
    let place = &mut wetness.patches[0].each[0];
    (place.soaked, place.film) = (1e-4, COAT * 0.5);
    let stains = wetness.stains();
    let own = stains.each()[0];
    assert!((own.damp.soaked - 0.25).abs() < 1e-5, "{own:?}");
    assert!((own.damp.film - 0.5).abs() < 1e-5, "{own:?}");
    assert!((own.radius - 0.013).abs() < 1e-6, "{own:?}");
    assert_eq!(own.normal, Some(Vec3::Y));
    let volume = (1e-4 + COAT * 0.5) * 1e-4;
    assert!((wetness.volume() / volume - 1.0).abs() < 1e-3);
    wetness.clear();
    assert_eq!((wetness.volume(), wetness.last.len()), (0.0, 0));
}

#[test]
fn a_live_one_is_smaller_coarser_and_drier() {
    let live = Wetness::live();
    assert!(live.rough && live.most == 4000);
    assert_eq!((live.other.grain, live.other.dries), (0.01, 1.5e-5));
    assert_eq!(live.other.holds, Soak::default().holds);
    assert_eq!(Soak::hard().holds, 0.0);
}

#[test]
fn a_drop_wets_as_much_as_it_struck_in_the_very_tick_it_lands() {
    let (world, _) = board();
    let mut wetness = lasting();
    wetness.rough = true;
    wetness.other.grain = 0.001;
    wetness.other.soaks = 0.0;
    let mut drops = Drops::default();
    drops.add(Vec3::Y * 0.1, 0.0015, Vec3::ZERO).unwrap();
    for _ in 0..100 {
        drops.step(TICK, &world, &NONE);
        wetness.step(TICK, &mut drops, &world, &NONE);
        let Some(landing) = drops.landings().first() else {
            assert_eq!(wetness.stains().each(), []);
            continue;
        };
        let stains = wetness.stains();
        let far = |own: &crate::Stain| own.at.distance(landing.at);
        let far = stains.each().iter().map(far).fold(0.0, f32::max);
        let wide = landing.wide;
        assert!(far > wide * 0.7 && far < wide + 0.001, "{far} {wide}");
        return;
    }
    panic!("it never landed");
}

#[test]
fn no_place_gets_more_than_the_drop_still_has() {
    let (world, _) = board();
    let mut wetness = lasting();
    wetness.other.grain = 0.0005;
    wetness.other.soaks = 0.0;
    let mut drops = Drops::default();
    drops.dries = 0.0;
    let fast = Vec3::NEG_Y * 8.0;
    drops.add(Vec3::Y * 0.02, 0.0001, fast).unwrap();
    let before: f32 = drops.beads().map(|own| own.volume()).sum();
    drops.step(TICK, &world, &NONE);
    let landing = drops.landings()[0];
    assert!(PI * landing.wide * landing.wide * COAT > before * 1.5);
    wetness.step(TICK, &mut drops, &world, &NONE);
    assert_eq!(drops.beads().count(), 0);
    let now = wetness.volume();
    assert!((now / before - 1.0).abs() < 1e-4, "{now} of {before}");
    let mut films = wetness.patches[0]
        .each
        .iter()
        .map(crate::wet::patch::Place::lies);
    assert!(films.all(|film| (0.0..COAT * 1.5).contains(&film)));
}

#[test]
fn the_very_last_of_a_small_drop_is_not_lost() {
    let (world, _) = board();
    let mut wetness = lasting();
    wetness.other.grain = 0.001;
    wetness.other.soaks = 0.01;
    let mut drops = Drops::default();
    drops.dries = 0.0;
    drops.add(Vec3::Y * 0.012, 0.0002, Vec3::ZERO).unwrap();
    let before: f32 = drops.beads().map(|own| own.volume()).sum();
    for _ in 0..120 {
        drops.step(TICK, &world, &NONE);
        wetness.step(TICK, &mut drops, &world, &NONE);
    }
    assert_eq!(drops.beads().count(), 0);
    let now = wetness.volume();
    assert!((now / before - 1.0).abs() < 1e-3, "{now} of {before}");
}

#[test]
fn a_drop_that_goes_over_to_another_thing_leaves_no_track_from_where_it_was() {
    let mut world = World::default();
    let half = Vec3::new(0.05, 0.01, 0.05);
    let turn = Quat::from_rotation_z(-1.0);
    let ids = [-0.05, 0.05].map(|x| {
        let piece = Piece::new(Kind::Fixed, [Shape::Block { half }]);
        world.add(piece.placed(turn * (Vec3::X * x), turn))
    });
    let mut wetness = lasting();
    wetness.other = Soak {
        dries: 0.0,
        ..Soak::hard()
    };
    let mut drops = Drops::default();
    let at = turn * Vec3::new(-0.02, 0.012, 0.0);
    drops.add(at, 0.0025, Vec3::ZERO).unwrap();
    let mut furthest = f32::MIN;
    for _ in 0..240 {
        drops.step(TICK, &world, &NONE);
        wetness.step(TICK, &mut drops, &world, &NONE);
        let bead = drops.beads().next().unwrap();
        if bead.on != Some(ids[1].into()) {
            continue;
        }
        let own = turn.inverse() * bead.at - Vec3::X * 0.05;
        furthest = furthest.max(own.x);
        let stains = wetness.stains();
        for stain in stains.on(bead.on) {
            assert!(stain.at.x < furthest + 0.012, "{stain:?} {furthest}");
        }
        if furthest > -0.02 {
            return;
        }
    }
    panic!("it never went over: {furthest}");
}

const FINE: f32 = 1.0 / 128.0;

fn slab(wetness: &mut Wetness) -> (World, Bed) {
    let (world, on) = board();
    wetness.other.grain = FINE;
    wetness.other.soaks = 0.0;
    (world, Bed { on, out: Vec3::Y })
}

fn along(x: f32) -> DVec3 {
    Vec3::new(x, 0.01, 0.0).as_dvec3()
}

fn none<T: Default>() -> T {
    T::default()
}

fn does(
    (world, wetness): (&World, &mut Wetness),
    radius: f32,
    last: Last,
    deeds: &[Deed],
) -> (One, bool, Last) {
    let mut each = [One::new(0, along(0.0), radius, Vec3::ZERO)];
    let before = Before::default();
    let mut shared = Shared {
        trail: none(),
        before: &before,
        liquid: Under::new(Liquid::default(), 9.81),
    };
    for deed in deeds {
        shared.trail.tell(0, 0.0, *deed);
    }
    let mut pour = Pour::new(&mut each, last, &shared, (world, &NONE));
    pour.follow(0.0, wetness);
    let last = pour.end(wetness);
    let took = pour.took;
    (each[0], took, last)
}

fn rest(bed: Bed, x: f32, wide: f32) -> Rest {
    let (at, radius) = (along(x), 0.0015);
    Rest {
        bed,
        at,
        wide,
        radius,
    }
}

#[test]
fn a_drop_that_hardly_stirs_leaves_a_track_only_once_it_is_a_quarter_of_a_place_away() {
    let stir = FINE * 0.25;
    for (x, goes) in [(stir * 0.5, false), (stir, true), (stir * 2.0, true)] {
        let mut wetness = lasting();
        let (world, bed) = slab(&mut wetness);
        let from = along(0.0).as_vec3();
        let last = Last::from([(0, (bed.on, from))]);
        let deeds = [Deed::Runs(rest(bed, x, 0.004))];
        let (_, took, last) = does((&world, &mut wetness), 0.0015, last, &deeds);
        let now = if goes { along(x).as_vec3() } else { from };
        assert_eq!(last, Last::from([(0, (bed.on, now))]), "{x}");
        assert_eq!((took, wetness.volume() > 0.0), (goes, goes), "{x}");
    }
}

#[test]
fn a_drop_that_ran_far_wets_all_its_way_on_a_thing() {
    let mut wetness = lasting();
    let (world, bed) = slab(&mut wetness);
    let last = Last::from([(0, (bed.on, along(-0.0625).as_vec3()))]);
    let deeds = [Deed::Runs(rest(bed, 0.0625, 0.004))];
    does((&world, &mut wetness), 0.0015, last, &deeds);
    let stains = wetness.stains();
    for own in -8..8_i8 {
        let x = (f32::from(own) + 0.5) * FINE;
        let near = |stain: &crate::Stain| (stain.at.x - x).abs() < FINE * 0.5;
        assert!(stains.each().iter().any(near), "{x}");
    }
}

#[test]
fn a_splash_far_wider_than_its_drop_has_water_for_leaves_no_more_than_that() {
    let mut wetness = lasting();
    let (world, bed) = slab(&mut wetness);
    let deeds = [Deed::Lands(rest(bed, 0.0, 0.002), 0.05)];
    let whole = One::new(0, along(0.0), 0.0005, Vec3::ZERO).volume();
    let (one, took, _) = does((&world, &mut wetness), 0.0005, Last::new(), &deeds);
    assert!(took && one.radius == 0.0, "{one:?}");
    assert!((wetness.volume() / whole - 1.0).abs() < 1e-4);
    for own in &wetness.patches[0].each {
        assert!((0.0..=COAT * 1.001).contains(&own.lies()), "{}", own.lies());
    }
}

#[test]
fn a_drop_gives_nothing_to_what_is_wet_enough_and_one_with_no_water_takes_no_place() {
    let mut wetness = lasting();
    let (world, bed) = slab(&mut wetness);
    let deeds = [Deed::Lands(rest(bed, 0.0, 0.004), 0.004)];
    does((&world, &mut wetness), 0.0, Last::new(), &deeds);
    assert!(wetness.patches.is_empty());
    let (one, took, _) = does((&world, &mut wetness), 0.0015, Last::new(), &deeds);
    assert!(took && one.radius < 0.0015);
    for own in &mut wetness.patches[0].each {
        own.film = COAT * 2.0;
    }
    let (one, took, _) = does((&world, &mut wetness), 0.0015, Last::new(), &deeds);
    assert_eq!((one.radius, took), (0.0015, false));
}
