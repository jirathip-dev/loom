use crate::drops::{NONE, dropped, pass_over, still, wet};
use crate::{block, cube, fixed, flat};
use loom_physics::{Drops, Kind, Piece, Quat, Rain, Vec2, Vec3, World};

fn into(turn: f32) -> Vec3 {
    let way = Vec2::from_angle(turn);
    Vec3::new(way.x, 0.0, way.y)
}

#[test]
fn a_burst_beside_a_cliff_stays_at_its_foot() {
    for rough in [false, true] {
        for turn in [0.0_f32, 0.7, 2.0, 3.1, 4.4] {
            let way = into(turn);
            let level = Vec2::new(way.x, way.z);
            let cliff = |at: Vec2| if at.dot(level) > 0.0 { 1.0 } else { 0.0 };
            for (out, radius) in [(0.0002, 0.002), (0.001, 0.002), (0.0002, 0.0045)] {
                for far in [Vec3::ZERO, Vec3::new(level.y, 0.0, -level.x) * 90.0] {
                    let from = far + way * -out + Vec3::Y * 0.3;
                    let mut drops = dropped(from, radius, Vec3::NEG_Y * 7.0);
                    drops.rough = rough;
                    let given = wet(&drops);
                    let landings = pass_over(&mut drops, &World::default(), 60, &cliff);
                    let what = format!("{rough} {turn} {out} {radius}");
                    assert!(landings[0].burst > 0.0 && landings.len() > 3, "{what}");
                    for landing in &landings {
                        assert!(landing.at.y < 0.29, "{what}: {landing:?}");
                    }
                    assert!((wet(&drops) / given - 1.0).abs() < 1e-3, "{what}");
                }
            }
        }
    }
}

fn beside(out: f32, radius: f32, rough: bool) -> Drops {
    let mut drops = still();
    drops.rough = rough;
    drops.liquid.tension = 1.0;
    for x in [-out, out] {
        drops.add(Vec3::new(x, radius, 0.0), radius, Vec3::ZERO);
    }
    drops
}

#[test]
fn drops_with_something_between_them_neither_join_nor_push() {
    let ridge = |at: Vec2| if at.x.abs() < 0.005 { 1.0 } else { 0.0 };
    for rough in [false, true] {
        let mut world = World::default();
        world.add(fixed(block(Vec3::new(0.005, 0.5, 0.5)), Vec3::Y * 0.5));
        let grounds: [(&World, &dyn Fn(Vec2) -> f32); 2] =
            [(&world, &flat), (&World::default(), &ridge)];
        for (i, (world, ground)) in grounds.into_iter().enumerate() {
            for tension in [1.0, 0.072] {
                let mut drops = beside(0.0052, 0.005, rough);
                drops.liquid.tension = tension;
                pass_over(&mut drops, world, 60, ground);
                let beads: Vec<_> = drops.beads().collect();
                assert_eq!(beads.len(), 2, "{i} {rough} {tension}");
                for (bead, x) in beads.iter().zip([-0.0052, 0.0052]) {
                    let off = (bead.at.x - x).abs();
                    assert!(off < 1e-5, "{i} {rough} {tension}: {bead:?}");
                }
            }
        }
        let mut drops = beside(0.0052, 0.005, rough);
        pass_over(&mut drops, &World::default(), 60, &flat);
        assert_eq!(drops.beads().count(), 1, "nothing is between these");
    }
}

#[test]
fn drops_on_two_sides_of_an_edge_or_in_a_corner_still_join() {
    for rough in [false, true] {
        for turn in [0.0, 0.8] {
            let turn = Quat::from_rotation_z(turn);
            let mut world = World::default();
            world.add(Piece::new(Kind::Fixed, [cube(0.05)]).placed(Vec3::ZERO, turn));
            let wall = turn * Vec3::new(-0.049, 0.1, 0.0);
            world.add(Piece::new(Kind::Fixed, [cube(0.05)]).placed(wall, turn));
            for (one, other) in [
                (
                    Vec3::new(0.0487, 0.0511, 0.0),
                    Vec3::new(0.0511, 0.0487, 0.0),
                ),
                (
                    Vec3::new(0.0022, 0.0511, 0.0),
                    Vec3::new(0.0021, 0.0515, 0.0),
                ),
            ] {
                let mut drops = still();
                drops.rough = rough;
                drops.liquid.tension = 1.0;
                for (at, way) in [(one, Vec3::NEG_Y), (other, Vec3::NEG_X)] {
                    drops.add(turn * at, 0.001, turn * way * 0.1);
                }
                pass_over(&mut drops, &world, 20, &NONE);
                assert_eq!(drops.beads().count(), 1, "{rough} {turn} {one}");
            }
        }
    }
}

