use crate::cloth_sure::{pierced, pinned};
use crate::run;
use loom_physics::{Cloth, Quat, Soft, SoftId, Vec3, World};
use std::f32::consts::FRAC_PI_2;

const NOWHERE: f32 = f32::NEG_INFINITY;

fn grained(grain: f32) -> Cloth {
    Cloth {
        grain,
        ..Cloth::default()
    }
}

fn strip(wide: f32, grain: f32) -> Soft {
    let corners = [(-0.25, -0.5), (0.25, -0.5), (0.25, 0.5), (-0.25, 0.5)];
    Soft::cloth(
        [corners.map(|(x, z)| Vec3::new(x, 0.0, z * wide))],
        grained(grain),
    )
}

fn tip() -> Soft {
    let corners = [(-0.25, -0.05), (0.25, 0.0), (-0.25, 0.05)];
    Soft::cloth([corners.map(|(x, z)| Vec3::new(x, 0.0, z))], grained(0.1))
}

fn crosses(one: &Soft, other: &Soft) -> bool {
    let goes_through = |one: &Soft, other: &Soft| {
        let mut sides = one.faces().iter().flat_map(|[a, b, c]| {
            let at = |node: u32| one.places()[usize::try_from(node).unwrap()];
            [[at(*a), at(*b)], [at(*b), at(*c)], [at(*c), at(*a)]]
        });
        sides.any(|side| pierced(other, side))
    };
    goes_through(one, other) || goes_through(other, one)
}

fn add(world: &mut World, [upper, lower]: [Soft; 2], upper_first: bool) -> [SoftId; 2] {
    if upper_first {
        let upper = world.add_soft(upper);
        [upper, world.add_soft(lower)]
    } else {
        let lower = world.add_soft(lower);
        [world.add_soft(upper), lower]
    }
}

struct Way {
    speed: f32,
    turn: f32,
    lean: f32,
    at: Vec3,
}

fn stays_apart(what: &str, [upper, lower]: [&Soft; 2], way: &Way) {
    for upper_first in [false, true] {
        let mut world = World::default();
        let turn = Quat::from_rotation_y(way.turn) * Quat::from_rotation_z(way.lean);
        let up = Vec3::new(0.013, 0.55 + 0.25 * way.lean.sin(), 0.007);
        let mut upper = upper.clone().placed(way.at + up, turn);
        upper.throw(Vec3::NEG_Y * way.speed, Vec3::ZERO);
        let lower = lower.clone().placed(way.at + Vec3::Y * 0.5, Quat::IDENTITY);
        let ids = add(&mut world, [upper, lower], upper_first);
        let mut told = false;
        for tick in 0..40 {
            run(&mut world, 1, &|_| NOWHERE);
            told |= !world.presses().is_empty();
            let [upper, lower] = ids.map(|id| world.soft(id).unwrap());
            assert!(
                !crosses(upper, lower),
                "{what}, upper first {upper_first}, {} m/s, turned {}, leaning {}: through at {tick}",
                way.speed,
                way.turn,
                way.lean
            );
        }
        assert!(told, "{what}, upper first {upper_first}: nothing is told");
    }
}

#[test]
fn a_strip_that_falls_across_another_lies_on_it_whichever_was_added_first() {
    for wide in [0.02, 0.04, 0.08] {
        for upper_first in [false, true] {
            let mut world = World::default();
            let upper = strip(wide, 0.1).placed(Vec3::Y * 0.55, Quat::from_rotation_y(FRAC_PI_2));
            let lower = pinned(strip(wide, 0.1)).placed(Vec3::Y * 0.5, Quat::IDENTITY);
            let [upper, lower] = add(&mut world, [upper, lower], upper_first);
            let mut borne = 0.0;
            for _ in 0..60 {
                run(&mut world, 1, &|_| NOWHERE);
                let press = world.presses().iter().find(|press| {
                    let both = [Some(press.soft.into()), press.other];
                    both.contains(&Some(upper.into())) && both.contains(&Some(lower.into()))
                });
                borne += press.map_or(0.0, |press| press.force);
            }
            let top = world.soft(upper).unwrap().places().iter().map(|at| at.y);
            let top = top.fold(f32::MIN, f32::max);
            assert!(
                top > 0.5 && top < 0.54 && borne > 0.0,
                "{wide} wide, upper first {upper_first}: at {top}, borne by {borne}"
            );
        }
    }
}

