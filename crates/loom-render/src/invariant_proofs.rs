use glam::{Mat4, Vec2, Vec3};

use crate::pick::{entry, ground, nearest};
use crate::stream::{cells, near};
use crate::{Bands, Bounds, Pickable, Ray, pick};

fn whole() -> f32 {
    f32::from(kani::any::<i8>())
}

fn whole_vec3() -> Vec3 {
    Vec3::new(whole(), whole(), whole())
}

fn unit_axis() -> Vec3 {
    let axis: u8 = kani::any();
    let negative: bool = kani::any();
    let along = match axis % 3 {
        0 => Vec3::X,
        1 => Vec3::Y,
        _ => Vec3::Z,
    };
    if negative { -along } else { along }
}

fn boxed(id: u64, pickable: bool, place: Mat4) -> Pickable {
    let min = Vec3::splat(whole());
    let extent = Vec3::splat(whole().abs());
    Pickable {
        id,
        place,
        bounds: Bounds {
            min,
            max: min + extent,
        },
        pickable,
    }
}

fn thing(id: u64, pickable: bool) -> Pickable {
    boxed(id, pickable, Mat4::IDENTITY)
}

#[kani::proof]
#[kani::unwind(3)]
fn entry_time_is_non_negative_and_inside_the_slab() {
    let from = Vec3::new(whole(), whole(), 1.0);
    let place = Mat4::from_translation(Vec3::new(3.0, -5.0, 7.0));
    let thing = boxed(kani::any(), kani::any(), place);
    for along in [Vec3::X, Vec3::NEG_Y] {
        let ray = Ray { from, along };
        if let Some(t) = entry(ray, &thing) {
            assert!(t.is_finite() && t >= 0.0);
            let local = ray.at(t) - place.w_axis.truncate();
            let slack = Vec3::splat(1.0e-2);
            assert!(local.cmpge(thing.bounds.min - slack).all());
            assert!(local.cmple(thing.bounds.max + slack).all());
        }
    }
}

#[kani::proof]
fn entry_refuses_a_place_with_no_inverse() {
    let ray = Ray {
        from: whole_vec3(),
        along: unit_axis(),
    };
    let mut thing = thing(kani::any(), kani::any());
    thing.place = Mat4::ZERO;
    assert!(entry(ray, &thing).is_none());
}

#[kani::proof]
#[kani::unwind(4)]
fn pick_takes_the_nearest_within_reach_and_the_lower_id_on_a_tie() {
    let met: [(f32, u64); 2] = [(kani::any(), kani::any()), (kani::any(), kani::any())];
    kani::assume(met.iter().all(|(t, _)| t.is_sign_positive() && !t.is_nan()));
    let reach: f32 = kani::any();
    let expected = match met.map(|hit| (hit.0 <= reach).then_some(hit)) {
        [Some(a), Some(b)] => Some(if b < a { b } else { a }),
        [one, other] => one.or(other),
    };
    assert_eq!(nearest(reach, met.into_iter()), expected);
}

#[kani::proof]
#[kani::unwind(3)]
fn pick_passes_through_a_thing_that_is_not_pickable() {
    let ray = Ray {
        from: whole_vec3(),
        along: Vec3::NEG_Y,
    };
    let hidden = boxed(kani::any(), false, Mat4::IDENTITY);
    assert!(pick(ray, 0.2, |_| None, &[hidden]).is_none());
}

#[kani::proof]
#[kani::unwind(22)]
fn ground_hit_lies_within_the_limit() {
    let ray = Ray {
        from: Vec3::new(0.0, whole() * 0.0625, 0.0),
        along: Vec3::NEG_Y,
    };
    for limit in [0.0, 0.2, 0.5] {
        if let Some(t) = ground(ray, limit, &|_: Vec2| Some(0.0)) {
            assert!(t > 0.0);
            assert!(t <= limit);
            assert!(ray.at(t).y <= 0.0);
        }
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn ground_refuses_an_unbounded_limit() {
    let ray = Ray {
        from: whole_vec3(),
        along: unit_axis(),
    };
    let limit: f32 = kani::any();
    kani::assume(!limit.is_finite());
    let level: f32 = kani::any();
    assert!(ground(ray, limit, &|_: Vec2| Some(level)).is_none());
}

#[kani::proof]
#[kani::unwind(3)]
fn streamer_near_is_empty_for_an_invalid_tile_or_reach() {
    let tile: f32 = kani::any();
    let reach: f32 = kani::any();
    kani::assume(!(tile.is_finite() && tile > 0.0) || !(reach.is_finite() && reach >= 0.0));
    let bands = Bands {
        tile,
        tiles: (kani::any(), kani::any()),
        bands: vec![(reach, 0_u8)],
    };
    let origin = (kani::any::<i16>(), kani::any::<i16>());
    let eye = Vec2::new(kani::any(), kani::any());
    assert!(near(origin, &bands, eye).is_empty());
    let none: Bands<u8> = Bands {
        tile,
        tiles: bands.tiles,
        bands: Vec::new(),
    };
    assert!(near(origin, &none, eye).is_empty());
}

#[kani::proof]
#[kani::unwind(3)]
fn streamer_cells_stay_on_the_grid() {
    let origin = (kani::any::<i16>(), kani::any::<i16>());
    let bands = Bands {
        tile: kani::any(),
        tiles: (kani::any(), kani::any()),
        bands: vec![(kani::any(), 0_u8)],
    };
    let eye = Vec2::new(kani::any(), kani::any());
    let Some((xs, zs)) = cells(origin, &bands, eye) else {
        return;
    };
    for (cells, first, count) in [(xs, origin.0, bands.tiles.0), (zs, origin.1, bands.tiles.1)] {
        let first = i32::from(first);
        assert!(*cells.start() >= first);
        assert!(*cells.end() < first + i32::from(count));
    }
}
