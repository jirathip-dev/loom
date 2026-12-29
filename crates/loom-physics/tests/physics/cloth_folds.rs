use crate::cloth::{coarse, sheet};
use crate::{cube, flat, run};
use loom_physics::{Cloth, Kind, Piece, Quat, Soft, SoftId, Vec3, World};

fn doubled(gap: f32) -> Soft {
    let of = Cloth {
        grain: 0.06,
        ..Cloth::default()
    };
    doubled_of(gap, of)
}

fn doubled_of(gap: f32, of: Cloth) -> Soft {
    let (wide, long) = (0.3, 0.5);
    let level = |up: f32| {
        [(0.0, 0.0), (wide, 0.0), (wide, long), (0.0, long)].map(|(x, z)| Vec3::new(x, up, z))
    };
    let [low, high] = [level(0.0), level(gap)];
    let back = [low[0], low[1], high[1], high[0]];
    Soft::cloth([low, back, high], of)
}

fn fallen(rough: bool) -> (Soft, World, SoftId) {
    let mut soft = doubled(0.06);
    soft.rough = rough;
    let mut world = World::default();
    let id = world.add_soft(soft.clone().placed(Vec3::Y * 0.02, Quat::IDENTITY));
    run(&mut world, 120, &flat);
    (soft, world, id)
}

fn apart(rest: &Soft, now: &Soft) -> [f32; 2] {
    let place = |above: bool| {
        let each = rest.places().iter().zip(now.places());
        each.filter(move |(rest, _)| (rest.y > 0.03) == above && rest.z > 0.1)
            .map(|(_, now)| *now)
    };
    let gaps = place(true).map(|up| {
        let near = place(false).min_by(|a, b| {
            let off = |at: &Vec3| (at.x - up.x).hypot(at.z - up.z);
            off(a).total_cmp(&off(b))
        });
        up.y - near.unwrap().y
    });
    gaps.fold([f32::MAX, f32::MIN], |[least, most], gap| {
        [least.min(gap), most.max(gap)]
    })
}

#[test]
fn doubled_over_it_lies_on_itself_and_sleeps() {
    let (rest, world, id) = fallen(false);
    let soft = world.soft(id).unwrap();
    let [least, most] = apart(&rest, soft);
    assert!(least > 0.001, "the upper half sank to {least}");
    assert!(most < 0.02, "it lies {most} up");
    assert!(soft.asleep());
}

#[test]
fn doubled_over_it_stays_in_order_under_a_load() {
    let (rest, mut world, id) = fallen(false);
    let load = Piece::new(Kind::Free, [cube(0.1)]);
    let load = world.add(load.placed(Vec3::new(0.15, 0.13, 0.28), Quat::IDENTITY));
    run(&mut world, 240, &flat);
    let soft = world.soft(id).unwrap();
    let [least, _] = apart(&rest, soft);
    assert!(least > 0.0, "the upper half is pressed to {least}");
    let up = world.piece(load).unwrap().centre().y;
    assert!((up - 0.1).abs() < 0.01, "{up}");
    assert!(soft.asleep() && world.piece(load).unwrap().asleep());
}

#[test]
fn piled_up_in_many_folds_it_comes_to_rest() {
    let of = Cloth {
        grain: 0.04,
        ..Cloth::default()
    };
    let strip = sheet(0.2, 1.0, of);
    let mut world = World::default();
    let turn = Quat::from_rotation_x(1.5);
    let id = world.add_soft(strip.placed(Vec3::Y * 1.05, turn));
    run(&mut world, 420, &flat);
    let soft = world.soft(id).unwrap();
    let up = soft.places().iter().map(|at| at.y).fold(0.0, f32::max);
    assert!(soft.asleep(), "it goes on at {} J", soft.energy());
    assert!(up > 0.01 && up < 0.2, "{up}");
}

#[test]
fn a_rough_one_does_not_look_for_itself() {
    let (rest, world, id) = fallen(true);
    let [least, _] = apart(&rest, world.soft(id).unwrap());
    assert!(least < 0.001, "{least}");
}

