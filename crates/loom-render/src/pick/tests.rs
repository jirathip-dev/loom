use std::cell::RefCell;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{DMat4, DVec3, Mat4, Quat, Vec2, Vec3};

use crate::Eye;
use crate::cases::Cases;

use super::{Bounds, Hit, Pickable, Ray, entry, ground, pick};

const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);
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

fn place(cases: &mut Cases, reach: f32) -> Vec3 {
    let mut any = || (f32::from(cases.below(2_001)) / 1_000.0 - 1.0) * reach;
    Vec3::new(any(), any(), any())
}

fn any_ray(cases: &mut Cases) -> Ray {
    let along = place(cases, 1.0).normalize_or(Vec3::X);
    let from = place(cases, 6.0);
    Ray { from, along }
}

#[test]
fn a_screens_ray_meets_every_depth_of_its_pixel() {
    let mut cases = Cases::new(198);
    for _ in 0..300 {
        let eye = eye(
            place(&mut cases, 9.0),
            place(&mut cases, 9.0) + Vec3::Z * 20.0,
        );
        let point = Vec2::new(cases.below(1_921).into(), cases.below(1_081).into());
        let ray = Ray::from_screen(&eye, point, SCREEN).unwrap();
        for metres in [0.0, 1.0, 40.0] {
            let seen = (eye.proj * eye.view).project_point3(ray.at(metres));
            let on = Vec2::new((seen.x + 1.0) * 960.0, (1.0 - seen.y) * 540.0);
            assert!(on.distance(point) < 0.1, "{on} at {metres} m, not {point}");
        }
        assert!((ray.along.length() - 1.0).abs() < 1e-5);
    }
    let blind = crate::Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::ZERO,
    };
    assert_eq!(Ray::from_screen(&blind, Vec2::ZERO, SCREEN), None);
    let edge = crate::Eye {
        view: Mat4::from_translation(Vec3::X * f32::INFINITY),
        ..blind
    };
    assert_eq!(Ray::from_screen(&edge, Vec2::ZERO, SCREEN), None);
}

enum Met {
    At(f64),
    Never,
    Unsure,
}

fn inside(ray: Ray, thing: &Pickable) -> Met {
    let back = DMat4::from_cols_array(&thing.place.to_cols_array().map(f64::from)).inverse();
    let from = back.transform_point3(ray.from.as_dvec3());
    let along = back.transform_vector3(ray.along.as_dvec3());
    let (low, high) = (thing.bounds.min.as_dvec3(), thing.bounds.max.as_dvec3());
    let holds = |at: DVec3, slack: f64| at.cmpge(low - slack).all() && at.cmple(high + slack).all();
    let mut met = Vec::new();
    for axis in 0..3 {
        for side in [low, high] {
            let t = (side[axis] - from[axis]) / along[axis];
            met.push(t);
        }
    }
    met.push(0.0);
    met.sort_by(f64::total_cmp);
    let near = met.iter().filter(|t| t.is_finite() && **t >= 0.0);
    let touching = |slack: f64| {
        near.clone()
            .copied()
            .find(|t| holds(from + along * *t, slack))
    };
    let (tight, loose) = (touching(-1e-4), touching(1e-4));
    match (touching(1e-9), loose) {
        (None, None) => Met::Never,
        (None, Some(_)) => Met::Unsure,
        (Some(t), _) if tight.is_none() && !crosses(&met, t, from, along, &holds) => Met::Unsure,
        (Some(t), _) => Met::At(t),
    }
}

fn crosses(
    met: &[f64],
    t: f64,
    from: DVec3,
    along: DVec3,
    holds: &impl Fn(DVec3, f64) -> bool,
) -> bool {
    let after = met.iter().filter(|next| next.is_finite() && **next > t);
    after.min_by(|a, b| a.total_cmp(b)).is_some_and(|next| {
        let middle = f64::midpoint(t, *next);
        holds(from + along * middle, -1e-4)
    })
}

#[test]
fn a_box_is_met_where_the_ray_first_passes_a_face_into_it() {
    let mut cases = Cases::new(199);
    let (mut hits, mut misses, mut within) = (0, 0, 0);
    for case in 0..6_000 {
        let turn = Quat::from_axis_angle(any_ray(&mut cases).along, 0.7);
        let turn = cases.pick(&[turn, Quat::IDENTITY]);
        let scale = cases.pick(&[Vec3::ONE, Vec3::new(3.0, 0.5, 2.0)]);
        let low = place(&mut cases, 1.0);
        let bounds = Bounds {
            min: low,
            max: low + place(&mut cases, 1.5).abs() + 0.25,
        };
        let thing = Pickable {
            id: 1,
            place: Mat4::from_scale_rotation_translation(scale, turn, place(&mut cases, 3.0)),
            bounds,
            pickable: true,
        };
        let from = if cases.below(8) == 0 {
            thing.place.transform_point3(low + 0.1)
        } else {
            place(&mut cases, 6.0)
        };
        let to = thing.place.transform_point3(low + place(&mut cases, 2.0));
        let ray = Ray {
            from,
            along: (to - from).normalize_or(Vec3::X),
        };
        let got = entry(ray, &thing).map(f64::from);
        match inside(ray, &thing) {
            Met::At(want) => {
                let near = got.is_some_and(|got| (got - want).abs() < 1e-3);
                assert!(near, "case {case}: {got:?}, not {want}");
                hits += 1;
                within += i32::from(want <= 0.0);
            }
            Met::Never => {
                assert_eq!(got, None, "case {case}");
                misses += 1;
            }
            Met::Unsure => {}
        }
    }
    assert!(
        hits > 300 && misses > 300 && within > 30,
        "{hits} {misses} {within}"
    );
}

