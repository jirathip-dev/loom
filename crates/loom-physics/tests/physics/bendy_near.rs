use crate::bendy_crossed::{kinds, tilted};
use crate::drops_soft::leaf;
use crate::thick::{kinds as matters, part};
use crate::{dense, flat, marks, none, orb};
use loom_physics::{Kind, Matter, Piece, Quat, Soft, SoftId, Thick, Thing, Vec3, Water, World};

const RATES: [f32; 4] = [24.0, 60.0, 96.0, 144.0];

type Bits = Vec<[u32; 3]>;

fn bits(world: &World, ids: &[SoftId]) -> Bits {
    let hard = world.pieces().map(|(_, own)| own.place().0);
    let soft = ids.iter().flat_map(|id| marks(world.soft(*id).unwrap()));
    let each = hard.chain(soft.map(|(_, at)| at));
    each.map(|at| at.to_array().map(f32::to_bits)).collect()
}

fn apart(world: &World) -> bool {
    let mut each = world.presses().iter();
    !each.any(|press| matches!(press.other, Some(Thing::Soft(_))))
}

fn ball(at: Vec3) -> Piece {
    Piece::new(Kind::Free, [dense(orb(0.02), 50.0)]).placed(at, Quat::IDENTITY)
}

#[test]
fn a_ball_on_one_that_is_only_near_another_and_all_far_off_go_as_if_that_were_not_there() {
    let kinds = kinds();
    for rate in RATES {
        for (nth, one) in kinds.iter().enumerate() {
            for other in [one, &kinds[(nth + 1) % kinds.len()]] {
                let played = |gap: f32| {
                    let mut world = World::default();
                    world.gravity = Vec3::NEG_Z * 9.8;
                    let strap = |own: &Soft| own.clone().held(Vec3::ZERO);
                    let own = world.add_soft(strap(&one.1));
                    let near = Vec3::NEG_Z * gap;
                    let beside = strap(&other.1).placed(near, Quat::IDENTITY);
                    let beside = world.add_soft(beside);
                    world.add(ball(Vec3::new(0.0, 0.12, 0.03)));
                    world.add(ball(Vec3::new(3.0, 0.5, 0.0)));
                    let far = strap(&one.1).placed(Vec3::X * -3.0, Quat::IDENTITY);
                    let far = world.add_soft(far);
                    let mut met = false;
                    let steps = (0_u16..).take_while(|step| f32::from(*step) < rate * 0.2);
                    let each = steps.map_while(|step| {
                        let turn = Quat::from_rotation_z(f32::from(step) * 3.0 / rate);
                        world.lead(own, &|at| turn * at, 0.004);
                        world.lead(beside, &|at| near + turn * at, 0.004);
                        world.step(rate.recip(), &none);
                        let on = |id| world.presses().iter().any(|press| press.soft == id);
                        (apart(&world) && !on(beside)).then(|| {
                            met |= on(own);
                            bits(&world, &[own, far])
                        })
                    });
                    let each: Vec<Bits> = each.collect();
                    (met, each)
                };
                let [alone, near] = [0.5, 0.03].map(played);
                let told = format!("{} by {} at {rate}", one.0, other.0);
                assert!(alone.0 && near.0, "{told}: the ball never lay on it");
                assert!(alone.1.starts_with(&near.1), "{told}");
            }
        }
    }
}

#[test]
fn a_ball_on_the_ground_lies_alike_however_two_beside_it_turn_or_lean() {
    let strap = &kinds()[0].1;
    for rate in RATES {
        for turns in [0.05, 0.8] {
            let played = |gap: f32, leans: f32| {
                let mut world = World::default();
                let mut met = false;
                let ids = [0.0, gap].map(|far| {
                    let own = strap.clone().held(Vec3::ZERO);
                    world.add_soft(own.placed(Vec3::Z * far, Quat::IDENTITY))
                });
                world.add(ball(Vec3::new(2.0, 0.5, 0.0)));
                world.add(ball(Vec3::new(0.14, 0.5, 0.2)));
                let each = (1..=6_u8).map(|step| {
                    let turn = Quat::from_rotation_z(turns * f32::from(step));
                    for (id, far) in ids.into_iter().zip([0.0, gap]) {
                        let nearer = far * (1.0 - leans * f32::from(step).min(4.0));
                        world.lead(id, &|at| Vec3::Z * nearer + turn * at, 0.05);
                    }
                    world.step(rate.recip(), &flat);
                    met |= !apart(&world);
                    bits(&world, &[])
                });
                let each: Vec<Bits> = each.collect();
                (met, each)
            };
            let [alone, near, against] =
                [(0.08, 0.0), (0.006, 0.0), (0.006, 0.11)].map(|(gap, leans)| played(gap, leans));
            assert!(!alone.0 && against.0, "at {rate}, {turns}");
            assert_eq!(near.1, alone.1, "near, at {rate}, {turns}");
            assert_eq!(against.1, alone.1, "against, at {rate}, {turns}");
        }
    }
}

