use crate::cloth::{grained, sheet};
use crate::saved_before::RATES;
use crate::{block, slice};
use loom_physics::{Cloth, Soft, SoftId, Tearing, Vec3, World};

fn cloth() -> Soft {
    sheet(0.1, 0.2, grained(0.05))
}

pub(crate) fn samples() -> [(Soft, Vec3); 3] {
    let block = Soft::stuffed([block(Vec3::new(0.1, 0.05, 0.05))], 0.05);
    let stem = Soft::bendy(
        [Vec3::ZERO, Vec3::X * 0.2].map(|at| slice(at, 0.02, 0.01)),
        Vec3::Y,
        500.0,
        7,
    );
    [
        (cloth(), Vec3::new(0.05, 0.0, 0.1)),
        (block, Vec3::ZERO),
        (stem, Vec3::X * 0.1),
    ]
}

pub(crate) fn rule(at: Vec3) -> Tearing {
    let mut rule = Tearing::new(1.0).along([at - Vec3::Z * 0.1, at + Vec3::Z * 0.1], 0.08);
    rule.speed = 1.5;
    rule
}

fn stretch(world: &mut World, id: SoftId, centre: Vec3, dt: f32) {
    world.lead(
        id,
        &|p| (p - centre) * Vec3::new(1.25, 1.0, 1.0) + Vec3::Y,
        0.0,
    );
    world.step(dt, &|_| 0.0);
}

fn saved(world: &World) -> Vec<u8> {
    serde_json::to_vec(world).unwrap()
}

#[test]
fn a_save_from_before_tearing_stays_whole() {
    let bytes = include_bytes!("before_tear.json");
    for dt in RATES {
        let mut world: World = serde_json::from_slice(bytes).unwrap();
        let id = world.softs().next().unwrap().0;
        let mut expected = World::default();
        expected.add_soft(sheet(0.1, 0.2, Cloth::default()).held(Vec3::X * 0.1));
        for _ in 0..8 {
            stretch(&mut world, id, Vec3::ZERO, dt);
            stretch(&mut expected, id, Vec3::ZERO, dt);
            assert_eq!(world.tears(), []);
            assert_eq!(saved(&world), saved(&expected));
        }
    }
}

#[test]
fn the_tip_and_the_two_sides_survive_a_save_and_a_copy() {
    for dt in RATES {
        for (kind, (soft, centre)) in samples().into_iter().enumerate() {
            let mut world = World::default();
            let id = world.add_soft(soft.tearable(rule(centre)));
            let mut slit = false;
            let mut apart = false;
            for _ in 0..90 {
                let mut restored: World = serde_json::from_slice(&saved(&world)).unwrap();
                let mut copy = world.clone();
                for own in [&mut world, &mut copy, &mut restored] {
                    stretch(own, id, centre, dt);
                }
                assert!(
                    saved(&world) == saved(&copy) && saved(&world) == saved(&restored),
                    "copy or load {kind} {dt}"
                );
                if let Some(change) = world.tears().first() {
                    assert_eq!(change.original, id);
                    assert!(change.pull > 0.0 && change.tip.is_finite());
                    let roots = [centre - Vec3::X * 0.035, centre + Vec3::X * 0.035];
                    let sides = roots.map(|p| {
                        let (part, root) = change.bind(&world, p).unwrap();
                        let at = world.soft(part).unwrap().at(&root);
                        assert!(at.is_finite());
                        part
                    });
                    if change.pieces.len() == 2 {
                        apart = true;
                        assert_ne!(
                            sides[0], sides[1],
                            "both fibres stayed together {kind} {dt}"
                        );
                        let mut after: World = serde_json::from_slice(&saved(&world)).unwrap();
                        assert_eq!(after.tears(), world.tears());
                        for _ in 0..3 {
                            after.step(dt, &|_| 0.0);
                            world.step(dt, &|_| 0.0);
                            assert!(saved(&after) == saved(&world));
                        }
                        break;
                    }
                    slit = true;
                }
            }
            assert!(apart, "no split {kind} {dt}");
            assert!(kind == 2 || slit, "no slit {kind} {dt}");
        }
    }
}

#[test]
fn disabled_and_unreachable_strength_give_the_same_motion() {
    for dt in RATES {
        for (soft, _) in samples() {
            let mut plain = World::default();
            let mut tough = World::default();
            let original = plain.add_soft(soft.clone());
            let same = tough.add_soft(soft.tearable(Tearing::new(f32::MAX)));
            for _ in 0..8 {
                plain.step(dt, &|_| 0.0);
                tough.step(dt, &|_| 0.0);
                let (left, right) = (plain.soft(original).unwrap(), tough.soft(same).unwrap());
                assert_eq!(left.place(), right.place());
                assert_eq!(left.velocity(), right.velocity());
                assert_eq!(left.places(), right.places());
                assert_eq!(tough.tears(), []);
            }
        }
    }
}
