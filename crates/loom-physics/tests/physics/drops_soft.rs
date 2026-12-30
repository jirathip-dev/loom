use crate::drops::{DROP, NONE, dropped, hover, only, still, way, wet};
use crate::{TICK, block, capsule, cube, dense, drum, flat, orb, slice, with_soft};
use loom_physics::{
    Bead, Cloth, Drops, Panel, Part, Quat, Rain, Shape, Soft, SoftId, Thing, Vec2, Vec3, World,
};

pub(crate) fn stuffed(shape: Shape, grain: f32) -> Soft {
    Soft::stuffed([dense(shape, 60.0)], grain)
}

pub(crate) fn sheet(half: f32) -> Soft {
    let at = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = at.map(|(x, z)| Vec3::new(x, 0.0, z) * half);
    let of = Cloth {
        grain: half * 0.2,
        ..Cloth::default()
    };
    Soft::cloth([Panel::Four(corners)], of)
}

pub(crate) fn leaf(long: f32, wide: f32, thick: f32, links: u8) -> Soft {
    let slices = [0.0, 0.5, 1.0].map(|at| slice(Vec3::X * at * long, wide, thick));
    Soft::bendy(slices, Vec3::Z, 500.0, links).held(Vec3::ZERO)
}

fn stands(soft: Soft, at: Vec3, turn: Quat) -> (World, SoftId) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    with_soft(world, soft.placed(at, turn))
}

#[test]
fn a_drop_lands_where_the_outside_of_each_soft_thing_is() {
    let things: [(Soft, f32, f32); 8] = [
        (stuffed(orb(0.05), 0.04), 0.05, 5e-4),
        (stuffed(cube(0.05), 0.04), 0.05, 1e-5),
        (stuffed(drum(0.05, 0.05), 0.04), 0.05, 1e-5),
        (stuffed(capsule(0.05, 0.03), 0.03), 0.08, 5e-4),
        (stuffed(block(Vec3::new(0.2, 0.03, 0.1)), 0.05), 0.03, 1e-5),
        (leaf(0.0002, 0.05, 0.01, 1), 0.005, 1e-5),
        (leaf(0.1, 0.04, 0.0005, 6), 0.00025, 1e-5),
        (sheet(0.1), 0.0005, 1e-5),
    ];
    for (i, (soft, high, slack)) in things.into_iter().enumerate() {
        let x = [0.0, 0.0001, 0.05][usize::from(i == 5) + 2 * usize::from(i == 6)];
        let (world, id) = stands(soft, Vec3::Y, Quat::IDENTITY);
        for rough in [false, true] {
            let mut drops = dropped(Vec3::new(x, 1.0 + high + 0.01, 0.0), 0.001, Vec3::NEG_Y);
            drops.rough = rough;
            let landings = hover(&mut drops, &world, 3);
            let what = format!("{i} {rough}: {landings:?}");
            assert_eq!(landings.len(), 1, "{what}");
            assert_eq!(landings[0].on, Some(Thing::Soft(id)));
            assert!((landings[0].at.y - 1.0 - high).abs() < slack, "{what}");
            assert!(landings[0].normal.y > 0.999, "{what}");
            assert!((landings[0].speed - 1.0).abs() < 0.01, "{what}");
        }
    }
}

fn rained_on(world: &World, half: f32) -> Drops {
    let mut drops = still();
    let mut rain = Rain::new(Vec3::Y * 1.3, Vec2::splat(half), 400.0, [0.0008, 0.002]);
    rain.velocity = Vec3::NEG_Y * 3.0;
    drops.rain.push(rain);
    hover(&mut drops, world, 120);
    drops.rain.clear();
    drops
}

#[test]
fn drops_run_round_a_soft_thing_gather_and_drip_from_under_it() {
    let nose = [Part::from(orb(0.05))];
    let (world, id) = stands(Soft::stuffed(nose, 0.04), Vec3::Y, Quat::IDENTITY);
    let mut world = world;
    world.gravity = Vec3::NEG_Y * 9.81;
    world.lead(id, &|at| at + Vec3::Y, 0.0);
    world.step(TICK, &NONE);
    let mut drops = rained_on(&world, 0.045);
    let on = |bead: &Bead| bead.on == Some(Thing::Soft(id));
    let under = drops
        .beads()
        .filter(|bead| on(bead) && bead.normal.unwrap().y < -0.5);
    assert!(under.count() > 0, "some hang");
    let drip = drops
        .beads()
        .filter(|bead| bead.normal.is_none() && bead.at.y < 0.9);
    let drip = drip.filter(|bead| Vec2::new(bead.at.x, bead.at.z).length() < 0.04);
    assert!(drip.count() > 0, "some drip");
    for bead in drops.beads().filter(on) {
        let off = bead.at.distance(Vec3::Y) - 0.05;
        assert!(off.abs() < 6e-4, "{off} {bead:?}");
        assert!(
            bead.normal.unwrap().dot((bead.at - Vec3::Y).normalize()) > 0.99,
            "{bead:?}"
        );
    }
    let all = wet(&drops);
    hover(&mut drops, &world, 10);
    assert!((wet(&drops) / all - 1.0).abs() < 1e-3);
}

