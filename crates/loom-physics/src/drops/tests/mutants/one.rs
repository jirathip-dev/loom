use crate::drops::DRY;
use crate::drops::around::Around;
use crate::drops::before::Before;
use crate::drops::liquid::{Under, volume};
use crate::drops::one::{Bed, One};
use crate::drops::view::Bead;
use crate::{Kind, Liquid, Piece, Quat, Shape, Thing, World};
use glam::{DVec3, Vec3};

const DT: f32 = 0.5;

fn lying(ride: Vec3, pull: Vec3) -> One {
    let mut one = One::new(3, DVec3::Y, 0.001, Vec3::X);
    (one.ride, one.pull) = (ride, pull);
    one.bed = Some(Bed {
        on: None,
        out: Vec3::Y,
    });
    one
}

#[test]
fn a_drop_is_even_only_on_what_neither_goes_nor_gets_faster() {
    for (ride, pull, even) in [
        (Vec3::ZERO, Vec3::ZERO, true),
        (Vec3::X, Vec3::ZERO, false),
        (Vec3::ZERO, Vec3::X, false),
        (Vec3::X, Vec3::X, false),
    ] {
        assert_eq!(lying(ride, pull).is_even(), even, "{ride} {pull}");
    }
}

#[test]
fn one_that_lets_go_keeps_the_speed_its_bed_had_by_then() {
    let mut one = lying(Vec3::Y * 4.0, Vec3::Y * 2.0);
    let bead = Bead::of(&one, &Under::new(Liquid::default(), 9.81));
    assert_eq!(bead.velocity, Vec3::new(1.0, 4.0, 0.0));
    one.fall(Vec3::Y * 0.5, 0.5);
    assert_eq!(one.velocity, Vec3::new(1.0, 3.0, 0.0));
    assert_eq!(one.at(), DVec3::Y * 1.5);
    assert!(one.is_even() && one.bed.is_none());
}

#[test]
fn one_that_goes_over_onto_something_else_is_as_fast_as_it_was() {
    let mut world = World::default();
    let half = Vec3::splat(0.5);
    let mut piece = Piece::new(Kind::Free, [Shape::Block { half }]);
    piece = piece.placed(Vec3::Y * 0.5, Quat::IDENTITY);
    piece.velocity = Vec3::Z * 0.5;
    let id = world.add(piece);
    let before = Before::default();
    let around = Around::new(&world, &|_| f32::NAN, &before, DT);
    let view = around.view(1.0);
    let mut one = lying(Vec3::Y * 4.0, Vec3::Y * 2.0);
    let bed = Bed {
        on: Some(Thing::Piece(id)),
        out: Vec3::Y,
    };
    let early = one;
    one.boards(bed, &view);
    assert_eq!(one.ride, Vec3::Z * 0.5);
    assert_eq!(one.velocity, Vec3::new(1.0, 4.0, -0.5));
    assert_eq!((one.pull, one.bed), (Vec3::ZERO, Some(bed)));
    one.pull = Vec3::X;
    let leans = Bed {
        out: Vec3::X,
        ..bed
    };
    one.ride = Vec3::Z * 0.75;
    let mut stands = one;
    one.boards(leans, &view);
    assert_eq!((one.pull, one.bed), (Vec3::X, Some(leans)));
    assert_eq!(one.ride, Vec3::Z * 0.5);
    assert_eq!(one.velocity, Vec3::new(1.0, 4.0, -0.25));

    stands.velocity = Vec3::ZERO;
    stands.boards(leans, &view);
    let told = (stands.velocity, stands.ride, stands.bed);
    assert_eq!(told, (Vec3::ZERO, Vec3::Z * 0.5, Some(leans)));

    let mut early = early;
    early.boards(bed, &around.view(0.5));
    assert_eq!(early.velocity, Vec3::new(1.0, 3.5, -0.5));
    let mut rests = lying(Vec3::Y, Vec3::ZERO);
    rests.velocity = Vec3::ZERO;
    rests.boards(bed, &view);
    assert_eq!(rests.velocity, Vec3::new(0.0, 1.0, -0.5));
}

#[test]
fn a_drop_that_loses_water_is_as_large_as_what_is_left() {
    let mut one = lying(Vec3::ZERO, Vec3::ZERO);
    let whole = 4.0 / 3.0 * std::f32::consts::PI * 1e-9;
    assert!((one.volume() / whole - 1.0).abs() < 1e-5);
    one.loses(whole * 0.875);
    assert!((one.radius - 0.0005).abs() < 1e-8, "{}", one.radius);
    let [left, dregs] = [one.volume(), volume(DRY)];
    assert_eq!(one.gives(left * 0.5), left * 0.5);
    assert_eq!(one.gives(left - dregs * 1.5), left - dregs * 1.5);
    assert_eq!(one.gives(left - dregs * 0.5), left);
    one.radius = DRY;
    assert_eq!(one.gives(0.0), one.volume(), "hardly any is all");
    one.loses(one.volume() * 2.0);
    assert_eq!(one.radius, 0.0);
}

#[test]
fn a_film_runs_by_the_square_of_its_depth_and_slower_if_it_is_thick() {
    let water = Liquid {
        density: 1000.0,
        viscosity: 0.001,
        ..Liquid::default()
    };
    let films = water.films(9.81, 2e-5);
    assert!((films / 1.308e-3 - 1.0).abs() < 1e-4, "{films}");
}
