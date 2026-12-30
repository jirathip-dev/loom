use crate::drops::{DROP, NONE, dropped, hover, only, pass, still, way};
use crate::drops_soft::{leaf, sheet, stuffed};
use crate::{TICK, block, capsule, cube, dense, drum, fixed, flat, free, orb};
use loom_physics::{
    Bead, Drops, Kind, Part, Piece, PieceId, Quat, Shape, Soft, Thing, Vec2, Vec3, World,
};

type Ground = fn(Vec2) -> f32;

fn moved(world: &mut World, shape: Shape, at: Vec3) -> PieceId {
    world.add(Piece::new(Kind::Moved, [shape]).placed(at, Quat::IDENTITY))
}

fn go(world: &mut World, drops: &mut Drops, ground: Ground) {
    world.step(TICK, &ground);
    drops.step(TICK, world, &ground);
}

#[test]
fn a_drop_added_after_a_time_without_any_meets_what_stopped_just_then() {
    for other in [false, true] {
        for rough in [false, true] {
            for idle in [1, 3] {
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                let half = Vec3::new(0.2, 0.01, 0.2);
                let from = Vec3::Y * (0.01 + 7.0 * TICK);
                let board = world.add(free(block(half), from));
                let mut drops = still();
                drops.rough = rough;
                if other {
                    drops.add(Vec3::new(5.0, 9.0, 0.0), DROP, Vec3::ZERO);
                }
                for _ in 0..idle {
                    go(&mut world, &mut drops, flat);
                }
                let name = drops.add(Vec3::Y * 0.06, DROP, Vec3::ZERO).unwrap();
                world.piece_mut(board).unwrap().velocity = Vec3::NEG_Y * 7.0;
                go(&mut world, &mut drops, flat);
                let what = format!("{other} {rough} {idle}");
                let stopped = world.piece(board).unwrap();
                assert!(stopped.velocity.y > -3.0, "{what} {stopped:?}");
                let landing = drops.landings().first().expect(&what);
                assert_eq!(landing.drop, name, "{what}");
                assert_eq!(landing.on, Some(Thing::Piece(board)), "{what}");
                assert!(landing.normal.y < -0.99, "{what} {landing:?}");
            }
        }
    }
}

fn wet_plate(tilted: bool) -> (World, Drops) {
    let mut world = World::default();
    let turn = Quat::from_rotation_x(if tilted { 0.1 } else { 0.0 });
    let plate = Piece::new(Kind::Fixed, [block(Vec3::new(0.3, 0.01, 0.1))]);
    world.add(plate.placed(Vec3::Y * -0.01, turn));
    let mut drops = still();
    for z in [-0.03, 0.0, 0.04] {
        drops.add(turn * Vec3::new(0.0, 0.0015, z), 0.001, Vec3::ZERO);
    }
    hover(&mut drops, &world, 5);
    assert!(drops.beads().all(|bead| bead.normal.is_some()));
    (world, drops)
}

