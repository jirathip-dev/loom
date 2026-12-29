use crate::drops::{DROP, NONE, dropped, only, pass_over, still};
use crate::drops_kept::bits;
use crate::{TICK, block, cube, fixed, flat};
use loom_physics::{Bead, Drops, Kind, Landing, Piece, Quat, Rain, Thing, Vec2, Vec3, World};

const G: f32 = 9.81;
const HALF: f32 = 1.0 / 120.0;

fn low(_: Vec2) -> f32 {
    -1.0
}

fn over_a_block(rough: bool, dt: f32) -> (World, loom_physics::PieceId, Drops, f32) {
    let mut world = World::default();
    let id = world.add(fixed(cube(0.05), Vec3::NEG_Y * 0.05));
    let mut drops = dropped(Vec3::Y * 0.014, 0.001, Vec3::NEG_Y);
    drops.rough = rough;
    drops.liquid.density = 1e5;
    drops.liquid.tension = 10.0;
    let mut time = 0.0;
    while time + dt < 0.0121 {
        drops.step(dt, &world, &low);
        time += dt;
    }
    assert!(only(&drops).normal.is_none());
    (world, id, drops, time)
}

#[test]
fn a_landing_still_to_come_is_not_told_if_what_it_would_be_on_is_gone() {
    for (rough, dt) in [(true, HALF), (true, 1.0 / 240.0), (false, 1.0 / 300.0)] {
        let (mut world, id, mut drops, mut time) = over_a_block(rough, dt);
        world.remove(id);
        for _ in 0..8 {
            drops.step(dt, &world, &low);
            time += dt;
            assert_eq!(drops.landings(), [], "{rough} {dt}");
            let bead = only(&drops);
            assert!(bead.on.is_none() && bead.normal.is_none(), "{bead:?}");
            let right = 0.014 - time - G * 0.5 * time * time;
            assert!((bead.at.y - right).abs() < 1e-4, "{bead:?} not at {right}");
        }
    }
}

#[test]
fn a_landing_still_to_come_goes_by_where_things_are_now() {
    for drop in [0.0_f32, 0.004, 0.02] {
        let (mut world, id, mut drops, mut time) = over_a_block(true, HALF);
        world.put(id, Vec3::NEG_Y * (0.05 + drop), Quat::IDENTITY);
        let right = ((1.0 + 2.0 * G * (0.013 + drop)).sqrt() - 1.0) / G;
        let landing = loop {
            drops.step(HALF, &world, &low);
            if let Some(landing) = drops.landings().first() {
                break *landing;
            }
            time += HALF;
            assert!(time < 0.1);
        };
        assert_eq!(landing.on, Some(Thing::Piece(id)));
        assert!((landing.at.y + drop).abs() < 1e-5, "{landing:?}");
        let when = time + landing.after;
        assert!((when - right).abs() < 2e-4, "{when} not {right}");
    }
}

#[test]
fn what_is_put_in_the_way_of_a_drop_that_falls_is_landed_on() {
    let mut world = World::default();
    let mut drops = dropped(Vec3::Y * 0.02, 0.001, Vec3::NEG_Y);
    drops.rough = true;
    drops.step(HALF, &world, &NONE);
    let id = world.add(fixed(block(Vec3::new(0.05, 0.005, 0.05)), Vec3::Y * 0.002));
    drops.step(HALF, &world, &NONE);
    assert_eq!(drops.landings()[0].on, Some(Thing::Piece(id)));
    let bead = only(&drops);
    assert!((bead.at.y - 0.007).abs() < 1e-5, "{bead:?}");
}

