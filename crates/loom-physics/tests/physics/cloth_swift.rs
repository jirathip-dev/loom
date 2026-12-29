use crate::cloth::{coarse, sheet, strain};
use crate::{TICK, run};
use loom_physics::{Quat, Soft, Vec3, World};

const NOWHERE: f32 = f32::NEG_INFINITY;

struct Goes {
    way: Vec3,
    turn: f32,
    ticks: u8,
}

fn most_off(soft: &Soft, gives: f32, gravity: Vec3, goes: &Goes) -> f32 {
    let mut world = World::default();
    world.gravity = gravity;
    let id = world.add_soft(soft.clone().placed(Vec3::ZERO, Quat::IDENTITY));
    let mut most = 0.0_f32;
    for tick in 0..goes.ticks + 10 {
        let by = f32::from(tick.min(goes.ticks));
        let turn = Quat::from_rotation_y(goes.turn * by);
        let pose = |own: Vec3| turn * own + goes.way * by;
        world.lead(id, &pose, gives);
        run(&mut world, 1, &|_| NOWHERE);
        let now = world.soft(id).unwrap().places().iter();
        let off = now.zip(soft.places()).map(|(now, own)| {
            let to = pose(*own);
            now.distance(to) - gives - to.length() * 1e-6
        });
        most = off.fold(most, f32::max);
    }
    most
}

#[test]
fn a_pose_takes_it_along_however_fast_that_goes() {
    let far = |way: Vec3, turn: f32| Goes {
        way,
        turn,
        ticks: 1,
    };
    let ways = [
        far(Vec3::X * 3.0, 0.0),
        far(Vec3::X * 4.0, 0.0),
        far(Vec3::new(-8.0, 5.0, 3.0), 0.7),
        far(Vec3::Y * 400.0, 0.0),
        Goes {
            way: Vec3::new(3.0, 0.0, 4.0),
            turn: 0.3,
            ticks: 5,
        },
    ];
    let mut wrong = Vec::new();
    for rough in [false, true] {
        let mut soft = sheet(0.5, 0.5, coarse());
        soft.rough = rough;
        for goes in &ways {
            for gives in [0.0, 0.005, 0.1, 2.0] {
                for gravity in [Vec3::ZERO, Vec3::NEG_Y * 9.81] {
                    let off = most_off(&soft, gives, gravity, goes);
                    if off > 1e-4 {
                        let Goes { way, ticks, .. } = goes;
                        wrong.push(format!(
                            "{way} a step for {ticks}, giving {gives}, rough {rough}: {off} m too far"
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn what_hangs_free_from_pins_that_go_fast_is_not_left_behind() {
    let mut soft = sheet(0.5, 0.5, coarse());
    for x in 0..6_u8 {
        soft.hold(Vec3::X * (f32::from(x) * 0.1));
    }
    let mut world = World::default();
    let id = world.add_soft(soft.clone());
    let (mut by, mut most) = (Vec3::ZERO, 0.0_f32);
    for tick in 0..60_u8 {
        by.x += 5.0 * (f32::from(tick) / 40.0).min(1.0);
        world.lead(id, &|own| own + by, f32::INFINITY);
        run(&mut world, 1, &|_| NOWHERE);
        let [_, own] = strain(world.soft(id).unwrap(), &soft);
        most = most.max(own);
    }
    assert!(most < 3.0, "stretched by {most}");
}

#[test]
fn one_without_a_pose_goes_no_faster_than_all_else() {
    let mut world = World::default();
    let id = world.add_soft(sheet(0.5, 0.5, coarse()));
    for by in [0.0, 10.0] {
        world.lead(id, &|own| own + Vec3::X * by, 0.0);
        run(&mut world, 1, &|_| NOWHERE);
    }
    let from = world.soft(id).unwrap().centre();
    run(&mut world, 1, &|_| NOWHERE);
    let far = world.soft(id).unwrap().centre().distance(from);
    assert!(far < 200.0 * TICK * 1.01, "{far} m in a step");
}
