use crate::drops::{DROP, NONE, dropped, only, still};
use crate::{TICK, block, cube, dense, flat, free, orb, slice};
use loom_physics::{Cloth, Drops, Panel, PieceId, Quat, Rain, Soft, Thing, Vec2, Vec3, World};

fn blade(thick: f32) -> Soft {
    let slices = [0.0, 0.1].map(|x| slice(Vec3::X * x, 0.02, thick));
    let mut soft = Soft::bendy(slices, Vec3::Z, 700.0, 6).held(Vec3::ZERO);
    soft.firmness = 1e8;
    soft
}

fn after(world: &mut World, drops: &mut Drops, ticks: u16) {
    for _ in 0..ticks {
        world.step(TICK, &flat);
        drops.step(TICK, world, &flat);
        drops.push(world);
    }
}

#[test]
fn a_drop_knocks_a_leaf_and_a_cloth_and_stirs_no_crate() {
    let cloth = Cloth {
        weight: 0.05,
        ..Cloth::default()
    };
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.1, 0.0, z * 0.1));
    let sheet = Soft::cloth([Panel::Four(corners)], cloth);
    let sheet = corners.into_iter().fold(sheet, Soft::held);
    for (soft, x) in [(blade(0.0003), 0.095), (sheet, 0.0)] {
        let mut world = World::default();
        let id = world.add_soft(soft.placed(Vec3::Y, Quat::IDENTITY));
        for _ in 0..600 {
            world.step(TICK, &flat);
        }
        let on = world.soft(id).unwrap().bind(Vec3::X * x);
        let lies = world.soft(id).unwrap().at(&on);
        let at = lies + Vec3::Y * 0.03;
        let mut calm = world.clone();
        let mut drops = dropped(at, DROP, Vec3::NEG_Y * 3.0);
        drops.step(TICK, &calm, &flat);
        assert_eq!(drops.landings()[0].on, Some(Thing::Soft(id)));
        let before = world.soft(id).unwrap().velocity();
        drops.push(&mut world);
        let soft = world.soft(id).unwrap();
        assert!(!soft.asleep());
        let push = (soft.velocity() - before) * soft.mass();
        let hit = drops.landings()[0].impulse;
        assert!(push.y < 0.0 && push.y > -hit * 1.01, "{push} {hit}");
        let mut far = 0.0_f32;
        for _ in 0..30 {
            world.step(TICK, &flat);
            calm.step(TICK, &flat);
            let [own, other] = [&world, &calm].map(|own| own.soft(id).unwrap().at(&on).y);
            far = far.max(other - own);
        }
        assert!(far > 5e-4 && far < 0.05, "{far}");
    }

    let mut world = World::default();
    let id = world.add(free(cube(0.1), Vec3::Y * 0.1));
    crate::run(&mut world, 60, &flat);
    let before = world.piece(id).unwrap().clone();
    assert!(before.asleep());
    let mut drops = dropped(Vec3::Y * 0.21, 0.003, Vec3::NEG_Y * 8.0);
    after(&mut world, &mut drops, 10);
    assert_eq!(world.piece(id).unwrap(), &before, "it sleeps on");
}

#[test]
fn a_light_ball_is_pushed_by_as_much_as_hits_it_and_takes_the_drop_along() {
    for (density, heavy) in [(1.0, false), (30.0, false), (5000.0, true)] {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add(free(dense(orb(0.02), density), Vec3::ZERO));
        let mut drops = dropped(Vec3::Y * 0.03, 0.002, Vec3::NEG_Y * 2.0);
        world.step(TICK, &NONE);
        drops.step(TICK, &world, &NONE);
        let landing = drops.landings()[0];
        drops.push(&mut world);
        let piece = world.piece(id).unwrap();
        let drop = landing.impulse / landing.speed;
        let right = landing.speed * drop / (drop + piece.mass());
        let speed = -piece.velocity.y;
        if heavy {
            assert!(speed.abs() < 1e-9, "{speed}");
        } else {
            assert!((speed / right - 1.0).abs() < 0.01, "{speed} {right}");
        }
    }
}

