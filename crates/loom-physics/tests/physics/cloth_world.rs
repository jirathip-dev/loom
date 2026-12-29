use crate::cloth::{coarse, hung, lowest, sheet, strain};
use crate::{cube, fixed, flat, free, run};
use loom_physics::{Cloth, Quat, Soft, SoftId, Vec3, World};

fn busy() -> (World, SoftId) {
    let mut world = World::default();
    world.add(free(cube(0.15), Vec3::new(0.3, 0.15, 0.35)));
    let id =
        world.add_soft(sheet(0.7, 0.7, coarse()).placed(Vec3::Y * 0.5, Quat::from_rotation_x(0.2)));
    world.add_soft(sheet(0.4, 0.4, coarse()).placed(Vec3::Y * 0.7, Quat::IDENTITY));
    (world, id)
}

fn go(world: &mut World, id: SoftId, ticks: u16) {
    for _ in 0..ticks {
        world.blow(id, &|at| Vec3::new(at.y * 3.0, 0.0, 1.0));
        run(world, 1, &flat);
    }
}

fn bits(world: &World) -> String {
    serde_json::to_string(world).unwrap()
}

#[test]
fn the_same_run_gives_the_same_bits_and_a_saved_one_goes_on() {
    let ((mut one, id), (mut other, _)) = (busy(), busy());
    go(&mut one, id, 40);
    go(&mut other, id, 40);
    assert_eq!(bits(&one), bits(&other));
    let mut resumed: World = serde_json::from_str(&bits(&one)).unwrap();
    go(&mut one, id, 30);
    go(&mut resumed, id, 30);
    assert_eq!(bits(&one), bits(&resumed));
    assert_eq!(one.presses(), resumed.presses());
}

#[test]
fn a_soft_piece_saved_before_there_was_cloth_still_loads() {
    let stuffed = Soft::stuffed([cube(0.1)], 0.1);
    let mut saved = serde_json::to_value(&stuffed).unwrap();
    saved.as_object_mut().unwrap().remove("web").unwrap();
    let loaded: Soft = serde_json::from_value(saved).unwrap();
    assert_eq!(
        serde_json::to_string(&loaded).unwrap(),
        serde_json::to_string(&stuffed).unwrap()
    );
}

#[test]
fn no_number_however_bad_does_harm() {
    let bad = [f32::NAN, f32::INFINITY, -1.0, 0.0, 1e30, 1e-30];
    let corners = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z, Vec3::Z];
    let mut cloths = vec![
        Soft::cloth([[Vec3::NAN; 4]], coarse()),
        Soft::cloth([[Vec3::ZERO; 3]], coarse()),
        Soft::cloth([[Vec3::ZERO, Vec3::X, Vec3::X * 2.0]], coarse()),
        Soft::cloth(Vec::<[Vec3; 3]>::new(), coarse()),
        Soft::cloth([corners.map(|at| at * 1e20)], coarse()),
    ];
    for by in bad {
        for of in [
            Cloth {
                thick: by,
                ..coarse()
            },
            Cloth {
                weight: by,
                ..coarse()
            },
            Cloth {
                bend: by,
                ..coarse()
            },
            Cloth {
                grain: if by <= 1e-30 { 0.2 } else { by },
                ..coarse()
            },
        ] {
            cloths.push(Soft::cloth([corners], of));
        }
        let mut soft = Soft::cloth([corners], coarse());
        (soft.firmness, soft.damping, soft.drag) = (by, by, by);
        cloths.push(soft);
    }
    for (at, soft) in cloths.into_iter().enumerate() {
        let mut world = World::default();
        let id = world.add_soft(soft.placed(Vec3::Y * 0.05, Quat::IDENTITY));
        for wind in [f32::NAN, 1e30, 1.0] {
            world.blow(id, &|_| Vec3::splat(wind));
            run(&mut world, 3, &flat);
        }
        let own = world.soft(id).unwrap();
        assert!(own.places().iter().all(|at| at.is_finite()), "cloth {at}");
        let _: World = serde_json::from_str(&bits(&world)).unwrap();
    }
}

#[test]
fn a_grain_too_fine_is_made_coarser() {
    let of = Cloth {
        grain: 1e-4,
        ..Cloth::default()
    };
    let count = sheet(1.0, 1.0, of).places().len();
    assert!(count > 1000 && count <= 4096, "{count}");
}