fn splashed(matter: Option<Matter>, gap: f32, rate: f32) -> (Bits, f32) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let own = leaf(0.12, 0.05, 0.002, 6);
    let under = Vec3::NEG_Y * (gap + 0.002);
    let ids = [Vec3::ZERO, under, Vec3::X * 2.0]
        .map(|at| world.add_soft(own.clone().placed(at, Quat::IDENTITY)));
    world.add(ball(Vec3::new(2.05, 0.05, 0.0)));
    let dt = rate.recip();
    world.step(dt, &none);
    let end = own.bind(Vec3::X * 0.12);
    let tip = |world: &World| world.soft(ids[0]).unwrap().at(&end);
    let before = tip(&world);
    let over = part(Vec3::splat(0.02), Vec3::new(0.07, 0.0225, 0.0));
    let fast = Vec3::NEG_Y * (0.007 * rate);
    if let Some(matter) = matter {
        let mut thick = Thick::live(matter);
        thick.fill(over, fast, &world, &none);
        thick.step(dt, &mut world, &none);
    } else {
        let mut water = Water::live();
        water.fill(over, fast, &world, &none);
        water.step(dt, &mut world, &none);
    }
    (
        bits(&world, &[ids[0], ids[2]]),
        tip(&world).distance(before),
    )
}

#[test]
fn water_and_thick_matter_move_one_that_is_only_near_its_like_as_if_that_were_not_there() {
    let thick = matters().map(|(name, matter)| (name, Some(matter)));
    for (told, matter) in thick.into_iter().chain([("water", None)]) {
        for rate in RATES {
            let (alone, _) = splashed(matter, 0.5, rate);
            for gap in [0.018, 0.012] {
                let (near, moved) = splashed(matter, gap, rate);
                assert!(near == alone, "{told}, {gap} off at {rate}");
                assert!(moved > 1e-5, "{told}, {gap} off at {rate}: {moved}");
            }
        }
    }
}

#[test]
fn what_leads_past_far_from_all_leaves_two_that_lean_as_they_are() {
    let kinds = kinds();
    for rate in RATES {
        let played = |also: bool| {
            let mut world = World::default();
            let ids = [&kinds[0], &kinds[3]].map(|own| {
                let own = own.1.clone().held(Vec3::ZERO);
                world.add_soft(own)
            });
            let far = also.then(|| {
                let two = [0.0, 0.01].map(|by| {
                    let own = kinds[1].1.clone().held(Vec3::ZERO);
                    own.placed(Vec3::new(4.0, 0.0, by), Quat::IDENTITY)
                });
                two.map(|own| world.add_soft(own))
            });
            let each = (0..30_u8).map(|step| {
                let at = Vec3::new(0.12, 0.0, (0.05 - f32::from(step) * 0.005).max(-0.03));
                world.lead(ids[1], &tilted(at, 0.7, 0.0), 0.06);
                if let Some([one, _]) = far {
                    let turn = Quat::from_rotation_x(f32::from(step) * 0.01);
                    world.lead(one, &|own| Vec3::X * 4.0 + turn * own, 0.05);
                }
                world.step(rate.recip(), &none);
                bits(&world, &ids)
            });
            each.collect::<Vec<Bits>>()
        };
        assert!(played(false) == played(true), "at {rate}");
    }
}

#[test]
fn two_that_cross_fast_leave_all_else_as_it_goes_without_them() {
    let kinds = kinds();
    for rate in RATES {
        let played = |cross: bool| {
            let mut world = World::default();
            world.gravity = Vec3::NEG_Z * 9.8;
            let hung = |own: usize, at: Vec3| {
                let own = kinds[own].1.clone().held(Vec3::ZERO);
                own.placed(at, Quat::IDENTITY)
            };
            let seen = world.add_soft(hung(0, Vec3::X * -3.0));
            world.add(ball(Vec3::new(-3.0, 0.12, 0.03)));
            world.add(ball(Vec3::new(2.0, 0.5, 0.0)));
            world.add_soft(hung(1, Vec3::ZERO));
            let from = Vec3::new(0.12, 0.0, 0.1);
            let id = world.add_soft(hung(5, from));
            let (mut met, mut each) = (false, Vec::new());
            for step in 0..12_u8 {
                let gone = (2.0 * f32::from(step) / rate).min(0.13);
                let down = if cross { gone } else { 0.0 };
                world.lead(id, &tilted(from - Vec3::Z * down, 0.9, 0.0), 0.06);
                world.step(rate.recip(), &none);
                met |= !apart(&world);
                each.push(bits(&world, &[seen]));
            }
            (met, each)
        };
        let [still, fast] = [false, true].map(played);
        assert!(!still.0 && (fast.0 || rate > 100.0), "at {rate}");
        assert!(still.1 == fast.1, "at {rate}");
    }
}