#[test]
fn rain_moves_only_what_is_light_and_a_drop_without_a_push_moves_nothing() {
    let run = |pushes: bool| {
        let mut world = World::default();
        let id = world.add_soft(blade(0.0003).placed(Vec3::Y * 0.3, Quat::IDENTITY));
        let mut drops = still();
        let mut rain = Rain::new(
            Vec3::new(0.05, 0.6, 0.0),
            Vec2::new(0.05, 0.01),
            60.0,
            [DROP; 2],
        );
        rain.velocity = Vec3::NEG_Y * 4.0;
        drops.rain.push(rain);
        let mut most = 0.0_f32;
        for tick in 0..240 {
            world.step(TICK, &flat);
            drops.step(TICK, &world, &flat);
            if pushes {
                drops.push(&mut world);
            }
            if tick > 60 {
                most = most.max(world.soft(id).unwrap().energy());
            }
        }
        most
    };
    let [calm, rained] = [false, true].map(run);
    assert!(rained > calm * 10.0 && rained < 1e-3, "{calm} {rained}");
}

fn struck(drift: Vec3, spin: Vec3, rough: bool) -> (World, PieceId, Drops) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let mut ball = free(dense(orb(0.02), 1.0), Vec3::ZERO);
    (ball.drag, ball.spin_drag) = (0.0, 0.0);
    (ball.velocity, ball.spin) = (drift, spin);
    let id = world.add(ball);
    let mut drops = dropped(Vec3::Y * 0.03, 0.002, Vec3::NEG_Y * 0.8 + drift);
    drops.rough = rough;
    for _ in 0..4 {
        world.step(TICK, &NONE);
        drops.step(TICK, &world, &NONE);
        drops.push(&mut world);
        if !drops.landings().is_empty() {
            return (world, id, drops);
        }
    }
    panic!("{drops:?}");
}

#[test]
fn a_light_ball_and_the_drop_that_hit_it_go_on_together() {
    for rough in [false, true] {
        for drift in [Vec3::ZERO, Vec3::X, Vec3::new(0.3, 0.5, -2.0)] {
            let (mut world, id, mut drops) = struck(drift, Vec3::ZERO, rough);
            let start = world.piece(id).unwrap().clone();
            let part = only(&drops).volume() * 1000.0 / start.mass();
            let own = drift - Vec3::Y * 0.8 * part / (1.0 + part);
            for tick in 0..30 {
                let what = format!("{rough} {drift} {tick}");
                let ball = world.piece(id).unwrap();
                assert!(ball.velocity.distance(own) < 0.01, "{what} {ball:?}");
                assert!(ball.spin.length() < 0.2, "{what} {}", ball.spin);
                let bead = only(&drops);
                assert_eq!(bead.on, Some(Thing::Piece(id)), "{what} {bead:?}");
                let goes = ball.velocity_at(bead.at);
                assert!(bead.velocity.distance(goes) < 0.02, "{what} {bead:?}");
                assert!(bead.at.distance(ball.centre()) - 0.02 < 5e-5, "{what}");
                world.step(TICK, &NONE);
                drops.step(TICK, &world, &NONE);
                drops.push(&mut world);
            }
        }
    }
}

#[test]
fn a_ball_that_spins_is_hit_where_the_drop_met_it() {
    for rough in [false, true] {
        for spin in [Vec3::Z * 10.0, Vec3::X * -20.0, Vec3::Y * 15.0] {
            let (world, id, _) = struck(Vec3::X * 0.5, spin, rough);
            let ball = world.piece(id).unwrap();
            assert!(
                ball.spin.distance(spin) < 0.5,
                "{rough} {spin} {}",
                ball.spin
            );
            assert!(ball.velocity.y < -0.2, "{}", ball.velocity);
        }
    }
}

#[test]
fn a_leaf_that_goes_is_hit_where_the_drop_met_it_and_keeps_it() {
    for rough in [false, true] {
        for drift in [0.0, 3.0] {
            let mut world = World::default();
            world.gravity = Vec3::ZERO;
            let slices = [-0.05, 0.05].map(|x| slice(Vec3::X * x, 0.03, 0.0003));
            let mut soft = Soft::bendy(slices, Vec3::Z, 100.0, 4);
            (soft.firmness, soft.drag) = (1e9, 0.0);
            soft.throw(Vec3::X * drift, Vec3::ZERO);
            let id = world.add_soft(soft);
            let start = Vec3::new(0.0, 0.006, 0.0);
            let velocity = Vec3::new(drift, -0.5, 0.0);
            let mut drops = dropped(start, 0.0012, velocity);
            drops.rough = rough;
            let (mut hit, mut fast) = (false, 0.0_f32);
            for tick in 0..30 {
                world.step(TICK, &NONE);
                drops.step(TICK, &world, &NONE);
                drops.push(&mut world);
                hit |= !drops.landings().is_empty();
                fast = fast.min(world.soft(id).unwrap().velocity().y);
                let what = format!("{rough} {drift} {tick} {:?}", only(&drops));
                assert_eq!(only(&drops).on.is_some(), hit, "{what}");
            }
            assert!(hit && fast < -0.01 && fast > -0.1, "{fast}");
            let soft = world.soft(id).unwrap();
            let [low, high] = [-0.05, 0.05].map(|x| soft.at(&soft.bind(Vec3::X * x)).y);
            assert!((low - high).abs() < 0.002, "it does not tip: {low} {high}");
        }
    }
}