#[test]
fn a_burst_still_to_come_is_undone_with_its_landing() {
    let mut world = World::default();
    let id = world.add(fixed(cube(0.05), Vec3::NEG_Y * 0.05));
    let mut drops = still();
    drops.rough = true;
    drops.most = 4;
    let mut lying = Vec::new();
    for x in [-0.03, 0.0, 0.03] {
        lying.push(drops.add(Vec3::new(x, -0.98, 0.0), DROP, Vec3::ZERO));
    }
    pass_over(&mut drops, &world, 30, &low);
    let name = drops.add(Vec3::Y * 0.08, 0.002, Vec3::NEG_Y * 7.0);
    let names = |drops: &Drops| {
        drops
            .beads()
            .map(|bead| Some(bead.name))
            .collect::<Vec<_>>()
    };
    let all = [lying, vec![name]].concat();
    drops.step(HALF, &world, &low);
    assert_eq!(names(&drops), all, "it has not burst yet");
    let mut kept = drops.clone();
    kept.step(HALF, &world, &low);
    assert!(kept.landings()[0].burst > 0.0);
    assert_eq!(kept.beads().count(), 4);
    assert_eq!(
        names(&kept).iter().filter(|own| all.contains(own)).count(),
        1
    );
    world.remove(id);
    drops.step(HALF, &world, &low);
    assert_eq!(drops.landings(), []);
    assert_eq!(names(&drops), all, "none has made room for a burst");
}

#[test]
fn what_lies_shows_nothing_that_is_gone_whatever_the_ticks_are() {
    for (rough, rate) in [(true, 240_u16), (true, 120), (false, 240), (false, 1000)] {
        for wait in 0..5 {
            let dt = 1.0 / f32::from(rate);
            let mut world = World::default();
            let id = world.add(fixed(cube(0.05), Vec3::NEG_Y * 0.05));
            let mut drops = dropped(Vec3::Y * 0.002, DROP, Vec3::ZERO);
            drops.rough = rough;
            for _ in 0..rate / 5 + wait * 3 {
                drops.step(dt, &world, &low);
            }
            assert_eq!(only(&drops).on, Some(Thing::Piece(id)));
            world.remove(id);
            let mut time = 0.0;
            for _ in 0..5 {
                drops.step(dt, &world, &low);
                time += dt;
                let bead = only(&drops);
                assert!(bead.on.is_none() && bead.normal.is_none(), "{bead:?}");
                let right = DROP - G * 0.5 * time * time;
                assert!((bead.at.y - right).abs() < 2e-5, "{rough} {rate}: {bead:?}");
            }
        }
    }
}

#[test]
fn a_change_of_the_wind_counts_from_when_it_is_made() {
    let far = |dt: f32, each: u8| {
        let mut drops = dropped(Vec3::ZERO, 0.0005, Vec3::ZERO);
        drops.rough = true;
        let tick = |drops: &mut Drops, times: u8| {
            for _ in 0..times {
                drops.step(dt, &World::default(), &NONE);
            }
        };
        tick(&mut drops, each);
        drops.wind = Vec3::X * 20.0;
        tick(&mut drops, each * 3);
        only(&drops).at.x
    };
    let [whole, half] = [far(HALF * 2.0, 1), far(HALF, 2)];
    assert!((whole - half).abs() < 1e-6);
    let mut late = dropped(Vec3::ZERO, 0.0005, Vec3::ZERO);
    late.rough = true;
    late.step(HALF, &World::default(), &NONE);
    late.wind = Vec3::X * 20.0;
    late.step(HALF, &World::default(), &NONE);
    assert!(only(&late).at.x > 1e-3, "{:?}", only(&late));
}

fn told_from(drops: &mut Drops, dt: f32, ticks: u16) -> Vec<(f32, Landing)> {
    let mut told = Vec::new();
    for tick in 0..ticks {
        drops.step(dt, &World::default(), &flat);
        let time = f32::from(tick) * dt;
        let each = drops.landings().iter();
        told.extend(each.map(|landing| (time + landing.after, *landing)));
    }
    told
}