#[test]
fn one_cloth_lies_on_another_whichever_was_added_first() {
    for upper_first in [false, true] {
        let mut world = World::default();
        let ups = if upper_first {
            [0.1, 0.03]
        } else {
            [0.03, 0.1]
        };
        let ids = ups.map(|up| {
            let soft = sheet(0.6, 0.6, coarse());
            let turn = Quat::from_rotation_y(up * 3.0);
            world.add_soft(soft.placed(Vec3::Y * up, turn))
        });
        run(&mut world, 120, &flat);
        let [mut low, mut high] = ids.map(|id| world.soft(id).unwrap().clone());
        if upper_first {
            std::mem::swap(&mut low, &mut high);
        }
        let inner = |at: &&Vec3| at.x > 0.1 && at.x < 0.45 && at.z > 0.1 && at.z < 0.45;
        let ups = |soft: &Soft| {
            let each = soft.places().iter().filter(inner).map(|at| at.y);
            each.fold([f32::MAX, f32::MIN], |[a, b], y| [a.min(y), b.max(y)])
        };
        let (under, on) = (ups(&low), ups(&high));
        assert!(on[0] > under[1] + 0.001, "{under:?} under {on:?}");
        assert!(on[1] < 0.02, "{on:?}");
        assert!(low.asleep() && high.asleep());
    }
}

#[test]
fn doubled_over_as_close_as_may_be_it_does_not_go_through_itself() {
    let thin = Cloth {
        grain: 0.06,
        ..Cloth::default()
    };
    let thick = Cloth {
        thick: 0.01,
        ..thin
    };
    let fine = Cloth {
        grain: 0.03,
        ..thin
    };
    for (of, gaps) in [
        (
            thin,
            &[0.0005, 0.001, 0.002, 0.003, 0.004, 0.0045, 0.005, 0.01][..],
        ),
        (fine, &[0.002, 0.004]),
        (thick, &[0.004, 0.01, 0.015, 0.02]),
    ] {
        for gap in gaps {
            for upper in [false, true] {
                let mut soft = doubled_of(*gap, of);
                let own = |at: &Vec3| (at.y > gap * 0.5) == upper;
                let pins: Vec<Vec3> = soft.places().iter().copied().filter(own).collect();
                for at in &pins {
                    soft.hold(*at);
                }
                let rest = soft.clone();
                let mut world = World::default();
                let turn = if upper {
                    Quat::from_rotation_z(std::f32::consts::PI)
                } else {
                    Quat::IDENTITY
                };
                let id = world.add_soft(soft.placed(Vec3::Y * 0.5, turn));
                for tick in 0..90 {
                    run(&mut world, 1, &flat);
                    let now = world.soft(id).unwrap().places().iter().zip(rest.places());
                    let loose = now.filter(|(_, rest)| !own(rest) && rest.z < 0.45);
                    let least = loose.map(|(now, _)| now.y).fold(f32::MAX, f32::min);
                    let floor = 0.5 - if upper { *gap } else { 0.0 };
                    assert!(
                        least > floor - 0.001,
                        "{gap} apart, {} thick, by its upper half {upper}: at {least} at {tick}",
                        of.thick
                    );
                }
            }
        }
    }
}

#[test]
fn a_cover_whose_two_halves_lie_in_one_place_stays_whole_and_sleeps() {
    let corners = [(0.0, 0.0), (0.4, 0.0), (0.4, 0.4), (0.0, 0.4)];
    let half = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    let soft = Soft::cloth([half, half], coarse());
    let mut world = World::default();
    let id = world.add_soft(soft.clone().placed(Vec3::Y * 0.02, Quat::IDENTITY));
    run(&mut world, 240, &flat);
    let now = world.soft(id).unwrap();
    let up = now.places().iter().map(|at| at.y).fold(0.0, f32::max);
    assert!(now.asleep() && up < 0.02, "{up}, {} J", now.energy());
}