const LIGHT: Vec3 = Vec3::new(0.02, 0.005, 0.02);

fn shower(drops: &[(Vec3, f32)], speed: f32, rough: bool) -> Drops {
    let mut all = still();
    all.rough = rough;
    for (at, radius) in drops {
        let toward = Vec3::NEG_Y * at.y.signum() * speed;
        all.add(*at, *radius, toward).unwrap();
    }
    all
}

fn go_along(world: &World, drops: &Drops, on: Thing, what: &str) {
    for bead in drops.beads() {
        assert_eq!(bead.on, Some(on), "{what} {bead:?}");
        let Thing::Piece(id) = on else {
            continue;
        };
        let piece = world.piece(id).unwrap();
        let goes = piece.velocity_at(bead.at);
        let slides = bead.velocity.distance(goes);
        let turns = piece.spin.length_squared() * bead.at.distance(piece.centre());
        let slack = 0.02 + (world.gravity.length() + turns) * TICK;
        assert!(slides < slack, "{what} {bead:?} {goes}");
    }
}

fn foam(gravity: Vec3) -> (World, PieceId) {
    let mut world = World::default();
    world.gravity = gravity;
    let mut foam = free(dense(block(LIGHT), 10.0), Vec3::ZERO);
    (foam.drag, foam.spin_drag) = (0.0, 0.0);
    let id = world.add(foam);
    (world, id)
}

#[test]
fn drops_that_hit_a_light_piece_in_one_tick_all_go_on_with_it() {
    let over = |x: f32, z: f32, high: f32| Vec3::new(x, 0.005 + high, z);
    let under = |x: f32, high: f32| Vec3::new(x, -0.005 - high, 0.0);
    let scenes = [
        vec![
            (over(-0.01, 0.0, 0.006), 0.003),
            (over(0.01, 0.0, 0.006), 0.003),
        ],
        vec![
            (over(0.0, 0.0, 0.006), 0.003),
            (over(0.015, 0.0, 0.006), 0.003),
        ],
        vec![
            (over(-0.01, 0.0, 0.004), 0.003),
            (over(0.01, 0.0, 0.009), 0.0015),
        ],
        vec![
            (over(-0.01, 0.01, 0.006), 0.002),
            (under(0.01, 0.006), 0.001),
        ],
        vec![
            (over(-0.012, -0.012, 0.004), 0.002),
            (over(0.012, -0.012, 0.005), 0.002),
            (over(0.012, 0.012, 0.006), 0.002),
            (over(-0.012, 0.012, 0.007), 0.002),
            (over(0.0, 0.0, 0.008), 0.002),
        ],
    ];
    for (at, scene) in scenes.iter().enumerate() {
        for rough in [false, true] {
            for gravity in [Vec3::ZERO, Vec3::NEG_Y * 9.81] {
                let (mut world, id) = foam(gravity);
                let mut drops = shower(scene, 0.6, rough);
                let balanced = matches!(at, 0 | 4);
                let (mut landed, mut since) = (0, 0);
                for tick in 0..30 {
                    world.step(TICK, &NONE);
                    drops.step(TICK, &world, &NONE);
                    drops.push(&mut world);
                    landed += drops.landings().len();
                    since += u8::from(landed == scene.len());
                    if since > 0 {
                        let what = format!("{at} {rough} {gravity} {tick}");
                        go_along(&world, &drops, id.into(), &what);
                    }
                    if since == 3 && !balanced {
                        break;
                    }
                }
                assert_eq!(landed, scene.len(), "{at} {rough} {gravity}");
            }
        }
    }
}

