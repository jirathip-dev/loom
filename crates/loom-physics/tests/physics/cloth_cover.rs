use crate::cloth::{coarse, sheet};
use crate::cloth_sure::pinned;
use crate::{block, free, run};
use loom_physics::{Quat, Shape, Slice, Soft, Vec3, World};
use std::f32::consts::FRAC_PI_2;

const NOWHERE: f32 = f32::NEG_INFINITY;
const OFFS: [f32; 9] = [
    0.0, 0.0005, 0.0019, 0.0021, 0.004, 0.0049, 0.0051, 0.01, 0.05,
];
const PLACE: Vec3 = Vec3::new(0.2, 0.0, 0.2);

fn brim(soft: &Soft, wide: f32) -> Soft {
    let mut soft = soft.clone();
    let rim = |at: &Vec3| at.x.min(at.z) < 0.001 || at.x.max(at.z) > wide - 0.001;
    for at in soft.places().to_vec().iter().filter(|at| rim(at)) {
        soft.hold(*at);
    }
    soft
}

fn on(soft: &Soft, wide: f32, (shape, at, turn): (Shape, Vec3, Quat), speed: f32) -> f32 {
    let mut world = World::default();
    world.add_soft(soft.clone());
    let mut piece = free(shape, at).placed(at, turn);
    piece.velocity = Vec3::NEG_Y * speed;
    let piece = world.add(piece);
    let mut up = 0.0;
    for _ in 0..24 {
        run(&mut world, 1, &|_| NOWHERE);
        let now = world.piece(piece).unwrap().centre();
        if now.x.min(now.z) < 0.0 || now.x.max(now.z) > wide {
            break;
        }
        up = now.y;
    }
    up
}

fn each_way(rough: bool) -> [Soft; 2] {
    let mut soft = sheet(0.4, 0.4, coarse());
    soft.rough = rough;
    [pinned(soft.clone()), brim(&soft, 0.4)]
}

#[test]
fn the_ball_that_fell_through_beside_a_place_lies_there() {
    for rough in [false, true] {
        for speed in [0.0, 5.0] {
            let mut soft = pinned(sheet(1.0, 1.0, coarse()));
            soft.rough = rough;
            let ball = Shape::Ball { radius: 0.005 };
            let at = Vec3::new(0.4, 0.055, 0.404);
            let up = on(&soft, 1.0, (ball, at, Quat::IDENTITY), speed);
            assert!(up > 0.0, "rough {rough}, {speed} m/s: at {up}");
        }
    }
}

fn beside() -> impl Iterator<Item = (usize, Vec3)> {
    let all = OFFS
        .iter()
        .flat_map(|x| OFFS.map(|z| Vec3::new(*x, 0.0, z)));
    all.enumerate().map(|(at, off)| (at % 2, off))
}

#[test]
fn a_ball_of_any_size_is_held_by_places_sides_and_triangles_alike() {
    let ways = [false, true].map(each_way);
    for radius in [0.003, 0.005, 0.03] {
        for (held, speeds, least) in [(0, [0.0, 5.0, 20.0], 0.0), (1, [0.0, 1.0, 5.0], -0.2)] {
            for speed in speeds {
                for (rough, off) in beside() {
                    let at = PLACE + off + Vec3::Y * (0.05 + radius);
                    let ball = (Shape::Ball { radius }, at, Quat::IDENTITY);
                    let up = on(&ways[rough][held], 0.4, ball, speed);
                    let what = format!("{radius} wide by {off} at {speed} m/s, {held}, {rough}");
                    assert!(up > least, "{what}: at {up}");
                }
            }
        }
    }
}

#[test]
fn a_small_box_plate_rod_or_drum_is_held_wherever_it_falls() {
    let upright = Quat::IDENTITY;
    let things = [
        (block(Vec3::splat(0.005)), upright),
        (block(Vec3::new(0.015, 0.001, 0.015)), upright),
        (block(Vec3::new(0.03, 0.002, 0.002)), upright),
        (
            block(Vec3::new(0.03, 0.002, 0.002)),
            Quat::from_rotation_y(0.6),
        ),
        (block(Vec3::splat(0.005)), Quat::from_rotation_x(0.4)),
        (
            Shape::Drum {
                half: 0.002,
                radius: 0.01,
            },
            upright,
        ),
        (
            Shape::Capsule {
                half: 0.02,
                radius: 0.004,
            },
            upright,
        ),
        (
            Shape::Capsule {
                half: 0.02,
                radius: 0.004,
            },
            Quat::from_rotation_x(1.2),
        ),
    ];
    let ways = [false, true].map(|rough| each_way(rough)[0].clone());
    for (shape, turn) in things {
        for speed in [0.0, 5.0] {
            for (rough, off) in beside() {
                let at = PLACE + off + Vec3::Y * 0.08;
                let up = on(&ways[rough], 0.4, (shape, at, turn), speed);
                let what = format!("{shape:?} by {off} at {speed} m/s, {rough}");
                assert!(up > 0.0, "{what}: at {up}");
            }
        }
    }
}

fn thing_on(soft: &Soft, thing: Soft, speed: f32) -> f32 {
    let mut world = World::default();
    world.add_soft(soft.clone());
    let mut thing = thing;
    thing.throw(Vec3::NEG_Y * speed, Vec3::ZERO);
    let id = world.add_soft(thing);
    run(&mut world, 24, &|_| NOWHERE);
    world.soft(id).unwrap().centre().y
}

