use super::{Bounds, Hit, Pickable, REFINE, Ray, STEP, pick};
use crate::Eye;
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::cell::Cell;

const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);
const MIDDLE: Vec2 = Vec2::new(960.0, 540.0);
const REACH: f32 = 200.0;
const UNIT: Bounds = Bounds {
    min: Vec3::splat(-0.5),
    max: Vec3::splat(0.5),
};

fn eye(from: Vec3, to: Vec3) -> Eye {
    Eye {
        view: look_at_mat4(from, to, Vec3::Y),
        proj: directx::perspective(1.0, 16.0 / 9.0, 0.1, 500.0),
    }
}

fn ray(from: Vec3, to: Vec3, point: Vec2) -> Ray {
    Ray::from_screen(&eye(from, to), point, SCREEN).unwrap()
}

fn cube(id: u64, at: Vec3) -> Pickable {
    Pickable {
        id,
        place: Mat4::from_translation(at),
        bounds: UNIT,
        pickable: true,
    }
}

fn map(size: f32) -> impl Fn(Vec2) -> Option<f32> {
    move |at: Vec2| (at.cmpge(Vec2::ZERO).all() && at.cmple(Vec2::splat(size)).all()).then_some(0.0)
}

fn no_ground(_: Vec2) -> Option<f32> {
    None
}

fn instance(hit: Option<Hit>) -> (u64, Vec3) {
    match hit {
        Some(Hit::Instance { id, at }) => (id, at),
        other => unreachable!("expected an instance, got {other:?}"),
    }
}

fn ground(hit: Option<Hit>) -> Vec3 {
    match hit {
        Some(Hit::Ground(at)) => at,
        other => unreachable!("expected the ground, got {other:?}"),
    }
}

fn near(got: Vec3, want: Vec3) {
    assert!(got.distance(want) < 1e-2, "hit {got}, expected {want}");
}

#[test]
fn the_middle_of_the_screen_looks_where_the_eye_looks() {
    let ray = ray(Vec3::new(0.0, 2.0, 10.0), Vec3::new(0.0, 2.0, 0.0), MIDDLE);
    near(ray.along, Vec3::NEG_Z);
    assert!(
        (ray.from.z - 9.9).abs() < 1e-3,
        "starts on the near plane: {ray:?}"
    );
}

#[test]
fn the_screen_top_left_looks_up_and_left() {
    let ray = ray(
        Vec3::new(0.0, 2.0, 10.0),
        Vec3::new(0.0, 2.0, 0.0),
        Vec2::ZERO,
    );
    assert!(ray.along.x < 0.0 && ray.along.y > 0.0 && ray.along.z < 0.0);
}

#[test]
fn flat_ground_is_hit_where_the_eye_looks() {
    let ray = ray(
        Vec3::new(50.0, 10.0, 60.0),
        Vec3::new(50.0, 0.0, 40.0),
        MIDDLE,
    );
    near(
        ground(pick(ray, REACH, map(100.0), &[])),
        Vec3::new(50.0, 0.0, 40.0),
    );
}

#[test]
fn a_slope_is_hit_on_its_surface() {
    let slope = |at: Vec2| Some(at.x * 0.5);
    let ray = ray(
        Vec3::new(0.0, 20.0, 0.0),
        Vec3::new(10.0, 5.0, -10.0),
        MIDDLE,
    );
    near(
        ground(pick(ray, REACH, slope, &[])),
        Vec3::new(10.0, 5.0, -10.0),
    );
}

#[test]
fn a_hit_on_rolling_ground_lies_on_it() {
    let rolling = |at: Vec2| Some((at.x * 0.3).sin() * 2.0 + (at.y * 0.2).cos());
    let ray = ray(
        Vec3::new(100.0, 30.0, 150.0),
        Vec3::new(90.0, 0.0, 100.0),
        MIDDLE,
    );
    let at = ground(pick(ray, REACH, rolling, &[]));
    let want = rolling(Vec2::new(at.x, at.z)).unwrap();
    assert!(
        (at.y - want).abs() < 1e-2,
        "{at} is off the ground at {want}"
    );
}

#[test]
fn the_sky_and_ground_past_the_reach_are_no_hit() {
    let flat = |_: Vec2| Some(0.0);
    let up = ray(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 10.0, -1.0), MIDDLE);
    assert_eq!(pick(up, REACH, flat, &[cube(1, Vec3::ZERO)]), None);
    let far = ray(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 0.0, -50.0), MIDDLE);
    assert_eq!(pick(far, 20.0, flat, &[]), None);
    near(
        ground(pick(far, 60.0, flat, &[])),
        Vec3::new(0.0, 0.0, -50.0),
    );
}

#[test]
fn ground_off_the_map_is_no_hit() {
    let ray = ray(
        Vec3::new(50.0, 10.0, 60.0),
        Vec3::new(50.0, 0.0, 40.0),
        MIDDLE,
    );
    assert_eq!(pick(ray, REACH, map(10.0), &[]), None);
}