#[test]
fn a_blade_that_wipes_a_wet_plate_takes_its_drops_along() {
    for far in [0.0005, 0.002, 0.02, 0.1] {
        for rough in [false, true] {
            for spin in [0.0, 0.3] {
                let (mut world, mut drops) = wet_plate(false);
                drops.rough = rough;
                let shape = block(Vec3::new(0.005, 0.03, 0.08));
                let blade = moved(&mut world, shape, Vec3::new(-0.0155, 0.03, 0.0));
                go(&mut world, &mut drops, NONE);
                let mut at = -0.0155;
                let mut turned = 0.0;
                while at < 0.03 {
                    at += far;
                    turned += spin * TICK;
                    let turn = Quat::from_rotation_y(turned);
                    world.carry(blade, Vec3::new(at, 0.03, 0.0), turn, TICK);
                    go(&mut world, &mut drops, NONE);
                    let what = format!("{far} {rough} {spin} {at}");
                    let back = world.piece(blade).unwrap().matrix().inverse();
                    assert_eq!(drops.beads().count(), 3, "{what}");
                    for bead in drops.beads() {
                        let own = back.transform_point3(bead.at);
                        assert!(own.x > 0.0049, "{what} {own} {bead:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn soft_things_wipe_drops_along_too() {
    let blade = leaf(0.06, 0.16, 0.002, 1);
    let pad = stuffed(block(Vec3::new(0.01, 0.03, 0.08)), 0.02);
    let upright = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let flap = sheet(0.08);
    for (i, (soft, half, low)) in [(blade, 0.0008, 0.0), (pad, 0.01, 0.03), (flap, 0.0, 0.08)]
        .into_iter()
        .enumerate()
    {
        for rough in [false, true] {
            let (mut world, mut drops) = wet_plate(false);
            drops.rough = rough;
            let stands = if i == 1 { Quat::IDENTITY } else { upright };
            let id = world.add_soft(soft.clone());
            let mut at = -0.015;
            while at < 0.03 {
                let to = Vec3::new(at, low, 0.0);
                world.lead(id, &|own| to + stands * own, 0.0);
                go(&mut world, &mut drops, NONE);
                for bead in drops.beads() {
                    let what = format!("{i} {rough} {at} {bead:?}");
                    assert!(bead.at.x > at + half - 1e-4 || at < -0.01, "{what}");
                }
                at += 0.02;
            }
        }
    }
}

#[test]
fn a_drop_that_is_carried_against_a_wall_or_the_ground_stays_before_it() {
    let wall = fixed(
        block(Vec3::new(0.005, 0.05, 0.05)),
        Vec3::new(0.1, 1.0493, 0.0),
    );
    for rough in [false, true] {
        for soft in [false, true] {
            let mut world = World::default();
            if soft {
                let sheet = sheet(0.05).placed(
                    Vec3::new(0.1, 1.0493, 0.0),
                    Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                );
                world.gravity = Vec3::ZERO;
                world.add_soft(sheet);
            } else {
                world.add(wall.clone());
            }
            let plate = moved(
                &mut world,
                block(Vec3::new(0.3, 0.01, 0.05)),
                Vec3::Y * 0.989,
            );
            let mut drops = dropped(Vec3::new(0.05, 1.001, 0.0), 0.001, Vec3::ZERO);
            drops.rough = rough;
            for _ in 0..5 {
                go(&mut world, &mut drops, NONE);
            }
            for tick in 1..=6_u8 {
                let at = Vec3::new(f32::from(tick) * 0.02, 0.989, 0.0);
                world.carry(plate, at, Quat::IDENTITY, TICK);
                go(&mut world, &mut drops, NONE);
                let bead = only(&drops);
                let most = if soft { 0.1 } else { 0.0951 };
                assert!(bead.at.x < most, "{rough} {soft} {tick} {bead:?}");
            }
        }
    }
    let mut world = World::default();
    let plate = moved(&mut world, block(Vec3::new(0.1, 0.01, 0.1)), Vec3::Y * 0.05);
    let mut drops = dropped(Vec3::Y * 0.062, 0.001, Vec3::ZERO);
    for _ in 0..5 {
        go(&mut world, &mut drops, flat);
    }
    for tick in 1..=30_u8 {
        let at = Vec3::Y * (0.05 - f32::from(tick) * 0.2 * TICK);
        world.carry(plate, at, Quat::IDENTITY, TICK);
        go(&mut world, &mut drops, flat);
        assert!(only(&drops).at.y >= -1e-6, "{tick} {:?}", only(&drops));
    }
    let bead = only(&drops);
    assert_eq!((bead.on, bead.at.y), (None, 0.0), "{bead:?}");
}

#[test]
fn drops_that_what_they_lie_on_brings_together_are_one() {
    for rough in [false, true] {
        for (speed, both) in [(0.002, false), (0.02, false), (0.02, true), (0.3, false)] {
            let mut world = World::default();
            let half = Vec3::new(0.02, 0.01, 0.05);
            let ends = [-0.0235, 0.0235];
            let plates = ends.map(|x| moved(&mut world, block(half), Vec3::X * x));
            let mut drops = still();
            drops.rough = rough;
            for x in [-0.0039, 0.0039] {
                drops.add(Vec3::new(x, 0.0112, 0.0), 0.001, Vec3::ZERO);
            }
            for _ in 0..30 {
                go(&mut world, &mut drops, NONE);
            }
            assert_eq!(drops.beads().count(), 2);
            let mut gap: f32 = 0.007;
            while gap > 0.0 {
                gap = (gap - speed * TICK).max(0.0);
                for (i, plate) in plates.iter().enumerate() {
                    let other = i == 1;
                    let gone = if both {
                        (0.007 - gap) * 0.5
                    } else if other {
                        0.007 - gap
                    } else {
                        0.0
                    };
                    let x = if other {
                        ends[1] - gone
                    } else {
                        ends[0] + gone
                    };
                    world.carry(*plate, Vec3::X * x, Quat::IDENTITY, TICK);
                }
                go(&mut world, &mut drops, NONE);
            }
            for _ in 0..3 {
                go(&mut world, &mut drops, NONE);
            }
            let all: Vec<Bead> = drops.beads().collect();
            assert_eq!(all.len(), 1, "{rough} {speed} {both} {all:?}");
        }
    }
}

#[test]
fn a_drop_beside_the_still_edge_of_a_cloth_that_turns_lands_only_if_it_is_touched() {
    let corners = [(0.0, -0.1), (0.2, 0.0), (0.0, 0.1)];
    let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    let of = loom_physics::Cloth {
        grain: 0.3,
        ..loom_physics::Cloth::default()
    };
    for rough in [false, true] {
        for (high, touches) in [(0.06e-3, false), (0.01e-3, false), (-0.05e-3, true)] {
            for x in [0.0005, 0.001, 0.003] {
                for side in [-1.0, 1.0] {
                    let mut world = World::default();
                    world.gravity = Vec3::ZERO;
                    let panel = loom_physics::Panel::Three(corners);
                    let id = world.add_soft(Soft::cloth([panel], of));
                    let pose = |turn: f32| move |at: Vec3| Quat::from_rotation_z(turn) * at;
                    world.lead(id, &pose(0.0), 0.0);
                    world.step(TICK, &NONE);
                    let turn = 0.15_f32;
                    let clear = 0.0005 + DROP + high;
                    let lies = Quat::from_rotation_z(turn * side);
                    let at = lies * Vec3::new(x, clear * side, 0.0);
                    let mut drops = still();
                    drops.rough = rough;
                    drops.step(TICK, &world, &NONE);
                    drops.add(at, DROP, Vec3::ZERO);
                    world.lead(id, &pose(turn * side), 0.0);
                    world.step(TICK, &NONE);
                    drops.step(TICK, &world, &NONE);
                    let what = format!("{rough} {high} {x} {side} {:?}", drops.landings());
                    assert_eq!(!drops.landings().is_empty(), touches, "{what}");
                }
            }
        }
    }
}

fn inside(parts: &[(Part, Quat)], at: Vec3) -> f32 {
    let each = parts.iter().map(|(part, whole)| {
        let own = part.turn.inverse() * (whole.inverse() * at - part.at);
        match part.shape {
            Shape::Block { half } => (own.abs() - half).max_element(),
            Shape::Ball { radius } => own.length() - radius,
            Shape::Capsule { half, radius } => {
                (own - Vec3::Y * own.y.clamp(-half, half)).length() - radius
            }
            Shape::Drum { half, radius } => {
                (Vec2::new(own.x, own.z).length() - radius).max(own.y.abs() - half)
            }
        }
    });
    each.fold(f32::INFINITY, f32::min)
}

#[test]
fn a_drop_that_starts_where_stuffed_parts_overlap_comes_out_of_all_of_them() {
    let part = |shape: Shape, at: Vec3, turn: f32| Part {
        at,
        turn: Quat::from_rotation_z(turn),
        ..dense(shape, 60.0)
    };
    let pairs = [
        [
            part(cube(0.05), Vec3::ZERO, 0.0),
            part(cube(0.05), Vec3::X * 0.08, 0.0),
        ],
        [
            part(cube(0.05), Vec3::ZERO, 0.0),
            part(cube(0.05), Vec3::new(0.07, 0.03, 0.0), 0.5),
        ],
        [
            part(orb(0.05), Vec3::ZERO, 0.0),
            part(cube(0.05), Vec3::X * 0.08, 0.0),
        ],
    ];
    for (i, parts) in pairs.into_iter().enumerate() {
        for apart in [false, true] {
            for (j, spot) in [0.04, 0.035, 0.045].into_iter().enumerate() {
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                let whole = Quat::from_rotation_y(if j == 1 { 0.4 } else { 0.0 });
                if apart {
                    for part in parts {
                        world.add_soft(Soft::stuffed([part], 0.04).placed(Vec3::ZERO, whole));
                    }
                } else {
                    world.add_soft(Soft::stuffed(parts, 0.04).placed(Vec3::ZERO, whole));
                }
                let mut drops = dropped(whole * Vec3::new(spot, 0.002, 0.001), 0.001, Vec3::ZERO);
                let mut last = None;
                let all = parts.map(|part| (part, whole));
                for tick in 0..6 {
                    drops.step(TICK, &world, &NONE);
                    let bead = only(&drops);
                    let what = format!("{i} {apart} {spot} {tick} {bead:?}");
                    assert!(bead.normal.is_some(), "{what}");
                    let off = inside(&all, bead.at);
                    assert!(off > -4e-4 && off < 1e-4, "{off} {what}");
                    if let Some(last) = last.replace(bead.at) {
                        assert!(bead.at.distance(last) < 1e-4, "{what} {last}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_drop_between_a_stuffed_block_and_a_hard_one_on_the_floor_comes_out_of_both() {
    let mut world = World::default();
    let soft = stuffed(cube(0.05), 0.04);
    world.add_soft(soft.placed(Vec3::new(0.0, 0.05, 0.0), Quat::IDENTITY));
    world.add(fixed(cube(0.05), Vec3::new(0.08, 0.04, 0.0)));
    let mut drops = dropped(Vec3::new(0.04, 0.01, 0.001), 0.001, Vec3::ZERO);
    pass(&mut drops, &world, 3);
    let bead = only(&drops);
    let parts = [
        (Part::from(cube(0.05)), Vec3::Y * 0.05),
        (Part::from(cube(0.05)), Vec3::new(0.08, 0.04, 0.0)),
    ];
    let parts = parts.map(|(part, at)| (Part { at, ..part }, Quat::IDENTITY));
    let off = inside(&parts, bead.at);
    assert!(off > -1e-4 && bead.at.y > -1e-5, "{off} {bead:?}");
}

fn deep(shape: Shape, own: Vec3) -> f32 {
    inside(&[(Part::from(shape), Quat::IDENTITY)], own)
}

fn stays_put(
    shape: Shape,
    [from, to]: [(Vec3, Quat); 2],
    rough: bool,
    carried: bool,
) -> (bool, Vec<Bead>) {
    let mut world = World::default();
    let half = Vec3::new(0.6, 0.01, 0.6);
    let low = Vec3::Y * -0.01;
    let plate = moved(&mut world, block(half), low);
    let mut drops = dropped(Vec3::Y * 0.001_05, 0.001, Vec3::ZERO);
    (drops.rough, drops.liquid.cling) = (rough, 100.0);
    for _ in 0..3 {
        go(&mut world, &mut drops, NONE);
    }
    assert!(only(&drops).normal.is_some());
    let thing = moved(&mut world, shape, Vec3::Y * 9.0);
    world.put(thing, from.0, from.1);
    world.step(TICK, &NONE);
    drops.step(TICK, &world, &NONE);
    let was = only(&drops).at;
    let along = if carried { to.0 - from.0 } else { Vec3::ZERO };
    world.carry(thing, to.0 - along, to.1, TICK);
    world.carry(plate, low - along, Quat::IDENTITY, TICK);
    go(&mut world, &mut drops, NONE);
    let all: Vec<Bead> = drops.beads().collect();
    let own = |bead: &Bead| bead.at.distance(was - along) < 2e-5;
    (all.iter().any(own), all)
}

#[test]
fn a_drop_that_lies_is_moved_by_just_those_things_that_come_through_its_middle() {
    let shapes = [
        orb(0.02),
        capsule(0.03, 0.005),
        block(Vec3::new(0.005, 0.02, 0.05)),
        drum(0.03, 0.01),
        block(Vec3::new(0.05, 0.005, 0.01)),
    ];
    let middle = Vec3::Y * 0.001 * 1.259_921 * 0.5;
    let mut told = [0; 2];
    for i in 0..400_u16 {
        let shape = shapes[usize::from(i % 5)];
        let fast = [0.05, 0.5, 2.0, 10.0, 30.0][usize::from(i / 5 % 5)];
        let spin = way(i + 9) * [0.0, 5.0, 15.0][usize::from(i / 25 % 3)];
        let turn = Quat::from_scaled_axis(way(i * 3) * 2.0);
        let level = way(i * 7 + 1) * Vec3::new(1.0, 0.0, 1.0);
        let goes = level.normalize() * fast * TICK;
        let aside = way(i * 11) * 0.03;
        let meet = 0.2 + 0.6 * f32::from(i % 9) / 8.0;
        let pose = |when: f32| {
            let turned = Quat::from_scaled_axis(spin * TICK * when) * turn;
            (middle + aside + goes * (when - meet), turned)
        };
        let far = |of: Vec3, when: f32| {
            let (at, turned) = pose(when);
            deep(shape, turned.inverse() * (of - at))
        };
        let nearest = [middle, Vec3::ZERO].map(|of| {
            let each = (0..=2000_u16).map(|at| far(of, f32::from(at) / 2000.0));
            each.fold(f32::INFINITY, f32::min)
        });
        let [nearest, foot] = nearest;
        let only_foot = nearest > 0.0 && foot < 1e-4;
        if far(middle, 0.0) < 1e-3 || (-2e-4..1e-4).contains(&nearest) || only_foot {
            continue;
        }
        for rough in [false, true] {
            for carried in [false, true] {
                if carried && fast > 10.0 {
                    continue;
                }
                let ends = [pose(0.0), pose(1.0)];
                let (stays, all) = stays_put(shape, ends, rough, carried);
                let what = format!("{i} {rough} {carried} {fast} {nearest} {all:?}");
                assert!(stays == (nearest > 0.0), "{what}");
                told[usize::from(stays)] += 1;
            }
        }
    }
    assert!(told[0] > 100 && told[1] > 100, "{told:?}");
}

#[test]
fn a_drop_beside_the_axis_of_a_long_board_that_turns_lands_only_if_it_is_touched() {
    for rough in [false, true] {
        for (high, touches) in [(0.06e-3, false), (0.01e-3, false), (-0.05e-3, true)] {
            for x in [0.001, 0.003, 0.01] {
                for turn in [0.02_f32, 0.15] {
                    let mut world = World::default();
                    world.gravity = Vec3::ZERO;
                    let board = moved(&mut world, block(Vec3::new(1.5, 0.005, 0.05)), Vec3::ZERO);
                    let mut drops = still();
                    drops.rough = rough;
                    go(&mut world, &mut drops, NONE);
                    let lies = Quat::from_rotation_z(turn);
                    let at = lies * Vec3::new(x, 0.005 + DROP + high, 0.0);
                    drops.add(at, DROP, Vec3::ZERO);
                    world.carry(board, Vec3::ZERO, lies, TICK);
                    go(&mut world, &mut drops, NONE);
                    let what = format!("{rough} {high} {x} {turn} {:?}", drops.landings());
                    assert_eq!(!drops.landings().is_empty(), touches, "{what}");
                }
            }
        }
    }
}