#[test]
fn strips_and_tips_that_cross_at_any_slant_and_speed_do_not_go_through_each_other() {
    let forms = [
        ("a ribbon", strip(0.02, 0.1)),
        ("a strip", strip(0.08, 0.1)),
        ("a fine strip", strip(0.08, 0.04)),
        ("a tip", tip()),
    ];
    for (name, lower) in &forms {
        let lower = pinned(lower.clone());
        for (other, upper) in &forms {
            for speed in [0.0, 5.0] {
                for turn in [FRAC_PI_2, 0.8, 0.3] {
                    let (lean, at) = (0.0, Vec3::ZERO);
                    let way = Way {
                        speed,
                        turn,
                        lean,
                        at,
                    };
                    stays_apart(&format!("{other} on {name}"), [upper, &lower], &way);
                }
            }
        }
    }
}

#[test]
fn nor_do_they_when_one_leans_or_is_far_out_or_very_fast() {
    let [ribbon, wide] = [0.02, 0.08].map(|wide| strip(wide, 0.1));
    let far = Vec3::new(500.0, 0.0, -300.0);
    for (speed, turn, lean, at) in [
        (0.0, 0.9, 0.4, Vec3::ZERO),
        (3.0, 0.9, 0.4, far),
        (3.0, FRAC_PI_2, 0.0, far),
        (20.0, FRAC_PI_2, 0.0, Vec3::ZERO),
        (20.0, 0.8, 0.0, Vec3::ZERO),
    ] {
        for (upper, lower) in [(&ribbon, &wide), (&wide, &ribbon), (&wide, &wide)] {
            let way = Way {
                speed,
                turn,
                lean,
                at,
            };
            stays_apart("a strip", [upper, &pinned(lower.clone())], &way);
        }
    }
}

#[test]
fn two_free_strips_that_fly_at_each_other_do_not_change_places() {
    for wide in [0.02, 0.08] {
        for speed in [1.0, 5.0] {
            for upper_first in [false, true] {
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                let own = |up: f32, turn: f32| {
                    let at = Vec3::new(0.0, up, 0.0);
                    let mut soft = strip(wide, 0.1).placed(at, Quat::from_rotation_y(turn));
                    soft.throw(Vec3::NEG_Y * (up.signum() * speed), Vec3::ZERO);
                    soft
                };
                let pair = [own(0.05, 0.0), own(-0.05, FRAC_PI_2)];
                let [upper, lower] = add(&mut world, pair, upper_first);
                for tick in 0..30 {
                    run(&mut world, 1, &|_| NOWHERE);
                    let [upper, lower] = [upper, lower].map(|id| world.soft(id).unwrap());
                    assert!(
                        !crosses(upper, lower),
                        "{wide} wide at {speed} m/s: through at {tick}"
                    );
                }
                let rest = strip(wide, 0.1);
                let [upper, lower] = [upper, lower].map(|id| {
                    let each = world.soft(id).unwrap().places().iter().zip(rest.places());
                    let middle = each.filter(|(_, rest)| rest.x.abs() < 0.06);
                    middle.map(|(now, _)| now.y).sum::<f32>() / 4.0
                });
                assert!(
                    upper > lower,
                    "{wide} wide at {speed} m/s: {upper}, {lower}"
                );
            }
        }
    }
}

#[test]
fn a_strip_that_a_pose_takes_up_under_another_lifts_it() {
    for (gives, upper_first) in [(0.0, false), (0.0, true), (0.01, false), (0.01, true)] {
        let mut world = World::default();
        let upper = strip(0.04, 0.1).placed(Vec3::Y * 0.02, Quat::from_rotation_y(FRAC_PI_2));
        let pair = [upper, strip(0.04, 0.1)];
        let [upper, lower] = add(&mut world, pair, upper_first);
        let mut up = 0.0;
        for tick in 0..30 {
            world.lead(lower, &|own| own + Vec3::Y * up, gives);
            run(&mut world, 1, &|_| NOWHERE);
            up += 0.02;
            let [upper, lower] = [upper, lower].map(|id| world.soft(id).unwrap());
            assert!(!crosses(upper, lower), "giving {gives}: through at {tick}");
        }
        let top = world.soft(upper).unwrap().places().iter().map(|at| at.y);
        let top = top.fold(f32::MIN, f32::max);
        assert!(top > up - 0.04, "giving {gives}: left at {top} for {up}");
    }
}