#[test]
fn an_instance_is_hit_on_its_near_face() {
    let ray = ray(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, MIDDLE);
    let (id, at) = instance(pick(ray, REACH, no_ground, &[cube(7, Vec3::ZERO)]));
    assert_eq!(id, 7);
    near(at, Vec3::new(0.0, 0.0, 0.5));
}

#[test]
fn a_turned_and_scaled_instance_is_hit_on_its_placed_box() {
    let place = Mat4::from_scale_rotation_translation(
        Vec3::new(4.0, 1.0, 1.0),
        Quat::from_rotation_y(core::f32::consts::FRAC_PI_2),
        Vec3::new(0.0, 0.0, -3.0),
    );
    let thing = Pickable {
        place,
        ..cube(3, Vec3::ZERO)
    };
    let ray = ray(Vec3::new(0.0, 0.0, 10.0), Vec3::new(0.0, 0.0, -3.0), MIDDLE);
    let (id, at) = instance(pick(ray, REACH, no_ground, &[thing]));
    assert_eq!(id, 3);
    near(at, Vec3::new(0.0, 0.0, -1.0));
}

#[test]
fn the_nearest_instance_wins_whatever_its_order() {
    let ray = ray(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, MIDDLE);
    let back = cube(1, Vec3::new(0.0, 0.0, -4.0));
    let front = cube(2, Vec3::ZERO);
    for list in [[back, front], [front, back]] {
        assert_eq!(instance(pick(ray, REACH, no_ground, &list)).0, 2);
    }
}

#[test]
fn an_unpickable_instance_lets_the_ray_through() {
    let ray = ray(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, MIDDLE);
    let front = Pickable {
        pickable: false,
        ..cube(1, Vec3::ZERO)
    };
    let behind = cube(2, Vec3::new(0.0, 0.0, -4.0));
    let (id, at) = instance(pick(ray, REACH, no_ground, &[front, behind]));
    assert_eq!(id, 2);
    near(at, Vec3::new(0.0, 0.0, -3.5));
    assert_eq!(pick(ray, REACH, no_ground, &[front]), None);
}

#[test]
fn a_hill_hides_an_instance_and_an_instance_hides_the_ground() {
    let ray = ray(Vec3::new(0.0, 2.0, 10.0), Vec3::new(0.0, 0.5, 0.0), MIDDLE);
    let behind_hill = cube(1, Vec3::new(0.0, 0.5, 0.0));
    let hill = |at: Vec2| Some(if at.y > 1.0 && at.y < 3.0 { 5.0 } else { 0.0 });
    assert!(ground(pick(ray, REACH, hill, &[behind_hill])).z > 1.0);
    let flat = |_: Vec2| Some(0.0);
    assert_eq!(instance(pick(ray, REACH, flat, &[behind_hill])).0, 1);
}

#[test]
fn four_hundred_instances_keep_each_pick_to_a_bounded_ground_march() {
    let things: Vec<Pickable> = (0..20u16)
        .flat_map(|x| (0..20u16).map(move |z| (x, z)))
        .map(|(x, z)| {
            let at = Vec3::new(f32::from(x) * 2.5, 0.5, f32::from(z) * 2.5);
            cube(u64::from(x) * 20 + u64::from(z), at)
        })
        .collect();
    let samples = Cell::new(0u32);
    let counted = |at: Vec2| {
        samples.set(samples.get() + 1);
        map(50.0)(at)
    };
    let eye = eye(Vec3::new(25.0, 20.0, 65.0), Vec3::new(25.0, 0.0, 25.0));
    let most = (REACH / STEP).ceil() + 1.0 + f32::from(u16::try_from(REFINE).unwrap());
    let (mut ground_hits, mut instance_hits, mut busiest) = (0, 0, 0);
    for i in 0..1000u16 {
        let point = Vec2::new(f32::from(i % 40) * 48.0, f32::from(i / 40) * 43.0);
        let ray = Ray::from_screen(&eye, point, SCREEN).unwrap();
        samples.set(0);
        match pick(ray, REACH, counted, &things) {
            Some(Hit::Ground(_)) => ground_hits += 1,
            Some(Hit::Instance { at, .. }) => {
                instance_hits += 1;
                let marched = ray.from.distance(at) / STEP + 2.0;
                assert!(f32::from(u16::try_from(samples.get()).unwrap()) <= marched);
            }
            None => {}
        }
        busiest = busiest.max(samples.get());
    }
    assert!(
        ground_hits > 100 && instance_hits > 100,
        "{ground_hits} and {instance_hits}"
    );
    assert!(
        f32::from(u16::try_from(busiest).unwrap()) <= most,
        "{busiest} samples a pick"
    );
}