#[test]
fn a_rough_one_ends_about_where_the_fine_one_does() {
    let ends = [false, true].map(|rough| {
        let (mut world, id, rest) = hung(coarse());
        world.soft_mut(id).unwrap().rough = rough;
        run(&mut world, 420, &flat);
        let soft = world.soft(id).unwrap();
        assert!(strain(soft, &rest)[1] < 0.1);
        lowest(soft)
    });
    assert!((ends[0] - ends[1]).abs() < 0.06, "{ends:?}");
}

#[test]
fn a_held_one_goes_with_its_pose_and_the_rest_lags_no_further_than_it_may() {
    let (mut world, id, rest) = hung(coarse());
    let mut lags = 0.0_f32;
    for tick in 0..90_u8 {
        let to = Vec3::new(f32::from(tick) * 0.03, 2.0, 0.0);
        let turn = Quat::from_rotation_x(1.4);
        world.lead(id, &|at| turn * at + to, 0.3);
        run(&mut world, 1, &flat);
        let each = rest.places().iter().zip(world.soft(id).unwrap().places());
        for (own, now) in each {
            let off = (turn * *own + to).distance(*now);
            let held = own.z < 1e-6 && (own.x < 1e-6 || own.x > 1.0 - 1e-6);
            let most = if held { 1e-4 } else { 0.32 };
            assert!(tick == 0 || off < most, "{off} off at {tick}");
            lags = lags.max(off);
        }
    }
    assert!(lags > 0.05, "it lags by no more than {lags}");
}

#[test]
fn let_go_or_cut_loose_it_falls() {
    let (mut world, id, _) = hung(coarse());
    run(&mut world, 30, &flat);
    world.soft_mut(id).unwrap().let_go();
    run(&mut world, 120, &flat);
    let top = world.soft(id).unwrap().places().iter().map(|at| at.y);
    assert!(top.fold(0.0, f32::max) < 0.3);

    let mut world = World::default();
    let rail = world.add(fixed(cube(0.05), Vec3::new(0.0, 2.0, 0.0)));
    let id = world.add_soft(sheet(0.4, 0.4, coarse()).placed(Vec3::Y * 1.94, Quat::IDENTITY));
    let seam = world.sew(rail, id, Vec3::Y * 1.94).unwrap();
    run(&mut world, 240, &flat);
    let places = |world: &World| world.soft(id).unwrap().places().to_vec();
    assert!((places(&world)[0] - Vec3::Y * 1.94).length() < 0.02);
    assert!(lowest(world.soft(id).unwrap()) > 1.3);
    assert!(world.unsew(seam));
    run(&mut world, 120, &flat);
    assert!(lowest(world.soft(id).unwrap()) < 0.1);
}

#[test]
fn pinned_all_round_it_lies_still_in_a_pose_that_moves_and_turns() {
    let mut soft = sheet(1.0, 0.7, coarse());
    let brink = |at: &Vec3| at.x < 0.001 || at.x > 0.999 || at.z < 0.001 || at.z > 0.699;
    let edge = soft.places().iter().copied().filter(brink);
    for at in edge.collect::<Vec<Vec3>>() {
        soft.hold(at);
    }
    for axis in [Vec3::X, Vec3::Z, Vec3::new(0.6, 0.0, 0.8)] {
        for from in 0..8_u8 {
            for speed in [0.0, 1e-4, 1.0] {
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                let pose = |tick: u8| {
                    let gone = f32::from(tick) * speed / 60.0;
                    let turn = Quat::from_axis_angle(axis, f32::from(from) * 0.8 + gone);
                    (turn, turn * Vec3::Y + axis * gone)
                };
                let (turn, at) = pose(0);
                let id = world.add_soft(soft.clone().placed(at, turn));
                for tick in 0..40 {
                    let (turn, to) = pose(tick);
                    world.lead(id, &|own| turn * own + to, f32::INFINITY);
                    run(&mut world, 1, &|_| f32::NEG_INFINITY);
                    let now = world.soft(id).unwrap().places().iter();
                    let off = now.zip(soft.places());
                    let off = off.map(|(now, own)| now.distance(turn * *own + to));
                    let off = off.fold(0.0, f32::max);
                    let most = if speed < 1.0 { 0.001 } else { 0.1 };
                    assert!(
                        off < most,
                        "about {axis} from {from}, at {speed}: {off} off at {tick}"
                    );
                }
            }
        }
    }
}