#[test]
fn no_drop_gets_through_a_cloth_or_a_leaf_however_fast_it_is() {
    for (i, soft) in [sheet(0.1), leaf(0.1, 0.1, 0.0005, 6)]
        .into_iter()
        .enumerate()
    {
        for speed in [0.1, 3.0, 20.0, 150.0] {
            for turn in [0.0, 0.6, 3.0] {
                let turn = Quat::from_rotation_x(turn);
                let (world, id) = stands(soft.clone(), Vec3::Y, turn);
                let middle = Vec3::Y + turn * Vec3::X * 0.05 * f32::from(u8::from(i == 1));
                for side in [-1.0, 1.0] {
                    for (j, rough) in [(0_u8, false), (1, true), (2, true)] {
                        let aside = turn * Vec3::new(0.003, 0.0, 0.011) * f32::from(j);
                        let out = turn * Vec3::Y * side;
                        let from = middle + aside + out * (0.004 + speed * 0.01);
                        let mut drops = dropped(from, DROP, out * -speed);
                        drops.rough = rough;
                        let landings = hover(&mut drops, &world, 4);
                        let what = format!("{i} {speed} {turn} {side} {j} {landings:?}");
                        assert_eq!(
                            landings.first().map(|own| own.on),
                            Some(Some(Thing::Soft(id))),
                            "{what}"
                        );
                        assert!(landings[0].normal.dot(out) > 0.99, "{what}");
                        let off = |bead: Bead| (bead.at - middle).dot(out);
                        assert!(drops.beads().all(|bead| off(bead) > 0.0), "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn drops_ride_a_leaf_that_swings_and_a_pillow_that_is_shaken() {
    let pillow = stuffed(block(Vec3::new(0.1, 0.03, 0.1)), 0.05);
    for (i, soft) in [pillow, leaf(0.2, 0.05, 0.002, 6), sheet(0.1)]
        .into_iter()
        .enumerate()
    {
        let mut world = World::default();
        let id = world.add_soft(soft);
        let pose = |tick: u16| {
            let time = f32::from(tick) * TICK;
            let turn = Quat::from_rotation_z((time * 6.0).sin() * 0.3);
            move |at: Vec3| Vec3::new((time * 4.0).sin() * 0.05, 1.0, 0.0) + turn * at
        };
        let mut drops = still();
        for x in [0.02, 0.05, 0.08] {
            drops.add(Vec3::new(x, 1.06, 0.01), 0.0008, Vec3::ZERO);
        }
        let mut marks = Vec::new();
        for tick in 0..120 {
            world.lead(id, &pose(tick), 0.0);
            world.step(TICK, &NONE);
            drops.step(TICK, &world, &NONE);
            if tick < 40 {
                continue;
            }
            let soft = world.soft(id).unwrap();
            assert!(
                drops.beads().all(|bead| bead.on == Some(Thing::Soft(id))),
                "{i} {tick}"
            );
            let own = |bead: Bead| {
                soft.skin()
                    .map(|(at, _)| at.distance(bead.at))
                    .fold(9.0, f32::min)
            };
            assert!(drops.beads().all(|bead| own(bead) < 0.03), "{i} {tick}");
            let turned = pose(tick);
            let inverse = |at: Vec3| {
                let from = turned(Vec3::ZERO);
                let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| turned(axis) - from);
                Vec3::from(axes.map(|axis| axis.dot(at - from)))
            };
            marks.push(
                drops
                    .beads()
                    .map(|bead| inverse(bead.at))
                    .collect::<Vec<_>>(),
            );
        }
        let (first, last) = (&marks[0], &marks[marks.len() - 1]);
        for (from, to) in first.iter().zip(last) {
            assert!(from.distance(*to) < 2e-3, "{i}: {from} {to}");
        }
    }
}

#[test]
fn drops_on_a_cloth_that_falls_and_folds_never_come_out_behind_it() {
    let (mut world, id) = with_soft(
        World::default(),
        sheet(0.15).placed(Vec3::Y * 0.4, Quat::IDENTITY),
    );
    world.add(crate::fixed(orb(0.06), Vec3::Y * 0.1));
    let mut drops = still();
    for i in 0..60_u8 {
        let [x, z] = [i % 10, i / 10].map(|at| f32::from(at) * 0.02 - 0.09);
        drops.add(Vec3::new(x, 0.41, z), 0.0008, Vec3::NEG_Y * 0.5);
    }
    let mut on = 0;
    for tick in 0..240 {
        world.step(TICK, &flat);
        drops.step(TICK, &world, &flat);
        let all = drops.beads().count();
        on = drops
            .beads()
            .filter(|bead| bead.on == Some(Thing::Soft(id)))
            .count();
        assert!(all <= 60, "{tick}");
        let ball = Vec3::Y * 0.1;
        for bead in drops.beads() {
            assert!(bead.at.distance(ball) > 0.0595, "{tick} {bead:?}");
        }
    }
    assert!(on > 40, "{on}");
}

#[test]
fn round_things_of_any_size_and_the_thinnest_cloth_are_met_where_they_are() {
    for radius in [0.02, 0.05, 0.1, 0.3, 1.0] {
        let shapes = [
            (orb(radius), 0.0),
            (capsule(radius, radius), radius),
            (drum(radius, radius), radius),
        ];
        for (i, (shape, half)) in shapes.into_iter().enumerate() {
            let soft = stuffed(shape, radius * 0.7);
            let (world, id) = stands(soft, Vec3::Y * 9.0, Quat::IDENTITY);
            for j in 0..12_u16 {
                let way = way(j * 7 + 3);
                let level = Vec3::new(way.x, 0.0, way.z).normalize();
                let (out, core) = match i {
                    0 => (way, Vec3::ZERO),
                    1 => (way, Vec3::Y * half.copysign(way.y)),
                    _ => (level, Vec3::Y * half * way.y * 0.9),
                };
                let at = Vec3::Y * 9.0 + core + out * (radius + 0.006);
                let mut drops = dropped(at, 0.001, out * -1.0);
                hover(&mut drops, &world, 2);
                let bead = only(&drops);
                let what = format!("{radius} {i} {j} {bead:?}");
                assert_eq!(bead.on, Some(Thing::Soft(id)), "{what}");
                let own = bead.at - Vec3::Y * 9.0;
                let from = match i {
                    0 => own,
                    1 => own - Vec3::Y * own.y.clamp(-half, half),
                    _ => Vec3::new(own.x, 0.0, own.z),
                };
                let off = from.length() - radius;
                assert!(off.abs() < 5e-4, "{off} {what}");
            }
        }
    }
    for thick in [1e-5, 1e-4, 2e-4, 0.001, 0.01] {
        for rough in [false, true] {
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z) * 0.1);
            let of = Cloth {
                thick,
                grain: 0.02,
                ..Cloth::default()
            };
            let soft = Soft::cloth([Panel::Four(corners)], of);
            let (world, id) = stands(soft, Vec3::Y, Quat::IDENTITY);
            for side in [-1.0, 1.0] {
                let at = Vec3::new(0.003, 1.0 + 0.02 * side, 0.007);
                let mut drops = dropped(at, 0.001, Vec3::Y * -side);
                drops.rough = rough;
                hover(&mut drops, &world, 60);
                let bead = only(&drops);
                assert_eq!(bead.on, Some(Thing::Soft(id)), "{thick} {side}");
                let off = (bead.at.y - 1.0) * side - thick * 0.5;
                assert!(off.abs() < 1e-5, "{thick} {rough} {side} {off}");
            }
        }
    }
}

#[test]
fn a_bendy_thing_as_thick_as_a_tail_is_met_where_it_is_round() {
    for (wide, off) in [(0.02, 5e-4), (0.06, 5e-4), (0.2, 5e-4)] {
        for rough in [false, true] {
            let mut soft = leaf(0.4, wide, wide, 3);
            soft.rough = rough;
            let (world, id) = stands(soft, Vec3::Y, Quat::IDENTITY);
            for i in 0..16_u8 {
                let turn = f32::from(i) * 0.41;
                let out = Vec3::new(0.0, turn.cos(), turn.sin());
                let core = Vec3::new(0.21, 1.0, 0.0);
                let from = core + out * (wide * 0.5 + 0.006);
                let mut drops = dropped(from, 0.001, out * -1.0);
                hover(&mut drops, &world, 2);
                let bead = only(&drops);
                assert_eq!(bead.on, Some(Thing::Soft(id)));
                let far = Vec3::new(0.0, bead.at.y - 1.0, bead.at.z).length() - wide * 0.5;
                let off = if rough { off * 4.0 } else { off };
                assert!(far.abs() < off, "{wide} {rough} {i} {far}");
            }
        }
    }
}