#[test]
fn a_drop_added_at_any_time_starts_then() {
    let right = ((1.0 + 2.0 * G * 0.004).sqrt() - 1.0) / G;
    for rough in [false, true] {
        for rate in [60_u16, 90, 120, 144, 240, 1000] {
            for before in 1..5 {
                let dt = 1.0 / f32::from(rate);
                let what = format!("{rough} {rate} {before}");
                let mut drops = still();
                drops.rough = rough;
                drops.add(Vec3::Y * 9.0, DROP, Vec3::ZERO);
                told_from(&mut drops, dt, before);
                let start = Vec3::new(0.3, 0.005, 0.0);
                let name = drops.add(start, 0.001, Vec3::NEG_Y).unwrap();
                let own = |drops: &Drops| drops.beads().find(|bead| bead.name == name);
                assert_eq!(own(&drops).unwrap().at, start, "{what}");
                let mut one = drops.clone();
                one.step(dt.min(0.003), &World::default(), &flat);
                let gone = dt.min(0.003);
                let high = 0.005 - gone - G * 0.5 * gone * gone;
                let at = own(&one).unwrap().at.y;
                assert!((at - high).abs() < 2e-5, "{what}: {at} not {high}");
                let told = told_from(&mut drops, dt, rate / 20 + 1);
                assert_eq!(told.len(), 1, "{what}");
                assert_eq!(told[0].1.drop, name);
                assert!((told[0].0 - right).abs() < 1e-4, "{what}: {told:?}");
            }
        }
    }
}

#[test]
fn rain_and_bursts_lose_no_time_either() {
    let mut drops = still();
    drops.rough = true;
    drops.add(Vec3::Y * 9.0, DROP, Vec3::ZERO);
    drops.step(HALF, &World::default(), &flat);
    let rain = Rain::new(Vec3::new(0.3, 5.0, 0.0), Vec2::ZERO, 200.0, [0.001; 2]);
    drops.rain.push(rain);
    drops.step(HALF, &World::default(), &flat);
    assert_eq!(drops.beads().count(), 2, "one comes every 5 ms");
    drops.step(HALF, &World::default(), &flat);
    assert_eq!(drops.beads().count(), 4);

    let mut drops = dropped(Vec3::Y * 0.0021, 0.002, Vec3::NEG_Y * 7.0);
    drops.rough = true;
    drops.step(TICK, &World::default(), &flat);
    let away: Vec<Bead> = drops.beads().filter(|bead| bead.normal.is_none()).collect();
    assert_eq!(away.len(), 3);
    for bead in away {
        let gone = Vec2::new(bead.at.x, bead.at.z).length();
        assert!(gone > 0.015, "it has flown since: {bead:?}");
    }
}

#[test]
fn none_gives_way_before_there_is_one_to_come() {
    for rough in [false, true] {
        for rate in [60_u16, 120] {
            let dt = 1.0 / f32::from(rate);
            let mut drops = still();
            drops.rough = rough;
            drops.most = 32;
            for i in 0..30_u8 {
                let at = Vec3::new(f32::from(i) * 0.05, 0.003, 0.0);
                drops.add(at, DROP, Vec3::ZERO);
            }
            told_from(&mut drops, dt, rate / 2);
            assert_eq!(drops.beads().count(), 30);
            let name = drops.add(Vec3::new(-0.3, 1.0, 0.0), 0.002, Vec3::NEG_Y * 5.0);
            let mut landed = false;
            for _ in 0..rate {
                drops.step(dt, &World::default(), &flat);
                let count = drops.beads().count();
                landed |= drops.landings().iter().any(|own| Some(own.drop) == name);
                if landed {
                    assert_eq!(count, 32, "only as many go as burst away");
                } else {
                    assert_eq!(count, 31);
                }
            }
            assert!(landed);
        }
    }
}