#[test]
fn the_ground_is_asked_every_quarter_metre_then_by_halves() {
    let mut cases = Cases::new(201);
    let (mut met, mut missed) = (0, 0);
    for case in 0..800 {
        let mut ray = any_ray(&mut cases);
        ray.along = (ray.along - Vec3::Y).normalize_or(Vec3::NEG_Y);
        let limit = f32::from(cases.below(61)) / 4.0 + cases.pick(&[0.0, 0.1]);
        let level = f32::from(cases.below(9)) - 6.0;
        let hole = f32::from(cases.below(12)) - 6.0;
        let height = |at: Vec2| (at.x > hole).then_some(level + at.y * 0.25);
        let asked = RefCell::new(Vec::new());
        let watched = |at: Vec2| {
            asked.borrow_mut().push(at);
            height(at)
        };
        let got = ground(ray, limit, &watched);
        let gap = |t: f32| {
            let at = ray.at(t);
            height(Vec2::new(at.x, at.z)).map(|ground| at.y - ground)
        };
        let quarters = (0_u16..).map(|n| (f32::from(n) / 4.0).min(limit));
        let mut steps: Vec<f32> = Vec::new();
        for t in quarters {
            steps.push(t);
            if t >= limit || gap(t).is_some_and(|gap| gap <= 0.0) {
                break;
            }
        }
        let last = *steps.last().unwrap();
        let under = gap(last).is_some_and(|gap| gap <= 0.0);
        let over = steps.iter().rev().nth(1).filter(|t| gap(**t).is_some());
        let name = format!("case {case}: {got:?}");
        let asked = asked.into_inner();
        let marched = asked.iter().zip(&steps).all(|(at, t)| {
            let want = ray.at(*t);
            *at == Vec2::new(want.x, want.z)
        });
        assert!(marched, "{name}");
        if let Some(over) = over.filter(|_| under) {
            let t = got.unwrap();
            assert_eq!(asked.len(), steps.len() + 20, "{name}");
            assert!(*over < t && t <= last, "{name}");
            assert!(
                gap(t).is_none_or(|gap| gap <= 0.0),
                "{name} is above the ground"
            );
            let before = t - 2e-6 * t.max(1.0);
            assert!(
                gap(before).is_none_or(|gap| gap > -1e-5),
                "{name} is not the first"
            );
            met += 1;
        } else {
            assert_eq!((got, asked.len()), (None, steps.len()), "{name}");
            missed += 1;
        }
    }
    assert!(met > 100 && missed > 100, "{met} and {missed}");
}

#[test]
fn an_endless_reach_meets_no_ground_and_a_huge_one_ends() {
    let ray = Ray {
        from: Vec3::Y,
        along: Vec3::X,
    };
    let flat = |_: Vec2| Some(0.0);
    for limit in [f32::INFINITY, f32::NAN] {
        assert_eq!(ground(ray, limit, &flat), None);
    }
    assert_eq!(ground(ray, -1.0, &flat), None);
    let down = Ray {
        from: Vec3::Y * 0.125,
        along: Vec3::NEG_Y,
    };
    assert_eq!(ground(down, 9.0, &flat), Some(0.125), "a gap of 0 is met");
}

#[test]
fn a_thing_on_the_ground_loses_to_it_only_when_it_is_farther() {
    let ray = Ray {
        from: Vec3::Y * 4.0,
        along: Vec3::NEG_Y,
    };
    let thing = |y| Pickable {
        id: 7,
        place: Mat4::from_translation(Vec3::Y * y),
        bounds: UNIT,
        pickable: true,
    };
    let flat = |_: Vec2| Some(0.0);
    let hit = |y, reach| pick(ray, reach, flat, &[thing(y)]);
    let at = Vec3::Y;
    assert_eq!(hit(0.5, 9.0), Some(Hit::Instance { id: 7, at }));
    assert_eq!(hit(0.5, 3.0), Some(Hit::Instance { id: 7, at }));
    assert_eq!(hit(0.5, 2.9), None);
    assert_eq!(hit(-0.6, 9.0), Some(Hit::Ground(Vec3::ZERO)));
}

#[test]
fn a_thing_that_is_not_pickable_lets_the_ray_through() {
    let ray = Ray {
        from: Vec3::Z * 9.0,
        along: Vec3::NEG_Z,
    };
    let thing = |id: u64, z, pickable| Pickable {
        id,
        place: Mat4::from_translation(Vec3::Z * z),
        bounds: UNIT,
        pickable,
    };
    let hit = |things: &[Pickable]| pick(ray, 20.0, |_| None, things);
    let at = Vec3::Z * -3.5;
    let behind = thing(2, -4.0, true);
    assert_eq!(
        hit(&[thing(1, 0.0, false), behind]),
        Some(Hit::Instance { id: 2, at })
    );
    assert_eq!(hit(&[thing(1, 0.0, false)]), None);
}