#[test]
fn a_drop_that_lets_go_of_the_side_of_a_hole_falls_past_it() {
    let hole = |at: Vec2| {
        let bend = (at.x * 20.0).sin() * (at.y * 20.0).cos();
        if bend > 0.3 { f32::NAN } else { at.x * 0.4 }
    };
    for (rough, rate) in [(false, 60_u16), (true, 60), (true, 960)] {
        let mut drops = still();
        drops.rough = rough;
        let mut rain = Rain::new(Vec3::Y * 0.6, Vec2::splat(0.15), 300.0, [0.0004, 0.002]);
        rain.velocity = Vec3::new(0.4, -3.0, 0.1);
        drops.rain.push(rain);
        for _ in 0..rate {
            drops.step(1.0 / f32::from(rate), &World::default(), &hole);
            for bead in drops.beads() {
                let deep = hole(Vec2::new(bead.at.x, bead.at.z)) - bead.at.y;
                assert!(deep.is_nan() || deep < 1e-3, "{rough} {rate}: {bead:?}");
            }
        }
    }
}

#[test]
fn a_drop_sticks_to_a_cliff_and_a_heavy_one_runs_down_it_whatever_is_under_it() {
    let world = World::default();
    for (i, turn) in [0.0_f32, 0.7, 2.0, 3.0].into_iter().enumerate() {
        let way = into(turn);
        let low = if i % 2 == 0 { 0.0 } else { f32::NAN };
        let cliff = |at: Vec2| {
            if way.dot(Vec3::new(at.x, 0.0, at.y)) > 0.0 {
                1.0
            } else {
                low
            }
        };
        for (radius, speed) in [(0.0005, 1.0), (0.0005, 20.0), (0.0002, 0.3), (0.0025, 0.3)] {
            for rough in [false, true] {
                let mut drops = dropped(way * -0.01 + Vec3::Y * 0.6, radius, way * speed);
                drops.rough = rough;
                drops.liquid.tension = 0.2;
                let told = pass_over(&mut drops, &world, 5, &cliff)[0].drop;
                let mut from = drops.beads().next().unwrap();
                let what = format!("{turn} {radius} {speed} {rough}: {from:?}");
                assert!(told == 0 && from.at.y > 0.55, "{what}");
                let mut other = drops.clone();
                for _ in 0..30 {
                    let told = pass_over(&mut drops, &world, 2, &cliff);
                    assert!(told.iter().all(|own| own.drop > 0), "{what}");
                    let to = drops.beads().next().unwrap();
                    assert!(to.normal.unwrap().dot(-way) > 0.999, "{what}: {to:?}");
                    assert!(to.at.dot(way).abs() < 1e-4, "{what}: {to:?}");
                    assert_eq!(from.at.y > to.at.y, radius > 0.001, "{what}: {to:?}");
                    from = to;
                }
                pass_over(&mut other, &world, 1, &|_| low);
                assert!(
                    other.beads().all(|bead| bead.normal.is_none()),
                    "{what}: gone"
                );
            }
        }
        let mut drops = dropped(way * -0.002 + Vec3::Y * 0.02, 0.0025, way * 0.1);
        pass_over(&mut drops, &world, 240, &cliff);
        let bead = drops.beads().next().unwrap();
        assert_eq!(bead.normal, (low == 0.0).then_some(Vec3::Y).or(bead.normal));
        assert_eq!(bead.at.y.abs() < 1e-5, low == 0.0, "{bead:?}");
    }
}