#[test]
fn a_lower_limit_holds_at_once_and_what_lies_goes_first() {
    for rough in [false, true] {
        for rate in [120_u16, 240, 700, 1000] {
            let mut drops = still();
            drops.rough = rough;
            for i in 0..20_u8 {
                let high = if i < 4 { 9.0 } else { 0.003 };
                drops.add(Vec3::new(f32::from(i) * 0.05, high, 0.0), DROP, Vec3::ZERO);
            }
            told_from(&mut drops, HALF, 60);
            drops
                .rain
                .push(Rain::new(Vec3::Y * 9.0, Vec2::ZERO, 75.0, [DROP; 2]));
            told_from(&mut drops, 1.0 / f32::from(rate), 1);
            for (most, falls) in [(14, 4), (3, 3), (0, 0)] {
                drops.most = most;
                for tick in 0..rate / 20 {
                    told_from(&mut drops, 1.0 / f32::from(rate), 1);
                    let count = drops.beads().count();
                    assert_eq!(
                        count,
                        usize::try_from(most).unwrap(),
                        "{rough} {rate} {tick}"
                    );
                    let left = drops.beads().filter(|bead| bead.normal.is_none());
                    assert!(left.count() >= falls, "{rough} {rate} {tick}");
                }
            }
        }
    }
}

#[test]
fn what_is_still_to_come_is_saved_and_goes_with_the_drops() {
    let mut drops = dropped(Vec3::Y * 0.014, 0.001, Vec3::NEG_Y);
    drops.rough = true;
    assert_eq!(told_from(&mut drops, HALF, 1), []);
    drops.add(Vec3::new(1.0, 0.03, 0.0), 0.001, Vec3::NEG_Y);
    let mut other: Drops = serde_json::from_str(&bits(&drops)).unwrap();
    assert_eq!(drops.frame(), other.frame());
    let mut cleared = drops.clone();
    cleared.clear();
    assert_eq!(told_from(&mut cleared, HALF, 9), []);
    let mut landed = 0;
    for _ in 0..9 {
        let told = told_from(&mut drops, HALF, 1);
        landed += told.len();
        assert_eq!(told, told_from(&mut other, HALF, 1));
        assert_eq!(bits(&drops), bits(&other));
    }
    assert_eq!(landed, 2);
}

#[test]
fn a_drop_that_lies_feels_what_is_under_it_turn_however_little() {
    let plate = Piece::new(Kind::Fixed, [block(Vec3::new(0.2, 0.005, 0.2))]);
    for live in [false, true] {
        for steep in [1.0_f32, 0.2, 0.01, -0.5] {
            for on_ground in [false, true] {
                let mut world = World::default();
                let id = (!on_ground)
                    .then(|| world.add(plate.clone().placed(Vec3::Y * -0.005, Quat::IDENTITY)));
                let ground =
                    |lean: f32| move |at: Vec2| if on_ground { at.x * lean } else { f32::NAN };
                let mut drops = dropped(Vec3::Y * 0.003, 0.002, Vec3::ZERO);
                (drops.rough, drops.liquid.cling) = (live, 0.0);
                pass_over(&mut drops, &world, 30, &ground(0.0));
                assert_eq!(only(&drops).normal, Some(Vec3::Y));
                let turn = Quat::from_rotation_z(steep.atan());
                if let Some(id) = id {
                    world.put(id, turn * Vec3::Y * -0.005, turn);
                }
                pass_over(&mut drops, &world, 1, &ground(steep));
                let what = format!("{live} {steep} {on_ground}: {:?}", only(&drops));
                let off = only(&drops).normal.unwrap().distance(turn * Vec3::Y);
                assert!(off < 1e-4, "{what}");
                pass_over(&mut drops, &world, 25, &ground(steep));
                let bead = only(&drops);
                assert!(
                    bead.at.x * steep < -1e-4 * steep.abs(),
                    "{what} now {bead:?}"
                );
                assert!(
                    (bead.at.y - bead.at.x * steep).abs() < 2e-4,
                    "{what} now {bead:?}"
                );
            }
        }
    }
}