#[test]
fn many_drops_push_a_light_piece_no_harder_than_all_they_had() {
    for count in [1_u8, 2, 4, 12] {
        for rough in [false, true] {
            let (mut world, id) = foam(Vec3::ZERO);
            let each = (0..count).map(|at| {
                let turn = std::f32::consts::TAU * f32::from(at) / f32::from(count);
                let far = if count == 1 { 0.0 } else { 0.014 };
                (Vec3::new(turn.cos() * far, 0.008, turn.sin() * far), 0.002)
            });
            let each: Vec<_> = each.collect();
            let mut drops = shower(&each, 0.6, rough);
            world.step(TICK, &NONE);
            drops.step(TICK, &world, &NONE);
            assert_eq!(drops.landings().len(), usize::from(count));
            let drop = drops.landings()[0].impulse / drops.landings()[0].speed;
            drops.push(&mut world);
            let piece = world.piece(id).unwrap();
            let wet = drop * f32::from(count);
            let right = Vec3::NEG_Y * 0.6 * wet / (wet + piece.mass());
            let off = piece.velocity.distance(right);
            assert!(off < 0.006, "{count} {rough} {} {right}", piece.velocity);
            assert!(piece.spin.length() < 0.5, "{count} {rough} {}", piece.spin);
        }
    }
}

#[test]
fn a_drop_that_lies_on_a_light_piece_stays_when_others_hit_it() {
    for rough in [false, true] {
        for gravity in [Vec3::ZERO, Vec3::NEG_Y * 9.81] {
            for near in [0.004, 0.012] {
                let (mut world, id) = foam(gravity);
                let mut drops = shower(&[(Vec3::new(-near, 0.008, 0.0), 0.003)], 0.05, rough);
                for tick in 0..40 {
                    if tick == 10 {
                        let piece = world.piece(id).unwrap().clone();
                        for x in [near, 0.0] {
                            let at = piece.centre() + piece.place().1 * Vec3::new(x, 0.009, 0.0);
                            let fast = piece.velocity_at(at) - Vec3::Y * 0.6;
                            drops.add(at, 0.003, fast).unwrap();
                        }
                    }
                    world.step(TICK, &NONE);
                    drops.step(TICK, &world, &NONE);
                    drops.push(&mut world);
                    if tick == 9 || tick > 12 {
                        let what = format!("{rough} {gravity} {near} {tick}");
                        go_along(&world, &drops, id.into(), &what);
                    }
                }
            }
        }
    }
}

#[test]
fn drops_that_hit_what_gives_in_one_tick_all_stay_on_it() {
    let leaf = || {
        let slices = [-0.02, 0.02].map(|x| slice(Vec3::X * x, 0.03, 0.0003));
        let mut soft = Soft::bendy(slices, Vec3::Z, 100.0, 4);
        (soft.firmness, soft.drag) = (1e9, 0.0);
        soft
    };
    let sheet = || {
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let corners = corners.map(|(x, z)| Vec3::new(x * 0.02, 0.0, z * 0.02));
        let of = Cloth {
            weight: 0.05,
            ..Cloth::default()
        };
        Soft::cloth([Panel::Four(corners)], of)
    };
    let pad = || Soft::stuffed([dense(block(LIGHT), 10.0)], 0.01);
    let kinds: [(&str, &dyn Fn() -> Soft, f32); 3] = [
        ("leaf", &leaf, 0.0),
        ("cloth", &sheet, 0.0),
        ("pad", &pad, LIGHT.y),
    ];
    for (kind, soft, high) in kinds {
        for rough in [false, true] {
            for across in [0.004, 0.012] {
                for radius in [0.0008, 0.0015, 0.003] {
                    let mut world = World::default();
                    world.gravity = Vec3::ZERO;
                    let id = world.add_soft(soft());
                    let up = high + radius + 0.003;
                    let each = [-across, across].map(|x| (Vec3::new(x, up, 0.0), radius));
                    let mut drops = shower(&each, 0.5, rough);
                    let mut landed = 0;
                    for tick in 0..5 {
                        world.step(TICK, &NONE);
                        drops.step(TICK, &world, &NONE);
                        drops.push(&mut world);
                        landed += drops.landings().len();
                        if landed > 0 {
                            let what = format!("{kind} {rough} {across} {radius} {tick}");
                            go_along(&world, &drops, id.into(), &what);
                        }
                    }
                    assert_eq!(landed, 2, "{kind} {rough} {across} {radius}");
                }
            }
        }
    }
}