fn stick(half: Vec3, thick: f32, links: u8) -> Soft {
    let ends = [-half, half].map(|at| Slice {
        at,
        wide: thick,
        thick,
    });
    let mut stick = Soft::bendy(ends, half.any_orthogonal_vector(), 500.0, links);
    stick.firmness = 1e9;
    stick
}

#[test]
fn a_small_stuffed_or_bendy_thing_or_a_patch_is_held_wherever_it_falls() {
    let fine = loom_physics::Cloth {
        grain: 0.02,
        ..coarse()
    };
    let things = [
        Soft::stuffed([Shape::Ball { radius: 0.01 }], 0.02),
        stick(Vec3::X * 0.025, 0.006, 1),
        sheet(0.02, 0.02, fine),
    ];
    let ways = [false, true].map(|rough| each_way(rough)[0].clone());
    for (which, thing) in things.iter().enumerate() {
        for speed in [0.0, 5.0] {
            for (rough, off) in beside() {
                let thing = thing.clone();
                let thing = thing.placed(PLACE + off + Vec3::Y * 0.06, Quat::IDENTITY);
                let up = thing_on(&ways[rough], thing, speed);
                let what = format!("{which} by {off} at {speed} m/s, {rough}");
                assert!(up > 0.0, "{what}: at {up}");
            }
        }
    }
}

#[test]
fn what_lies_across_a_narrow_strip_is_held_by_its_sides_alone() {
    let rods = [
        (block(Vec3::new(0.002, 0.002, 0.06)), Quat::IDENTITY),
        (
            Shape::Capsule {
                half: 0.06,
                radius: 0.003,
            },
            Quat::from_rotation_x(FRAC_PI_2),
        ),
    ];
    for rough in [false, true] {
        let mut soft = sheet(0.4, 0.05, coarse());
        soft.rough = rough;
        let soft = pinned(soft).placed(Vec3::Z * 0.175, Quat::IDENTITY);
        for x in OFFS.into_iter().chain([0.007, 0.03, 0.091, 0.096, 0.099]) {
            let at = PLACE + Vec3::new(x, 0.03, 0.0);
            for speed in [0.0, 1.0] {
                for (shape, turn) in rods {
                    let up = on(&soft, 0.4, (shape, at, turn), speed);
                    assert!(up > 0.0, "{shape:?} by {x} at {speed} m/s: at {up}");
                }
                for links in [1, 3] {
                    let stick = stick(Vec3::Z * 0.06, 0.006, links);
                    let up = thing_on(&soft, stick.placed(at, Quat::IDENTITY), speed);
                    assert!(up > 0.0, "{links} links by {x} at {speed} m/s: at {up}");
                }
            }
        }
    }
}

fn roof(slope: f32) -> Soft {
    let half = |z: f32| {
        let ends = [0.0, 0.4].map(|x| Vec3::new(x, 0.0, 0.2));
        let far = [0.4, 0.0].map(|x| Vec3::new(x, -slope * 0.2, 0.2 + z));
        [ends[0], ends[1], far[0], far[1]]
    };
    pinned(Soft::cloth([half(0.2), half(-0.2)], coarse()))
}

fn over(slope: f32, (shape, at): (Shape, Vec3), speed: f32) -> f32 {
    let mut world = World::default();
    world.add_soft(roof(slope));
    let mut piece = free(shape, at);
    piece.velocity = Vec3::NEG_Y * speed;
    let piece = world.add(piece);
    let mut least = f32::MAX;
    for _ in 0..24 {
        run(&mut world, 1, &|_| NOWHERE);
        let off = world.piece(piece).unwrap().centre() - PLACE;
        if off.abs().max_element() > 0.19 {
            break;
        }
        least = least.min(off.y + slope * off.z.abs());
    }
    least
}

#[test]
fn a_ridge_and_a_valley_hold_a_ball_as_a_flat_one_does() {
    for (slope, speeds) in [
        (-3.0, [0.0, 1.0]),
        (-1.0, [0.0, 1.0]),
        (-0.3, [1.0, 5.0]),
        (0.3, [1.0, 5.0]),
        (1.0, [1.0, 5.0]),
        (3.0, [0.0, 5.0]),
    ] {
        for (radius, speed) in [0.003, 0.005, 0.02]
            .into_iter()
            .flat_map(|radius| speeds.map(|speed| (radius, speed)))
        {
            for x in [0.0, 0.0019, 0.0051, 0.05] {
                for z in [-0.01, -0.004, -0.001, 0.0, 0.0005, 0.0019] {
                    let at = PLACE + Vec3::new(x, 0.05 + radius, z);
                    let up = over(slope, (Shape::Ball { radius }, at), speed);
                    let what = format!("slope {slope}, {radius} wide by {x} and {z}");
                    assert!(up > 0.0, "{what} at {speed} m/s: {up}");
                }
            }
        }
    }
}

#[test]
fn what_topples_along_a_ridge_is_held_as_its_far_end_comes_down() {
    let shape = Shape::Capsule {
        half: 0.02,
        radius: 0.004,
    };
    for slope in [0.3, 1.0, 3.0] {
        for x in [0.0019, 0.0051, 0.03] {
            let up = over(slope, (shape, PLACE + Vec3::new(x, 0.074, 0.0)), 1.0);
            assert!(up > 0.0, "slope {slope} by {x}: {up}");
        }
    }
}
